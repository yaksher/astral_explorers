//! Rigid-body attitude in an inertial angular-momentum representation.
//! X points right, Y through the nose, Z out of the vehicle's front.
//! Controller outputs are torques, never direct changes of attitude.
use super::*;
use crate::airframe::{Airframe, Flow, Gimbals, Hinges, Loads, Properties, Readings};
use crate::inertia::Inertia;

/// Nozzle angles in radians at the last accepted steering step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GimbalReading {
    /// Current angle from the mount's neutral axis.
    pub angle: f64,
    /// Requested angle from the same axis, after cone limiting.
    pub target: f64,
    /// Shortest arc between directions, including a change in azimuth.
    pub remaining: f64,
}

impl Flight {
    /// Read a live movable nozzle. A stage change or a restored snapshot
    /// has no command sample until the next accepted steering step.
    pub fn gimbal_reading(&self, slot: usize) -> Option<GimbalReading> {
        if !self.attitude.targets_committed
            || self.status == Status::Pad
            || self.display_group().instances.get(slot)?.gimbal_degrees() <= 0.
            || self.jammed(slot)
            || self.overheated(slot)
            || self
                .impact_damage()
                .get(slot)
                .is_some_and(|&loss| loss >= 100)
        {
            return None;
        }
        let (_, neutral) = self.airframe.nozzle(self.stages.len() - 1, slot);
        let direction = |axes: &[(usize, Vec3)]| {
            axes.binary_search_by_key(&slot, |&(i, _)| i)
                .map_or(neutral, |i| axes[i].1)
        };
        let axis = direction(&self.attitude.gimbals);
        let goal = direction(&self.attitude.gimbal_targets);
        let turn = |a: Vec3, b: Vec3| a.cross(b).len().atan2(a.dot(b));
        Some(GimbalReading {
            angle: turn(neutral, axis),
            target: turn(neutral, goal),
            remaining: turn(axis, goal),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Basis {
    pub right: Vec3,
    pub nose: Vec3,
}
impl Basis {
    pub(super) fn world(self, v: Vec3) -> Vec3 {
        self.right * v.x + self.nose * v.y + self.right.cross(self.nose) * v.z
    }
    pub(super) fn local(self, v: Vec3) -> Vec3 {
        Vec3::new(
            v.dot(self.right),
            v.dot(self.nose),
            v.dot(self.right.cross(self.nose)),
        )
    }
    pub(super) fn turn(self, delta: Vec3) -> Self {
        let angle = delta.len();
        if angle < 1e-15 {
            return self;
        }
        let axis = delta * (1. / angle);
        let nose = self.nose.rotated(axis, angle).normalized();
        let right = self.right.rotated(axis, angle);
        Self {
            nose,
            right: (right - nose * nose.dot(right)).normalized(),
        }
    }
    /// Rodrigues' formula for the short turns in the attitude integrator.
    /// For |v| <= 0.12 the first omitted sine coefficient times |v|^10
    /// is below 1.6e-17. Fall back to sin_cos outside that interval.
    fn short_turn(self, v: Vec3) -> Self {
        let s = v.dot(v);
        if s > 0.12 * 0.12 {
            return self.turn(v);
        }
        let sinc = 1. + s * (-1. / 6. + s * (1. / 120. + s * (-1. / 5040. + s / 362880.)));
        let cosc = 0.5 + s * (-1. / 24. + s * (1. / 720. + s * (-1. / 40320. + s / 3628800.)));
        let rotate = |x| {
            let d = v.cross(x);
            x + d * sinc + v.cross(d) * cosc
        };
        let nose = rotate(self.nose).normalized();
        let right = rotate(self.right);
        Self {
            nose,
            right: (right - nose * nose.dot(right)).normalized(),
        }
    }
    pub(super) fn omega(self, momentum: Vec3, inertia: Inertia) -> Vec3 {
        inertia.inverse.apply(self.local(momentum))
    }
}

/// Torque-free symmetric top. The nose precesses about the inertial
/// angular momentum L at L/I_transverse. Its component along L is
/// constant, so the remaining roll about the nose has constant rate
/// too. Apply that roll in the initial frame, then precess both axes.
#[derive(Clone, Copy, Debug)]
pub(super) struct FreeSpin {
    pub precession: Vec3,
    pub roll: Vec3,
}

impl FreeSpin {
    pub fn new(basis: Basis, momentum: Vec3, inertia: Inertia) -> Option<Self> {
        if !inertia.body.axially_symmetric() {
            return None;
        }
        let inv = inertia.inverse.diag;
        let axial = momentum.dot(basis.nose) * (inv.y - inv.x);
        Some(Self {
            precession: momentum * inv.x,
            roll: basis.nose * axial,
        })
    }

    fn pose(self, basis: Basis, dt: f64) -> Basis {
        basis.turn(self.roll * dt).turn(self.precession * dt)
    }
}

/// Propagate an inertial angular momentum under constant inertial torque.
/// Choose each interval from its initial rates so a shorter contact probe
/// follows the same substeps until the last, partial turn.
fn turning_pose(mut basis: Basis, momentum: Vec3, torque: Vec3, i: Inertia, dt: f64) -> Basis {
    const ANGLE: f64 = 0.08;
    const CURVE: f64 = ANGLE * ANGLE;
    // The torque can turn into the low-inertia axis of a slender
    // vehicle within this very step. Bound its acceleration in every
    // orientation before accounting for the gyroscopic term below.
    let mut limit = dt;
    if torque != Vec3::ZERO {
        let bound = i.inverse.norm_bound();
        let a2 = torque.dot(torque) * (bound * bound);
        if a2 * (dt * dt) * (dt * dt) > CURVE * CURVE {
            limit = (CURVE / a2.sqrt()).sqrt();
        }
    }
    let mut elapsed = 0.;
    for _ in 0..2048 {
        let left = dt - elapsed;
        let l = basis.local(momentum + torque * elapsed);
        let spin = i.inverse.apply(l);
        let couple = basis.local(torque);
        let rate = couple - spin.cross(l);
        let accel = i.inverse.apply(rate);
        let mut h = left.min(limit);
        let w2 = spin.dot(spin);
        if w2 * h * h > ANGLE * ANGLE {
            h = ANGLE / w2.sqrt();
        }
        let a2 = accel.dot(accel);
        if a2 * (h * h) * (h * h) > CURVE * CURVE {
            h = (CURVE / a2.sqrt()).sqrt();
        }

        // Differentiate body momentum L' = T - w × L and the rotating
        // components of the applied torque T' = T × w. Scale derivatives
        // by h so a..e are h*w, h²*w', ... , h⁵*w''''.
        let t = couple * h;
        let a = spin * h;
        let l1 = rate * h;
        let b = accel * (h * h);
        let t1 = t.cross(a);
        let l2 = t1 - a.cross(l1) - b.cross(l);
        let c = i.inverse.apply(l2) * h;
        let t2 = t1.cross(a) + t.cross(b);
        let l3 = t2 - a.cross(l2) - b.cross(l1) * 2. - c.cross(l);
        let d = i.inverse.apply(l3) * h;
        let t3 = t2.cross(a) + t1.cross(b) * 2. + t.cross(c);
        let l4 = t3 - a.cross(l3) - b.cross(l2) * 3. - c.cross(l1) * 3. - d.cross(l);
        let e = i.inverse.apply(l4) * h;

        // The logarithm r of the turn obeys
        // r' = w + r × w / 2 + r × (r × w) / 12 + ... in body axes.
        // Keep through h⁵. The cross terms capture a changing spin axis.
        let ab = a.cross(b);
        let ac = a.cross(c);
        let fifth = e * 6. + a.cross(d * 9. + ac - a.cross(ab)) + b.cross(c * 6. - ab * 3.);
        let angle = a + b * 0.5 + (c * 4. + d + ab * 2. + ac + fifth * (1. / 30.)) * (1. / 24.);
        basis = basis.short_turn(basis.world(angle));
        if h >= left {
            return basis;
        }
        elapsed += h;
    }

    // Bound the work of an extreme spin. Approximate any remaining
    // turns about the midpoint momentum. On a free coast this holds
    // body momentum and energy fixed, losing only the unresolved tumble.
    let left = dt - elapsed;
    let mid = momentum + torque * (elapsed + 0.5 * left);
    let axis = mid.normalized();
    let omega = basis.world(basis.omega(mid, i));
    basis.turn(axis * (omega.dot(axis) * left))
}

fn diag(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x * b.x, a.y * b.y, a.z * b.z)
}

#[derive(Default, Clone, Copy)]
pub(super) struct Control {
    pub(super) sweep_nozzles: bool,
    jet_braking: Vec3,
    gimbals: Gimbals,
    assisted: bool,
    interval: f64,
}

fn fractions(demand: Vec3, cap: Vec3) -> Vec3 {
    let ratio = |d: f64, c: f64| if c > 0. { d / c } else { 0. };
    Vec3::new(
        ratio(demand.x, cap.x),
        ratio(demand.y, cap.y),
        ratio(demand.z, cap.z),
    )
}
fn clamp(v: Vec3) -> Vec3 {
    Vec3::new(v.x.clamp(-1., 1.), v.y.clamp(-1., 1.), v.z.clamp(-1., 1.))
}
fn limited(v: Vec3, cap: Vec3) -> Vec3 {
    Vec3::new(
        v.x.clamp(-cap.x, cap.x),
        v.y.clamp(-cap.y, cap.y),
        v.z.clamp(-cap.z, cap.z),
    )
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Attitude {
    pub basis: Basis,
    pub wheel_limit: Vec3,
    pub wheel_fraction: f64,
    pub wheel_axes: Vec3,
    pub momentum: Vec3, // inertial kg m²/s
    pub aim: Option<Vec3>,
    pub stability: Option<Basis>,
    pub axes: Vec3,
    pub sas: bool,
    pub stalled: u8,
    pub drag: f64,
    pub aero_force: Vec3,
    pub water: Option<Immersion>,
    // Live control tick only. Forecasts and intermediate RK stages cannot
    // overwrite these part-local loads or advance structural damage.
    pub gimbals: Vec<(usize, Vec3)>,
    // Trial targets double as live instruments after commit. Only the
    // physical pose persists across saves and topology changes.
    #[serde(skip)]
    targets_committed: bool,
    #[serde(skip)]
    gimbal_targets: Vec<(usize, Vec3)>,
    #[serde(skip)]
    gimbal_sample: Vec<(usize, Vec3)>,
    pub parts: Vec<Loads>,
    pub absorbed: Vec<f64>,
    #[serde(skip)]
    pub(super) incident: Vec<crate::thermal::Zones>,
    pub density: f64,
}

reuse_clone!(Attitude {
    basis,
    wheel_limit,
    wheel_fraction,
    wheel_axes,
    momentum,
    aim,
    stability,
    axes,
    sas,
    stalled,
    drag,
    aero_force,
    water,
    gimbals,
    targets_committed,
    gimbal_targets,
    gimbal_sample,
    parts,
    absorbed,
    incident,
    density,
});
impl Attitude {
    /// Immersion and ablation remove the same fraction of every local
    /// contribution before the accepted interval is integrated.
    pub(super) fn retain_heat(&mut self, slot: usize, fraction: f64) {
        self.absorbed[slot] *= fraction;
        if self.density > 0. {
            for q in &mut self.incident[slot] {
                *q *= fraction;
            }
        }
    }

    pub fn new(count: usize) -> Self {
        Self {
            basis: Basis {
                right: Vec3::X,
                nose: Vec3::Y,
            },
            wheel_limit: Vec3::ZERO,
            wheel_fraction: 0.,
            wheel_axes: Vec3::ZERO,
            momentum: Vec3::ZERO,
            aim: None,
            stability: None,
            axes: Vec3::ZERO,
            sas: false,
            stalled: 0,
            drag: 0.,
            aero_force: Vec3::ZERO,
            water: None,
            gimbals: Vec::new(),
            targets_committed: false,
            gimbal_targets: Vec::new(),
            gimbal_sample: Vec::new(),
            parts: vec![Loads::default(); count],
            absorbed: vec![0.; count],
            incident: Vec::new(),
            density: 0.,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Air<'a> {
    frame: &'a Airframe,
    props: Properties,
    gear: Gear,
    basis: Basis,
    omega: Vec3,
    pub fins: Hinges,
}
impl Air<'_> {
    /// Force ≤ k (|inertial velocity| + offset)². Allow for the
    /// atmosphere's rotation at the top and for the outer fin strips.
    pub fn force_bound(self, body: Body, hull: f64) -> (f64, f64) {
        let rate = body.angular_speed().abs();
        let offset =
            rate * (body.radius() + body.atmosphere()) + (hull + 3.) * (self.omega.len() + rate);
        (
            self.frame.pressure_bound(self.props) * (air_density(body, 0.) / 1.225),
            offset,
        )
    }

    #[inline(always)]
    pub(super) fn loads(
        self,
        s: State,
        layer: atmosphere::Layer,
        parts: Option<Readings<'_>>,
    ) -> Loads {
        self.frame
            .loads(self.props, self.gear, self.flow(s, layer), parts)
    }

    /// Use the same posed loads and hot-wall transfer as the integrator.
    /// The live scratch may describe an earlier step, another topology,
    /// or the power remaining *after* vaporization.
    pub(super) fn entry_heating(
        self,
        body: Body,
        state: State,
        thermal: &crate::thermal::Thermal,
        count: usize,
    ) -> Option<(EntryHeating, f64)> {
        use crate::scratch::Scratch;
        let layer = atmosphere::Layer::at(body, state.r.len() - body.radius())?;
        let velocity = state.v - body.surface_velocity(state.r);
        let speed_sq = velocity.dot(velocity);
        if speed_sq * layer.inverse_sound().powi(2) <= 1. {
            return None;
        }
        let flow = self.flow(state, layer);
        let mut watts = Scratch::new(count, 0.);
        let loads = self.frame.loads(
            self.props,
            self.gear,
            flow,
            Some(Readings {
                entry: Some(crate::airframe::Entry::new(
                    thermal,
                    self.props,
                    layer.density,
                    layer.temperature,
                )),
                sites: &mut Scratch::new(count, Loads::default()),
                watts: &mut watts,
                stalled: &mut 0,
            }),
        );
        let absorbed = watts.iter().sum::<f64>();
        let work = -loads.force.dot(flow.velocity) - loads.torque.dot(flow.omega);
        let radius = self.frame.entry_radius(self.props);
        let heating = EntryHeating {
            velocity,
            recovery_kelvin: layer.temperature + crate::airframe::recovery_rise(speed_sq),
            shock_flux: (work - absorbed).max(0.) / (std::f64::consts::PI * radius * radius),
            ablation_rate: 0.,
            radius,
        };
        Some((heating, absorbed))
    }

    fn flow(self, s: State, layer: atmosphere::Layer) -> Flow {
        Flow {
            density: layer.density,
            inverse_sound: layer.inverse_sound(),
            velocity: self.basis.local(s.v - layer.body.surface_velocity(s.r)),
            omega: self.omega - self.basis.local(layer.body.rotation().spin()),
            fins: self.fins,
        }
    }

    pub(super) fn can_interpolate_drag(self) -> bool {
        self.omega.dot(self.omega) < 0.25 * 0.25 && self.frame.can_interpolate_drag(self.props)
    }

    pub fn force(self, body: Body, s: State) -> Vec3 {
        let Some(layer) = atmosphere::Layer::at(body, s.r.len() - body.radius()) else {
            return Vec3::ZERO;
        };
        self.basis.world(self.loads(s, layer, None).force)
    }
}

impl Attitude {
    pub fn omega(&self, i: Inertia) -> Vec3 {
        self.basis.omega(self.momentum, i)
    }
    pub fn air<'a>(&self, frame: &'a Airframe, props: Properties, gear: Gear) -> Air<'a> {
        Air {
            frame,
            props,
            gear,
            basis: self.basis,
            omega: self.omega(props.inertia),
            fins: Hinges::default(),
        }
    }
    /// Dropped stages and consumed propellant carry away their own spin.
    pub fn retain_rate(&mut self, old: Inertia, new: Inertia) {
        if self.momentum != Vec3::ZERO {
            self.momentum = self.basis.world(new.body.apply(self.omega(old)));
        }
    }

    /// Fuel leaving during an accepted burn carries its local velocity.
    /// Move the reference to the remaining mass without moving the hull.
    pub fn recenter(&mut self, state: &mut State, before: Properties, after: Properties) -> Vec3 {
        let shift = after.center - before.center;
        let displacement = self.basis.world(shift);
        state.r = state.r + displacement;
        state.v = state.v + self.basis.world(self.omega(before.inertia).cross(shift));
        self.retain_rate(before.inertia, after.inertia);
        displacement
    }
    pub fn hold_attitude(&mut self) {
        if self.axes != Vec3::ZERO {
            return;
        }
        let target = *self.stability.get_or_insert(self.basis);
        // At solver precision let the normal damping path settle any
        // residual spin without firing jets on every quiet coast tick.
        if (target.nose - self.basis.nose).len() > 1e-12
            || (target.right - self.basis.right).len() > 1e-12
        {
            self.aim = Some(target.nose);
        }
    }
    pub fn park_steering(&mut self, frame: &mut Airframe, props: Properties, elapsed: f64) {
        self.forget_targets();
        self.commit_steering(frame, props, self.axes, elapsed);
    }

    /// Capture the steering limits set by the current fuel, mounts and valves.
    /// Panel authority is available once torque samples the local airflow.
    pub fn controls(
        &mut self,
        i: Inertia,
        gimbals: Gimbals,
        jet_braking: Vec3,
        assisted: bool,
        interval: f64,
    ) -> Control {
        // Settle the spin before sampling the relative air velocity.
        if assisted && self.aim.is_none() && self.axes == Vec3::ZERO {
            let omega = self.omega(i);
            if omega.dot(omega) < 1e-24 {
                self.momentum = Vec3::ZERO;
            }
        }
        Control {
            sweep_nozzles: false,
            jet_braking,
            gimbals,
            assisted,
            interval,
        }
    }
    pub fn servo(&self, i: Inertia, capacity: Vec3) -> Vec3 {
        let omega = self.omega(i);
        let desired = if let Some(goal) = self.aim {
            let local = self.basis.local(goal);
            let error = Vec3::Y.cross(local);
            let sine = error.len();
            let axis = if sine > 1e-12 {
                error * (1. / sine)
            } else {
                Vec3::Z
            };
            let angle = sine.atan2(local.y);
            // Steering axes can have very different lever arms on a jet rig.
            let projected = capacity.x + (capacity.z - capacity.x) * axis.z.powi(2).min(1.);
            let braking = 1.45 * angle * projected / i.body.diag.x.max(i.body.diag.z);
            let mut rate = axis * (angle * 4.).min(braking.sqrt()).min(1.35);
            if let Some(target) = self.stability {
                // Undo the shortest nose rotation before measuring the
                // remaining twist about +Y. Positive roll takes +X to -Z.
                let right = self.basis.local(target.right).rotated(axis, -angle);
                let roll = (-right.z).atan2(right.x);
                let braking = 1.45 * roll.abs() * capacity.y / i.body.diag.y;
                rate.y = roll.signum() * (roll.abs() * 4.).min(braking.sqrt()).min(1.35);
            }
            rate
        } else {
            self.axes * 0.95
        };
        Self::rate_torque(i, omega, desired)
    }
    fn rate_torque(i: Inertia, omega: Vec3, desired: Vec3) -> Vec3 {
        i.body.apply((desired - omega) * 11.) + omega.cross(i.body.apply(omega))
    }
    /// Preview the command part's torque during an unpowered inertial
    /// hold in vacuum. The contact solve must include this as a free
    /// load, without advancing controls or applying a second impulse.
    pub fn free_wheel(&self, i: Inertia, assisted: bool, e: Electricity) -> Vec3 {
        let cap = e.wheels * e.wheel_scale();
        if !assisted {
            return diag(self.axes, cap);
        }
        let omega = self.omega(i);
        if self.axes == Vec3::ZERO && omega.dot(omega) < 1e-24 {
            return Vec3::ZERO;
        }
        limited(Self::rate_torque(i, omega, self.axes * 0.95), cap)
    }
    /// Return inertial torque, the air step bound and the body-frame
    /// thrust vector per newton of propellant-driven thrust. Multiple
    /// nozzles can partially cancel, so that vector can be shorter than one.
    pub fn torque(
        &mut self,
        air: &mut Air<'_>,
        (arc, hull, terrain): (&Arc, &contact::Hull, &Terrain),
        heat: &crate::thermal::Thermal,
        control: Control,
        force: f64,
    ) -> (Vec3, f64, Vec3) {
        self.parts.fill(Loads::default());
        self.stalled = 0;
        let state = arc.local;
        let body = arc.body;
        let cap = self.wheel_limit + control.gimbals.capacity;
        let sample = atmosphere::Layer::at(body, state.r.len() - body.radius())
            .map(|layer| (layer, air.flow(state, layer)));
        let (command, requested) = if control.assisted {
            // Stability hold also works on aircraft without wheels or
            // gimbals. Include panel authority when planning how soon
            // to brake and when converting that request to hinge travel.
            // Direct rate damping only needs the latter. Other pointing
            // modes keep the guidance controller's original limits.
            let lock = self.stability.is_some() && self.aim.is_some();
            let with_panels = || {
                let Some((_, flow)) = sample else { return cap };
                let p = air.frame.panel_authority(air.props, flow);
                Vec3::new(cap.x.max(p.x), cap.y.max(p.y), cap.z.max(p.z))
            };
            let braking = if lock { with_panels() } else { cap };
            let requested = self.servo(air.props.inertia, braking + control.jet_braking);
            let scale = if self.aim.is_none() && requested != Vec3::ZERO {
                with_panels()
            } else {
                braking
            };
            (clamp(fractions(requested, scale)), requested)
        } else {
            (self.axes, diag(self.axes, cap))
        };
        air.fins = Hinges::after(command, control.interval);
        let (mut loads, mut max_step) = if let Some((layer, mut flow)) = sample {
            self.density = layer.density;
            self.absorbed.fill(0.);
            self.incident.clear();
            self.incident.resize(self.absorbed.len(), [0.; 8]);
            flow.fins = air.fins;
            let loads = air.frame.loads(
                air.props,
                air.gear,
                flow,
                Some(Readings {
                    entry: Some(
                        crate::airframe::Entry::new(
                            heat,
                            air.props,
                            layer.density,
                            layer.temperature,
                        )
                        .resolve(&mut self.incident),
                    ),
                    sites: &mut self.parts,
                    watts: &mut self.absorbed,
                    stalled: &mut self.stalled,
                }),
            );
            let step = air
                .frame
                .panel_step(air.props, flow, air.omega, loads, CONTROL_DT);
            (loads, step.max(arc.time.next_up() - arc.time))
        } else {
            self.density = 0.;
            (Loads::default(), f64::INFINITY)
        };
        self.water = self.immerse(*arc, hull, terrain, air.props, air.omega, &mut loads);
        self.aero_force = self.basis.world(loads.force);
        let air_force = loads.force - self.water.map_or(Vec3::ZERO, |w| w.force);
        self.drag = if air_force == Vec3::ZERO {
            0.
        } else {
            -air_force.dot(
                self.basis
                    .local((state.v - body.surface_velocity(state.r)).normalized()),
            )
        };
        let demand = if control.assisted {
            // Counter air loads and the neutral thrust moment. A tilted
            // nozzle also loses axial force, so close the wheel loop on
            // the achieved moment after clamping each cone.
            limited(
                requested - loads.torque - air.frame.thrust_torque(air.props, force),
                cap,
            )
        } else {
            requested
        };
        let fraction = fractions(demand, cap);
        self.targets_committed = false;
        air.frame.vector_thrust(
            air.props,
            force,
            control.gimbals,
            diag(control.gimbals.capacity, fraction),
            &mut self.gimbal_targets,
        );
        // An end-of-tick nozzle angle held for the whole sweep can
        // rotate the rim into a clear pass. Sample force and moment at
        // mid-turn, keeping the accepted bearing on its full travel.
        let sample_at = if control.sweep_nozzles && self.turning_nozzles() {
            const STEP: f64 = CONTROL_DT / 32.;
            let next = ((arc.time / STEP + 1e-7).floor() + 1.) * STEP;
            let span = next.max(arc.time.next_up()) - arc.time;
            if span + 1e-9 < control.interval {
                max_step = max_step.min(span);
            }
            0.5 * control.interval.min(max_step)
        } else {
            control.interval
        };
        air.frame.slew_gimbals(
            air.props,
            &self.gimbals,
            &self.gimbal_targets,
            sample_at,
            &mut self.gimbal_sample,
        );
        let drive = air
            .frame
            .drive(air.props, &mut self.parts, force, &self.gimbal_sample);
        let external = loads.torque + drive.torque;
        let wheel = if control.assisted {
            limited(requested - external, self.wheel_limit)
        } else {
            diag(self.wheel_limit, fraction)
        };
        let w = fractions(wheel, self.wheel_limit);
        self.wheel_axes = w;
        self.wheel_fraction = w.x.abs().max(w.y.abs()).max(w.z.abs());
        let axis = if force > 0. {
            drive.force * force.recip()
        } else {
            Vec3::ZERO
        };
        (self.basis.world(wheel + external), max_step, axis)
    }

    fn turning_nozzles(&self) -> bool {
        // Both lists omit neutral slots. Ignore changes at the angular
        // tolerance used by slew_gimbals when flex rotates a settled axis.
        self.gimbals.len() != self.gimbal_targets.len()
            || self
                .gimbals
                .iter()
                .zip(&self.gimbal_targets)
                .any(|(&(i, a), &(j, b))| {
                    let delta = a - b;
                    i != j || delta.dot(delta) > 1e-26
                })
    }

    /// A contact, fracture or fuel boundary may truncate the trial.
    /// Charge travel only for the interval the integrator accepted.
    pub fn commit_steering(
        &mut self,
        frame: &mut Airframe,
        props: Properties,
        command: Vec3,
        elapsed: f64,
    ) {
        if elapsed <= 0. {
            return;
        }
        frame.advance_surfaces(props, Hinges::after(command, elapsed));
        frame.slew_gimbals(
            props,
            &self.gimbals,
            &self.gimbal_targets,
            elapsed,
            &mut self.gimbal_sample,
        );
        std::mem::swap(&mut self.gimbals, &mut self.gimbal_sample);
        self.targets_committed = true;
    }

    pub(super) fn forget_targets(&mut self) {
        self.targets_committed = false;
        self.gimbal_targets.clear();
    }

    // Flex carries the committed goal and the nozzle together. A target
    // still being evaluated belongs solely to the steering solver.
    pub(super) fn nozzle_bearings(&mut self) -> impl Iterator<Item = &mut (usize, Vec3)> {
        let targets = if self.targets_committed {
            &mut self.gimbal_targets[..]
        } else {
            &mut []
        };
        self.gimbals.iter_mut().chain(targets)
    }

    /// Trial and committed poses use the same rotation law, including
    /// when a contact search bisects the accepted time step.
    pub fn pose_at(&self, torque: Vec3, i: Inertia, dt: f64) -> Basis {
        if dt == 0. || (torque == Vec3::ZERO && self.momentum == Vec3::ZERO) {
            return self.basis;
        }
        if torque == Vec3::ZERO
            && let Some(spin) = FreeSpin::new(self.basis, self.momentum, i)
        {
            return spin.pose(self.basis, dt);
        }
        turning_pose(self.basis, self.momentum, torque, i, dt)
    }
    pub fn integrate(&mut self, torque: Vec3, i: Inertia, dt: f64) {
        self.apply_pose(self.pose_at(torque, i, dt), torque, dt);
    }
    pub fn apply_pose(&mut self, basis: Basis, torque: Vec3, dt: f64) {
        self.basis = basis;
        self.momentum = self.momentum + torque * dt;
    }
    pub fn match_surface_spin(&mut self, body: Body, inertia: Inertia) {
        let spin = self.basis.local(body.rotation().spin());
        self.momentum = self.basis.world(inertia.body.apply(spin));
    }

    /// Small rolling losses for passive hardware, applied only while in
    /// contact. Damp spin relative to the ground, including on a moving moon.
    pub fn damp_rolling(&mut self, body: Body, inertia: Inertia, dt: f64) -> f64 {
        let surface = self.basis.local(body.rotation().spin());
        let spin = self.omega(inertia) - surface;
        self.momentum = self
            .basis
            .world(inertia.body.apply(surface + spin * (1. + dt).recip()));
        spin.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;

    #[test]
    fn t02_driven_turn_and_free_tumble() {
        use crate::inertia::Tensor;
        let inertia =
            |x, y, z| Inertia::new(Tensor::symmetric(|v| Vec3::new(x * v.x, y * v.y, z * v.z)));
        let mut body = Attitude::new(0);
        // Independent RK4 integration of right, nose and front as three
        // world vectors, with L(t) projected onto each axis at every
        // sample. See benchmarks/orbit for step counts and convergence.
        let asymmetric = inertia(2., 3., 4.);
        for (i, l, torque, dt, right, nose) in [
            (
                inertia(1., 1., 1.),
                Vec3::new(2., -6., 0.),
                Vec3::Y * 720.,
                CONTROL_DT,
                Vec3::new(0.999999845710, -0.000555423296, -0.000009256369),
                Vec3::new(0.000555423296, 0.999444526741, 0.033321606677),
            ),
            (
                asymmetric,
                Vec3::new(61., 19., -28.),
                Vec3::new(-1500., 720., 2640.),
                CONTROL_DT,
                Vec3::new(0.989748242267, -0.004417220801, -0.142754702512),
                Vec3::new(0.059690477959, 0.920836476684, 0.385353383338),
            ),
            (
                inertia(3000., 1., 3000.5),
                Vec3::new(-19500., -4.7, -20703.45),
                Vec3::new(270000., -50., -252042.),
                CONTROL_DT,
                Vec3::new(-0.860439567781, 0.060998288033, -0.505888287129),
                Vec3::new(0.126118920103, 0.987412394897, -0.095450408044),
            ),
            (
                asymmetric,
                Vec3::new(6., 12., 8.),
                Vec3::ZERO,
                2.,
                Vec3::new(-0.455143174465, 0.110562004281, 0.883527438140),
                Vec3::new(0.161506920653, 0.986052775221, -0.040192524938),
            ),
        ] {
            body.momentum = l;
            let p = body.pose_at(torque, i, dt);
            let error = (p.right - right).len().max((p.nose - nose).len());
            assert!(
                error < 3e-8,
                "axis error {error:e} at {dt} s with torque {torque:?}"
            );
        }
        let slender = inertia(80., 1., 80.5);
        body.momentum = Vec3::new(4., 4., 550.);
        let energy = |b: &Attitude| b.basis.local(b.momentum).dot(b.omega(slender)) * 0.5;
        let initial = energy(&body);
        for _ in 0..512 {
            body.integrate(Vec3::ZERO, slender, 2.);
        }
        let drift = (energy(&body) / initial - 1.).abs();
        assert!(drift < 2e-6, "energy drift {drift:e}");
    }

    #[test]
    fn t02_precessing_tank_keeps_phase_at_warp() {
        let mut start = Flight::try_new(&Craft::decode("KSP7 0 Ba").unwrap()).unwrap();
        start.orbit_test();
        start.set_sas(false);
        // Symmetric top. The nose describes a cone about the fixed
        // angular momentum +Z. Measure the additional roll relative
        // to the tangent of that cone, not a rotation at fixed omega.
        let inertia = start.collider(0).props.inertia.body.diag;
        let rate = 6.;
        let l = inertia.x * rate;
        let roll = 0.6 * l * (1. / inertia.y - 1. / inertia.x);
        start.attitude.basis = Basis {
            nose: Vec3::new(0.8, 0., 0.6),
            right: Vec3::Y,
        };
        start.attitude.momentum = Vec3::Z * l;
        let energy = |f: &Flight| 0.5 * f.collider(0).spin.dot(f.angular_momentum());
        for (t, count) in [(CONTROL_DT, 1), (2., 1), (2., 120), (1024., 1)] {
            let mut f = start.clone();
            for i in 1..=count {
                f.time_warp_to(t * f64::from(i) / f64::from(count), 50.);
            }
            let (s, c) = (t * rate).sin_cos();
            let nose = Vec3::new(0.8 * c, 0.8 * s, 0.6);
            let tangent = Vec3::new(-s, c, 0.);
            let (sr, cr) = (t * roll).sin_cos();
            let right = tangent * cr + nose.cross(tangent) * sr;
            assert_eq!(f.time, t);
            assert_eq!(f.angular_momentum(), start.angular_momentum());
            let error = (f.direction() - nose).len().max((f.right() - right).len());
            let drift = (energy(&f) / energy(&start) - 1.).abs();
            assert_eq!(f.coast_epoch(), Some(0.));
            assert!(
                error < 1e-9 && drift < 1e-12,
                "{t} s in {count} steps, phase {error:e}, energy {drift:e}"
            );
        }
    }

    #[test]
    fn kestrel_release_and_sas_handoff_share_the_same_fin_command() {
        for assisted in [false, true] {
            let mut f = Flight::try_new(&Craft::default()).unwrap();
            f.set_sas(assisted);
            f.launch();
            f.steer(1., 0., 0.);
            f.step(CONTROL_DT);
            assert!(f.control_surfaces().all(|c| c.angle.abs() > 0.1));
            f.steer(0., 0., 0.);
            if assisted {
                f.set_sas(false);
            }
            // No tick between releasing the stick and enabling rate damping.
            let angles = |f: &Flight| f.control_surfaces().map(|c| c.angle).collect::<Vec<_>>();
            let before = angles(&f);
            f.set_sas(true);
            assert_eq!(angles(&f), before);
            f.set_sas(false);
            f.step(2. * CONTROL_DT);
            assert!(f.control_surfaces().all(|c| c.angle == 0.));
        }
    }

    #[test]
    fn stability_recovers_a_bank_on_aerodynamic_controls_alone() {
        let craft = Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap();
        for speed in [160., 560.] {
            // Give the unpowered jet a bank error with no angular
            // velocity. Rate damping cannot sense this disturbance.
            let mut f = Flight::runway(&craft).unwrap();
            f.pos = f.pos + f.up() * 5000.;
            f.vel = Body::Earth.surface_velocity(f.pos) + f.direction() * speed;
            f.set_hold(Hold::Stability);
            let target = f.right();
            f.attitude.basis = f.attitude.basis.turn(f.direction() * 0.12);
            f.attitude.momentum = Vec3::ZERO;
            let mut max_deflection = 0_f64;
            for _ in 0..180 {
                f.step(CONTROL_DT);
                assert_eq!(f.attitude.wheel_limit, Vec3::ZERO);
                for aileron in f.control_surfaces().filter(|surface| surface.aileron) {
                    max_deflection = max_deflection.max(aileron.angle.abs());
                }
            }
            assert!(max_deflection > 0.);
            assert!((f.right() - target).len() < 0.01);
        }
    }

    #[test]
    fn kestrel_rate_damping_settles_after_steering_release() {
        let mut launch = Flight::try_new(&Craft::default()).unwrap();
        launch.set_sas(true);
        launch.launch();
        // A short pitch tap and a sustained roll near peak dynamic pressure.
        for (start, hold, pitch, roll) in [(1620, 45, 0., 1.), (1920, 10, 1., 0.)] {
            let mut turn = launch.clone();
            for _ in 1..start {
                turn.step(CONTROL_DT);
            }
            turn.steer(pitch, 0., roll);
            for _ in 0..hold {
                turn.step(CONTROL_DT);
            }
            turn.steer(0., 0., 0.);
            for throttle in [0., 1.] {
                let mut f = turn.clone();
                f.set_throttle(throttle);
                let initial_rate = f.angular_velocity().len();
                assert!(initial_rate > 0.1);
                let mut last: Vec<_> = f.control_surfaces().map(|c| c.angle).collect();
                for tick in 0..120 {
                    f.step(CONTROL_DT);
                    assert_eq!(f.control_surfaces().count(), 4);
                    for (c, angle) in f.control_surfaces().zip(&mut last) {
                        // Even full travel from stop to stop takes five ticks.
                        // Once the braking reversal settles, retain the
                        // tighter damping bound against alternating throws.
                        let delta = (c.angle - *angle).abs().to_degrees();
                        assert!(delta <= 6. + 1e-8);
                        if tick >= 5 {
                            assert!(delta < 2., "{start} {throttle} {tick} {delta}");
                        }
                        *angle = c.angle;
                    }
                }
                assert!(f.angular_velocity().len() < 0.1 * initial_rate);
                if throttle > 0. {
                    assert!(last.iter().all(|a| a.abs() < 1e-5));
                }
            }
        }
    }

    #[test]
    fn partial_steps_and_reversals_respect_each_hinge_and_the_combined_gimbal_rate() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        f.set_sas(false);
        f.set_throttle(1.);
        let direction = |f: &Flight| {
            f.gimbal_axes().first().map_or(Vec3::Y, |&(slot, axis)| {
                f.ground.hulls[f.stages.len() - 1]
                    .pose(slot)
                    .inverse_direction(axis)
            })
        };
        let angles = |f: &Flight| f.control_surfaces().map(|p| p.angle).collect::<Vec<_>>();
        let goals = |f: &Flight| {
            f.control_surfaces()
                .map(|p| f.panel_target(p.slot))
                .collect::<Vec<_>>()
        };
        assert!(goals(&f).iter().all(Option::is_none));
        for sign in [1., -1., 0.] {
            let start = (direction(&f), angles(&f));
            let previous = goals(&f);
            f.steer(sign, sign, sign);
            assert_eq!(start, (direction(&f), angles(&f)));
            assert_eq!(previous, goals(&f));
            for _ in 0..24 {
                let prev = direction(&f);
                let surfaces = angles(&f);
                let dt = CONTROL_DT / 4.;
                f.step(dt);
                let next = direction(&f);
                let turn = prev.cross(next).len().atan2(prev.dot(next));
                assert!(turn.to_degrees() <= 0.5 + 1e-8, "{turn}");
                assert!((next.len() - 1.).abs() < 1e-10);
                for ((now, before), goal) in angles(&f).into_iter().zip(surfaces).zip(goals(&f)) {
                    assert!((now - before).abs().to_degrees() <= 1.5 + 1e-8);
                    let demand = goal.unwrap() - before;
                    assert!(
                        (now - before - demand.clamp(-1.5_f64.to_radians(), 1.5_f64.to_radians()))
                            .abs()
                            < 1e-10
                    );
                }
            }
            if sign != 0. {
                assert!((direction(&f).y.acos().to_degrees() - 5.).abs() < 1e-4);
                assert!(angles(&f).into_iter().any(|a| a.abs().to_degrees() > 14.9));
            } else {
                assert!(f.gimbal_axes().is_empty());
                assert!(angles(&f).into_iter().all(|a| a == 0.));
                assert!(goals(&f).into_iter().all(|a| a == Some(0.)));
            }
        }
    }

    #[test]
    fn gimbal_readings_follow_the_accepted_arc_through_reversal_and_restore() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::Main, 1).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        f.set_sas(false);
        f.set_throttle(1.);
        let check = |f: &Flight, angle: f64, target: f64, left: f64| {
            let reading = f.gimbal_reading(1).unwrap();
            for (value, expected) in [
                (reading.angle, angle),
                (reading.target, target),
                (reading.remaining, left),
            ] {
                assert!((value.to_degrees() - expected).abs() < 1e-5, "{reading:?}");
            }
        };
        assert_eq!(f.gimbal_reading(1), None);
        f.steer(1., 0., 0.);
        f.step(CONTROL_DT / 4.);
        check(&f, 0.5, 5., 4.5);
        assert!(f.gimbal_reading(0).is_none());
        assert!(f.gimbal_reading(usize::MAX).is_none());
        f.step(3. * CONTROL_DT);
        check(&f, 5., 5., 0.);
        f.steer(-1., 0., 0.);
        check(&f, 5., 5., 0.);
        f.step(CONTROL_DT);
        check(&f, 3., 5., 8.);
        let saved = bincode::serialize(&f).unwrap();
        let mut restored: Flight = bincode::deserialize(&saved).unwrap();
        assert!(restored.gimbal_reading(1).is_none());
        assert_eq!(restored.gimbal_axes(), f.gimbal_axes());
        for ship in [&mut f, &mut restored] {
            ship.step(CONTROL_DT);
            check(ship, 1., 5., 6.);
            ship.set_throttle(0.);
            ship.step(CONTROL_DT / 4.);
            check(ship, 0.5, 0., 0.5);
            ship.step(CONTROL_DT);
            check(ship, 0., 0., 0.);
        }
        assert!(bincode::serialize(&restored).unwrap() == bincode::serialize(&f).unwrap());
    }

    #[test]
    fn dropping_boosters_preserves_the_retained_steering_pose() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        f.set_sas(false);
        f.set_throttle(1.);
        f.steer(1., 0., 0.);
        f.step(CONTROL_DT);
        let angles = |f: &Flight| f.control_surfaces().map(|c| c.angle).collect::<Vec<_>>();
        let axis = |f: &Flight| {
            let &[(slot, axis)] = f.gimbal_axes() else {
                panic!("one live Atlas")
            };
            f.ground.hulls[f.stages.len() - 1]
                .pose(slot)
                .inverse_direction(axis)
        };
        let start = (angles(&f), axis(&f));
        assert_eq!(start.0.len(), 4);
        assert!(
            f.control_surfaces()
                .all(|p| f.panel_target(p.slot).is_some())
        );
        let saved = bincode::serialize(&f).unwrap();
        let mut loaded: Flight = bincode::deserialize(&saved).unwrap();
        assert_eq!(angles(&loaded), start.0);
        assert!(
            loaded
                .control_surfaces()
                .all(|p| loaded.panel_target(p.slot).is_none())
        );
        let mut warm = f.clone();
        for ship in [&mut warm, &mut loaded] {
            ship.steer(-1., 0., 0.);
            ship.step(CONTROL_DT);
            assert!(
                ship.control_surfaces()
                    .all(|p| ship.panel_target(p.slot).is_some())
            );
        }
        assert!(bincode::serialize(&warm).unwrap() == bincode::serialize(&loaded).unwrap());
        assert!(f.gimbal_reading(f.gimbal_axes()[0].0).is_some());
        assert!(f.stage());
        assert_eq!(angles(&f), start.0);
        assert!(
            f.control_surfaces()
                .all(|p| f.panel_target(p.slot).is_none())
        );
        assert!(f.gimbal_reading(f.gimbal_axes()[0].0).is_none());
        assert!((axis(&f) - start.1).len() < 1e-12);
        assert!(f.stage());
        assert!(f.gimbal_axes().is_empty());
        assert_eq!(f.control_surfaces().count(), 0);
    }

