//! The orbit propagates the center of mass. The surface event belongs to
//! the lowest actual contact feature, evaluated at that same instant.
#[path = "ground/buildings.rs"]
mod buildings;
pub(super) use buildings::{BuildingPoint, WALL_SPEED_LIMIT, site_blocks, site_solids};
#[cfg(test)]
#[path = "ground/crater_coast.rs"]
mod crater_coast;
#[cfg(test)]
#[path = "ground/drops.rs"]
mod drops;
#[cfg(test)]
#[path = "ground/facility_tests.rs"]
mod facility_tests;
#[cfg(test)]
#[path = "ground/fast_ground.rs"]
pub(super) mod fast_ground;
#[path = "ground/spin.rs"]
mod spin;
#[path = "ground/trace.rs"]
mod trace;

use super::{
    contact::{GroundPatch, Hull},
    gear::GearView,
    *,
};
use crate::{
    airframe::{Loads, Properties},
    craft::Report,
    inertia::Inertia,
};
use trace::{Envelope, Reach};

pub(super) fn site_position(pos: Vec3, time: f64) -> Vec3 {
    Body::Earth.rotation().carry(pos, -time) - Vec3::Y * EARTH_RADIUS
}

pub(super) fn site_world(local: Vec3, time: f64) -> Vec3 {
    Body::Earth
        .rotation()
        .carry(local + Vec3::Y * EARTH_RADIUS, time)
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
enum Support {
    Pad,
    Free,
    Parked(Parked),
}

/// Rest in the rotating frame. Always evaluate from the same epoch,
/// so a long warp and many short steps agree.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Parked {
    epoch: f64,
    position: Vec3,
    basis: rotation::Basis,
}

impl Parked {
    pub fn new(arc: Arc, basis: rotation::Basis) -> Self {
        Self {
            epoch: arc.time,
            position: arc.local.r,
            basis,
        }
    }

    pub fn at(self, body: Body, time: f64) -> (State, rotation::Basis) {
        let dt = time - self.epoch;
        let r = body.rotation().carry(self.position, dt);
        let primary = body.center(time);
        (
            State {
                r: primary.r + r,
                v: primary.v + body.surface_velocity(r),
            },
            self.basis.turn(body.rotation().spin() * dt),
        )
    }
}

/// Both velocities are relative to the rotating primary.
const QUIET_SPEED: f64 = 0.025;
const QUIET_SPIN: f64 = 0.01;

pub(super) fn quiet(velocity: Vec3, spin: Vec3) -> bool {
    velocity.len() < QUIET_SPEED && spin.len() < QUIET_SPIN
}

pub(super) fn rest_interval(broad: bool) -> f64 {
    // A cylinder lying on its side may have only a line of contact.
    // Require longer uninterrupted rest to distinguish it from tipping.
    if broad { 0.15 } else { 0.5 }
}

impl Attitude {
    /// One sleep test for intact hulls, wrecks and detached parts.
    /// A free body needs sustained buoyant support to qualify.
    pub(super) fn settled(
        &mut self,
        arc: Arc,
        props: Properties,
        dt: f64,
        elapsed: &mut f64,
        contact: Option<&contact::Contact>,
        idle: bool,
    ) -> bool {
        let broad = contact.is_some_and(|hit| hit.supported);
        let supported = match contact {
            Some(_) => !self.floats(props.mass),
            None => self.buoyant_rest(props.mass),
        };
        if !idle || !supported {
            *elapsed = 0.;
            return false;
        }
        let relative = arc.local.v - arc.body.surface_velocity(arc.local.r);
        let spin = self.omega(props.inertia) - self.basis.local(arc.body.rotation().spin());
        if contact.is_some() && !broad {
            self.damp_rolling(arc.body, props.inertia, dt);
        }
        if !quiet(relative, spin) {
            // A resting rim sometimes transfers its weight to a single
            // point for a moment. Charge that excursion the time it
            // would take to travel the same distance or angle at the
            // quiet limit. Impacts, loss of support and control input
            // still restart the wait. Never settle on a moving sample.
            *elapsed =
                if *elapsed > 0. && contact.is_some_and(|hit| hit.drive_idle && hit.speed < 0.25) {
                    let cost = (relative.len() / QUIET_SPEED).max(spin.len() / QUIET_SPIN);
                    (*elapsed - dt * cost).max(0.)
                } else {
                    0.
                };
            return false;
        }
        *elapsed += dt;
        *elapsed >= rest_interval(broad) && contact.is_none_or(|hit| hit.drive_idle)
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Ground {
    pub(super) hulls: Vec<Hull>,
    // Fractions remain unquantized, including through a stage cut.
    pub(super) loss: Vec<f64>,
    pub(super) crush: contact::Crush,
    pub(super) longitude: f64,
    last_touch: f64,
    pad: Option<(Hull, Vec3)>,
    support: Support,
    settling: f64,
    touching: bool,
    // Remaining part-local impulse, used only for the structural response.
    pub(super) pending: Vec<Impact>,
    pub(super) transmitting: bool,
}

reuse_clone!(Ground {
    hulls,
    loss,
    crush,
    longitude,
    last_touch,
    pad,
    support,
    settling,
    touching,
    pending,
    transmitting,
});

pub(super) fn transmit(
    pending: &mut [Impact],
    transmitting: &mut bool,
    parts: &mut [Loads],
    dt: f64,
) -> Vec3 {
    let fraction = crate::craft::structure::pulse_fraction(dt);
    let rate = fraction / dt;
    *transmitting = false;
    let mut force = Vec3::ZERO;
    for (load, tail) in parts.iter_mut().zip(pending) {
        let f = tail.force * rate;
        force = force + f;
        load.force = load.force + f;
        load.torque = load.torque + tail.torque * rate;
        tail.force = tail.force * (1. - fraction);
        tail.torque = tail.torque * (1. - fraction);
        *transmitting |= tail.force.dot(tail.force) + tail.torque.dot(tail.torque) > 1e-18;
    }
    force
}

impl Ground {
    pub(super) fn change_pad_mass(&mut self, site: Vec3, before: f64, delta: f64) {
        if let Some((_, center)) = &mut self.pad {
            *center = *center + (site - *center) * (delta / (before + delta));
        }
    }

    pub(super) fn shift_anchor(&mut self, local: Vec3) {
        if let Support::Parked(p) = &mut self.support {
            p.position = p.position + p.basis.world(local);
        }
    }

    pub(super) fn stationary(&self) -> Option<Parked> {
        if let Support::Parked(p) = self.support {
            Some(p)
        } else {
            None
        }
    }

    pub fn on_pad(&self) -> bool {
        matches!(self.support, Support::Pad)
    }

    pub fn release(&mut self) {
        self.support = Support::Free;
        self.last_touch = f64::NEG_INFINITY;
        self.transmitting = false;
        self.pending.fill(Default::default());
        self.settling = 0.;
        self.touching = false;
    }

    pub fn cut(&mut self, structure: &Structure, old_row: usize) {
        self.settling = 0.;
        self.touching = false;
        self.crush.retain(&self.hulls[old_row - 1]);
        if !self.transmitting {
            return;
        }
        // A cut can move a surviving booster into a discarded one's slot.
        // Recover the unspent pulse by physical identity. Slot zero is
        // always the root, and moments are already about each part center.
        let mut by_id = crate::scratch::Scratch::new(self.loss.len(), Impact::default());
        for (slot, _, id) in structure.attachments(old_row) {
            by_id[id] = self.pending[slot];
        }
        self.pending[1..].fill(Impact::default());
        for (slot, _, id) in structure.attachments(old_row - 1) {
            self.pending[slot] = by_id[id];
        }
    }

    /// Apply an exponential pulse with a 25 ms time constant. Its integral
    /// is the contact impulse regardless of how a step was split by the
    /// impact search. Never feed this force back into the rigid motion.
    pub fn transmit(&mut self, parts: &mut [Loads], dt: f64) -> Vec3 {
        if !self.transmitting || dt <= 0. {
            return Vec3::ZERO;
        }
        transmit(&mut self.pending, &mut self.transmitting, parts, dt)
    }

    pub(super) fn refit_mechanisms(
        &mut self,
        report: &Report,
        structure: &Structure,
        air: &mut crate::airframe::Airframe,
        active: usize,
    ) {
        if let (Some((hull, _)), Some(pad)) = (&mut self.pad, &report.pad) {
            *hull = Hull::linked(&pad.instances, structure, report.groups.len());
        }
        for (row, (hull, group)) in self.hulls.iter_mut().zip(report.groups.iter()).enumerate() {
            if !group.instances.iter().any(|v| v.part.deployable()) {
                continue;
            }
            air.refit_mechanisms(row, &group.instances);
            *hull = Hull::linked(&group.instances, structure, row);
            hull.apply_wear(&self.loss, &self.crush);
            if row == active {
                hull.articulate(structure.poses(), &structure.rig);
            }
            hull.update_sites(air, row);
        }
    }

    pub fn new(report: &Report, structure: &Structure) -> Self {
        let pad = report.pad.as_ref().map(|g| {
            let mut first = Vec3::ZERO;
            for (i, p) in g.instances.iter().enumerate() {
                let [x, y, z] = p.center();
                let mut at = Vec3::new(x.into(), y.into(), z.into());
                if let Some(shell) = p.fairing {
                    let [x, y, z] = p.direction([0., 1., 0.]);
                    at = at + Vec3::new(x.into(), y.into(), z.into()) * shell.mass_shape()[0];
                }
                first = first + at * (p.dry() + g.stage.loads[i]);
            }
            (
                Hull::linked(&g.instances, structure, report.groups.len()),
                first * report.mass.recip(),
            )
        });
        Self {
            hulls: report
                .groups
                .iter()
                .enumerate()
                .map(|(row, group)| Hull::linked(&group.instances, structure, row))
                .collect(),
            loss: vec![0.; report.instances().len()],
            crush: Default::default(),
            longitude: 0.,
            last_touch: f64::NEG_INFINITY,
            pad,
            support: Support::Pad,
            settling: 0.,
            touching: false,
            pending: vec![Impact::default(); report.instances().len()],
            transmitting: false,
        }
    }
}

// A radial gap h leaves only h / sqrt(1 + slope²) along the local
// normal. Include even steep terrain and cuts when admitting a hull.
fn contact_range(body: Body, radius: f64, terrain: &Terrain) -> f64 {
    let slope = terrain_slope(body) + terrain.slope(body);
    radius * (1. + slope * slope).sqrt() + 1.
}

// Envelope of metres of relief per metre of travel. The noise
// interpolant has |∇noise| <= 3√3 / wavelength. For Earth this gives
// < 3.2 for relief, plus < 2.1 and < 4.4 for coast and apron blends.
// In Split Ridge the relief is <=2474 m and its coast-weighted
// slope <=4.63 before the plateau P = smoothstep(t). Its final grade
// is <=4.63 P + 2.474 t(1-t)(1 + 5.97 t), since the transition is
// >=6000 m wide with width gradient <=3900 * 5.2 / 3400. This is <7
// (split at t=0.8, t²(1-t) <=4/27). The new spurs add <2.7 m/m.
// On Moon allow eight crater contributions at each of four scales.
// Separate the ground-height bound from changes in the footprint.
pub(super) fn terrain_slope(body: Body) -> f64 {
    match body {
        Body::Earth => 10.,
        _ => 50.,
    }
}

impl Arc {
    // Choose one surface for the whole trial, including its normal,
    // water entry and final impulse. Use velocity relative to the ground
    // so a parked rover does not inherit the planet's rotation.
    pub(super) fn high_energy(self, mass: f64, attitude: &Attitude, inertia: Inertia) -> bool {
        const TWICE_THRESHOLD: f64 = 2. * 250_000.;
        let v = self.local.v - self.body.surface_velocity(self.local.r);
        let translation = mass * v.dot(v);
        if translation >= TWICE_THRESHOLD {
            return true;
        }
        // A tumbling stage can have little centre-of-mass motion even
        // as its rim moves quickly. Subtract the ground's spin as well.
        let w = attitude.omega(inertia) - attitude.basis.local(self.body.rotation().spin());
        translation + w.dot(inertia.body.apply(w)) >= TWICE_THRESHOLD
    }

    // A distance bound suffices outside the highest terrain shell. Inside,
    // query the immutable body-fixed terrain at the actual epoch of the arc.
    fn elevation_gap(self, terrain: &Terrain) -> f64 {
        self.local.r.len()
            - self.body.radius()
            - terrain.height(self.body, self.local.r.normalized(), self.time)
    }

    // A point near sea level may require a close sweep. Even over a
    // deep dry bowl, taking that path is conservative. The exact patch
    // distinguishes water entry from contact with exposed ground.
    fn near_sea(self, range: f64) -> bool {
        self.body.has_ocean() && self.local.r.len() - self.body.radius() <= range
    }

    pub(super) fn ground_bound(self, range: f64, terrain: &Terrain) -> f64 {
        let low = self.local.r.len() - self.body.radius() - self.body.terrain_bounds().1;
        if low > range {
            low
        } else {
            self.elevation_gap(terrain)
        }
    }

    pub(super) fn contact_patch(self, radius: f64, terrain: &Terrain) -> Option<GroundPatch> {
        if !self.body.is_solid() {
            return None;
        }
        let range = if buildings::nearby(self.body, self.local.r, self.time, radius) {
            // A roof is independent of the height of the edited terrain below it.
            f64::INFINITY
        } else {
            contact_range(self.body, radius, terrain)
        };
        Location::from(self)
            .patch(range, true, terrain)
            .ok()
            .map(|p| p.0)
    }
}

// Ground clearance depends only on position, epoch and orientation.
// A search probe carries no velocity and cannot be committed as an arc.
#[derive(Clone, Copy)]
pub(super) struct Location {
    pub body: Body,
    pub time: f64,
    pub r: Vec3,
}
impl From<Arc> for Location {
    fn from(a: Arc) -> Self {
        Self {
            body: a.body,
            time: a.time,
            r: a.local.r,
        }
    }
}
impl Location {
    // An out-of-range query returns a lower bound without sampling slopes.
    // Use the ocean for initial entry and for the map. During water
    // integration a second crossing can occur at the underlying rock.
    fn patch(self, range: f64, solid: bool, terrain: &Terrain) -> Result<(GroundPatch, bool), f64> {
        let altitude = self.r.len() - self.body.radius();
        let bound = altitude - self.body.terrain_bounds().1;
        if bound > range {
            return Err(bound);
        }
        let surface = terrain.levels(self.body, self.r.normalized(), self.time);
        let floor = surface.floor;
        let h = altitude - if solid { floor } else { surface.height };
        if h > range {
            Err(h)
        } else if !solid && floor < surface.height {
            Ok((GroundPatch::level(self.body), false))
        } else {
            Ok((GroundPatch::at(self, h, terrain), true))
        }
    }
}

/// Full-step pose and optional measured solid clearance. Neither a
/// water crossing nor a clearance bound can seed the contact solver.
#[derive(Clone, Copy)]
pub(super) struct Endpoint {
    pub basis: rotation::Basis,
    pub bed: Option<(GroundPatch, f64)>,
}

#[derive(Clone, Copy)]
pub(super) struct Sweep<'a> {
    hull: &'a Hull,
    terrain: &'a Terrain,
    center: Vec3,
    attitude: &'a Attitude,
    gear: GearView<'a>,
    inertia: Inertia,
    torque: Option<Vec3>,
    pub radius: f64,
    field: impulse::Field<'a>,
}

/// The nonsmooth terrain term can be removed from a shorter
/// interval only when all five paths are clear of corners.
struct Stencil {
    speed: f64,
    other_rate: f64,
    edits: Option<EditMotion>,
}

struct EditMotion {
    slope: f64,
    speed2: f64,
    accel: f64,
}

impl<'a> Sweep<'a> {
    pub fn new(
        hull: &'a Hull,
        terrain: &'a Terrain,
        center: Vec3,
        attitude: &'a Attitude,
        gear: impl Into<GearView<'a>>,
        inertia: Inertia,
        torque: Option<Vec3>,
    ) -> Self {
        Self {
            hull,
            terrain,
            center,
            attitude,
            gear: gear.into(),
            inertia,
            torque,
            radius: hull.radius(center),
            field: impulse::Field::default(),
        }
    }

    pub(super) fn for_motion(mut self, start: Arc, mass: f64) -> Self {
        self.terrain =
            self.terrain
                .for_contact(start.high_energy(mass, self.attitude, self.inertia));
        self
    }

    pub(super) fn with_field(mut self, field: impulse::Field<'a>) -> Self {
        self.field = field;
        self
    }

    #[cfg(test)]
    fn advance(
        &self,
        start: Arc,
        end: Arc,
        sample: impl Fn(f64) -> Result<Arc, InvalidCoast>,
        endpoint: &mut Option<Endpoint>,
    ) -> Result<(Arc, Option<Boundary>), InvalidCoast> {
        self.advance_path(
            start,
            end,
            &sample,
            |t| sample(t).map(|a| a.local.r),
            endpoint,
        )
    }

    pub fn advance_path(
        &self,
        start: Arc,
        end: Arc,
        sample: impl Fn(f64) -> Result<Arc, InvalidCoast>,
        position: impl Fn(f64) -> Result<Vec3, InvalidCoast>,
        endpoint: &mut Option<Endpoint>,
    ) -> Result<(Arc, Option<Boundary>), InvalidCoast> {
        if let Some(limit) = start.body.pressure_limit_atm() {
            // In vacuum the air edge will interrupt the arc first. Inside
            // the atmosphere use the same pressure sample as the engines.
            if !start.in_air() {
                return Ok((end, None));
            }
            let gap = |arc: Arc| limit - atmosphere::pressure_atm(arc.body, arc.local.r);
            if gap(start) <= 0. {
                // A newly created vehicle can already be below the limit.
                return Ok((end, Some(Boundary::Pressure)));
            }
            let hit = if gap(end) <= 0. {
                end
            } else if start.local.r.dot(start.local.v) < 0. && end.local.r.dot(end.local.v) > 0. {
                let low = start.crossing(end, &sample, |a| -a.local.r.dot(a.local.v))?;
                if gap(low) > 0. {
                    return Ok((end, None));
                }
                low
            } else {
                return Ok((end, None));
            };
            return Ok((start.crossing(hit, sample, gap)?, Some(Boundary::Pressure)));
        }
        let (end, boundary) = self.terrain_advance(start, end, &sample, position, endpoint)?;
        if let Some(event) = self.building_event(start, end, &sample)? {
            *endpoint = None;
            return Ok(event);
        }
        Ok((end, boundary))
    }

