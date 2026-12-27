//! Passive trajectory forecasts and instantaneous planning impulses.
//! Times are absolute mission seconds. Every position is Earth-inertial.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Sample {
    pub pos: Vec3,
    /// Earth-inertial velocity, including the primary's motion.
    pub vel: Vec3,
    pub time: f64,
    pub body: Body,
}

impl Sample {
    /// Osculating orbit in the primary's frame at this forecast epoch.
    pub fn orbit(self) -> Elements {
        let local = Arc::new(self.body, self.time, self.pos, self.vel, None).local;
        Elements::from_local(self.body, local)
    }

    /// Next periapsis of the instantaneous two-body orbit. A planning aid
    /// only: atmospheric drag or contact can prevent reaching this point.
    pub fn conic_periapsis(self) -> Option<Self> {
        let state = Arc::new(self.body, self.time, self.pos, self.vel, None).local;
        let mu = self.body.mu();
        let h = state.r.cross(state.v);
        let e = state.eccentricity(mu);
        let eccentricity = e.len();
        let rp = h.dot(h) / (mu * (1. + eccentricity));
        if eccentricity < 1e-9 || rp <= 0. {
            return None;
        }
        // Universal anomaly to periapsis. Evaluate the time equation from
        // periapsis so that near escape we don't subtract two large times.
        let alpha = state.inverse_axis(mu);
        let q = -state.r.dot(state.v) / mu.sqrt();
        let root = alpha.abs().sqrt();
        let x = if alpha > 0. {
            (q * root).atan2(1. - alpha * state.r.len()).rem_euclid(TAU) / root
        } else if q < 0. {
            return None; // An outbound open orbit has already passed it.
        } else if alpha < 0. {
            (q * root / eccentricity).asinh() / root
        } else {
            q
        };
        let (_, s) = stumpff(alpha * x * x);
        let time = self.time + (rp * x + eccentricity * x.powi(3) * s) / mu.sqrt();
        if !time.is_finite() {
            return None;
        }
        let center = self.body.center(time);
        let axis = e * eccentricity.recip();
        Some(Self {
            pos: center.r + axis * rp,
            vel: center.v + h.cross(axis) * rp.recip(),
            time,
            body: self.body,
        })
    }

    fn from_arc(arc: Arc, body: Body) -> Self {
        // The last sample before an SOI change still belongs to the old
        // primary, even though advance_to has already switched frames.
        let world = arc.world();
        Self {
            pos: world.r,
            vel: world.v,
            time: arc.time,
            body,
        }
    }