    #[test]
    fn integral_engine_fins_slew_to_neutral() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::TestFinnedEngine, 1).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        f.set_sas(false);
        f.set_throttle(1.);
        f.steer(1., 0., 1.);
        assert_eq!(f.fin_angles(), [0.; 4]);
        assert!(f.fin_travel().is_none());
        f.step(CONTROL_DT);
        let max = |f: &Flight| {
            f.fin_angles()
                .into_iter()
                .map(|a| a.abs().to_degrees())
                .fold(0_f32, f32::max)
        };
        assert!((max(&f) - 6.).abs() < 1e-4);
        assert!((f.fin_travel().unwrap().to_degrees() - 9.).abs() < 1e-6);
        let loaded: Flight = bincode::deserialize(&bincode::serialize(&f).unwrap()).unwrap();
        assert_eq!(loaded.fin_angles(), f.fin_angles());
        assert!(loaded.fin_travel().is_none());
        f.step(2. * CONTROL_DT);
        assert!((max(&f) - 15.).abs() < 1e-4);
        assert_eq!(f.fin_travel(), Some(0.));
        f.set_throttle(0.);
        f.steer(0., 0., 0.);
        f.step(CONTROL_DT);
        assert!((max(&f) - 9.).abs() < 1e-4);
        assert!((f.fin_travel().unwrap().to_degrees() - 9.).abs() < 1e-6);
        f.step(2. * CONTROL_DT);
        assert!(f.gimbal_axes().is_empty());
        assert_eq!(f.fin_angles(), [0.; 4]);
        assert_eq!(f.fin_travel(), Some(0.));
        f.airframe.lock_fins(f.stages.len() - 1, |_| true);
        assert!(f.fin_travel().is_none());
    }

    #[test]
    fn atlas_gimbal_turns_the_actual_burn_within_one_cone() {
        for (limit, pitch, yaw, roll, degrees) in [
            (100, 1., 0., 0., 5_f64),
            (100, 1., -1., 0., 5.),
            (50, 0., 1., 0., 2.5),
            (0, 1., 1., 0., 0.),
            (100, 0., 0., 1., 0.),
        ] {
            // A single axial Atlas, no wheels, no air, no RCS.
            let mut craft = Craft::empty();
            craft.insert(Part::Core, 0).unwrap();
            craft.insert(Part::Main, 1).unwrap();
            let mut config = craft.config(1).unwrap();
            config.gimbal_limit = limit;
            craft.set_config(1, config).unwrap();
            let mut f = Flight::try_new(&craft).unwrap();
            f.orbit_test();
            f.set_sas(false);
            f.set_throttle(1.);
            f.steer(pitch, yaw, roll);
            let basis = f.attitude.basis;
            let props = f.airframe.properties(&f.stages);
            let frame = f.airframe.clone();
            let arm = frame.nozzle(0, 1).0 - props.center;
            let (s, c) = degrees.min(2.).to_radians().sin_cos();
            let expected = Vec3::Y * c + Vec3::new(-yaw, 0., -pitch).normalized() * s;
            f.step(CONTROL_DT);
            let delivered = basis.local(f.thrust_delta_v);
            let rating = Part::Main.spec();
            let dv = rating.isp * G0 * (props.mass / f.mass()).ln();
            assert!((delivered - expected * dv).len() < 1e-9, "{delivered:?}");
            let impulse = expected * (rating.thrust * CONTROL_DT);
            let angular = basis.local(f.angular_momentum());
            // Fuel leaving the vehicle carries its share of the spin.
            // Refitting flex happens after that debit and conserves momentum.
            let remaining = frame.properties(&f.stages);
            let predicted = remaining
                .inertia
                .body
                .apply(props.inertia.inverse.apply(arm.cross(impulse)));
            assert!(
                (angular - predicted).len() < 1e-6,
                "{angular:?} vs {predicted:?}"
            );
            if degrees == 0. {
                assert!(f.gimbal_axes().is_empty());
            } else {
                let [(1, axis)] = f.gimbal_axes() else {
                    panic!("expected one moving nozzle")
                };
                let local = f.ground.hulls[0].pose(1).inverse_direction(*axis);
                assert!((local - expected).len() < 1e-10);
            }
            f.set_throttle(0.);
            f.step(CONTROL_DT);
            assert!(f.gimbal_axes().is_empty());
        }
    }

    #[test]
    fn sas_offsets_a_single_booster_in_vacuum() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        let rack = craft.attach(Part::Radial, 0, 90, 0, 1).unwrap();
        craft.mount(Part::Booster, rack).unwrap();
        let report = craft.check();
        let frame = Airframe::new(&report);
        let props = frame.properties(&report.stages().unwrap());
        let mut attitude = Attitude::new(craft.count());
        attitude.wheel_limit = electric::authority(Part::Capsule.spec());
        let mut air = attitude.air(&frame, props, Gear::Missing);
        let thermal = crate::thermal::Thermal::new(&report, &Structure::new(&craft, &report));
        let arc = Arc::new(Body::Moon, 0., Vec3::ZERO, Vec3::ZERO, None);
        let hull = contact::Hull::new(report.instances());
        let mut torque = |force, assisted| {
            attitude
                .torque(
                    &mut air,
                    (&arc, &hull, &Terrain::default()),
                    &thermal,
                    Control {
                        assisted,
                        ..Control::default()
                    },
                    force,
                )
                .0
        };
        // Use a low thrust that Aster can still counter on its own.
        assert!(torque(100., false).z > 0.);
        assert_eq!(torque(100., true), Vec3::ZERO);
        // At full thrust the engine moment exceeds the steering budget.
        let force = Part::Booster.spec().thrust;
        let remaining = torque(force, true);
        assert!(remaining.z > 0.);
        assert_eq!(
            remaining.z,
            torque(force, false).z - electric::authority(Part::Capsule.spec()).z
        );
    }
}