    /// Resolve ground separately: endpoint signs cannot distinguish a
    /// single approach, a brief graze, or a ridge before a deeper hit.
    fn terrain_advance(
        &self,
        start: Arc,
        end: Arc,
        sample: impl Fn(f64) -> Result<Arc, InvalidCoast>,
        position: impl Fn(f64) -> Result<Vec3, InvalidCoast>,
        endpoint: &mut Option<Endpoint>,
    ) -> Result<(Arc, Option<Boundary>), InvalidCoast> {
        let dt = end.time - start.time;
        let range = contact_range(start.body, self.radius, self.terrain) + 1.;
        // limit() approaches the contact zone from outside in a
        // separate step. Distant conics need no terrain evaluation.
        if dt <= 0.
            || (!start.near_sea(range)
                && start.ground_bound(range, self.terrain) > range
                && end.ground_bound(range, self.terrain) > range)
        {
            return Ok((end, None));
        }
        if start.body == Body::Moon
            && let Some(basis) = self.clear_turn(start, end)
        {
            *endpoint = Some(Endpoint { basis, bed: None });
            return Ok((end, None));
        }
        let a = self.gap(start, 0.);
        let b = self.measure(end.into(), dt, endpoint);
        // A prefix returned by the ground search may end close to
        // first touch. A positive gap above its 1 nm resolution still
        // needs a sweep even inside the response tolerance.
        if a <= trace::RESOLUTION || self.hull.carrying_load(start.time, a) {
            // Already in the manifold. A zero-duration first touch would
            // leave no time for support impulses or a subsequent release.
            return Ok((end, (b < 0.).then_some(Boundary::Ground)));
        }
        let (envelope, stencil) = self.envelope(start, end, a.min(b.abs()) < contact::SKIN);
        // A rim may unload briefly between two support impulses. New
        // arrivals, driven feet and water entry always need a sweep.
        let band = (0.05 * dt).min(1e-6);
        let sag = dt * (0.5 * envelope.rate + 0.125 * dt * envelope.curvature);
        let rolling = a <= band
            && b.abs() <= band
            && envelope.rate == 0.
            && sag > 16. * band
            && sag + band < contact::SKIN;
        let room = (0.1 * dt).min(contact::SKIN * 0.25) - 4. * sag;
        let gentle = a <= contact::RESPONSE_GAP && b < 0. && a - b < room;
        if (rolling || gentle)
            && dt <= crate::craft::structure::RESPONSE_STEP
            && self.torque.is_some()
            && !self.gear.summary().requested()
            && self.hull.recent_rigid_support(start.time)
            && let Some(Endpoint {
                basis,
                bed: Some((bed, _)),
            }) = *endpoint
            && let Ok((first, true)) =
                Location::from(start).patch(range, self.attitude.water.is_some(), self.terrain)
        {
            let from = (first, start.local.r, self.attitude.basis);
            let to = (bed, end.local.r, basis);
            // The lower chord bounds total loss of clearance over
            // every prefix. Check the actual returning material points.
            if gentle
                && self
                    .hull
                    .gentle_return(from, to, self.center, self.gear, room)
            {
                return Ok((end, Some(Boundary::Ground)));
            }
            // Rotation about the axis changes which point on a ring is
            // lowest without moving the ring itself. When the generic
            // bound dwarfs the gap, keep a single side-on rim in support
            // if it stays within a micron at both ends and halfway.
            if rolling
                && self
                    .hull
                    .rolling_rim(from, to, self.center, self.gear, band, sag)
            {
                let mid = sample(start.time + 0.5 * dt)?;
                if self.gap(mid, mid.time - start.time).abs() <= band {
                    return Ok((end, (b < 0.).then_some(Boundary::Ground)));
                }
            }
        }
        if b < 0.
            && self.torque.is_some()
            && a <= contact::SKIN
            && let Some(check) = self.hull.rechecking(start.time)
        {
            // A flexing member withdrew from a predicted contact. A
            // single retry usually suffices. Bound loss of clearance by
            // one skin and recompute flex within one structural substep.
            let cap = CONTROL_DT / 16.;
            let mut probe = end;
            let mut bound = envelope;
            let mut gap = b;
            if check == contact::Recheck::Repeated {
                // A long chord converts curvature into a very large
                // apparent approach speed. Use a shorter chord with at
                // most half a skin of curvature error at its midpoint.
                let h = (4. * contact::SKIN / envelope.curvature).sqrt().min(cap);
                if h < dt && start.time + h > start.time {
                    probe = sample(start.time + h)?;
                    gap = self.gap(probe, probe.time - start.time);
                }
                if envelope.rate > 0. {
                    // Reuse the first crossing search's midpoint bound.
                    // Charging the full crater slope here can turn one
                    // millisecond into thousands of frame solves.
                    let (local, stencil) = self.envelope(start, probe, true);
                    bound = local;
                    if let Some(s) = stencil {
                        let span = probe.time - start.time;
                        let time = start.time + 0.5 * span;
                        let mid = Location {
                            body: start.body,
                            time,
                            r: position(time)?,
                        };
                        self.tighten(
                            &s,
                            mid,
                            (time - start.time).max(probe.time - time),
                            &mut bound,
                        );
                        // Include the added curvature in the chord limit.
                        // The same bound holds on any shorter prefix.
                        let shorter = (4. * contact::SKIN / bound.curvature).sqrt();
                        if shorter < 0.5 * span && start.time + shorter > start.time {
                            probe = sample(start.time + shorter)?;
                            gap = self.gap(probe, probe.time - start.time);
                        }
                    }
                }
                // The lower chord lies at most e/4 below the lower
                // endpoint. Take the whole probe when it fits the skin.
                let span = probe.time - start.time;
                let sag = span * (0.5 * bound.rate + 0.125 * span * bound.curvature);
                if (a - gap).max(0.) + sag <= contact::SKIN && span <= cap {
                    return Ok((probe, Some(Boundary::Ground)));
                }
            }
            let h = probe.time - start.time;
            let speed = (a - gap) / h + 2. * bound.rate + 0.5 * h * bound.curvature;
            let step = if speed > 0. {
                (contact::SKIN / speed).min(cap)
            } else {
                cap
            };
            let t = start.time + step;
            if t > start.time {
                let at = if t >= probe.time { probe } else { sample(t)? };
                return Ok((at, Some(Boundary::Ground)));
            }
        }
        let event = envelope.search((start.time, a), (end.time, b), |time, half, bound| {
            let arc = Location {
                body: start.body,
                time,
                r: position(time)?,
            };
            let gap = self.measure(arc, time - start.time, &mut None);
            if let Some(s) = &stencil
                && bound.rate > s.other_rate
            {
                self.tighten(s, arc, half, bound);
            }
            Ok::<_, InvalidCoast>(gap)
        })?;
        match event {
            Reach::Clear => Ok((end, None)),
            Reach::Prefix(t) => Ok((sample(t)?, None)),
            Reach::Touch(t) => {
                let at = if t == end.time { end } else { sample(t)? };
                Ok((at, Some(Boundary::Ground)))
            }
        }
    }

    // Enclose this interval about its measured midpoint. A shorter arc
    // can clear the edits altogether or stay on one smooth profile.
    fn tighten(&self, s: &Stencil, arc: Location, half: f64, bound: &mut Envelope) {
        let up = arc.r.normalized();
        let fixed = arc.body.rotation().carry(up, -arc.time);
        let travel = s.speed * half;
        let Some(edit) = &s.edits else {
            let floor = self.terrain.levels(arc.body, up, arc.time).floor;
            if crate::terrain::smooth_stencil(fixed, travel, Some(floor)) {
                bound.rate = s.other_rate;
            }
            return;
        };
        let grade = if arc.body == Body::Earth
            && (fixed - Vec3::Y).len() * arc.body.radius() + travel + 2. < crate::terrain::APRON
        {
            // Only the edits have a slope on the flat launch plateau.
            edit.slope
        } else {
            terrain_slope(arc.body) + edit.slope
        };
        let bed = self.torque.is_some() && self.attitude.water.is_some();
        if let Some(bend) = self.terrain.sweep_bend(arc.body, fixed, travel, grade, bed) {
            if bend > 0. {
                // Differentiating the normalized stencil normal adds
                // products of first derivatives. Include cross terms
                // with the natural grade, the rotating site's speed
                // and the acceleration along the slope.
                let scale = 1. + 1.5 * self.radius;
                bound.curvature += scale
                    * ((4. * bend + 16. * grade * edit.slope) * edit.speed2
                        + 4. * edit.slope * edit.accel);
            }
            bound.rate = s.other_rate;
        } else if self.terrain.sweep_slope(arc.body, fixed, travel) == 0. {
            bound.rate = s.other_rate;
        }
    }

    fn envelope(&self, start: Arc, end: Arc, near: bool) -> (Envelope, Option<Stencil>) {
        let dt = end.time - start.time;
        let body = start.body;
        let up = start.local.r.normalized();
        let rate = |arc: Arc| {
            let v = arc.local.v - body.surface_velocity(arc.local.r);
            v.cross(arc.local.r.normalized()).len()
        };
        let acceleration = (end.local.v - start.local.v).len() / dt;
        let travel = start.local.v.len().max(end.local.v.len());
        let (spin, alpha) = if let Some(torque) = self.torque {
            let alpha = torque.len() * self.inertia.inverse.norm_bound();
            (self.attitude.omega(self.inertia).len() + alpha * dt, alpha)
        } else {
            (0., 0.)
        };
        // Translation, rotation of the arm and radial projection onto
        // the planet. Pad and open-water passes need just these terms.
        let mut envelope = Envelope {
            rate: 0.,
            curvature: 2.
                * (acceleration
                    + self.radius * (spin * spin + alpha)
                    + (travel + self.radius * spin).powi(2) / body.radius()),
        };
        if self.gear.summary().moving() && self.torque.is_some() {
            // Include the cross term between bulk attitude and the leg's own motion.
            let scale = self.hull.link_scale();
            envelope.curvature += scale * (gear::LINK_ACCELERATION + 2. * gear::LINK_SPEED * spin);
            if self.gear.mixed() || self.gear.summary().obstruction_time() < dt {
                // The motor can stop against the airframe while it
                // still has speed. A smooth chord alone cannot bound it.
                envelope.rate += scale * gear::LINK_SPEED;
            }
        }
        let across = rate(start).max(rate(end));
        let run = across * dt;
        let fixed = body.rotation().carry(up, -start.time);
        let scale = 1. + 1.5 * self.radius;
        let turn = body.angular_speed().abs();
        let accel = ((end.local.v - start.local.v).cross(up)).len() / dt
            + 2. * travel * turn
            + body.radius() * turn * turn
            + 2. * travel * travel / body.radius();
        // Enclose the curved path in the rotating frame, including
        // projection from below the reference sphere onto the edit grid.
        let edit_speed =
            (across + accel * dt) * body.radius() / (body.radius() + body.terrain_bounds().0);
        let extra = self.terrain.sweep_slope(body, fixed, edit_speed * dt);
        let edit_rate = extra * scale * edit_speed;
        let edited = |mut envelope: Envelope| {
            let stencil = (edit_rate > 0.).then_some(Stencil {
                speed: edit_speed,
                other_rate: envelope.rate,
                edits: Some(EditMotion {
                    slope: extra,
                    speed2: (edit_speed + spin).powi(2),
                    accel,
                }),
            });
            envelope.rate += edit_rate;
            (envelope, stencil)
        };
        if body == Body::Earth {
            let site = fixed - Vec3::Y;
            if site.len() * body.radius() + run + 2. < crate::terrain::APRON {
                return edited(envelope);
            }
            let solid = self.torque.is_some() && self.attitude.water.is_some();
            if !solid
                && extra == 0.
                && self.terrain.surface(body, up, start.time).material < -(run + 2.)
            {
                return edited(envelope);
            }
            let (corners, bend) = crate::terrain::vale_bounds(fixed, run + 2.);
            // The wide stencil bound includes creases that none of
            // the five sampled points can reach. Cover each point
            // about the middle of its chord, allowing for curvature.
            let mut rate = corners;
            if near && rate > 0. && run < 4. {
                let last = body.rotation().carry(end.local.r.normalized(), -end.time);
                let half = 0.5 * run + 0.25 * dt * dt * accel;
                if crate::terrain::smooth_stencil((fixed + last).normalized(), half, None) {
                    rate = 0.;
                }
            }
            // A long search near an actual crease can spend its
            // entire budget on a smooth stretch before the crease.
            // At each split enclose the subarc about its sampled
            // midpoint. Preserve motor stops and natural creases when
            // tightening the separate contribution from terrain edits.
            let stencil = (near && rate > 0. && run < 4. && extra == 0.).then_some(Stencil {
                speed: across + accel * dt,
                other_rate: envelope.rate,
                edits: None,
            });
            envelope.rate += rate * scale * across;
            envelope.curvature +=
                scale * (bend * (across + spin).powi(2) + terrain_slope(body) * accel);
            return if extra > 0. {
                edited(envelope)
            } else {
                (envelope, stencil)
            };
        }

        // Cover both ends of the asymmetric height clamp.
        let (low, high) = body.terrain_bounds();
        let h = self.terrain.height(body, up, start.time);
        if (h - low).min(high - h) > terrain_slope(body) * (run + 2.) {
            envelope.curvature += 20. * scale * (across + spin).powi(2);
        } else {
            envelope.rate += terrain_slope(body) * scale * across;
        }
        edited(envelope)
    }

    pub fn gap(&self, arc: Arc, dt: f64) -> f64 {
        self.measure(arc.into(), dt, &mut None)
    }

    fn measure(&self, arc: Location, dt: f64, endpoint: &mut Option<Endpoint>) -> f64 {
        let range = contact_range(arc.body, self.radius, self.terrain);
        let solid = self.torque.is_some() && self.attitude.water.is_some();
        let (patch, bed) = match arc.patch(range, solid, self.terrain) {
            Ok(patch) => patch,
            Err(h) => return h - self.radius,
        };
        let basis = match self.torque {
            Some(torque) => self.attitude.pose_at(torque, self.inertia, dt),
            None => self.attitude.basis, // the map holds the current pose
        };
        let gear = if self.torque.is_some() {
            self.gear.after(dt)
        } else {
            self.gear
        };
        let gap = self.hull.clearance(patch, arc.r, basis, self.center, gear);
        *endpoint = Some(Endpoint {
            basis,
            bed: bed.then_some((patch, gap)),
        });
        gap
    }

    /// The ordinary two-second coast still resolves every threshold.
    /// Extend it only within an established, unobstructed vacuum arc.
    /// No numerical integration of a tumbling body is skipped.
    pub fn coast_step(&self, start: Arc, floor: Option<f64>) -> f64 {
        if start.coast.is_none() || self.torque != Some(Vec3::ZERO) {
            return 2.;
        }
        let mut cap = start.horizon(self.radius, floor.unwrap_or(0.));
        // A single symmetric part can precess analytically without
        // skipping changes of load across any internal attachments.
        if self.attitude.momentum != Vec3::ZERO
            && !(self.hull.damage.len() == 1 && self.inertia.body.axially_symmetric())
        {
            let l = self.attitude.basis.local(self.attitude.momentum);
            let w = self.inertia.inverse.apply(l);
            let moment = w.cross(l);
            if moment.dot(moment) > 1e-24 * w.dot(w) * l.dot(l) {
                return 2.;
            }
            // Constant rotation about a principal axis. Stay inside the
            // attitude integrator's single-turn limit even at high warp.
            cap = cap.min(0.08 / w.len());
        }
        cap.max(2.)
    }

    pub fn limit(&self, start: Arc, end: f64, coasting: bool, approach: bool) -> f64 {
        // Only resolve individual sites near the surface. Away from the
        // shell, use a conservative approach time at the current speed.
        let dt = end - start.time;
        let relative = start.local.v - start.body.surface_velocity(start.local.r);
        let speed = relative.len();
        let mut reach = contact_range(start.body, self.radius, self.terrain);
        // End a warped trial inside the local slowdown band, before a
        // high mountain can rise through the entire final approach.
        if approach {
            reach = reach.max(0.75 * super::APPROACH);
        }
        let shell =
            start.local.r.len() - start.body.radius() - start.body.terrain_bounds().1 - reach;
        let radial = speed + 20. * dt;
        if shell > 1. + dt * radial {
            return end;
        }
        // A long stellar coast can span days. If even periapsis clears
        // the contact shell, only the radial event search can shorten it.
        if coasting
            && dt > 60.
            && start
                .local
                .periapsis_above(start.body.mu(), start.body.clear_radius(reach + 1.))
        {
            return end;
        }
        if !start.near_sea(reach) {
            let gap = start.elevation_gap(self.terrain) - reach;
            if gap > 1. {
                // Either bound can exclude an interval. Above the peak use
                // the enclosing sphere. Near the ground also bound rising
                // relief, including lateral travel on an ascending trajectory.
                let across = relative.cross(start.local.r.normalized()).len();
                let closing = radial
                    + (terrain_slope(start.body) + self.terrain.slope(start.body))
                        * (across + 20. * dt);
                let approach = (gap / closing).max(shell / radial);
                return end.min(start.time + approach);
            }
        }
        let max_dt = if self.torque.is_some() {
            let rate = self.attitude.omega(self.inertia).len();
            // Keep an active jack on two structural substeps while
            // coupled to the surface. Longer gaps stay inexpensive.
            let contact = if self.gear.summary().under_load() {
                1. / 480.
            } else {
                CONTROL_DT * 0.5
            };
            contact.min(0.01 / rate)
        } else {
            0.1
        };
        end.min(start.time + max_dt.min(20. / speed))
    }
}

impl Flight {
    pub fn terrain(&self) -> &Terrain {
        &self.terrain
    }