    /// Interpolate inside a single vacuum forecast step. Callers must stop
    /// at its endpoint, including entry into air, a burn or a change of body.
    /// This temporary evaluator never replaces the ship's coast epoch.
    pub fn coast_at(self, time: f64) -> Option<Self> {
        let mut arc = Arc::new(self.body, self.time, self.pos, self.vel, None);
        if time < self.time || arc.in_air() {
            return None;
        }
        arc.local = Coast {
            epoch: self.time,
            initial: arc.local,
            mu: self.body.mu(),
        }
        .at(time)?;
        arc.time = time;
        Some(Self::from_arc(arc, self.body))
    }
}
/// First radial turning points within this patch. A missing apsis may be
/// outside the arc of interest or undefined.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Apsides {
    pub apo: Option<Sample>,
    pub peri: Option<Sample>,
}
impl Apsides {
    fn locate(
        &mut self,
        start: Arc,
        end: Arc,
        air: bool,
        idle: Burn<'_>,
        terrain: &Terrain,
    ) -> Option<Sample> {
        // Bracket the zero of d(|r|²)/dt, not a maximum of sampled radii.
        // At an SOI crossing both derivatives must use the outgoing primary.
        let body = start.body;
        let last = if end.body == body {
            end.local
        } else {
            let world = end.world();
            let center = body.center(end.time);
            State {
                r: world.r - center.r,
                v: world.v - center.v,
            }
        };
        // A tangential impulse often places an apsis exactly at a patch
        // endpoint. Suppress roundoff in the dot product there or the pin
        // could miss the patch altogether, or be timed one orbit late.
        let radial = |s: State| {
            let d = s.r.dot(s.v);
            if !air && d * d <= 1e-26 * s.r.dot(s.r) * s.v.dot(s.v).max(1e6) {
                0.
            } else {
                d
            }
        };
        let left = radial(start.local);
        let right = radial(last);
        let (apo, slot) = if left >= 0. && right <= 0. {
            (true, &mut self.apo)
        } else if left <= 0. && right >= 0. {
            (false, &mut self.peri)
        } else {
            return None;
        };
        if slot.is_some() || left == right || start.time == end.time {
            return None;
        }
        let coast = start.coast.unwrap_or(Coast {
            epoch: start.time,
            initial: start.local,
            mu: body.mu(),
        });
        let at = |time: f64| {
            if air {
                Some(idle.integrate(body, start.local, time - start.time))
            } else {
                coast.at(time)
            }
        };
        let e = coast.initial.eccentricity(coast.mu);
        let eccentricity = e.len();
        // A circle has no preferred apsidal direction. Roundoff in radial
        // velocity alone would otherwise produce a pair of arbitrary pins.
        if !air && eccentricity < 1e-9 {
            return None;
        }
        let (mut lo, mut hi) = (start.time, end.time);
        if left == 0. {
            hi = lo;
        } else if right == 0. {
            lo = hi;
        }
        for _ in 0..40 {
            let mid = (lo + hi) * 0.5;
            if mid == lo || mid == hi {
                break;
            }
            let s = at(mid)?;
            if (s.r.dot(s.v) > 0.) == apo {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let time = (lo + hi) * 0.5;
        let local = if air {
            at(time)?.r
        } else {
            // Pin the position to the immutable conic's eccentricity vector.
            // This stays fixed even as the display resamples a near-circle.
            let h = coast.initial.r.cross(coast.initial.v);
            let rp = h.dot(h) / (coast.mu * (1. + eccentricity));
            let signed_radius = if apo {
                let inverse_a = coast.initial.inverse_axis(coast.mu);
                if inverse_a <= 0. {
                    return None;
                }
                rp - 2. / inverse_a
            } else {
                rp
            };
            e * (signed_radius / eccentricity)
        };
        if local.len() <= body.radius() + terrain.height(body, local.normalized(), time) {
            return None;
        }
        let point = Sample {
            pos: body.center(time).r + local,
            vel: body.center(time).v + at(time)?.v,
            time,
            body,
        };
        *slot = Some(point);
        Some(point)
    }
}

/// A velocity change (m/s) in the orbital frame *before* the impulse.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Maneuver {
    pub time: f64,
    pub prograde: f64,
    pub normal: f64,
    pub radial: f64,
}
impl Maneuver {
    pub fn magnitude(self) -> f64 {
        (self.prograde.powi(2) + self.normal.powi(2) + self.radial.powi(2)).sqrt()
    }
}

/// Keep the editable orbital-frame components intact. Once a burn starts,
/// its remaining impulse is already expressed in inertial coordinates.
#[derive(Default)]
pub(super) struct Plan<'a> {
    nodes: &'a [Maneuver],
    remaining: Option<(usize, Vec3)>,
}