    /// Replace a whole history at the current simulation boundary.
    /// A change under the hull invalidates planted impulses, the wet
    /// volume and sleeping supports. Keep all physical momentum, pending
    /// impact work and unperturbed conics intact until the next solve.
    /// Returns the number of assemblies that lost stationary support.
    pub fn set_terrain(&mut self, terrain: Terrain) -> usize {
        if self.terrain.same_snapshot(&terrain) {
            return 0;
        }
        let parked = |f: &Self| {
            f.ships().filter(|s| s.grounded()).count()
                + f.debris.iter().filter(|d| d.parked()).count()
        };
        let before = parked(self);
        let old = std::mem::replace(&mut self.terrain, terrain);
        for ship in self
            .companions
            .iter_mut()
            .map(|s| &mut **s)
            .chain(self.crew.supported.as_deref_mut())
        {
            ship.set_terrain(self.terrain.clone());
        }
        let changes = self.terrain.changes_since(&old);
        let substrate = self
            .terrain
            .for_contact(true)
            .changes_since(old.for_contact(true));
        let time = self.time;
        let affected = |arc: Arc, high_energy: bool, radius: f64| {
            let body = arc.body;
            let r = arc.local.r;
            let changes = if high_energy { &substrate } else { &changes };
            let reach = radius + 2.;
            let shell = body.radius() + body.terrain_bounds().1 + reach;
            r.dot(r) <= shell * shell
                && changes.affects(body, body.rotation().carry(r.normalized(), -time), reach)
        };
        let props = self.airframe.properties(&self.stages);
        let (hull, center) = self.geometry(props);
        let arc = self.arc();
        let pilot = affected(
            arc,
            arc.high_energy(props.mass, &self.attitude, props.inertia),
            hull.radius(center),
        );
        let mut dirty = pilot;
        for d in &mut self.debris {
            let arc = Arc::new(d.body, time, d.pos, d.vel, None);
            if !d.destroyed() && affected(arc, d.high_energy(arc), d.radius()) {
                d.invalidate_support();
                dirty = true;
            }
        }
        if pilot {
            self.wake();
            // A preflight craft stays clamped until ignition, so undo
            // can still put it back on the intact deck before launch.
            if self.status != Status::Pad && self.ground.on_pad() {
                self.ground.release();
            }
            self.ground.hulls[self.stages.len() - 1].invalidate_surface(time);
            self.ground.settling = 0.;
            self.ground.touching = false;
            self.attitude.water = None;
        }
        if dirty || !self.companions.is_empty() {
            self.recheck_supports();
        }
        before - parked(self)
    }

    /// Place a cut below the current center, in rotating coordinates.
    pub fn excavate_below(
        &mut self,
        radius: f64,
        depth: f64,
    ) -> Result<usize, crate::terrain::EditError> {
        let mut edited = self.terrain.clone();
        let fixed = self.body.rotation().carry(self.up(), -self.time);
        edited.excavate(self.body, fixed, radius, depth)?;
        Ok(self.set_terrain(edited))
    }

    /// Impact damage in percent in active physical instance order.
    pub fn impact_damage(&self) -> &[u8] {
        if self.status == Status::Pad {
            return &[];
        }
        &self.ground.hulls[self.stages.len() - 1].damage
    }

    /// Permanent shell deformation, in metres per active instance. Empty
    /// until the first crushed fitting or folded shell.
    pub fn part_crush(&self) -> &[PartCrush] {
        if self.status == Status::Pad {
            return &[];
        }
        self.ground.hulls[self.stages.len() - 1].folds()
    }

    pub fn worst_impact(&self) -> Option<(crate::craft::Part, u8)> {
        self.ground.hulls[self.stages.len() - 1].worst_hit()
    }

    /// A parked pose belongs to the primary, even when Moon itself moves.
    /// Evaluate from one fixed epoch so warp and small steps agree.
    pub(super) fn follow_support(&mut self, target: f64) {
        let Support::Parked(parked) = self.ground.support else {
            unreachable!("landed flight requires stationary support")
        };
        let (world, basis) = parked.at(self.body, target);
        self.pos = world.r;
        self.vel = world.v;
        self.attitude.basis = basis;
        self.attitude
            .match_surface_spin(self.body, self.airframe.properties(&self.stages).inertia);
        let density = air_density(self.body, self.center_altitude());
        let burned = self
            .thermal
            .advance(&self.stages, density, &[], target - self.time);
        self.time = target;
        self.apply_failures(&burned);
        if burned != 0 {
            self.record_failures(&burned);
        }
    }

    /// Waking restores the solver at the existing position and surface
    /// velocity. Only real thrust or a contact impulse can start a climb.
    pub(super) fn wake(&mut self) {
        if self.pressure_loss() {
            return;
        }
        if self.ground.stationary().is_some() {
            self.ground.release();
            if self.status != Status::Crashed {
                self.status = Status::Flying;
            }
        }
    }

    /// Retain an inert loss marker for the pilot, undo and saved fleet.
    /// It has no contact surface, available fuel or surviving hardware.
    pub fn pressure_loss(&self) -> bool {
        !self.body.is_solid()
            && self.status == Status::Crashed
            && self.ground.stationary().is_some()
            && self.impact_damage().iter().all(|&v| v == 100)
    }

    pub(super) fn destroy_at_pressure(&mut self) {
        self.feedback.push(Event {
            id: 0,
            time: self.time,
            pos: self.pos,
            vel: self.vel,
            cockpit: true,
            radius: 0.45,
            cue: Cue::Fracture,
        });
        self.lose_control();
        self.throttle = 0.;
        self.emitters.clear();
        self.recovery.collapse();
        self.layout.routing.destroy();
        for (row, stage) in self.stages.iter_mut().enumerate() {
            self.ground.hulls[row].damage.fill(100);
            self.layout.routing.update(row, stage);
            self.airframe
                .apply_damage(row, stage, &self.ground.hulls[row].damage);
        }
        self.refresh_valves();
        self.park_on_hardware();
    }

    pub(super) fn park_on_hardware(&mut self) {
        let arc = self.arc();
        if self.status != Status::Crashed {
            self.status = Status::Landed;
        }
        self.autopilot = false;
        self.vel = self.body.center(self.time).v + self.body.surface_velocity(arc.local.r);
        self.attitude
            .match_surface_spin(self.body, self.airframe.properties(&self.stages).inertia);
        self.settle(arc);
        self.coast = None;
    }

    fn settle(&mut self, arc: Arc) {
        self.structure
            .settle(&mut self.stress, &mut self.ground.pending);
        self.ground.transmitting = false;
        self.ground.support = Support::Parked(Parked::new(arc, self.attitude.basis));
    }

    /// Changes to the active shape never rewrite the shared editor mesh
    /// or any of the unopened stage layouts. The next burn consumes the
    /// same nozzle axes as local loads and the swept hull.
    pub(super) fn update_geometry(&mut self) {
        let row = self.stages.len() - 1;
        let hull = &mut self.ground.hulls[row];
        // Structural flex and joint motion carry the gimbal bearing with
        // the motor. Only motion relative to the bearing costs servo travel.
        for (slot, axis) in self.attitude.nozzle_bearings() {
            *axis = hull.pose(*slot).inverse_direction(*axis);
        }
        hull.update_geometry(
            self.structure.poses(),
            &self.structure.rig,
            &mut self.airframe,
            row,
        );
        for (slot, axis) in self.attitude.nozzle_bearings() {
            *axis = hull.pose(*slot).direction(*axis).normalized();
        }
    }

    /// Work remaining in the current component's contact pulses, in joules.
    pub fn pending_work(&self) -> f64 {
        self.ground.pending.iter().map(|p| p.joules).sum()
    }

    /// Render transforms indexed by the active physical slots. A straight
    /// unloaded frame uses the original mesh without an extra transform.
    pub fn part_poses(&self) -> &[PartPose] {
        self.ground.hulls[self.stages.len() - 1].poses()
    }

    pub(super) fn geometry(&self, props: Properties) -> (&Hull, Vec3) {
        if self.status == Status::Pad
            && let Some((ref hull, center)) = self.ground.pad
        {
            return (hull, center);
        }
        (&self.ground.hulls[self.stages.len() - 1], props.center)
    }

    pub(super) fn sweep(&self, props: Properties, torque: Option<Vec3>) -> Sweep<'_> {
        let (hull, center) = self.geometry(props);
        Sweep::new(
            hull,
            &self.terrain,
            center,
            &self.attitude,
            self.gear_groups.view(self.gear),
            props.inertia,
            torque,
        )
        .with_field(impulse::Field::new(
            &self.structure,
            self.stages.len() - 1,
            &self.stress,
        ))
    }

    /// Return the world tip offset and the farthest hull face on each
    /// vehicle axis from the mass center. The box includes radial hardware
    /// and the gear sweep, with only one pass over the mass properties.
    pub fn model_frame(&self) -> (Vec3, Vec3) {
        let (hull, center) = self.geometry(self.airframe.properties(&self.stages));
        let (d, half) = hull.enclosure(
            rotation::Basis {
                right: Vec3::X,
                nose: Vec3::Y,
            },
            center,
        );
        (
            self.attitude.basis.world(center * -1.),
            half + Vec3::new(d.x.abs(), d.y.abs(), d.z.abs()),
        )
    }

    /// World displacement from the propagated mass center to the model origin.
    pub fn model_tip_offset(&self) -> Vec3 {
        let (_, center) = self.geometry(self.airframe.properties(&self.stages));
        self.attitude.basis.world(center * -1.)
    }

    /// Mass center relative to the reference radius (atmosphere and orbits).
    pub fn center_altitude(&self) -> f64 {
        self.arc().local.r.len() - self.body.radius()
    }

    /// A tyre on the active craft is carrying a terrain load now. Unlike
    /// grounded(), this also covers a moving vehicle under power or braking.
    pub fn wheel_supported(&self) -> bool {
        if !self.ground.touching || self.ground.last_touch != self.time {
            return false;
        }
        let hull = &self.ground.hulls[self.stages.len() - 1];
        let mut treads = hull.loaded_treads(self.time).peekable();
        if treads.peek().is_none() {
            return false;
        }
        // Check the loaded tread itself at the displayed pose. A different
        // part touching the ground cannot keep an unloaded wheel supported.
        let arc = self.arc();
        let props = self.airframe.properties(&self.stages);
        let terrain =
            self.terrain
                .for_contact(arc.high_energy(props.mass, &self.attitude, props.inertia));
        let Some(patch) = arc.contact_patch(hull.radius(props.center), terrain) else {
            return false;
        };
        treads.any(|arm| {
            let (_, gap) = patch.tangent(arc.local.r + self.attitude.basis.world(arm));
            hull.carrying_load(self.time, gap.abs())
        })
    }

    /// Clearance to the lowest hull or foot. Only resolve the local
    /// slope near the ground, where the contact solver needs it too.
    pub fn altitude(&self) -> f64 {
        let props = self.airframe.properties(&self.stages);
        let (hull, center) = self.geometry(props);
        let arc = self.arc();
        let clearance = |patch| {
            hull.clearance(
                patch,
                arc.local.r,
                self.attitude.basis,
                center,
                self.gear_groups.view(self.gear),
            )
        };
        let terrain =
            self.terrain
                .for_contact(arc.high_energy(props.mass, &self.attitude, props.inertia));
        let surface = terrain.levels(self.body, arc.local.r.normalized(), self.time);
        let elevation = surface.height;
        let h = arc.local.r.len() - self.body.radius() - elevation;
        if h > contact_range(self.body, hull.radius(center), terrain) || surface.floor < elevation {
            (clearance(GroundPatch::level(self.body)) - elevation).max(0.)
        } else {
            clearance(GroundPatch::at(arc.into(), h, terrain)).max(0.)
        }
    }

    /// Site up and ground-plane offset in the displayed craft frame.
    pub fn launch_stands(&self) -> Option<(&crate::craft::LaunchStands, Vec3, f64)> {
        if self.status != Status::Pad || !self.launch_stands.enabled() {
            return None;
        }
        let up = self.attitude.basis.local(self.up());
        let (_, center) = self.geometry(self.airframe.properties(&self.stages));
        Some((
            &self.launch_stands,
            up,
            up.dot(center) - self.center_altitude(),
        ))
    }

    pub(super) fn seat_on_pad(&mut self) {
        if self.runway_hold {
            self.seat_on_runway();
            return;
        }
        let (s, c) = (Body::Earth.angular_speed() * self.time + self.ground.longitude).sin_cos();
        self.attitude.basis.nose = Vec3::new(s, c, 0.);
        self.attitude.basis.right = Vec3::new(c, -s, 0.);
        let props = self.airframe.properties(&self.stages);
        self.attitude.match_surface_spin(Body::Earth, props.inertia);
        let (hull, center) = self.geometry(props);
        let r = self.direction() * EARTH_RADIUS;
        let gap = hull.clearance(
            GroundPatch::level(Body::Earth),
            r,
            self.attitude.basis,
            center,
            self.gear_groups.view(self.gear),
        );
        let lift = if self.launch_stands.enabled() {
            crate::craft::LaunchStands::CLEARANCE
        } else {
            0.
        };
        self.pos = self.direction() * (EARTH_RADIUS - gap + lift);
        self.vel = Body::Earth.surface_velocity(self.pos);
    }

    /// The clamp already established rest in the rotating frame. Hand that
    /// state to the deck before gravity can start a new impact on each bell.
    pub(super) fn try_park_on_deck(&mut self) {
        if self.status != Status::Flying
            || !self.grounded()
            || !self.terrain.has_launch_deck()
            || self.autopilot
            || self.hold != Hold::Inertial
            || !self.controls_idle()
            // A previous jet mix can still be cached when the pilot
            // changes throttle before the first free interval.
            || self.reaction.delivered().is_some() && self.main_thrust() > 0.
            || self.gear.requested()
            || self.driving()
            || self.ground.transmitting
            || self.ground.crush.forming()
            || self.structure.vibrating()
        {
            return;
        }
        let props = self.airframe.properties(&self.stages);
        let (hull, center) = self.geometry(props);
        let basis = self.attitude.basis;
        let spin = self.attitude.omega(props.inertia) - basis.local(self.body.rotation().spin());
        if spin.len() > 1e-12
            || !hull.balanced_on_deck(self.pos, basis, center, self.gear_groups.view(self.gear))
            || !hull
                .buildings(
                    self.body,
                    self.pos,
                    self.time,
                    basis,
                    center,
                    self.gear_groups.view(self.gear),
                )
                .is_empty()
        {
            return;
        }
        self.park_on_hardware();
        self.load_g = self.body.mu() / (self.pos.dot(self.pos) * G0);
    }

    /// A staging event can remove the lowest hardware. Preserve the model
    /// origin and the surface velocity field instead of snapping to terrain.
    pub(super) fn retain_support(&mut self, props: Properties) {
        let primary = self.body.center(self.time);
        self.vel = primary.v + self.body.surface_velocity(self.pos - primary.r);
        self.attitude.match_surface_spin(self.body, props.inertia);
        if self.altitude() > 1e-5 {
            self.ground.release();
        }
    }

    pub(super) fn pending_by_id(&self) -> crate::scratch::Scratch<Impact> {
        let mut pending = crate::scratch::Scratch::new(self.ground.loss.len(), Impact::default());
        pending[0] = self.ground.pending[0];
        for (slot, _, id) in self.structure.attachments(self.stages.len() - 1) {
            pending[id] = self.ground.pending[slot];
        }
        pending
    }

    pub(super) fn break_attachments(&mut self) {
        self.topology += 1;
        let row = self.stages.len() - 1;
        let before = self.airframe.properties(&self.stages);
        let mut pending = self.pending_by_id();
        self.feedback.fractures(
            self.time,
            State {
                r: self.pos,
                v: self.vel,
            },
            before,
            &self.attitude,
            true,
            self.structure.reactions(row),
        );
        let mut cuts = self.structure.failed_release(row);
        let tear =
            self.structure
                .split_wall(row, &mut cuts, &self.layout.groups[row].instances, |slot| {
                    self.ground.hulls[row].current_fold(slot, &self.ground.crush)
                });
        self.last_break = if let Some(t) = &tear {
            self.ground.crush.divide(t.id, t.fore);
            self.ground.loss[t.id] = 1.;
            self.layout.routing.divide(t.id, t.share);
            self.stages[row].loads[t.slot] *= 0.5;
            self.ground.pending[t.slot].halve();
            pending[t.id] = self.ground.pending[t.slot];
            // The outgoing copy still uses the old reference. Move the
            // retained pulse alone to its new section's centre.
            let hull = &self.ground.hulls[row];
            hull.shift_pulse(
                t.slot,
                hull.current_fold(t.slot, &self.ground.crush),
                &mut pending[t.id],
            );
            Some(Fracture::Torn(
                self.layout.groups[row].instances[t.slot].part,
            ))
        } else if cuts.components().is_empty() {
            self.stress.part.map(Fracture::Seam)
        } else {
            self.stress.part.map(Fracture::Detached)
        };
        self.structure.cut_feeds(&mut self.layout, row);
        let retained = self.release_debris(&cuts, before);
        if let Some(t) = tear {
            self.thermal.retain_section(
                t.id,
                self.ground.crush.section(t.id),
                self.layout.groups[row].instances[t.slot].hardware(),
            );
        }
        self.parts_lost += self.compact_release(&cuts, before, retained, &pending, false);
    }

    /// Rebuild all reachable layouts after an unscheduled release. Preserve
    /// thermal history, impact wear, fuel inventory and unspent pulses.
    pub(super) fn compact_release(
        &mut self,
        cuts: &crate::craft::structure::Release,
        before: Properties,
        retained: Momentum,
        pending: &[Impact],
        seated: bool,
    ) -> usize {
        let row = self.stages.len() - 1;
        let lost = self.structure.detach_failed(&mut self.layout, row, cuts);
        self.thermal.rebuild(&self.layout, &self.structure, |id| {
            self.ground.crush.section(id)
        });
        if cuts.components().is_empty() {
            for (i, stage) in self.stages.iter_mut().enumerate() {
                self.structure.fit_torn_sections(
                    i,
                    row,
                    &self.layout.groups[i].instances,
                    self.ground.hulls[i].folds(),
                );
                self.layout.routing.update(i, stage);
                self.airframe.set_outputs(i, &stage.outputs);
            }
            self.stress = self.structure.retained(&self.stages);
            self.prune_stages();
            return lost;
        }
        let steering = self.steering_before_cut();
        self.airframe = crate::airframe::Airframe::new(&self.layout);
        let mut ground = Ground::new(&self.layout, &self.structure);
        if seated {
            ground.support = self.ground.support;
            ground.longitude = self.ground.longitude;
        } else {
            ground.support = Support::Free;
        }
        ground.loss = std::mem::take(&mut self.ground.loss);
        ground.crush = std::mem::take(&mut self.ground.crush);
        ground.crush.retain(&ground.hulls[row]);
        ground.last_touch = self.ground.last_touch;
        ground.transmitting = self.ground.transmitting;
        ground.pending[0] = pending[0];
        for (slot, _, id) in self.structure.attachments(row) {
            ground.pending[slot] = pending[id];
        }
        for (r, stage) in self.stages.iter_mut().enumerate() {
            stage.loads.fill(0.);
            self.layout.routing.update(r, stage);
            let hull = &mut ground.hulls[r];
            // Resampling geometry must not restore fired ammunition.
            for i in 0..self.layout.groups[r].instances.len() {
                self.airframe
                    .set_dry_mass(r, i, self.layout.routing.dry_mass_at(hull.id(i), r));
            }
            hull.apply_wear(&ground.loss, &ground.crush);
            self.structure.fit_torn_sections(
                r,
                row,
                &self.layout.groups[r].instances,
                hull.folds(),
            );
            if !self.structure.rig.is_empty()
                && hull.articulate(self.structure.poses(), &self.structure.rig)
            {
                hull.update_sites(&mut self.airframe, r);
            }
            self.airframe.apply_damage(r, stage, &hull.damage);
            self.airframe
                .lock_fins(r, |i| self.thermal.failed().contains(hull.id(i)));
        }
        self.ground = ground;
        if self.eva().is_some() && self.pilot_slot().is_some() {
            // A rebuilt airframe starts with the catalogue's occupied mass.
            self.pod_mass(false);
        }
        self.check_control();
        if self.status != Status::Crashed {
            self.status = Status::Flying;
        }
        self.autopilot = false;
        self.coast = None;
        self.after_cut(before, seated, retained, &steering);
        self.prune_stages();
        lost
    }

    fn apply_wear(&mut self) {
        self.record_failures(&Slots::new());
        self.manifold.clear();
        let active = self.stages.len() - 1;
        if self.ground.transmitting {
            self.ground.hulls[active].shift_pending(&self.ground.crush, &mut self.ground.pending);
        }
        for (row, stage) in self.stages.iter_mut().enumerate() {
            let hull = &mut self.ground.hulls[row];
            if hull.apply_wear(&self.ground.loss, &self.ground.crush) {
                self.layout.routing.apply_damage(row, &hull.damage);
                self.layout.routing.update(row, stage);
                self.airframe.apply_damage(row, stage, &hull.damage);
            }
            self.structure.fit_torn_sections(
                row,
                active,
                &self.layout.groups[row].instances,
                hull.folds(),
            );
        }
        if !self.ground.hulls[self.stages.len() - 1].folds().is_empty() {
            self.update_geometry();
        }
        self.refit_gear();
        self.check_control();
        self.prune_stages();
        self.refresh_valves();
        self.ground.settling = 0.;
    }

    pub(super) fn check_control(&mut self) {
        let hull = &self.ground.hulls[self.stages.len() - 1];
        if hull.destroyed(self.thermal.failed()) {
            self.lose_control();
        }
    }

    pub(super) fn displace(&mut self, shift: Vec3) {
        self.wake();
        if self.ground.on_pad() {
            self.ground.release();
        }
        self.pos = self.pos + shift;
        self.coast = None;
        self.ground.settling = 0.;
    }

    pub(super) fn strike(&mut self, hit: super::intercraft::Strike) {
        self.apply_strike(hit, None);
    }

    pub(super) fn apply_strike(&mut self, hit: intercraft::Strike, source: Option<usize>) {
        self.displace(Vec3::ZERO);
        let props = self.airframe.properties(&self.stages);
        let hull = &self.ground.hulls[self.stages.len() - 1];
        let kind = hull.member(hit.slot).0;
        let id = hull.id(hit.slot);
        if source.is_none() {
            self.vel = self.vel + hit.impulse * props.mass.recip();
            self.attitude.momentum = self.attitude.momentum + hit.arm.cross(hit.impulse);
        }
        if hit.impulse != Vec3::ZERO {
            hit.transmit(
                hull,
                self.attitude.basis,
                props.center,
                &mut self.ground.pending,
                source,
            );
            self.ground.transmitting = true;
        }
        if hit.work > 0. && self.ground.loss[id] < 1. {
            self.ground.loss[id] = (self.ground.loss[id] + hit.work / kind.spec().impact).min(1.);
            self.apply_wear();
        }
        if self.layout.routing.turbines && source.is_none() && hit.impulse != Vec3::ZERO {
            self.refresh_pressure();
        }
    }

    pub(super) fn receive_blows(
        &mut self,
        rows: &mut [contact::Blow],
        trial: &mut contact::FoldTrial,
    ) {
        let props = self.airframe.properties(&self.stages);
        let row = self.physical_row();
        let g = &mut self.ground;
        if let Some(ruptured) = g.hulls[row].receive(
            rows,
            trial,
            contact::HitTarget {
                attitude: &self.attitude,
                air: &self.airframe,
                props,
                loss: &mut g.loss,
                state: &mut g.crush,
                pulses: &mut g.pending,
            },
            self.stages[row].loads.iter().copied(),
        ) {
            self.layout.routing.crush(ruptured);
            self.apply_wear();
            // All contact arms still belonged to the closed shell during
            // impulse delivery. Once destroyed, its exterior must not
            // survive as a solid volume around the released payload.
            if let Some(slot) = rows.iter().map(|r| r.slot).find(|&slot| {
                self.impact_damage().get(slot) == Some(&100)
                    && self.display_group().instances[slot].fairing.is_some()
            }) {
                self.shed_shell(slot);
            }
        }
    }

    pub(super) fn controls_idle(&self) -> bool {
        self.thrust() == 0.
            && !self.air_starting()
            && self.attitude.axes == Vec3::ZERO
            && !self.reaction.busy()
            && self.rover == [0; 2]
    }

    fn check_rest(&mut self, arc: Arc, props: Properties, dt: f64, hit: Option<&contact::Contact>) {
        self.ground.touching = hit.is_some();
        let idle = self.stress.damage < 1.
            && !self.ground.crush.forming()
            && self.controls_idle()
            && (hit.is_some() || !self.gear.requested());
        if self
            .attitude
            .settled(arc, props, dt, &mut self.ground.settling, hit, idle)
        {
            self.park_on_hardware();
            self.load_g = self.body.mu() / (arc.local.r.dot(arc.local.r) * G0);
        }
    }