impl Plan<'_> {
    fn impulse(&self, index: usize, now: f64) -> Option<(Maneuver, Option<Vec3>)> {
        let mut node = *self.nodes.get(index)?;
        if !node.time.is_finite() {
            return None;
        }
        if let Some((at, dv)) = self.remaining
            && at == index
        {
            // Once the scheduled epoch has passed, the earliest possible
            // completion is from the current state. Never move later nodes.
            node.time = node.time.max(now);
            return dv.len().is_finite().then_some((node, Some(dv)));
        }
        node.magnitude().is_finite().then_some((node, None))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeState {
    pub sample: Sample,
    /// Incoming vacuum period in seconds, before applying this impulse.
    /// A sphere crossing can still interrupt the next revolution.
    pub incoming_period: Option<f64>,
    pub prograde: Vec3,
    pub normal: Vec3,
    pub radial: Vec3,
}
impl NodeState {
    fn new(sample: Sample, arc: Arc, reach: f64) -> Self {
        let state = arc.local;
        let (period, clear) = arc.preview_shape(reach);
        let up = state.r.normalized();
        let east = || {
            let e = up.clockwise();
            if e.dot(e) < 1e-22 {
                Vec3::X
            } else {
                e.normalized()
            }
        };
        let prograde = if state.v.dot(state.v) < 1e-18 {
            east()
        } else {
            state.v.normalized()
        };
        let h = up.cross(prograde);
        // Purely radial motion has no unique normal. Complete the basis
        // with local east so a transverse impulse still works.
        let normal = if h.dot(h) < 1e-22 {
            east().cross(prograde)
        } else {
            h
        }
        .normalized();
        Self {
            sample,
            incoming_period: period.filter(|p| clear && p.is_finite()),
            prograde,
            normal,
            radial: prograde.cross(normal),
        }
    }
    pub fn delta_v(self, m: Maneuver) -> Vec3 {
        self.prograde * m.prograde + self.normal * m.normal + self.radial * m.radial
    }
}

/// Each range includes both endpoints in one primary's frame. Neighbouring
/// ranges join at the same world position and time, including SOI changes.
#[derive(Debug, PartialEq)]
pub struct Patch {
    pub samples: std::ops::Range<usize>,
    pub apsides: Apsides,
    pub burns: usize,
}

#[derive(Debug, Default, PartialEq)]
pub struct Forecast {
    pub samples: Vec<Sample>,
    pub patches: Vec<Patch>,
    /// Complete closed vacuum orbit without an intervening event.
    pub closed: bool,
    /// Contact of the projected hull or feet, while the center can still be
    /// metres above the surface. A time or work limit is never an impact.
    pub impact: Option<Sample>,
    /// The reachable prefix of the requested sequence.
    pub nodes: Vec<NodeState>,
}

impl Arc {
    fn preview_shape(self, reach: f64) -> (Option<f64>, bool) {
        let state = self.coast.map_or(self.local, |c| c.initial);
        let mu = self.body.mu();
        let inv_a = state.inverse_axis(mu);
        let period = (inv_a > 0.).then(|| TAU / (mu * inv_a.powi(3)).sqrt());
        // A periapsis above the atmosphere (or lunar surface) rules out
        // crossing that boundary. Low parking orbits can use longer chords.
        let floor = self.body.clear_radius(reach);
        let clear = state.periapsis_above(mu, floor);
        (period, clear)
    }
    fn preview_air_step(self, drag: Vec3) -> f64 {
        // A planning impulse can put even a bare, lightweight part into
        // hypersonic motion at sea level. Limit the fractional speed change
        // from drag to keep the explicit integrator stable in dense air.
        let velocity = self.local.v - self.body.surface_velocity(self.local.r);
        let speed_sq = velocity.dot(velocity).max(1.);
        let accel_sq = drag.dot(drag);
        if accel_sq > speed_sq {
            0.25 * (speed_sq / accel_sq).sqrt()
        } else {
            0.25
        }
    }

    fn preview_coast_step(self, clear: bool, terrain: &Terrain) -> f64 {
        let r = self.local.r.len();
        let speed = self.local.v.len().max(1.);
        // Limit both the chord length and the gravitational deflection
        // near a slow turning point. Approach boundaries with shorter steps.
        let mut step = (0.033 * r / speed).min(0.08 * r * (r / self.body.mu()).sqrt());
        let approach = self.patch_time(|gap, rate| gap / rate.max(1.));
        step = step.min((0.8 * approach).max(2.));
        if !clear {
            let gap = if self.body.atmosphere() > 0. {
                self.gap(Shell::Air)
            } else {
                self.ground_bound(0., terrain)
            };
            step = step.min((0.8 * gap / speed).max(2.));
        }
        step
    }
}

impl Arc {
    /// The pilot and each independent vehicle supply their own hull,
    /// attitude and idle aerodynamics. No live state is advanced.
    pub(super) fn forecast(
        self,
        out: &mut Forecast,
        sweep: Sweep<'_>,
        idle: Burn<'_>,
        terrain: &Terrain,
        active: bool,
        plan: Plan<'_>,
    ) {
        let mut arc = self;
        out.samples.clear();
        out.patches.clear();
        out.impact = None;
        out.nodes.clear();
        out.closed = false;
        // Hard work limits for grazing, atmospheric and multi-encounter paths.
        let mut steps = if active { 16_384 } else { 0 };
        let mut crossings = 0;
        loop {
            let first = out.samples.len();
            out.samples.push(Sample::from_arc(arc, arc.body));
            let mut apsides = Apsides::default();
            let (period, clear) = arc.preview_shape(sweep.radius);
            // Cap displayed time and work independently. Near escape speed
            // an initially fast coast may slow almost to rest at the sphere.
            let span = period.unwrap_or(300_000_000.).min(300_000_000.);
            let node = plan
                .impulse(out.nodes.len(), self.time)
                .filter(|(m, _)| m.time >= arc.time);
            let end = node.map_or(arc.time + span, |(m, _)| m.time);
            let mut event = None;
            while arc.time < end && steps > 0 {
                steps -= 1;
                let start = arc;
                let air = start.in_air();
                // The stability limit, RK step and apsis probes start
                // from the same state. Discard its force at the next step.
                let mut trial = idle;
                let step = if air {
                    let force = idle.air.force(start.body, start.local);
                    trial.fluid = FluidForce::Initial(force);
                    start.preview_air_step(force * idle.mass.recip())
                } else {
                    start.preview_coast_step(clear, terrain)
                };
                let Ok(boundary) =
                    arc.advance_to(end.min(start.time + step), trial, step, &sweep, None)
                else {
                    break;
                };
                if arc.time <= start.time || !arc.local.v.dot(arc.local.v).is_finite() {
                    steps = 0;
                    break;
                }
                event = boundary;
                if let Some(point) = apsides.locate(start, arc, air, trial, terrain)
                    && point.time > out.samples.last().unwrap().time
                    && point.time < arc.time
                {
                    out.samples.push(point);
                }
                if !air
                    || step < 0.25
                    || event.is_some()
                    || arc.time >= end
                    || arc.time - out.samples.last().unwrap().time >= 2.
                {
                    out.samples.push(Sample::from_arc(arc, start.body));
                }
                if matches!(
                    event,
                    Some(
                        Boundary::Ground | Boundary::Pressure | Boundary::Radial(Shell::Sphere(_))
                    )
                ) {
                    break;
                }
            }
            out.patches.push(Patch {
                samples: first..out.samples.len(),
                apsides,
                burns: out.nodes.len(),
            });
            if matches!(event, Some(Boundary::Ground | Boundary::Pressure)) {
                out.impact = out.samples.last().copied();
                break;
            }
            if steps == 0 {
                break;
            }
            if matches!(event, Some(Boundary::Radial(Shell::Sphere(_)))) {
                crossings += 1;
                if crossings >= 4 {
                    break;
                }
                continue;
            }
            let Some((m, remaining)) = node else {
                // The display can wrap the elapsed prefix only on a
                // complete, single, unbroken vacuum revolution.
                out.closed = first == 0 && clear && period == Some(span) && arc.time == end;
                break;
            };
            if arc.time != m.time {
                break;
            }
            let state = NodeState::new(*out.samples.last().unwrap(), arc, sweep.radius);
            let delta = remaining.unwrap_or_else(|| state.delta_v(m));
            if delta != Vec3::ZERO {
                arc.local.v = arc.local.v + delta;
                arc.coast = None;
            }
            out.nodes.push(state);
        }
    }
}

struct Initial {
    arc: Arc,
    props: crate::airframe::Properties,
    center: Vec3,
    gear: Gear,
    gear_groups: gear::GearGroups,
    mass: f64,
    active: bool,
}

impl Initial {
    fn at(f: &Flight) -> (Self, &contact::Hull) {
        let props = f.airframe.properties(&f.stages);
        let (hull, center) = f.geometry(props);
        let state = Self {
            arc: f.arc(),
            props,
            center,
            gear: f.gear,
            gear_groups: f.gear_groups.clone(),
            mass: f.mass(),
            active: f.status == Status::Flying && !f.grounded() && f.immersion().is_none(),
        };
        (state, hull)
    }

    fn forecast(
        &self,
        hull: &contact::Hull,
        terrain: &Terrain,
        attitude: &Attitude,
        airframe: &Airframe,
        out: &mut Forecast,
        plan: Plan<'_>,
    ) {
        let sweep = Sweep::new(
            hull,
            terrain,
            self.center,
            attitude,
            self.gear_groups.view(self.gear),
            self.props.inertia,
            None,
        );
        let idle = Burn {
            fluid: FluidForce::Sample,
            air: attitude.air(airframe, self.props, self.gear_groups.view(self.gear)),
            force: 0.,
            direction: Vec3::ZERO,
            mass: self.mass,
            flow: 0.,
        };
        self.arc
            .forecast(out, sweep, idle, terrain, self.active, plan);
    }
}

/// An owned input for a prediction worker. It has no other craft,
/// assembly graph, contact solver workspace or inactive stage rows.
pub struct ForecastInput {
    initial: Initial,
    hull: contact::Hull,
    terrain: Terrain,
    attitude: Attitude,
    airframe: Airframe,
}

impl ForecastInput {
    pub fn new(f: &Flight) -> Self {
        let (mut initial, hull) = Initial::at(f);
        let mut airframe = Airframe::default();
        airframe.copy_active(&f.airframe, &mut initial.props);
        Self {
            initial,
            hull: hull.clone(),
            terrain: f.terrain.clone(),
            attitude: f.attitude.clone(),
            airframe,
        }
    }

    pub fn update(&mut self, f: &Flight) {
        let (mut initial, hull) = Initial::at(f);
        self.airframe.copy_active(&f.airframe, &mut initial.props);
        self.initial = initial;
        self.hull.clone_from(hull);
        self.terrain.clone_from(&f.terrain);
        self.attitude.clone_from(&f.attitude);
    }

    pub fn forecast_into(&self, out: &mut Forecast, nodes: &[Maneuver]) {
        self.initial.forecast(
            &self.hull,
            &self.terrain,
            &self.attitude,
            &self.airframe,
            out,
            Plan {
                nodes,
                remaining: None,
            },
        );
    }
}

impl Flight {
    /// Propagate the same conics, transitions and unpowered drag as live
    /// flight. Impulses modify only this local arc, never the ship or fuel.
    /// Supply future maneuvers in chronological order.
    pub fn forecast_into(&self, out: &mut Forecast, nodes: &[Maneuver]) {
        self.forecast_plan_into(out, nodes, None);
    }

    /// Replace only the indicated node with its remaining inertial Δv.
    pub fn forecast_plan_into(
        &self,
        out: &mut Forecast,
        nodes: &[Maneuver],
        remaining: Option<(usize, Vec3)>,
    ) {
        let (initial, hull) = Initial::at(self);
        initial.forecast(
            hull,
            &self.terrain,
            &self.attitude,
            &self.airframe,
            out,
            Plan { nodes, remaining },
        );
    }

    /// Single-path compatibility view. The map retains a Forecast instead to
    /// reuse patch and node storage and expose apsides on every segment.
    pub fn preview_into(&self, out: &mut Vec<Sample>) -> Apsides {
        let mut forecast = Forecast {
            samples: std::mem::take(out),
            ..Default::default()
        };
        self.forecast_into(&mut forecast, &[]);
        *out = forecast.samples;
        forecast.patches[0].apsides
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conic_periapsis_recovers_inbound_and_returning_passes() {
        let body = Body::Earth;
        let mu = body.mu();
        let rp = body.radius() + 30_000.;
        for e in [0.02, 0.95, 1. - 1e-9, 1., 1. + 1e-9, 1.5] {
            let peri = State {
                r: Vec3::Y * rp,
                v: Vec3::new(0.8, 0., 0.6) * ((1. + e) * mu / rp).sqrt(),
            };
            let orbit = Coast {
                epoch: 500.,
                initial: peri,
                mu,
            };
            for time in [0., 1000.] {
                if time > orbit.epoch && (e - 1.).abs() < 1e-6 {
                    continue; // The next revolution is undefined or arbitrarily far away.
                }
                let state = orbit.at(time).unwrap();
                let sample = Sample {
                    body,
                    time,
                    pos: state.r,
                    vel: state.v,
                };
                let point = sample.conic_periapsis();
                if e > 1. && time > orbit.epoch {
                    assert!(point.is_none());
                    continue;
                }
                let point = point.unwrap();
                let next = if time > orbit.epoch {
                    sample.orbit().period.unwrap()
                } else {
                    0.
                };
                assert!((point.time - orbit.epoch - next).abs() < 1e-6);
                assert!((point.pos - peri.r).len() < 1e-5);
                assert!((point.vel - peri.v).len() < 1e-7);
            }
        }
    }

    #[test]
    fn forecast_input_keeps_one_instant_through_staging_and_terrain_edits() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        let mut input = ForecastInput::new(&f);
        let mut expected = Forecast::default();
        let mut actual = Forecast::default();
        let mut compare = |f: &Flight, input: &ForecastInput| {
            let nodes = [Maneuver {
                time: f.time + 0.31,
                normal: 5.,
                ..Default::default()
            }];
            f.forecast_into(&mut expected, &nodes);
            input.forecast_into(&mut actual, &nodes);
            assert_eq!(expected, actual);
        };
        compare(&f, &input);
        f.launch();
        f.set_throttle(0.);
        f.pos = Vec3::Y * (EARTH_RADIUS + 100.);
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y;
        input.update(&f);
        let before = f.clone();
        assert!(f.stage());
        f.excavate_below(16., 0.5).unwrap();
        compare(&before, &input);
        input.update(&f);
        compare(&f, &input);
        assert!(actual.impact.is_some());
        before.forecast_into(&mut expected, &[]);
        assert_ne!(actual.samples.first(), expected.samples.first());
    }

    #[test]
    fn forecast_first_drag_matches_fresh_rk_stages_until_impact() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.airframe.advance_surfaces(
            f.airframe.properties(&f.stages),
            Vec3::new(0.2, -0.3, 0.1).into(),
        );
        let mut path = Forecast::default();
        for (height, velocity, time) in [
            (ATMOSPHERE + 300., Vec3::new(1400., -175., 13.), 31.125),
            (900., Vec3::new(4600., -150., 27.), 0.315),
        ] {
            f.pos = Vec3::Y * (EARTH_RADIUS + height);
            f.vel = velocity;
            let ship = (f.pos, f.vel, f.time, f.mass());
            let impulse = Maneuver {
                time,
                prograde: -35.,
                normal: 40.,
                radial: -20.,
            };
            f.forecast_into(&mut path, &[impulse]);
            assert_eq!(ship, (f.pos, f.vel, f.time, f.mass()));
            assert_eq!(path.nodes.len(), 1);
            assert_eq!(path.patches.len(), 2);
            assert!(path.impact.is_some());

            // Use the live stepper with no stored force, including all
            // root probes. Compare the world state at every displayed knot.
            let props = f.airframe.properties(&f.stages);
            let sweep = f.sweep(props, None);
            let idle = Burn {
                air: f.attitude.air(&f.airframe, props, f.gears()),
                fluid: FluidForce::Sample,
                direction: Vec3::ZERO,
                force: 0.,
                mass: f.mass(),
                flow: 0.,
            };
            let mut arc = f.arc();
            let mut event = None;
            for patch in &path.patches {
                let deadline = if patch.burns == 0 {
                    time
                } else {
                    f64::INFINITY
                };
                for point in &path.samples[patch.samples.clone()] {
                    while arc.time < point.time {
                        assert_ne!(event, Some(Boundary::Ground));
                        let dt = if arc.in_air() {
                            let drag = idle.air.force(arc.body, arc.local) * idle.mass.recip();
                            arc.preview_air_step(drag)
                        } else {
                            arc.preview_coast_step(false, f.terrain())
                        };
                        let end = (arc.time + dt).min(deadline);
                        assert!(end > arc.time);
                        event = arc.advance_to(end, idle, dt, &sweep, None).unwrap();
                    }
                    assert_eq!(point.time, arc.time);
                    assert_eq!(point.pos, arc.world().r);
                    assert_eq!(point.vel, arc.world().v);
                }
                if patch.burns == 0 {
                    assert!(arc.in_air());
                    assert_eq!(arc.time, time);
                    arc.local.v = arc.local.v + path.nodes[0].delta_v(impulse);
                    arc.coast = None;
                }
            }
            assert_eq!(event, Some(Boundary::Ground));
            assert_eq!(arc.time, path.impact.unwrap().time);
        }
    }

    #[test]
    fn forecast_records_hull_impact_and_clears_it_on_reuse() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.pos = Vec3::Y * (EARTH_RADIUS + 100.);
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y;
        let mut path = Forecast::default();
        f.forecast_into(&mut path, &[]);
        let hit = path.impact.unwrap();
        assert!(hit.pos.len() > EARTH_RADIUS + 1.);
        assert_eq!(hit.time, path.samples.last().unwrap().time);
        assert!((3.0..6.0).contains(&hit.time));
        f.pos = Vec3::Y * (EARTH_RADIUS + 180_000.);
        f.vel = Vec3::X * (EARTH_MU / (EARTH_RADIUS + 180_000.)).sqrt();
        f.forecast_into(&mut path, &[]);
        assert!(path.impact.is_none());
    }

    #[test]
    fn planned_transfer_and_lunar_capture() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.pos = Vec3::Y * (EARTH_RADIUS + 180_000.);
        f.vel = Vec3::X * (EARTH_MU / (EARTH_RADIUS + 180_000.)).sqrt();
        let ship = (f.time, f.pos, f.vel, f.mass());
        let mut path = Forecast::default();
        let injection = Maneuver {
            time: 900.,
            prograde: 3150.,
            ..Default::default()
        };
        f.forecast_into(&mut path, &[injection]);
        let flyby = path.patches[2].apsides.peri.unwrap();
        assert_eq!(flyby.body, Body::Moon);
        assert!(path.patches[2].apsides.apo.is_none());
        let arrival = path.samples[path.patches[2].samples.start].orbit();
        let altitude = (flyby.pos - moon_pos(flyby.time)).len() - MOON_RADIUS;
        assert!((arrival.periapsis - altitude).abs() < 1e-3);
        assert!(arrival.apoapsis.is_none());

        let capture = Maneuver {
            time: flyby.time,
            prograde: -500.,
            ..Default::default()
        };
        f.forecast_into(&mut path, &[injection, capture]);
        assert_eq!(ship, (f.time, f.pos, f.vel, f.mass()));
        assert_eq!(path.nodes[1].sample.time, flyby.time);
        assert!((path.nodes[1].sample.pos - flyby.pos).len() < 1e-4);
        for pair in path.patches.windows(2) {
            let a = path.samples[pair[0].samples.end - 1];
            let b = path.samples[pair[1].samples.start];
            assert_eq!((a.time, a.pos), (b.time, b.pos));
            if a.body != b.body {
                assert_eq!(a.vel, b.vel);
            } else {
                assert!((a.vel - b.vel).len() > 100.);
            }
        }
        // Reconstruct each vacuum step independently, including the steps
        // either side of lunar entry and capture and both pinned apsides.
        for patch in &path.patches {
            for pair in path.samples[patch.samples.clone()].windows(2) {
                let end = pair[0].coast_at(pair[1].time).unwrap();
                assert!((end.pos - pair[1].pos).len() < 1e-3);
            }
        }
        let lunar = path.patches.last().unwrap();
        assert_eq!(lunar.burns, 2);
        let local = |p: Sample| p.pos - moon_pos(p.time);
        let apo = local(lunar.apsides.apo.unwrap());
        let peri = local(lunar.apsides.peri.unwrap());
        assert!(apo.len() < MOON_SOI && apo.len() > peri.len() && peri.len() > MOON_RADIUS);
        let captured = path.samples[lunar.samples.start].orbit();
        assert!((captured.apoapsis.unwrap() + MOON_RADIUS - apo.len()).abs() < 1e-3);
        assert!((captured.periapsis + MOON_RADIUS - peri.len()).abs() < 1e-3);
        assert!((apo.normalized() + peri.normalized()).len() < 1e-9);
    }
}