    pub(super) fn contact_step(
        &mut self,
        dt: f64,
        applied: Vec3,
        high_energy: bool,
        rim: Option<&contact::RimStart>,
    ) {
        let props = self.airframe.properties(&self.stages);
        let mut arc = self.arc();
        let rover = self.rover_drive(dt);
        let hull = &mut self.ground.hulls[self.stages.len() - 1];
        let terrain = self.terrain.for_contact(high_energy);
        let contact = if arc.body == Body::Moon
            && hull.clear_turn_contact(
                arc,
                terrain,
                props.center,
                &mut self.attitude,
                self.gear_groups.view(self.gear),
            ) {
            None
        } else if let Some(patch) = arc.contact_patch(hull.radius(props.center), terrain) {
            let hit = hull.solve_from(
                patch,
                &mut arc.local,
                &mut self.attitude,
                props,
                rim,
                contact::Surface {
                    terrain,
                    wheel_brake: self.throttle <= 0.,
                    rover: rover.as_ref(),
                    end_gap: None,
                    time: arc.time,
                    dt,
                    loss: &mut self.ground.loss,
                    crush: &mut self.ground.crush,
                    pulses: &mut self.ground.pending,
                    gear: &mut self.gear,
                    groups: &mut self.gear_groups,
                    applied,
                    field: impulse::Field::new(
                        &self.structure,
                        self.stages.len() - 1,
                        &self.stress,
                    ),
                },
            );
            hit.touching.then_some((patch, hit))
        } else {
            self.gear_groups.advance(&mut self.gear, dt);
            self.gear_groups.map(&mut self.gear, |g| g.with_speed(1.));
            None
        };
        let change = hull.advance_folds(
            &mut self.ground.crush,
            &mut self.ground.loss,
            dt,
            arc.time,
            props.center,
        );
        let folded = change.is_some();
        if let Some(ruptured) = change {
            self.layout.routing.crush(ruptured);
        }
        let Some((patch, hit)) = contact else {
            if folded {
                self.apply_wear();
                return;
            }
            self.check_rest(arc, props, dt, None);
            return;
        };
        if hit.wheel_work > 0.
            && let Some(drive) = rover
        {
            self.draw_drive(&drive.bus, hit.wheel_work / super::rover::WORK_PER_KJ, dt);
        }
        self.earthworks.extend(hit.terrain);
        if let Some(sample) = hit.feedback {
            self.feedback.contact(sample);
        }
        self.structure
            .attenuate(self.stages.len() - 1, &mut self.stress, hit.remaining);
        let detached = self.structure.absorb_mount_work(
            self.stages.len() - 1,
            &mut self.stress,
            &hit.overloads,
            &mut self.ground.pending,
        );
        if !detached.is_empty() {
            let row = self.stages.len() - 1;
            self.structure.split_mount_impulse(
                row,
                &self.stages[row].loads,
                &detached,
                |slot| self.ground.hulls[row].load_center(slot),
                &mut self.attitude.parts,
                &mut self.ground.pending,
            );
        }
        // The first real impact ends automatic descent. A manual pilot
        // retains throttle and can lift off during a soft brush.
        if !self.ground.touching {
            // Preserve the hardest hit through a bounce or collapsed leg.
            self.touchdown_speed = if self.time - self.ground.last_touch < 2. {
                self.touchdown_speed.max(hit.speed)
            } else {
                hit.speed
            };
            if self.autopilot {
                self.autopilot = false;
                self.throttle = 0.;
            }
        }
        self.ground.last_touch = self.time;
        self.ground.touching = true;
        self.ground.transmitting = true;
        for (tail, impulse) in self.ground.pending.iter_mut().zip(&self.attitude.parts) {
            tail.force = tail.force + impulse.force;
            tail.torque = tail.torque + impulse.torque;
        }
        let world = arc.world();
        self.pos = world.r;
        self.vel = world.v;
        self.coast = None;
        if hit.damaged || folded {
            self.apply_wear();
            let center = self.airframe.properties(&self.stages).center;
            let hull = &mut self.ground.hulls[self.stages.len() - 1];
            self.pos = self.pos
                + hull.support_fold(
                    patch,
                    &arc,
                    self.attitude.basis,
                    center,
                    self.gear_groups.view(self.gear),
                    hit.seated,
                );
            return;
        }
        self.check_rest(arc, props, dt, Some(&hit));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;

    #[test]
    fn released_wheels_still_transmit_the_stop_to_the_cabin() {
        let c = Craft::decode(include_str!("../examples/wren-trainer.craft")).unwrap();
        for (sink, forward, lost) in [(1., 35., 0), (35., 0., 2), (35., 35., 3)] {
            let mut f = Flight::runway(&c).unwrap();
            let up = f.up();
            let east = up.cross(f.right()).normalized();
            let center = f.airframe.properties(&f.stages).center;
            let gap = f.ground.hulls[0].clearance(
                GroundPatch::level(f.body),
                f.pos,
                f.attitude.basis,
                center,
                f.gear,
            );
            f.pos = f.pos + up * (0.002 - gap);
            f.vel = f.body.surface_velocity(f.pos) - up * sink + east * forward;
            let before = bincode::serialize(&f).unwrap();
            let mut retry = f.clone();
            // A discarded trial must never pre-charge the real assembly.
            retry.step_to(CONTROL_DT);
            assert_eq!(before, bincode::serialize(&f).unwrap());
            f.step_to(CONTROL_DT);
            assert!(bincode::serialize(&retry).unwrap() == bincode::serialize(&f).unwrap());
            let mut peak = 0_f64;
            for tick in 1..=if lost == 0 { 60 } else { 600 } {
                let end = f64::from(tick) * CONTROL_DT;
                while f.time < end {
                    let previous = f.time;
                    f.step_to(end);
                    assert!(!f.encounters.limited && f.time > previous);
                }
                peak = peak.max(f.crew_strain());
                if lost > 0 && tick == 60 {
                    assert!(f.blacked_out() && f.has_control());
                }
            }
            assert_eq!(f.parts_lost, lost);
            if lost == 0 {
                assert_eq!(peak, 0.);
                assert_eq!(f.stress.damage, 0.);
                assert!(f.impact_damage().iter().all(|&value| value == 0));
            } else {
                assert!(peak > 0.95 && !f.blacked_out());
                assert_eq!(f.crew_strain(), 0.);
                assert_eq!(f.status, Status::Landed);
                assert!(f.has_control());
                assert!(f.vertical_speed().abs() < 2.);
            }
        }
    }

    #[test]
    fn stage_loss_waits_for_the_last_booster_and_preserves_the_next_cut() {
        let craft = Craft::direct_boosters()
            .insert_stage(2)
            .unwrap()
            .assign_stage(7, 2)
            .unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        let intact = f.clone();
        let mass = f.mass();
        f.ground.loss[8] = 1.;
        f.apply_wear();
        assert_eq!(f.stages().len(), 3);
        assert_eq!(
            f.stages()[1].thrust,
            Part::Main.spec().thrust_at_pressure(f.pressure_atm())
                + Part::Booster.spec().thrust_at_pressure(f.pressure_atm())
        );
        f.ground.loss[9] = 1.;
        f.apply_wear();
        assert_eq!(f.stages().len(), 2);
        assert_eq!(f.group(1).actions, [7]);
        assert_eq!(f.stage_delta_v().len(), 2);
        assert_eq!(f.mass(), mass);
        assert_eq!(f.topology_revision(), intact.topology_revision());
        assert!(f.debris().is_empty());
        assert_eq!(intact.group(1).actions, [8]);
        assert!(f.stage());
        assert_eq!(f.debris().len(), 1);
        assert_eq!(
            f.stages()[0].thrust,
            Part::Engine.spec().thrust_at_pressure(f.pressure_atm())
        );
        assert!(!f.stage());
    }

    #[test]
    fn stage_loss_keeps_a_scheduled_cut_even_with_a_dead_engine() {
        let mut f = Flight::try_new(&Craft::direct_boosters()).unwrap();
        f.launch();
        f.ground.loss[3] = 1.;
        f.apply_wear();
        assert_eq!(f.stages().len(), 2);
        assert!(f.stage());
        assert_eq!(f.debris().len(), 1);
        assert_eq!(f.stages()[0].thrust, 0.);
    }

    #[test]
    fn sliding_boosters_keep_advancing_with_or_without_a_working_separator() {
        use crate::craft::{Placement, Source};
        let (craft, _) = Craft::direct_boosters()
            .placed(Source::New(Part::Radial), Placement::UnderRing(8), true)
            .unwrap();
        for failed in [false, true] {
            let mut f = Flight::try_new(&craft).unwrap();
            f.launch();
            for _ in 0..60 {
                f.step(1. / 60.);
            }
            assert!(f.stage());
            f.set_throttle(0.);
            if failed {
                let row = f.stages.len() - 1;
                let slot = f
                    .group(row)
                    .instances
                    .iter()
                    .position(|p| p.part == Part::Split)
                    .unwrap();
                let id = f.ground.hulls[row].id(slot);
                f.ground.loss[id] = 1.;
                f.apply_wear();
                assert_eq!(f.impact_damage()[slot], 100);
            }
            for _ in 0..65 {
                let before = f.time;
                f.step(1. / 60.);
                assert!(
                    f.time > before && !f.encounters.limited,
                    "failed={failed} at {before} s"
                );
            }
            assert!(f.collision_count > 0 && f.time > 2.);
        }
    }

    #[test]
    fn independent_landing_rings_lift_only_on_the_selected_feet() {
        let craft = Craft::decode("KSP7 0 AaCaBaBaCaDa").unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.ground.release();
        f.pos.y += 0.015;
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 0.2;
        f.step(4.);
        assert_eq!(f.status, Status::Landed);
        let deck = f.center_altitude();
        f.command_gear(Some(4));
        f.step(8.);
        assert_eq!(f.part_gear(1), Gear::Stowed);
        assert_eq!(f.part_gear(4), Gear::Deployed);
        assert!((f.center_altitude() - deck - 0.345).abs() < 0.02);
        assert!(f.altitude() < 0.01);
        f.command_gear(Some(4));
        f.step(8.);
        assert_eq!(f.part_gear(1), Gear::Stowed);
        assert_eq!(f.part_gear(4), Gear::Stowed);
        assert!((f.center_altitude() - deck).abs() < 0.02);
    }

    #[test]
    fn gear_lifts_the_lander_and_can_reverse_under_load() {
        let mut craft = Craft::empty();
        for part in [Part::Capsule, Part::Tank, Part::Gear, Part::Engine] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        // Start resting on the bell, on level ground and on a gentle
        // lunar slope. Only a moving foot can supply upward momentum.
        for (body, x) in [(Body::Earth, 0.), (Body::Moon, 1502.)] {
            let mut f = Flight::try_new(&craft).unwrap();
            f.launch();
            f.set_throttle(0.);
            let center = f.center_altitude();
            f.ground.release();
            f.body = body;
            let up = Vec3::new(x, body.radius(), 0.).normalized();
            f.attitude.basis.nose = up;
            f.attitude.basis.right = up.cross(Vec3::Z);
            let origin = body.center(0.);
            f.pos = origin.r
                + up * (body.radius() + crate::terrain::height(body, up, 0.) + center + 0.015);
            f.vel = origin.v + body.surface_velocity(f.pos - origin.r) - up * 0.2;
            f.step(3.);
            assert_eq!(f.status, Status::Landed);
            let h = f.center_altitude();
            f.toggle_gear();
            assert_eq!(f.time_warp_limit().0, 1.);
            f.step(1.);
            assert!(f.gear().moving() && (f.center_altitude() - h).abs() < 0.02);
            let mut peak = 0_f64;
            for _ in 0..180 {
                let old = f.center_altitude();
                f.step(1. / 60.);
                assert!(f.center_altitude() - old < 0.1);
                peak = peak.max(f.surface_velocity().dot(f.up()));
            }
            assert!(peak > 0.5, "{body:?}: {peak}");
            assert_eq!(f.gear(), Gear::Deployed);
            f.step(12.);
            assert_eq!(f.status, Status::Landed);
            assert!((f.center_altitude() - h - 0.345).abs() < 0.02);
            assert_eq!(f.impact_damage(), &[0; 4]);
            f.toggle_gear();
            f.step(0.25);
            assert!(f.gear().moving() && !f.gear().extending());
            let part = f.gear().fraction();
            f.toggle_gear();
            assert_eq!(f.gear().fraction(), part);
            f.step(1.);
            assert_eq!(f.gear(), Gear::Deployed);
            f.step(4.);
            f.toggle_gear();
            f.step(10.);
            assert_eq!((f.gear(), f.status), (Gear::Stowed, Status::Landed));
            assert!((f.center_altitude() - h).abs() < 0.02);
            assert_eq!(f.impact_damage(), &[0; 4]);
        }
    }

    fn with_tank_fill(design: &str, tank: usize, percent: u8) -> Craft {
        let mut craft = Craft::decode(design).unwrap();
        let mut config = craft.config(tank).unwrap();
        config.fuel = percent;
        config.oxidizer = percent;
        craft.set_config(tank, config).unwrap();
        craft
    }

    #[test]
    fn gear_holds_an_overload_until_thrust_assists_or_the_drive_reverses() {
        // Four full tanks and a half load put the weight just above the
        // drive's lifting limit and within reach of the Pico's assistance.
        let craft = with_tank_fill("KSP7 0 AaBaBaBaBaBaCaDa", 1, 50);
        let mut f = Flight::try_new(&craft).unwrap();
        f.toggle_gear();
        let mut free = Debris::unfired(&f, f.attitude.basis);
        free.pos = free.pos + Vec3::Y * 0.015;
        free.vel = free.body.surface_velocity(free.pos) - Vec3::Y * 0.2;
        free.step_to(6., &f.terrain);
        assert!(free.parked() && free.gear().stalled());

        f.toggle_gear();
        f.launch();
        f.set_throttle(0.);
        f.ground.release();
        f.pos.y += 0.015;
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 0.2;
        f.step(4.);
        let base = f.center_altitude();
        f.toggle_gear();
        f.step(5.);
        assert!(f.gear().stalled() && !f.gear_jammed());
        assert_eq!(f.status, Status::Landed);
        assert!((free.gear().fraction() - f.gear().fraction()).abs() < 0.001);
        f.step(60.);
        assert!((f.center_altitude() - base).abs() < 0.001);

        let mut back = f.clone();
        back.toggle_gear();
        back.step(4.);
        assert_eq!((back.gear(), back.status), (Gear::Stowed, Status::Landed));

        // The engine alone supplies less than half the weight.
        f.set_throttle(1.);
        f.step(4.);
        assert!(f.thrust() < 0.5 * f.mass() * G0);
        assert_eq!(f.gear(), Gear::Deployed);
        assert!((f.center_altitude() - base - 0.345).abs() < 0.005);
        assert!(f.impact_damage().iter().all(|&d| d == 0));
    }

    fn drop_lander(speed: f64, legs: bool) -> Flight {
        let mut craft = Craft::empty();
        for part in [Part::Capsule, Part::Tank, Part::Gear, Part::Engine] {
            if legs || part != Part::Gear {
                craft.insert(part, craft.stack_len()).unwrap();
            }
        }
        let mut f = Flight::try_new(&craft).unwrap();
        if legs {
            f.toggle_gear();
            f.step(3.);
        }
        f.launch();
        f.set_throttle(0.);
        f.pos = f.pos + Vec3::Y * 0.001;
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * speed;
        f.step(0.005);
        f
    }

    #[test]
    fn physics_warp_continues_through_touchdown_but_node_warp_stops() {
        use crate::pilot::{Command, MapAction, Run, WarpMode, WarpStop};
        let mut run = Run::new(drop_lander(1., false));
        assert_eq!(run.sim.status, Status::Flying);
        let mut node = run.clone();
        node.command(Command::Map(MapAction::Warp(60.)));
        run.command(Command::Select(WarpMode::Physics, 4));
        for _ in 0..12 {
            assert_eq!(run.warp_rate(), 16.);
            assert!(!run.tick());
            if node.tick() {
                break;
            }
        }
        assert_eq!(node.warp_stop(), Some(WarpStop::Landed));
        assert_eq!(run.sim.status, Status::Landed);
        assert_eq!(run.sim.time, node.sim.time);
        assert_eq!(run.warp_stop(), None);
        assert_eq!(run.warp_rate(), 16.);
        run.tick();
        assert_eq!(run.sim.time, node.sim.time + 16. / 60.);
    }

    #[test]
    fn physics_warp_follows_a_wreck_after_a_ground_strike() {
        use crate::pilot::{Command, Run, WarpMode};
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
        f.drop_test(TAU * 0.5, 100.);
        let mut run = Run::new(f);
        run.command(Command::Select(WarpMode::Physics, 4));
        assert_eq!(run.warp_rate(), 16.);
        assert!(!run.tick());
        assert_eq!(run.sim.status, Status::Crashed);
        assert_eq!(run.warp_rate(), 16.);
        assert_eq!(run.warp_stop(), None);
        assert!(run.running());
        let hit = run.sim.time;
        run.tick();
        assert!(run.sim.time > hit);
    }

    #[test]
    fn t07_rocking_ring_settles_on_both_edges() {
        let craft = Craft::decode("KSP7 0 Ca").unwrap();
        let h = f64::from(Part::Gear.spec().height) * 0.5;
        let radius = f64::from(Part::Gear.spec().width) * 0.5;
        // A rim can land almost flat or tip down from one side. Both
        // the ship and a detached copy must stop rocking on the ground.
        for (tilt, rate) in [(0.003_f64, 0.2_f64), (0.2, -0.2)] {
            let mut f = Flight::formation(&craft, Site::Orbit).unwrap();
            f.set_sas(false);
            let basis = rotation::Basis {
                right: Vec3::X,
                nose: Vec3::Y,
            }
            .turn(Vec3::Z * tilt);
            f.attitude.basis = basis;
            f.pos = Vec3::Y * (EARTH_RADIUS + h * tilt.cos() + radius * tilt.sin());
            f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * (rate.abs() * radius);
            let inertia = f.airframe.properties(&f.stages).inertia;
            let spin = f.body.rotation().spin() + Vec3::Z * rate;
            f.attitude.momentum = basis.world(inertia.body.apply(basis.local(spin)));
            let mut piece = debris::release_whole(&f);
            piece.pos = piece.pos + Vec3::X * 10.;
            piece.vel = piece.vel + f.body.surface_velocity(piece.pos - f.pos);
            f.debris.push(piece);
            for _ in 0..90 {
                f.step(CONTROL_DT);
            }
            assert!(f.grounded() && f.debris[0].parked(), "tilt {tilt}");
            assert!(f.surface_velocity().len() < 1e-8);
            let piece = &f.debris[0];
            assert!((piece.vel - piece.body.surface_velocity(piece.pos)).len() < 1e-8);
        }
    }

    #[test]
    fn t07_terrain_rolling_hull_and_debris_slow_to_rest() {
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let mut f = Flight::formation(&tank, Site::Orbit).unwrap();
        f.set_sas(false);
        let radius = f64::from(Part::Tank.spec().width) * 0.5;
        f.pos = Vec3::Y * (EARTH_RADIUS + radius);
        // Start in pure roll. The bottom rim is stationary relative to Earth.
        let speed = 2.;
        let velocity = Vec3::Z * speed;
        f.vel = f.body.surface_velocity(f.pos) + velocity;
        let basis = f.attitude.basis;
        let inertia = f.airframe.properties(&f.stages).inertia;
        let spin = f.body.rotation().spin() + f.direction() * (speed / radius);
        f.attitude.momentum = basis.world(inertia.body.apply(basis.local(spin)));
        let mut piece = debris::release_whole(&f);
        piece.pos = piece.pos + Vec3::X * 40.;
        piece.vel = f.body.surface_velocity(piece.pos) + velocity;
        f.debris.push(piece);
        for _ in 0..60 {
            f.step(CONTROL_DT);
        }
        let piece = &f.debris[0];
        let speeds = [
            f.surface_velocity().z,
            (piece.vel - piece.body.surface_velocity(piece.pos)).z,
        ];
        eprintln!("hull and debris after 1 s {speeds:?} m/s");
        for speed in speeds {
            assert!((0.8..1.2).contains(&speed), "{speed} m/s");
        }
        for _ in 60..210 {
            f.step(CONTROL_DT);
            assert!(f.surface_velocity().z > -1e-5);
        }
        eprintln!("roll distances {} m and {} m", f.pos.z, f.debris[0].pos.z);
        assert!(f.grounded() && f.debris[0].parked());
        assert!(f.pos.z < 2.5 && f.debris[0].pos.z < 2.5);
    }

    #[test]
    fn launch_stands_hold_and_release_above_pad_and_runway() {
        for runway in [false, true] {
            let mut craft = if runway {
                Craft::decode(include_str!("../examples/survey-plane.craft")).unwrap()
            } else {
                Craft::default()
            };
            craft.toggle_auto_stands();
            let mut f = if runway {
                Flight::runway(&craft).unwrap()
            } else {
                Flight::try_new(&craft).unwrap()
            };
            for time in [0., 32.] {
                f.step_to(time);
                assert_eq!(f.status, Status::Pad);
                assert!(f.grounded() && f.launch_stands().is_some());
                assert!((f.altitude() - 0.3048).abs() < 0.002, "{} m", f.altitude());
                assert!(f.surface_velocity().len() < 1e-6);
                let spin = f.attitude.basis.world(f.angular_velocity());
                assert!((spin - f.body.rotation().spin()).len() < 1e-12);
            }
            let before = f.pos;
            f.launch();
            assert_eq!(f.status, Status::Flying);
            assert!(!f.grounded() && f.launch_stands().is_none());
            assert!((f.pos - before).len() < 1e-5);
            f.step(CONTROL_DT);
            assert!(f.altitude() > 0.29);
        }
    }

    #[test]
    fn t07_terrain_rolling_wheels_coast_with_brakes_released() {
        let craft = Craft::decode(include_str!("../examples/survey-plane.craft")).unwrap();
        let mut f = Flight::runway(&craft).unwrap();
        f.vel = f.vel + f.direction() * 10.;
        f.set_throttle(0.001); // Keep the automatic brakes off with minimal thrust.
        for _ in 0..120 {
            f.step(CONTROL_DT);
        }
        let speed = f.horizontal_speed();
        eprintln!("unbraked aircraft after 2 s {speed} m/s");
        assert!((8.9..9.3).contains(&speed), "{speed} m/s");
        assert_eq!(f.terrain.revision(), 0);
        f.set_throttle(0.);
        for _ in 0..150 {
            f.step(CONTROL_DT);
        }
        assert_eq!(f.status, Status::Landed);
        assert!(f.impact_damage().iter().all(|&damage| damage == 0));
    }

    #[test]
    fn t07_sideways_hull_and_debris_ride_the_surface_without_contact_trials() {
        for lost in [false, true] {
            let tank = Craft::decode("KSP7 0 Ba").unwrap();
            let mut f = Flight::formation(&tank, Site::Orbit).unwrap();
            f.set_sas(false);
            f.pos = Vec3::Y * (EARTH_RADIUS + f64::from(Part::Tank.spec().width) * 0.5);
            f.vel = f.body.surface_velocity(f.pos);
            let mut piece = debris::release_whole(&f);
            piece.pos = piece.pos + Vec3::X * 40.;
            piece.vel = piece.body.surface_velocity(piece.pos);
            f.debris.push(piece);
            if lost {
                f.lose_control();
            }
            for _ in 0..180 {
                f.step(CONTROL_DT);
                if f.time < rest_interval(false) {
                    assert!(!f.grounded() && !f.debris[0].parked());
                }
            }
            assert!(
                f.grounded() && f.debris[0].parked(),
                "{:?} {:?}",
                f.status,
                f.debris[0].parked()
            );
            assert_eq!(
                f.status,
                if lost {
                    Status::Crashed
                } else {
                    Status::Landed
                }
            );
            let before = [f.pos, f.debris[0].pos];
            f.step(43_200.);
            assert_eq!(f.time, f.debris[0].time);
            assert_eq!(
                (
                    f.encounters.trials,
                    f.encounters.batches,
                    f.encounters.casts
                ),
                (0, 0, 0)
            );
            for (start, end) in before.into_iter().zip([f.pos, f.debris[0].pos]) {
                assert!((f.body.rotation().carry(start, 43_200.) - end).len() < 1e-6);
            }
        }
    }

    #[test]
    fn t07_retained_fragment_can_finish_falling_while_a_new_launch_waits() {
        use crate::pilot::Run;
        let mut f = drop_lander(0.2, false);
        let mut piece = debris::release_whole(&f);
        piece.pos = piece.pos + Vec3::Y * 0.05;
        piece.vel = piece.body.surface_velocity(piece.pos);
        f.debris.push(piece);
        f.add_ship(&Craft::default(), Site::Apron).unwrap();
        f.remove_ship(0).unwrap();
        let mut run = Run::new(f);
        assert!(run.running());
        assert!(!run.sim.debris[0].parked());
        for _ in 0..180 {
            run.tick();
        }
        assert_eq!(run.sim.status, Status::Pad);
        assert!(run.sim.debris[0].parked());
        assert_eq!(run.sim.time, run.sim.debris[0].time);
    }

    #[test]
    fn t07_saturn_v_rests_on_the_deck_until_throttle_up() {
        use crate::{
            pilot::Command,
            recording::{Session, Start},
        };
        let craft = Craft::decode(include_str!("../examples/saturn-v.craft")).unwrap();
        let mut session = Session::new(craft, Start::Pad).unwrap();
        session.command(Command::Stage);
        session.command(Command::Throttle(0.));
        let start = session.run().sim.pos;
        for _ in 0..20 * 60 {
            session.tick();
            let f = &session.run().sim;
            assert_eq!(f.status, Status::Landed);
            assert!(f.surface_velocity().len() < 1e-9);
            assert!((f.direction() - f.up()).len() < 1e-10);
            assert!((f.pos - Body::Earth.rotation().carry(start, f.time)).len() < 1e-7);
            assert!(
                !f.events()
                    .iter()
                    .any(|e| matches!(e.cue, Cue::Impact { .. } | Cue::Explosion { .. }))
            );
        }
        assert!((session.run().sim.time - 20.).abs() < 1e-9);
        session.command(Command::Throttle(1.));
        for _ in 0..30 {
            session.tick();
        }
        let f = &session.run().sim;
        assert!(f.under_thrust() && f.altitude() > 0.1);
        assert_eq!(f.parts_lost, 0);
    }

    #[test]
    fn t07_pad_release_keeps_unbalanced_and_steered_stacks_live() {
        let mut craft = Craft::decode("KSP7 0 AaFaHa").unwrap();
        let activate = |craft: &Craft| {
            let mut f = Flight::try_new(craft).unwrap();
            f.launch();
            f.set_throttle(0.);
            f
        };
        let mut steered = activate(&craft);
        steered.steer(1., 0., 0.);
        steered.step(1. / 60.);
        assert!(!steered.grounded());

        let mut hovering = activate(&craft);
        hovering.pos = hovering.pos + hovering.up() * 0.01;
        hovering.vel = hovering.body.surface_velocity(hovering.pos);
        hovering.step(1. / 60.);
        assert!(hovering.surface_velocity().dot(hovering.up()) < -0.1);

        // The displaced bell has a flat rim, but all of it is on one
        // side of the gravity line. It cannot carry the stack upright.
        let mut mount = craft.pose(2).unwrap();
        mount.offset[0] = 150;
        craft.set_pose(2, mount).unwrap();
        let mut leaning = activate(&craft);
        leaning.step(0.1);
        assert!(!leaning.grounded() && leaning.tilt() > 0.01);
    }

    #[test]
    fn t07_cutoff_on_the_launch_stand_keeps_the_same_controls() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaFaHa").unwrap()).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.step(2.);
        assert_eq!(f.status, Status::Landed);
        for command in [Hold::Stability, Hold::Prograde] {
            let mut held = f.clone();
            held.set_hold(command);
            assert_eq!(held.status, Status::Flying);
            assert_eq!(held.hold(), command);
        }
        let mut pilot = f.clone();
        pilot.set_autopilot(true);
        assert!(pilot.autopilot && !pilot.grounded());
        let sas = f.sas();
        f.set_sas(!sas);
        assert_eq!(f.sas(), !sas);
        assert!(!f.grounded());
        f.step(2.);
        assert!(f.grounded());
        f.set_throttle(1.);
        f.step(0.5);
        assert!(f.under_thrust() && f.altitude() > 0.1);
    }

    #[test]
    fn t07_neutral_sticks_leave_sleepers_alone_and_steering_applies_on_first_tick() {
        use crate::pilot::{Command, Run, Sticks, WarpMode};
        let mut f = drop_lander(1., false);
        f.step(3.);
        assert_eq!(f.status, Status::Landed);
        let mut run = Run::new(f);
        run.command(Command::Sticks(Sticks::default()));
        run.command(Command::Select(WarpMode::Time, 3));
        run.tick();
        assert_eq!(run.sim.status, Status::Landed);
        assert_eq!(run.warp_rate(), 50.);
        run.command(Command::Sticks(Sticks {
            roll: 1,
            ..Default::default()
        }));
        run.tick();
        assert_eq!(run.sim.status, Status::Flying);
        assert_eq!(run.sim.attitude.axes, Vec3::Y);
        assert_eq!(run.warp_rate(), 1.);
        for _ in 0..60 {
            run.tick();
            assert!(!run.sim.grounded());
        }
    }

    #[test]
    fn losing_the_pod_does_not_freeze_or_restore_control_of_the_last_body() {
        let mut craft = Craft::empty();
        for part in [Part::Capsule, Part::Tank, Part::Engine] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.4);
        f.set_sas(true);
        f.pos = Vec3::Y * (EARTH_RADIUS + 120_000.);
        f.vel = Vec3::X * 2000.;
        let mass = f.mass();
        let hit = |impulse| intercraft::Strike {
            slot: 0,
            arm: Vec3::ZERO,
            impulse: Vec3::Y * impulse,
            joules: Part::Capsule.spec().impact + 0.5 * impulse * impulse / mass,
            work: Part::Capsule.spec().impact,
        };
        f.strike(hit(-500.));
        assert_eq!(f.status, Status::Crashed);
        assert_eq!(f.impact_damage(), [100, 0, 0]);
        f.set_throttle(0.);
        f.set_sas(true);
        f.step(0.5);
        assert_eq!(f.time, 0.5);
        assert!(f.debris().is_empty() && !f.sas());
        assert!(f.under_thrust() && f.mass() < mass && f.pos.x > 990.);
        f.strike(hit(1_000_000.));
        f.step(0.025);
        assert!(f.parts_lost > 0 && f.status == Status::Crashed);
        assert_eq!(f.impact_damage().len() + f.parts_lost, 3);
        assert!(f.debris().iter().all(|piece| piece.time == f.time));
    }

    #[test]
    fn landing_on_a_bell_can_spare_dent_or_crush_it() {
        // A lightly fueled probe can lift off on the vacuum motor at sea level.
        let craft = with_tank_fill("KSP7 0 PaBaDa", 1, 10);
        for speed in [1., 7., 17.] {
            let mut f = Flight::try_new(&craft).unwrap();
            f.drop_test(0., speed);
            f.step(0.005);
            assert_eq!(f.status, Status::Flying);
            assert!(
                f.stress.vibration_energy + f.stress.contact_transfer > 0.
                    && f.stress.damping_loss > 0.
            );
            let early = f.impact_damage()[2];
            if speed > 1. {
                assert!((1..40).contains(&early));
                assert!(f.vertical_speed() < -2. && f.altitude() < 0.08);
                f.step(0.2);
            }
            let damage = f.impact_damage()[2];
            assert_eq!(f.impact_damage(), [0, 0, damage]);
            if speed > 1. {
                assert!(damage > early);
            }
            if speed == 1. {
                assert_eq!(damage, 0);
                assert!(f.part_crush().is_empty());
                // The bell remains in contact and transfers its inward
                // vibration into the support during this step.
                assert!(f.stress.contact_transfer > 0.);
                assert!(f.stress.vibration_energy < 1e-9);
            } else if speed == 7. {
                // Kinetic work above the cushion plus gravity over the
                // stroke (using the full travel as an upper bound).
                let bell = Part::Engine.spec();
                let depth = f64::from(f.part_crush()[2].axial);
                let kinetic = 0.5 * f.mass() * (speed.powi(2) - contact::HULL_CUSHION.powi(2));
                let work = f64::from(damage) * 0.01 * bell.impact;
                assert!(
                    (kinetic..=kinetic + f.mass() * G0 * depth + 0.01 * bell.impact)
                        .contains(&work)
                );
                assert!((depth - f64::from(bell.crush_depth) * work / bell.impact).abs() < 0.01);
                assert_eq!(f.part_crush()[1].axial, 0.);
            } else {
                assert_eq!(damage, 100);
                assert_eq!(f.part_crush()[2].axial, Part::Engine.crush_depth());
                assert!(f.part_crush()[1].axial > 0. && f.altitude().abs() < 0.01);
            }
            let output = f.stages[0].available_thrust();
            assert!(
                (output
                    - Part::Engine.spec().thrust_at_pressure(f.pressure_atm())
                        * f64::from(100 - damage)
                        / 100.)
                    .abs()
                    < 1e-6
            );
            f.step(3.);
            assert_eq!(f.status, Status::Landed, "{speed} m/s, {:?}", f.stress);
            assert_eq!(f.pending_work(), 0.);
            assert!(f.altitude() < 0.001 && (f.touchdown_speed - speed).abs() < 0.02);
            assert_eq!(f.impact_damage()[2], damage);
            f.set_throttle(1.);
            let mass = f.mass();
            f.step(0.5);
            if damage == 100 {
                assert_eq!(f.status, Status::Landed);
                assert_eq!(f.mass(), mass);
            } else {
                assert!(f.status == Status::Flying && f.altitude() > 0.1);
                assert!(f.mass() < mass);
                // The dented motor lifts this load with little thrust to spare.
                let lift = output / mass - f.body.mu() / f.body.radius().powi(2);
                assert!((f.vertical_speed() - 0.5 * lift).abs() < 0.1);
            }
        }
    }

    #[test]
    fn failed_legs_drop_the_craft_onto_the_engine() {
        let mut f = drop_lander(14., true);
        assert_eq!(f.gear(), Gear::Missing);
        assert_eq!(f.impact_damage(), [0, 0, 100, 0]);
        assert!(f.altitude() > 0.30);
        f.step(3.);
        assert_eq!(f.status, Status::Landed, "{:?}", f.stress);
        assert!(f.altitude() < 0.001 && f.impact_damage()[3] > 0);
        assert!(f.touchdown_speed > 13.9);
    }

    fn inline_lander() -> Craft {
        // Short liquid-engine hop, without the demo's solid boosters.
        let mut craft = Craft::empty();
        for part in [
            Part::Capsule,
            Part::Tank,
            Part::Gear,
            Part::Engine,
            Part::Split,
            Part::Adapter,
            Part::Core,
            Part::TestFinnedEngine,
        ] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        craft
    }

    fn stacked_lander() -> Flight {
        let mut f = Flight::try_new(&inline_lander()).unwrap();
        f.launch();
        f
    }

    #[test]
    fn broadside_landing_folds_the_mounts_before_the_stack_tears() {
        // A 45-degree roll puts one fin straight down. At zero
        // roll, tilt the engine toward the pad so the wider core
        // does not stop the two tips before their full stroke.
        for (angle, tilt, speed) in [
            (45_f64, 84_f64, 10.),
            (45., 89., 15.),
            (0., 60., 13.5),
            (0., 90., 25.),
        ] {
            let mut f = stacked_lander();
            f.set_throttle(0.);
            f.set_sas(false);
            f.attitude.basis = f
                .attitude
                .basis
                .turn(Vec3::Y * angle.to_radians())
                .turn(Vec3::X * tilt.to_radians());
            f.attitude.momentum = Vec3::ZERO;
            f.pos = f.pos + Vec3::Y * (0.001 - f.altitude());
            f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * speed;
            let roll = |f: &Flight| {
                f.airframe
                    .loads(
                        f.airframe.properties(&f.stages),
                        Gear::Stowed,
                        crate::airframe::Flow {
                            inverse_sound: 1. / 340.,
                            density: 1.,
                            velocity: Vec3::Y * 100.,
                            omega: Vec3::ZERO,
                            fins: Vec3::Y.into(),
                        },
                        None,
                    )
                    .torque
                    .y
            };
            let full = roll(&f);
            let thrust = f.stages()[1].available_thrust();
            f.step(CONTROL_DT);
            if speed == 10. {
                assert!(matches!(f.part_crush()[7].fins, [0, 0, 0, 1..=254]));
            }
            // A later strike can partly straighten a folded mount.
            // Track the largest plastic set separately from what remains.
            let mut peak_set = f.stress.permanent;
            // Check the two-tip hit after the engine buckles but before
            // the nose swings back down and breaks the stack apart.
            let ticks = if tilt == 60. { 25 } else { 90 };
            for _ in 1..ticks {
                f.step(CONTROL_DT);
                peak_set = peak_set.max(f.stress.permanent);
            }
            if speed == 25. {
                assert!(f.parts_lost > 0 && !f.debris().is_empty());
                assert!(
                    f.debris()
                        .iter()
                        .flat_map(|d| d.part_crush())
                        .any(|s| s.fins[3] > 0)
                );
                continue;
            }
            assert!(
                f.debris().is_empty() && f.parts_lost == 0 && f.has_control(),
                "speed {speed} tilt {tilt}"
            );
            if speed == 10. {
                assert_eq!(f.part_crush()[7].fins, [0, 0, 0, 255]);
                assert!((0.70..0.77).contains(&(roll(&f) / full)));
                assert!((0.01..thrust).contains(&f.stages()[1].available_thrust()));
                assert_eq!(f.status, Status::Landed);
                continue;
            }
            assert!(
                peak_set > 0.015 && f.stress.permanent > 0. && f.stress.plastic_energy > 0.,
                "{speed} m/s at {angle}° roll, peak set {peak_set} m, final set {} m, plastic work {} J",
                f.stress.permanent,
                f.stress.plastic_energy
            );
            assert_eq!(f.stages()[1].available_thrust(), 0.);
            if angle == 0. {
                assert_eq!(f.part_crush()[7].fins, [255, 0, 0, 255]);
                assert_eq!(f.fin_condition().unwrap().folded, f.part_crush()[7].fins);
                assert!(f.part_crush()[6].radial() > 0.16);
                assert!((0.42..0.5).contains(&(roll(&f) / full)));
                for _ in ticks..90 {
                    f.step(CONTROL_DT);
                }
                assert!(f.parts_lost > 0 && !f.debris().is_empty());
            } else {
                let angles = f.airframe.fin_angles(f.stages.len() - 1, Vec3::Y.into());
                assert!(angles[..3].iter().all(|a| *a != 0.) && angles[3] == 0.);
            }
        }
    }

    #[test]
    fn returning_pod_folds_its_shoulder_and_keeps_the_stack() {
        // After a glancing hit on the lower booster, the pod swings
        // down onto the pad. The impulse used to tear off the adapter.
        let mut craft = inline_lander();
        craft
            .attach(Part::Booster, 6, 90, Part::Core.spec().wall_offset_cm, 4)
            .unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.set_sas(false);
        f.attitude.basis = f.attitude.basis.turn(Vec3::X * 84_f64.to_radians());
        f.attitude.momentum = Vec3::ZERO;
        f.pos = f.pos + Vec3::Y * (0.001 - f.altitude());
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 7.25;
        f.step(1. / 600.);
        for _ in 0..120 {
            f.step(1. / 60.);
        }
        let dent = f.part_crush()[0];
        assert!(dent.radial() > 0.02 && dent.axial == 0.);
        assert!((1..100).contains(&f.impact_damage()[0]));
        assert_eq!(f.parts_lost, 1);
        assert_eq!(f.stages.len(), 2);
        // Releasing the wider core changes the ladder's stand-off,
        // but the hatch on the pod must stay in the same place.
        let sill = |f: &Flight| {
            let hatch = f.hatch().unwrap();
            hatch.sill - hatch.out * hatch.stand_off
        };
        let before = sill(&f);
        assert!(f.stage());
        assert!((sill(&f) - before).len() < 0.001);
        assert_eq!(f.part_crush()[0], dent);
    }

    #[test]
    fn bare_booster_casing_dents_and_keeps_running_after_staging() {
        let mut craft = inline_lander();
        craft
            .attach(Part::Booster, 6, 90, Part::Core.spec().wall_offset_cm, 4)
            .unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.set_sas(false);
        f.attitude.basis = f.attitude.basis.turn(Vec3::X * (TAU * 0.25));
        f.attitude.momentum = Vec3::ZERO;
        f.pos = f.pos + Vec3::Y * (0.001 - f.altitude());
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 5.;

        // The casing itself takes the first hit.
        f.step(CONTROL_DT);
        let (slot, &first) = f
            .part_crush()
            .iter()
            .enumerate()
            .skip(craft.stack_len())
            .find(|(_, fold)| fold.radial() > 0.)
            .unwrap();
        assert_eq!(first.fins, [0; 4]);
        for _ in 1..29 {
            f.step(CONTROL_DT);
        }
        let dent = f.part_crush()[slot];
        assert!(dent.radial() > first.radial());
        assert_eq!(dent.fins, [0; 4]);
        assert_eq!(dent.axial, 0.);
        assert!((0.03..0.12).contains(&dent.radial()));
        assert!((1..100).contains(&f.impact_damage()[slot]));
        assert!(f.debris().is_empty() && !f.rupturing());
        assert!(f.stage());
        let [d] = f.debris() else {
            panic!("expected the four boosters to remain on the released stage")
        };
        let i = d.part_crush().iter().position(|&p| p == dent).unwrap();
        assert!(d.engine_output(i) > 0.);
    }

    #[test]
    fn broadside_dent_stays_with_the_tank_through_a_cut() {
        let mut f = stacked_lander();
        f.set_throttle(0.);
        f.set_sas(false);
        f.attitude.basis = f.attitude.basis.turn(Vec3::X * 80_f64.to_radians());
        f.attitude.momentum = Vec3::ZERO;
        f.pos = f.pos + Vec3::Y * 10.;
        f.pos = f.pos + Vec3::Y * (0.001 - f.altitude());
        // The two fins take the first blow. Strike hard enough to reach
        // the tank while the separator and both engines stay attached.
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 10.5;
        let before = f.clone();
        f.step(0.42);
        assert!(f.debris().is_empty() && !f.rupturing());
        assert!(before.part_crush().is_empty());
        let dent = f.part_crush()[6];
        let r = dent.radial();
        assert_eq!(dent.axial, 0.);
        assert!(
            (0.17..0.20).contains(&r) && dent.inset[1] < -0.17,
            "{dent:?}"
        );
        assert!(f.stage());
        let [stage] = f.debris() else {
            panic!("expected a single connected stage")
        };
        let core = stage
            .instances()
            .iter()
            .position(|p| p.part == Part::Core)
            .unwrap();
        assert_eq!(stage.part_crush()[core], dent);
        assert!(f.part_crush().iter().all(|p| p.radial() == 0.));
    }

    #[test]
    fn clustered_bells_share_the_landing_stroke() {
        for speed in [8., 16.] {
            let mut f = Flight::try_new(&Craft::direct_boosters()).unwrap();
            f.launch();
            f.set_throttle(0.);
            f.set_sas(false);
            f.pos = f.pos + Vec3::Y * 0.001;
            f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * speed;
            f.step(CONTROL_DT);
            let first = &f.part_crush()[7..];
            assert_eq!(first.len(), 3);
            assert!(first.iter().all(|d| d.axial > 0. && d.axial < 0.3));
            assert!(f.vertical_speed() < -0.7 * speed && !f.rupturing());
            f.step(0.45);
            if speed == 8. {
                assert!(f.debris().is_empty() && !f.rupturing());
                let ends = &f.part_crush()[7..];
                assert!(
                    ends.iter().all(|d| (0.20..0.30).contains(&d.axial)),
                    "{ends:?}"
                );
                assert!((ends[1].axial - ends[2].axial).abs() < 0.01);
                assert!(f.vertical_speed().abs() < 0.2);
            } else {
                // Once the nozzles bottom out, the mounts can still fail.
                assert!(f.parts_lost > 0 && !f.debris().is_empty());
            }
        }
    }

    #[test]
    fn pad_bounce_folds_before_breaking_and_leaves_staging_live() {
        // The probe needs a battery to wait out the long pause and
        // a light upper stage to relaunch on the Pico at sea level.
        let craft = with_tank_fill("KSP7 0 PaLaBaDaEaIaFa~FF02a", 2, 10);
        for speed in [8.6, 20.] {
            let mut f = Flight::try_new(&craft).unwrap();
            f.launch();
            if speed == 8.6 {
                f.step(0.8);
            } else {
                f.pos = f.pos + Vec3::Y * 0.001;
                f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * speed;
            }
            f.set_throttle(0.);
            let mass = f.mass();
            let fuel = f.propellants(6);
            // A renderer can still hold an intact frame while the writer
            // shortens the rocket or compacts the surviving physical slots.
            let mut visible = f.clone();
            if speed == 20. {
                f.step(CONTROL_DT * 2.);
                let stroke: f32 = f.part_crush().iter().map(|v| v.axial).sum();
                assert!((0.3..1.3).contains(&stroke) && f.vertical_speed() < -10.);
                assert!(f.altitude().abs() < 0.16);
                f.step(0.2);
                assert!(f.vertical_speed().abs() < 1. && f.altitude().abs() < 0.05);
            }
            f.step(5.);
            assert_eq!(visible.group(1).instances.len(), 8);
            assert_eq!(visible.impact_damage(), [0; 8]);
            assert!(visible.part_crush().is_empty() && visible.debris().is_empty());
            visible.clone_from(&f);
            assert_eq!(visible.group(1).instances, f.group(1).instances);
            assert_eq!(visible.impact_damage(), f.impact_damage());
            assert_eq!(visible.part_crush(), f.part_crush());
            assert_eq!(f.status, Status::Landed);
            assert!((f.touchdown_speed - speed).abs() < 0.1);
            let depth = f.part_crush();
            assert_eq!((f.last_break, f.parts_lost), (None, 0));
            assert_eq!(f.propellants(6), fuel);
            assert!(f.debris().is_empty() && f.has_fins());
            assert_eq!(f.group(1).instances.len(), 8);
            assert!((mass - f.mass()).abs() < 1e-6 && f.altitude().abs() < 0.002);
            if speed == 8.6 {
                assert!(
                    depth[7].axial > 0.30 && depth[7].axial <= Part::TestFinnedEngine.crush_depth()
                );
                assert_eq!(depth[6].axial, 0.);
            } else {
                assert_eq!(depth[7].axial, Part::TestFinnedEngine.crush_depth());
                assert!(depth[6].axial > 0.72 && depth[6].axial < Part::Core.crush_depth());
                assert_eq!(f.stages()[1].available_thrust(), 0.);
            }
            f.step(1.);
            visible.step(1.);
            assert_eq!(visible.pos, f.pos);
            assert_eq!(visible.part_crush(), f.part_crush());
            let position = f.pos;
            f.step(1024.);
            let expected = position.rotated(Vec3::Z, -Body::Earth.angular_speed() * 1024.);
            assert!((f.pos - expected).len() < 1e-6);
            assert_eq!(visible.pos, position);
            let folds = f.part_crush()[4..].to_vec();
            assert!(f.stage());
            assert_eq!(f.debris().len(), 1);
            let dropped = f.debris().last().unwrap();
            assert_eq!(dropped.instances().len(), folds.len());
            assert_eq!(dropped.part_crush(), folds);
            assert_eq!(f.impact_damage(), [0; 4]);
            f.set_throttle(1.);
            f.step(0.5);
            assert!(f.status == Status::Flying && f.vertical_speed() > 0.);
            assert!(f.debris().iter().all(|d| d.time == f.time && d.parked()));
        }
    }

    #[test]
    fn t03_capsule_crushes_from_either_end_and_shares_an_oblique_hit() {
        let craft = Craft::decode("KSP7 0 Aa").unwrap();
        let drop = |angle: f64, speed| {
            let mut f = Flight::try_new(&craft).unwrap();
            f.drop_test(angle.to_radians(), speed);
            f.step_to(1. / 60.);
            if f.time < 1. / 60. {
                f.step_to(1. / 60.);
            }
            let first = f.part_crush().first().copied().unwrap_or_default();
            f.step_to(1.);
            if f.time < 1. {
                f.step_to(1.);
            }
            assert!(f.debris().is_empty() && f.time == 1.);
            (first, f)
        };
        let (_, soft) = drop(0., 4.);
        assert!(soft.part_crush().is_empty() && soft.has_control());
        for angle in [0., 180.] {
            let (first, f) = drop(angle, 65.);
            let fold = f.part_crush()[0];
            assert!(first.axial > 0. && first.axial < fold.axial);
            assert!(fold.axial > Part::Capsule.crush_depth() && fold.radial() == 0.);
            let nose = fold.nose_depth(Part::Capsule.crush_depth());
            assert_eq!(nose, if angle == 0. { 0. } else { fold.axial });
            assert_eq!(first.pod_floor > 0, angle == 0.);
            let cap = f.ground.hulls[0].solids()[0].piece;
            let rim = cap.support((Vec3::Y + Vec3::X * 0.001).normalized());
            let radius = PartCrush::POD_TIP + nose * PartCrush::CAP_SLOPE;
            assert!((rim.x - f64::from(radius)).abs() < 1e-6, "{rim:?} {radius}");
            assert!(f.altitude().abs() < 0.01 && f.vertical_speed().abs() < 0.01);
        }
        // Reverse a partly folded cabin and hit the other end. The
        // original creases cannot open or draw down a new work budget.
        for angle in [0., 180.] {
            let (_, mut f) = drop(angle, 25.);
            let first = f.part_crush()[0];
            f.status = Status::Flying;
            f.ground.release();
            f.attitude.basis = f.attitude.basis.turn(Vec3::Z * std::f64::consts::PI);
            f.attitude.momentum = Vec3::ZERO;
            let props = f.airframe.properties(&f.stages);
            let gap = f.sweep(props, Some(Vec3::ZERO)).gap(f.arc(), 0.);
            f.pos = f.pos + Vec3::Y * (0.001 - gap);
            f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 25.;
            f.step_to(2.);
            let last = f.part_crush()[0];
            let stroke = Part::Capsule.crush_depth();
            assert!(last.axial > first.axial && last.axial <= 1.5 * stroke);
            assert!(last.pod_floor > 0 && last.nose_depth(stroke) > 0.);
            if angle == 0. {
                assert_eq!(last.pod_floor, first.pod_floor);
            } else {
                assert_eq!(last.nose_depth(stroke), first.axial);
            }
        }
        for angle in [45., 135.] {
            let (first, _) = drop(angle, 40.);
            assert!(first.axial > 0. && first.radial() > 0.);
        }
    }

    #[test]
    fn t03_crushing_both_tanks_spends_their_contents_once() {
        for (nose, speed) in [(true, 32.), (false, 45.), (true, 200.)] {
            let mut f = Flight::try_new(&inline_lander()).unwrap();
            f.drop_test(if nose { std::f64::consts::PI } else { 0. }, speed);
            let before = f.clone();
            let dry = f.mass() - Part::Tank.spec().fuel - Part::Core.spec().fuel;
            // Use the surviving shell and its actual world arm. Both the
            // length and the mass center can change as the tanks empty.
            let far_end = |f: &Flight| {
                let slot = if nose { 7 } else { 0 };
                let (_, point) = f.ground.hulls[f.stages.len() - 1].release_site(slot);
                let arm = f.model_tip_offset() + f.attitude.basis.world(point);
                (f.center_altitude() + arm.y, arm)
            };
            let support = |f: &Flight| {
                let props = f.airframe.properties(&f.stages);
                f.sweep(props, Some(Vec3::ZERO)).gap(f.arc(), 0.)
            };
            let (mut last, mut arm) = far_end(&f);
            let mut gap = support(&f);
            let mut rise = 0_f64;
            let mut blasts = 0;
            let mut released = 0.;
            for tick in 1..=60 {
                let to = f64::from(tick) / 60.;
                let dt = to - f.time;
                let v = f.vertical_speed();
                for _ in 0..2 {
                    f.step_to(to);
                    let energy = f.encounters.release;
                    assert!(energy.sink() >= -1e-6 && !f.encounters.limited);
                    released += energy.released;
                    assert!(released <= (before.mass() - f.mass()) * blast::BURST_J_PER_KG + 1e-5);
                    if f.time == to {
                        break;
                    }
                }
                assert_eq!(f.time, to);
                rise = rise.max(f.vertical_speed());
                let (now, new_arm) = far_end(&f);
                let motion = now - last;
                let next = support(&f);
                assert!(next >= -0.00005, "{speed} m/s tick {tick} buried {next}");
                if speed == 200. {
                    assert_eq!(f.terrain.revision(), 1);
                    let arc = f.arc();
                    let levels = f.terrain.levels(f.body, arc.local.r.normalized(), f.time);
                    assert_eq!(levels.height, levels.floor);
                    assert!(levels.floor < 0. && f.immersion().is_none());
                    // On the first step measure the same folded hull against
                    // the old pavement too. The change of datum is not flight.
                    let change = if tick == 1 {
                        let (hull, center) = f.geometry(f.airframe.properties(&f.stages));
                        let old = hull.clearance(
                            GroundPatch::level(f.body),
                            arc.local.r,
                            f.attitude.basis,
                            center,
                            f.gear_groups.view(f.gear),
                        );
                        let depth = -levels.floor;
                        let opening = next - old;
                        assert!(old < 0. && next > 0. && (opening - depth).abs() < 0.05 * depth);
                        old - gap
                    } else {
                        next - gap
                    };
                    // Keep the original fold limit in the moving support
                    // frame. Only actual closure can extend the descent.
                    // Independently cap translation by endpoint speeds and
                    // one tick of gravity, plus rotation and refolding.
                    let travel = dt * (v.abs().max(f.vertical_speed().abs()) + 10. * dt);
                    assert!((motion - change).abs() < 0.70);
                    assert!(motion.abs() < 0.70 + (-change).clamp(0., travel));
                    assert!(motion.abs() <= travel + (new_arm - arm).len());
                    assert!(motion < dt * (0.5 + 10. * dt));
                    match tick {
                        1..=9 => assert!(next > 0. && next <= -levels.floor && change < 0.),
                        10 | 16 => assert!(f.ground.touching && next.abs() < contact::SKIN),
                        11..=15 => assert!(next < 0.02), // brief rebound after folding
                        60 => assert!(next.abs() < contact::SKIN),
                        _ => assert!(next.abs() < 0.001),
                    }
                } else {
                    assert_eq!(f.terrain.revision(), 0);
                    assert!(motion.abs() < 0.55 && f.altitude() < 0.01 && next.abs() < 0.01);
                }
                arm = new_arm;
                gap = next;
                if tick <= 3 {
                    assert!(last - now > 0.15);
                    assert!(f.vertical_speed() < -5. && f.vertical_speed() > -30.);
                    // The 0.65 m pod can bottom out during the second tick.
                    if tick == 1 {
                        assert!(f.part_crush()[1].axial == 0. && f.mass() == before.mass());
                    }
                }
                last = now;
                let count = f
                    .events()
                    .iter()
                    .filter(|e| matches!(e.cue, Cue::Explosion { .. }))
                    .count();
                assert!(count <= blasts + 1);
                blasts = count;
            }
            // The capsule can be lost while the wreck still simulates.
            assert_eq!(f.status, Status::Crashed);
            assert_eq!(f.time, 1.);
            assert!(before.part_crush().is_empty());
            assert_eq!(f.parts_lost, 0);
            assert!(f.debris().is_empty());
            assert!((f.mass() - dry).abs() < 1e-6);
            assert_eq!(blasts, 2);
            for (i, kind) in [(1, Part::Tank), (6, Part::Core)] {
                let fraction = f.part_crush()[i].axial / kind.spec().height;
                assert!((0.4..=0.75).contains(&fraction));
                if speed == 200. {
                    assert!(fraction > 0.65);
                }
                assert_eq!(f.propellants(i), Some([0.; 3]));
            }
            if nose {
                assert_eq!(f.part_crush()[0].axial, 1.5 * Part::Capsule.crush_depth());
            }
            assert!(
                rise < 0.5 && f.altitude().abs() < 0.01,
                "{rise} {}",
                f.altitude()
            );
            f.step(1.);
            assert!((f.mass() - dry).abs() < 1e-6 && f.time > 1.);
        }
    }

    #[test]
    fn cutting_a_loaded_rail_retains_only_the_surviving_pulse() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::Main, 1).unwrap();
        let rail = craft.attach(Part::Radial, 0, 0, 0, 2).unwrap();
        craft.mount(Part::Booster, rail).unwrap();
        let kept = craft.attach(Part::Booster, 0, 90, 0, 2).unwrap();
        let report = craft.check();
        let slot = |row: usize| {
            report.groups[row]
                .instances
                .iter()
                .position(|p| p.index == kept)
                .unwrap()
        };
        assert_ne!(slot(1), slot(0));
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.ground.release();
        f.ground.transmitting = true;
        f.ground.pending[slot(0)].force = Vec3::X * 300.;
        f.ground.pending[slot(1)].force = Vec3::Y * 120.;
        f.ground.pending[slot(1)].torque = Vec3::Z * 8.;
        assert!(f.stage());
        let mut loads = vec![Loads::default(); craft.count()];
        let dt = 0.025 * std::f64::consts::LN_2;
        let applied = f.ground.transmit(&mut loads, dt);
        assert!((applied * dt - Vec3::Y * 60.).len() < 1e-9);
        assert!((loads[slot(0)].torque * dt - Vec3::Z * 4.).len() < 1e-9);
    }

    #[test]
    fn t07_grazing_a_nearby_edit_finishes_in_one_search() {
        let p = Vec3::new(2105.7690, 6371008.0351, -464.5581);
        let body = Body::Earth;
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 ~FF03a").unwrap()).unwrap();
        f.launch();
        let mut edited = Terrain::default();
        edited.crater(body, Vec3::new(2096., p.y, p.z), 2.).unwrap();
        edited
            .trough(
                body,
                Vec3::new(2113.8112, 6371008.0323, -466.4690),
                Vec3::new(2115.4627, 6371008.0317, -466.8149),
                2.,
                0.32,
            )
            .unwrap();
        f.set_terrain(edited);
        let sweep = f.sweep(f.airframe.properties(&f.stages), None);
        let up = p.normalized();
        let normal = f.terrain.survey(body, up, 0.).normal;
        let path = Vec3::new(1.2577, 0., -0.2535);
        let along = (path - normal * path.dot(normal)).normalized();
        let mut a = f.arc();
        a.local.r = p;
        for _ in 0..4 {
            a.local.r = a.local.r + up * (14e-9 - sweep.gap(a, 0.));
        }
        assert!((12e-9..16e-9).contains(&sweep.gap(a, 0.)));
        for speed in [-0.38, 0.38] {
            a.local.v = body.surface_velocity(a.local.r) + along * 209.45 + normal * speed;
            let sample = |t| {
                let mut b = a;
                b.time = t;
                b.local.r = a.local.r + a.local.v * t;
                b
            };
            let b = sample(0.006125508);
            let (at, hit) = sweep.advance(a, b, |t| Ok(sample(t)), &mut None).unwrap();
            if speed < 0. {
                assert_eq!(hit, Some(Boundary::Ground));
                assert!((1e-8..1e-7).contains(&at.time));
            } else {
                assert_eq!(hit, None);
                assert_eq!(at.time, b.time);
            }
        }
    }

    #[test]
    fn t07_first_contact_when_only_one_normal_sample_crosses_an_edit() {
        let body = Body::Earth;
        let site = |x, z| Vec3::new(x, EARTH_RADIUS, z);
        for trough in [true, false] {
            let mut f = Flight::try_new(&Craft::decode("KSP7 0 ~FF03a").unwrap()).unwrap();
            f.launch();
            let mut terrain = Terrain::default();
            if trough {
                terrain
                    .trough(body, site(100., 21.), site(100., 22.), 0.32, 0.05)
                    .unwrap();
            } else {
                terrain.crater(body, site(100., 21.), 0.24).unwrap();
            }
            f.set_terrain(terrain);
            let sweep = f.sweep(f.airframe.properties(&f.stages), None);
            let dt = 0.006;
            let mut a = f.arc();
            a.local.r = site(99.4, 20.);
            a.local.r = a.local.r + Vec3::Y * (0.012 - sweep.gap(a, 0.));
            let sample = |t| {
                let mut b = a;
                b.time = t;
                b.local.r = body.rotation().carry(a.local.r + Vec3::X * (200. * t), t);
                b.local.v =
                    body.surface_velocity(b.local.r) + body.rotation().carry(Vec3::X * 200., t);
                b
            };
            // The central height stays flat. The changing normal alone
            // brings one edge of the tank into contact then clears it.
            let gap = |t| sweep.gap(sample(t), t);
            assert!(gap(0.) > 0. && gap(dt) > 0. && gap(dt * 0.5) < 0.);
            let (mut lo, mut hi) = (0., dt * 0.5);
            for _ in 0..32 {
                let mid = 0.5 * (lo + hi);
                if gap(mid) > 0. {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let (at, hit) = sweep
                .advance(sample(0.), sample(dt), |t| Ok(sample(t)), &mut None)
                .unwrap();
            assert_eq!(hit, Some(Boundary::Ground));
            assert!((at.time - hi).abs() < 1e-8, "{hi} vs {}", at.time);
        }
    }

    #[test]
    fn t07_slow_motion_follows_a_skid_that_a_fast_body_crosses() {
        let body = Body::Earth;
        let at = |x| Vec3::new(x, body.radius(), 40.);
        let mut terrain = Terrain::default();
        terrain.trough(body, at(94.), at(106.), 1., 0.15).unwrap();
        let f = Flight::try_new(&Craft::lunar()).unwrap();
        let props = f.airframe.properties(&f.stages);
        let mut arc = f.arc();
        arc.local.r = at(100.).normalized() * (body.radius() + 1.);
        let mut gap = |speed, mass| {
            arc.local.v = body.surface_velocity(arc.local.r) + Vec3::X * speed;
            let ground = terrain.for_contact(arc.high_energy(mass, &f.attitude, props.inertia));
            arc.contact_patch(2., ground)
                .unwrap()
                .tangent(arc.local.r)
                .1
        };
        assert!((gap(0., 1000.) - 1.15).abs() < 1e-6);
        assert!((gap(5., 1000.) - 1.15).abs() < 1e-6);
        assert!((gap(30., 1000.) - 1.).abs() < 1e-6);
        assert!((gap(30., 100.) - 1.15).abs() < 1e-6);
        assert!(terrain.sample(body, arc.local.r.normalized(), 0.).scar > 0.);
        arc.local.v = body.surface_velocity(arc.local.r);
        let mut tumbling = f.attitude;
        tumbling.momentum = tumbling.basis.world(props.inertia.body.apply(Vec3::X));
        assert!(arc.high_energy(props.mass, &tumbling, props.inertia));
    }

    #[test]
    fn t07_forecast_keeps_the_first_rim_across_search_retries() {
        let site = Vec3::new(100., EARTH_RADIUS, 21.);
        for (x, gap, speed, first) in [
            (105.25, 0.024, 1050., Some(0.001226664)),
            (102.775, 0.008, 555., None),
        ] {
            let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaBa").unwrap()).unwrap();
            f.launch();
            f.pos = Vec3::new(x, EARTH_RADIUS + 100., 20.);
            f.pos = f.pos + Vec3::Y * (gap - f.altitude());
            f.vel = f.body.surface_velocity(f.pos) - Vec3::X * speed;
            let mut edits = Terrain::default();
            if speed == 1050. {
                edits.crater(f.body, site, 2.5).unwrap();
            } else {
                edits
                    .trough(f.body, site, site + Vec3::Z, 0.85, 0.136)
                    .unwrap();
            }
            // A high-energy approach crosses the skid just as it
            // crosses clean ground, but still hits the impact rim.
            let mut path = Forecast::default();
            let first = first.unwrap_or_else(|| {
                f.forecast_into(&mut path, &[]);
                path.impact.unwrap().time
            });
            f.set_terrain(edits);
            // A zero-delta-v node changes the trial length. Both searches
            // must see the same first hit before the craft clears the rim.
            let node = Maneuver {
                time: 0.006,
                ..Default::default()
            };
            for plan in [&[][..], &[node][..]] {
                f.forecast_into(&mut path, plan);
                let hit = path.impact.unwrap().time;
                assert!((hit - first).abs() < 1e-8, "{speed} m/s, hit at {hit}");
            }
        }
    }

    #[test]
    fn t07_shallow_slide_just_outside_the_apron_finishes_in_one_search() {
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        let sweep = f.sweep(f.airframe.properties(&f.stages), None);
        // Reproduce the rotating site, speed and sub-micrometre
        // clearance of wreckage that needed thousands of prefixes.
        let mut a = f.arc();
        a.local.r = Vec3::new(-323.293, EARTH_RADIUS, -76.728);
        let up = a.local.r.normalized();
        for _ in 0..3 {
            a.local.r = a.local.r + up * (0.515e-6 - sweep.gap(a, 0.));
        }
        let drift = a.body.surface_velocity(a.local.r) + Vec3::new(-4.26, 0., -15.6);
        for speed in [-0.1, 0.1] {
            a.local.v = drift + up * speed;
            let sample = |t: f64| {
                let mut arc = a;
                arc.time = t;
                arc.local.r = a.local.r + a.local.v * t;
                arc
            };
            let end = sample(0.005483525);
            let (at, hit) = sweep.advance(a, end, |t| Ok(sample(t)), &mut None).unwrap();
            if speed < 0. {
                assert_eq!(hit, Some(Boundary::Ground));
                assert!(at.time > 0. && at.time < end.time && sweep.gap(at, at.time).abs() < 2e-9);
            } else {
                assert!(hit.is_none() && at.time == end.time);
            }
        }
    }

    #[test]
    fn t07_a_brief_unload_keeps_only_a_gentle_return_in_support() {
        let mut craft = Craft::empty();
        craft.insert(Part::ReferenceTank, 0).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.ground.release();
        let props = f.airframe.properties(&f.stages);
        let up = f.arc().local.r.normalized();
        let gap = f.sweep(props, Some(Vec3::ZERO)).gap(f.arc(), 0.);
        f.pos = f.pos - up * (gap + 1e-6);
        f.vel = f.vel - up * 0.01;
        let trial = |f: &Flight, speed: f64, delay: f64| {
            let sweep = f.sweep(props, Some(Vec3::ZERO));
            let mut a = f.arc();
            a.time += delay;
            a.local.r = a.local.r + up * (5e-8 - sweep.gap(a, 0.));
            a.local.v = up * -speed;
            let sample = |t: f64| {
                let mut b = a;
                b.time = t;
                b.local.r = a.local.r + a.local.v * (t - a.time);
                b
            };
            let end = sample(a.time + 0.0002);
            let (at, hit) = sweep.advance(a, end, |t| Ok(sample(t)), &mut None).unwrap();
            assert_eq!(hit, Some(Boundary::Ground));
            at.time == end.time
        };
        assert!(!trial(&f, 0.01, 1e-5));
        f.contact_step(1e-4, Vec3::ZERO, false, None);
        assert!(trial(&f, 0.01, 1e-5));
        assert!(!trial(&f, 20., 1e-5));
        assert!(!trial(&f, 0.01, CONTROL_DT));

        // Roll through level. Both poses have nearly the same minimum
        // gap but the rim on the other side arrives at over 1 m/s.
        let turn = Vec3::Z;
        let basis = f.attitude.basis.turn(turn * -0.0001);
        f.attitude.basis = basis;
        f.attitude.momentum = basis.world(props.inertia.body.apply(basis.local(turn)));
        assert!(!trial(&f, 0.01, 1e-5));
        // A side-on tank can spin quickly about its symmetry axis
        // without driving the entire rim into the bed. Only the slow
        // return of an already supported ring should join the endpoint.
        let basis = basis.turn(turn * 1.3);
        f.attitude.basis = basis;
        f.attitude.momentum = basis.world(props.inertia.body.apply(Vec3::Y * 80.));
        // The longer arc of the faster spin exceeds the skin allowance.
        assert!(!trial(&f, 0.001, 1e-5));
        f.attitude.momentum = basis.world(props.inertia.body.apply(Vec3::Y * 45.));
        assert!(trial(&f, 0.001, 1e-5));
        assert!(!trial(&f, 1., 1e-5));
        assert!(!trial(&f, 0.001, CONTROL_DT));
    }

    #[test]
    fn t07_clear_prefix_inside_response_tolerance_still_needs_a_sweep() {
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        let sweep = f.sweep(f.airframe.properties(&f.stages), None);
        // A previous search stopped with 50 nm still clear. Turn
        // through the apron and out again between clear endpoints.
        let mut a = f.arc();
        let up = a.local.r.normalized();
        a.local.r = a.local.r + up * (5e-8 - sweep.gap(a, 0.));
        let gap = sweep.gap(a, 0.);
        assert!(gap > 1e-9 && gap < 1e-7);
        let dt = 0.002;
        let sample = |t: f64| {
            let mut arc = a;
            arc.time = t;
            arc.local.r = a.local.r - up * (5. * t * (dt - t));
            arc.local.v = up * (5. * (2. * t - dt));
            arc
        };
        let (at, hit) = sweep
            .advance(sample(0.), sample(dt), |t| Ok(sample(t)), &mut None)
            .unwrap();
        let first = (dt - (dt * dt - 0.8 * gap).sqrt()) * 0.5;
        assert_eq!(hit, Some(Boundary::Ground));
        assert!((at.time - first).abs() < 5e-8);
    }

    #[test]
    fn t07_crossing_a_crease_on_one_slope_sample() {
        let mut craft = Craft::empty();
        craft.insert(Part::ReferenceTank, 0).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        let sweep = f.sweep(f.airframe.properties(&f.stages), None);
        let dt = 0.00651;
        // A slope sample on the west side crosses a crease at
        // about 3.6 ms, as in the one-booster crash. Both endpoints
        // are clear. The first two passes clip the ridge.
        for (h, crosses) in [(0.00078, true), (0.00080, true), (0.00082, false)] {
            let mut a = f.arc();
            let mut b = a;
            b.time = dt;
            let xyz = Vec3::new(-1125.4, EARTH_RADIUS, -1.73773);
            let v = Vec3::new(-137.955, 0., -2.32);
            for (arc, gap) in [(&mut a, 5.35e-6), (&mut b, h)] {
                let point = xyz + v * (arc.time - 0.5 * dt);
                let up = arc.body.rotation().carry(point.normalized(), arc.time);
                arc.local.r = up * EARTH_RADIUS;
                for _ in 0..3 {
                    arc.local.r = arc.local.r + up * (gap - sweep.gap(*arc, arc.time));
                }
            }
            a.local.v = (b.local.r - a.local.r) * dt.recip();
            b.local.v = a.local.v;
            let sample = |t| {
                let mut arc = a;
                arc.time = t;
                arc.local.r = a.local.r + a.local.v * t;
                arc
            };
            let gap = |t| sweep.gap(sample(t), t);
            let (mut lo, mut hi) = (0., 0.0035);
            assert!(gap(lo) > 0. && gap(dt) > 0.);
            assert_eq!(gap(hi) < 0., crosses);
            // Independently bracket the incoming root on the
            // approach to the ridge.
            if crosses {
                for _ in 0..32 {
                    let mid = (lo + hi) * 0.5;
                    if gap(mid) > 0. {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
            }
            let step = |start| {
                sweep
                    .advance(start, b, |t| Ok(sample(t)), &mut None)
                    .unwrap()
            };
            let (mut at, mut hit) = step(a);
            if hit.is_none() && at.time < dt {
                (at, hit) = step(at);
            }
            if crosses {
                assert_eq!(hit, Some(Boundary::Ground));
                assert!((at.time - hi).abs() < 1e-6);
            } else {
                assert!(hit.is_none() && at.time == dt);
            }
        }
    }

    #[test]
    fn t07_shallow_pass_between_terrain_creases() {
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        let sweep = f.sweep(f.airframe.properties(&f.stages), None);
        // The broad footprint includes a crease, but the five actual
        // samples of this eastbound pass never cross it.
        let dt = 0.00237;
        let mut a = f.arc();
        let mut b = a;
        b.time += dt;
        for (arc, x, h) in [(&mut a, 880.598, 0.15e-6), (&mut b, 880.908, -2.2e-6)] {
            let up = Vec3::new(x, EARTH_RADIUS, 2.282).normalized();
            let up = arc.body.rotation().carry(up, arc.time);
            arc.local.r = up * EARTH_RADIUS;
            for _ in 0..3 {
                arc.local.r = arc.local.r + up * (h - sweep.gap(*arc, arc.time));
            }
        }
        a.local.v = (b.local.r - a.local.r) * dt.recip();
        b.local.v = a.local.v;
        assert!(sweep.envelope(a, b, false).0.rate > 0.);
        assert_eq!(sweep.envelope(a, b, true).0.rate, 0.);
        let sample = |t| {
            let mut arc = a;
            arc.time = t;
            arc.local.r = a.local.r + a.local.v * t;
            Ok(arc)
        };
        let (at, hit) = sweep.advance(a, b, sample, &mut None).unwrap();
        assert_eq!(hit, Some(Boundary::Ground));
        assert!(at.time > 0. && at.time < dt && sweep.gap(at, at.time).abs() < 2e-9);

        // Now model a flexing contact which twice withdrew from
        // the predicted impact. The second check should advance on a
        // local chord, still within one skin of the previous clearance.
        let props = f.airframe.properties(&f.stages);
        let mut last = 0.;
        f.ground.hulls[0].deform(&[Deflection {
            translation: Vec3::X * 1e-7,
            ..Default::default()
        }]);
        for repeated in [false, true] {
            if repeated {
                f.ground.hulls[0].probed(-2., -1.);
            }
            f.ground.hulls[0].probed(-1., 0.);
            let check = f.sweep(props, Some(Vec3::ZERO));
            let (at, _) = check.advance(a, b, sample, &mut None).unwrap();
            let h = at.time;
            assert!(
                h > 5. * last && h <= CONTROL_DT / 16.,
                "{h:e} after {last:e}"
            );
            assert!(check.gap(a, 0.) - check.gap(at, h) <= contact::SKIN);
            last = h;
        }
    }

    #[test]
    fn high_speed_graze_between_clear_endpoints() {
        // A horizontal tank travels 20 m over the level spaceport
        // in one step. Curvature raises both ends of the chord by ~8 µm.
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        let radius = f64::from(Part::Tank.spec().width) * 0.5;
        for (offset, expected) in [(-0.000003, Status::Crashed), (0.000003, Status::Flying)] {
            let mut f = Flight::try_new(&craft).unwrap();
            f.launch();
            f.attitude.basis = f.attitude.basis.turn(Vec3::X * (TAU * 0.25));
            f.pos = Vec3::new(-10., EARTH_RADIUS + radius + offset, 0.);
            f.vel = Vec3::X * 20_000.;
            assert!(f.altitude() > 0.000001);
            if expected == Status::Flying {
                // Stop near closest approach, inside the contact manifold's
                // numerical margin. A margin cannot initiate an impact.
                f.step(0.0005);
            }
            f.step_to(0.001);
            assert_eq!(f.status, expected);
            if expected == Status::Crashed {
                assert!(f.time < 0.0005 && f.altitude() < 1e-6);
            } else {
                assert!(f.altitude() > 0.000001);
            }
        }
    }

    #[test]
    fn forecast_and_impact_resolve_olympus_mons_above_nineteen_kilometres() {
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        let body = Body::Mars;
        f.orbit_test_at(body);
        let up = Vec3::Y
            .rotated(Vec3::X, -18.65_f64.to_radians())
            .rotated(Vec3::Z, 133.8_f64.to_radians());
        let h = f.terrain().height(body, up, 0.);
        assert!(h > 19_000.);
        let r = up * (body.radius() + h + 100.);
        f.pos = body.position(0.) + r;
        f.vel = body.velocity(0.) + body.surface_velocity(r) - up * 1000.;
        let mut path = Forecast::default();
        f.forecast_into(&mut path, &[]);
        let hit = path.impact.unwrap();
        assert!((0.09..0.11).contains(&hit.time));
        assert!((hit.pos - body.position(hit.time)).len() > body.radius() + 19_000.);
        f.step(0.25);
        assert_eq!(f.status, Status::Crashed);
        assert!(
            (f.time - hit.time).abs() < 1e-4,
            "{} vs {}",
            f.time,
            hit.time
        );
    }

    #[test]
    fn steep_facet_reaches_a_hull_more_than_two_radii_above_vesta() {
        let terrain = Terrain::default();
        let body = Body::Vesta;
        let up = Vec3::new(
            -0.14339182905231582,
            -0.37240970689360187,
            -0.9169240936808526,
        );
        let h = terrain.height(body, up, 0.);
        assert!(h < -20_000.);
        let center = up * (body.radius() + h + 43.);
        let arc = Arc::new(
            body,
            0.,
            body.position(0.) + center,
            body.velocity(0.),
            None,
        );
        let patch = arc.contact_patch(20., &terrain).unwrap();
        let (_, clearance) = patch.tangent(arc.local.r);
        assert!(clearance < 20., "clearance {clearance}");
    }

    #[test]
    fn lunar_relief_between_clear_endpoints() {
        // This 4 m chord skims a local crest. Both endpoints clear the
        // surface, but only the second trajectory clears the middle.
        let mut craft = Craft::empty();
        craft.insert(Part::ReferenceTank, 0).unwrap();
        let radius = f64::from(Part::ReferenceTank.spec().width) * 0.5;
        // Project back to the chord, accounting for the radial offset
        // of the mapped basin and the curvature of the Moon.
        let x0: f64 = 1058.;
        let mut y = MOON_RADIUS;
        for _ in 0..3 {
            let up = Vec3::new(x0, y, 0.).normalized();
            let h = crate::terrain::height(Body::Moon, up, 0.);
            y = ((MOON_RADIUS + h).powi(2) - x0 * x0).sqrt();
        }
        for (offset, expected) in [(-0.06, Status::Crashed), (0.08, Status::Flying)] {
            let mut f = Flight::try_new(&craft).unwrap();
            f.launch();
            f.body = Body::Moon;
            f.attitude.basis = f.attitude.basis.turn(Vec3::X * (TAU * 0.25));
            for x in [x0 + 2., x0 - 2.] {
                f.pos = moon_pos(0.) + Vec3::new(x, y + radius + offset, 0.);
                assert!(f.altitude() > 0.004);
            }
            assert_eq!(f.physics_warp_limit().0, 16.);
            assert_eq!(f.time_warp_limit().0, 1.);
            f.vel = moon_vel(0.) + Vec3::X * 20_000.;
            let mut intact = f.clone();
            f.step(0.0002);
            assert_eq!(f.status, expected);
            if expected == Status::Crashed {
                // The incoming wall must reach the crest at impact.
                // A collapsed tank has already withdrawn from it.
                intact.pos = f.pos;
                intact.time = f.time;
                intact.attitude.basis = f.attitude.basis;
                assert!(f.time < 0.0002 && intact.altitude() < 1e-6);
                // Measure withdrawal against the original crest. The new
                // floor includes the crater left at the same epoch.
                assert!(f.terrain.revision() > 0);
                f.set_terrain(intact.terrain.clone());
                assert!((f.altitude() - f64::from(f.part_crush()[0].radial())).abs() < 0.001);
            } else {
                assert_eq!(f.coast.unwrap().epoch, 0.);
            }
        }
    }

    #[test]
    fn tilted_lunar_strike_stops_at_the_same_footprint_as_the_map() {
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.body = Body::Moon;
        f.attitude.basis = f.attitude.basis.turn(Vec3::Z * (std::f64::consts::PI / 3.));
        let h = crate::terrain::height(Body::Moon, Vec3::Y, 0.);
        f.pos = moon_pos(0.) + Vec3::Y * (MOON_RADIUS + h + 500.);
        f.vel = moon_vel(0.) - Vec3::Y * 20_000.;
        let mut forecast = Forecast::default();
        f.forecast_into(&mut forecast, &[]);
        let end = forecast.impact.expect("terrain strike");
        f.step(2.);
        assert_eq!(f.status, Status::Crashed);
        // Project the tank analytically along the local slope normal.
        let sample = |d| {
            crate::terrain::height(
                f.body,
                (Vec3::Y * (MOON_RADIUS + h) + d).normalized(),
                f.time,
            )
        };
        let normal = Vec3::new(
            (sample(Vec3::X * -1.) - sample(Vec3::X)) * 0.5,
            1.,
            (sample(Vec3::Z * -1.) - sample(Vec3::Z)) * 0.5,
        )
        .normalized();
        let tank = Part::Tank.spec();
        let along = f.direction().dot(normal).abs();
        let reach = f64::from(tank.height) * along * 0.5
            + f64::from(tank.width) * (1. - along * along).sqrt() * 0.5;
        assert!((f.center_altitude() - sample(Vec3::ZERO) - reach / normal.y).abs() < 0.0001);
        assert!((f.time - end.time).abs() < 1e-7 && (end.pos - f.pos).len() < 0.001);
        assert!(f.touchdown_speed > 19_999.);
    }

    #[test]
    fn t07_excavation_wakes_only_affected_supports_after_reload() {
        let mut craft = Craft::empty();
        for part in [Part::Tank, Part::Split, Part::Tank] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.ground.release();
        let body = Body::Moon;
        f.body = body;
        let up = Vec3::new(1449., MOON_RADIUS, 0.).normalized();
        let site = f.terrain().survey(body, up, 0.);
        let n = site.normal;
        f.attitude.basis.nose = n;
        f.attitude.basis.right = n.clockwise().normalized();
        f.attitude
            .match_surface_spin(body, f.airframe.properties(&f.stages).inertia);
        f.pos = moon_pos(0.) + up * (MOON_RADIUS + site.surface.height + 10.);
        f.vel = moon_vel(0.) + body.surface_velocity(f.pos - moon_pos(0.));
        assert!(f.stage());
        let d = &mut f.debris[0];
        let side = (up * MOON_RADIUS + Vec3::Z * 45.).normalized();
        let far = crate::terrain::height(body, side, 0.);
        d.pos = moon_pos(0.) + side * (MOON_RADIUS + far + 2.7);
        d.vel = moon_vel(0.) + body.surface_velocity(d.pos - moon_pos(0.));
        f.pos = moon_pos(0.) + up * (MOON_RADIUS + site.surface.height + 2.);
        f.vel = moon_vel(0.) + body.surface_velocity(f.pos - moon_pos(0.));
        f.step(6.);
        f.step(6.);
        assert_eq!(f.status, Status::Landed);
        assert!(f.debris[0].parked());

        // A remote edit and a copy of the same history preserve sleep.
        let mut remote = f.terrain().clone();
        remote.excavate(body, Vec3::Z, 16., 0.5).unwrap();
        assert_eq!(f.set_terrain(remote), 0);
        let mut twin = f.clone();
        let original = (f.time, f.pos, f.vel, f.angular_momentum());
        let h = f.center_altitude();
        assert_eq!(f.excavate_below(16., 0.5), Ok(1));
        assert_eq!(original, (f.time, f.pos, f.vel, f.angular_momentum()));
        assert_eq!(f.status, Status::Flying);
        // The radar measures clearance normal to the slope.
        assert!(
            (f.altitude() - 0.5 * n.dot(up)).abs() < 0.001,
            "gap {}",
            f.altitude()
        );
        assert!(f.debris[0].parked());
        let loaded = Terrain::decode(&f.terrain().encode()).unwrap();
        assert_eq!(twin.set_terrain(loaded), 1);
        let mut path = Forecast::default();
        f.forecast_into(&mut path, &[]);
        let first = path.impact.expect("new ground in forecast");
        assert!((0.6..1.).contains(&(first.time - f.time)));
        for world in [&mut f, &mut twin] {
            world.step(5.);
            eprintln!(
                "after: {:?}, h={:.6}, drop={:.6} speed={:.6}",
                world.status,
                world.altitude(),
                h - world.center_altitude(),
                world.touchdown_speed
            );
            assert_eq!(world.status, Status::Landed);
            assert!((h - world.center_altitude() - 0.5).abs() < 0.01);
            assert!(world.altitude() < 0.001);
            world.step(7000.);
            let survey = world.terrain().survey(body, world.up(), world.time);
            let uncut = crate::terrain::height(body, world.up(), world.time);
            assert_eq!(survey.revision, 2);
            assert!((uncut - survey.surface.height - 0.5).abs() < 1e-7);
            let expected = site
                .normal
                .rotated(Vec3::Z, -body.angular_speed() * world.time);
            assert!((survey.normal - expected).len() < 0.001);
            assert!(
                (survey.velocity
                    - survey
                        .angular_velocity
                        .cross(world.up() * (MOON_RADIUS + uncut - 0.5)))
                .len()
                    < 1e-8
            );
            assert!(world.altitude() < 0.001 && world.surface_velocity().len() < 1e-8);
        }
        assert_eq!((f.time, f.pos, f.vel), (twin.time, twin.pos, twin.vel));
        assert_eq!(f.set_terrain(twin.terrain().clone()), 0);
        let d = &f.debris[0];
        let fixed = body
            .rotation()
            .carry((d.pos - moon_pos(d.time)).normalized(), -d.time);
        let mut under_stage = f.terrain().clone();
        under_stage.excavate(body, fixed, 16., 0.5).unwrap();
        assert_eq!(f.set_terrain(under_stage), 1);
        assert!(!f.debris[0].parked() && f.status == Status::Landed);
        let start = (f.debris[0].pos - moon_pos(f.time)).len();
        f.step(8.);
        let end = (f.debris[0].pos - moon_pos(f.time)).len();
        assert!(f.debris[0].parked() && (start - end - 0.5).abs() < 0.01);
    }

    #[test]
    fn bare_tank_supports_a_payload_after_settling_on_the_rotating_surface() {
        let mut craft = Craft::empty();
        craft.insert(Part::Capsule, 0).unwrap();
        craft.insert(Part::Tank, 1).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.pos = f.pos + Vec3::Y * 0.05;
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 0.3;
        f.step(0.1);
        assert_eq!(f.status, Status::Flying);
        assert!(f.touchdown_speed > 0.9);
        assert_eq!(f.stress.part, Some(Part::Tank));
        assert!((0.017..0.019).contains(&f.stress.utilization) && f.stress.damage == 0.);
        assert!(f.peak_g > 1. && f.peak_g < 6.);
        f.step(2.);
        assert_eq!(f.status, Status::Landed);
        assert!(f.altitude() < 0.0001 && f.surface_velocity().len() < 1e-9);
        assert!((f.angular_velocity().len() - f.body.angular_speed()).abs() < 1e-10);
    }
}
