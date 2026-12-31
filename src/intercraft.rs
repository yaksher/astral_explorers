//! One clock for the active vehicle, its wreck and every released body.
//! Reject far intervals first. Use a reusable trial for a possible
//! encounter or concurrent breaks. Only nearby pairs need shape casts.
use super::{
    contact::Hull,
    impulse::{Field, Motion, friction, normal_step},
    rotation::Basis,
    *,
};
use crate::{
    airframe::Properties,
    encounter::{self, Path, Sweep as Cast, Touch, UniformSweep, sphere_window},
    inertia::Tensor,
};
use std::ops::Range;
#[path = "companion.rs"]
mod companion;
pub(crate) use companion::Companion;
#[path = "compression.rs"]
mod compression;
pub(super) use compression::{Compression, ContactLoad};
#[path = "contact_block.rs"]
mod contact_block;
#[path = "manifold.rs"]
mod manifold;
pub(super) use manifold::History;
#[cfg(test)]
#[path = "drag_pass.rs"]
mod drag_pass;
#[path = "gear_load.rs"]
mod gear_load;
#[path = "sweep_bounds.rs"]
mod sweep_bounds;
#[path = "swing.rs"]
mod swing;

/// Latest impact. At first touch a coupled contact has no impulse yet.
/// Body 0 is the pilot or its wreck. Body
/// IDs 1..=companions.len() are additional ships, then fragments in
/// release order within the current roster. The initial ship slots stay reserved after disconnect.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Collision {
    pub time: f64,
    pub bodies: [usize; 2],
    pub parts: [Part; 2],
    pub position: Vec3,
    pub closing_speed: f64,
    /// Net impulse applied to bodies[1] across the entire contact patch.
    pub impulse: Vec3,
    /// This pair's share of the group's mechanical loss, in joules.
    pub dissipated: f64,
}

pub(super) struct Strike {
    pub slot: usize,
    pub arm: Vec3,
    pub impulse: Vec3,
    /// Work available to excite the struck component. The separate
    /// wear index below rates severity, without spending energy again.
    pub joules: f64,
    pub work: f64,
}

impl Strike {
    /// Deposit an impulse at a world-space lever. An internal shock
    /// also pushes back at the source, along exactly the same line.
    /// Split one energy budget between both sides of the load path.
    pub(super) fn transmit(
        &self,
        hull: &Hull,
        basis: Basis,
        center: Vec3,
        pulses: &mut [Impact],
        source: Option<usize>,
    ) {
        let point = center + basis.local(self.arm);
        let impulse = basis.local(self.impulse);
        let energy = if source.is_some() {
            self.joules * 0.5
        } else {
            self.joules
        };
        let mut add = |slot, force| {
            let arm = point - hull.load_center(slot);
            let tail = &mut pulses[slot];
            tail.force = tail.force + force;
            tail.torque = tail.torque + arm.cross(force);
            tail.joules += energy;
        };
        add(self.slot, impulse);
        if let Some(slot) = source {
            debug_assert_ne!(self.slot, slot);
            add(slot, impulse * -1.);
        }
    }
}

pub(super) struct View<'a> {
    pub coast: Option<Coast>,
    pub stationary: Option<ground::Parked>,
    pub hull: &'a Hull,
    pub field: Field<'a>,
    pub props: Properties,
    pub basis: Basis,
    pub pos: Vec3,
    pub vel: Vec3,
    pub spin: Vec3,
    pub gear: Gear,
    pub gears: gear::GearView<'a>,
    pub body: Body,
    pub rest: bool,
    pub thrust: f64,
}

// Keep the struck surface with the witness. A coincident ground impact
// may remove a leg and change the dense solid indices before delivery.
// Index comes first so derived ordering still follows the pair search.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
struct ContactFeature {
    index: usize,
    owner: usize,
    fin: Option<contact::Fin>,
}

impl ContactFeature {
    fn new(index: usize, slot: usize, crushed: bool, fin: Option<contact::Fin>) -> Self {
        Self {
            index,
            // A crushed bell at the same slot needs a fresh contact.
            owner: (slot << 1) | usize::from(crushed),
            fin,
        }
    }

    fn index(self) -> usize {
        self.index
    }

    fn crushed(self) -> bool {
        self.owner & 1 != 0
    }

    fn slot(self) -> usize {
        self.owner >> 1
    }
}

impl View<'_> {
    /// Project incoming radiation onto the receiving member's material
    /// axes. A ray in +X strikes the -X side of the part.
    pub(super) fn heat_weights(&self, slot: usize, ray: Vec3) -> crate::thermal::Zones {
        let toward = self.basis.local(ray) * -1.;
        let x = self.hull.member_right(slot);
        let y = self.hull.member_axis(slot);
        crate::thermal::windward(Vec3::new(
            toward.dot(x),
            toward.dot(y),
            toward.dot(x.cross(y)),
        ))
    }

    // One implicit midpoint step follows its chord plus
    // t(1-t/dt) times half the initial minus final local rate.
    // Measure both fields at the same body origin. A static
    // reprojection of the pose cannot create velocity here.
    fn flex_curve(&self, end: Field<'_>, slot: usize) -> (Vec3, Vec3) {
        let p = self.props.center;
        let drift = self.field.at(slot, p) - end.at(slot, p);
        let turn = self.field.angular_rate(slot) - end.angular_rate(slot);
        (self.basis.world(drift) * 0.5, self.basis.world(turn) * 0.5)
    }

    fn internal(&self, slot: usize, arm: Vec3) -> Vec3 {
        self.basis.world(
            self.field
                .at(slot, self.props.center + self.basis.local(arm)),
        )
    }
    fn drive(&self, feature: ContactFeature, arm: Vec3) -> Vec3 {
        if !self.gear.moving() {
            return Vec3::ZERO;
        }
        self.basis.world(self.hull.drive(
            feature.index(),
            self.props.center + self.basis.local(arm),
            self.gears.at(feature.slot()),
        ))
    }

    fn surface(&self, proxy: &Proxy, arm: Vec3) -> Vec3 {
        self.surface_at(proxy.slot, proxy.feature, arm)
    }

    fn surface_at(&self, slot: usize, feature: ContactFeature, arm: Vec3) -> Vec3 {
        self.spin.cross(arm) + self.internal(slot, arm) + self.drive(feature, arm)
    }

    #[cfg(test)]
    pub(super) fn reach(&self, n: Vec3) -> f64 {
        self.hull
            .solids()
            .iter()
            .enumerate()
            .filter_map(|(i, s)| self.contact_piece(self.contact_feature(i, s.slot)))
            .map(|(p, _)| p.piece.support(n).dot(n))
            .fold(0., f64::max)
    }

    // Partial wear leaves the profile intact. Every lookup still samples
    // the current pose and checks whether a leg has disappeared.
    fn contact_feature(&self, index: usize, slot: usize) -> ContactFeature {
        ContactFeature::new(
            index,
            slot,
            self.hull.damage[slot] == 100,
            self.hull.solids()[index].fin,
        )
    }

    fn adjacent(&self, current: ContactFeature, old: ContactFeature) -> bool {
        if current.owner != old.owner || current.index.abs_diff(old.index) != 1 {
            return false;
        }
        let solids = self.hull.solids();
        let i = current.index().min(old.index());
        let Some([a, b]) = solids.get(i..i + 2) else {
            return false;
        };
        a.slot == b.slot && !a.leg() && !b.leg() && a.piece.joins_below(&b.piece)
    }

    #[cfg(test)]
    fn test_piece(&self, index: usize) -> Path {
        let slot = self.hull.solids()[index].slot;
        self.contact_piece(self.contact_feature(index, slot))
            .unwrap()
            .0
    }

    // Recover one previous support from its current pose. Discard the
    // hint when a cut, failed fitting or missing leg changed the feature.
    fn contact_piece(&self, feature: ContactFeature) -> Option<(Path, usize)> {
        let solid = self.hull.solids().get(feature.index())?;
        let gear = self.gears.at(solid.slot);
        if self.contact_feature(feature.index(), solid.slot) != feature
            || (solid.leg() && gear == Gear::Missing)
        {
            return None;
        }
        let shape = self.hull.member_piece(solid, gear);
        let pose = self.hull.pose(solid.slot);
        Some((
            Path {
                piece: placed(shape, pose, self.props.center, self.basis),
                center: self.pos,
                velocity: self.vel,
                spin: self.spin,
            },
            solid.slot,
        ))
    }
}

pub(super) fn placed(
    shape: encounter::Piece,
    pose: PartPose,
    origin: Vec3,
    basis: Basis,
) -> encounter::Piece {
    let moved = if pose == PartPose::IDENTITY {
        shape
    } else {
        shape.deformed(pose)
    };
    moved.placed(origin, |p| basis.world(p))
}

/// A loaded feature can carry a second hit while the bodies are still
/// together. It lives only across short impacts within one outer step.
/// Every use has to query the geometry again.
#[derive(Clone, Copy)]
struct Loaded {
    time: f64,
    ids: [usize; 2],
    features: [ContactFeature; 2],
    normal: Vec3,
}

impl Loaded {
    fn at(c: &Constraint, time: f64) -> Self {
        Self {
            time,
            ids: c.ids,
            features: c.features,
            normal: c.hit.normal,
        }
    }
}

#[path = "intercraft/rest.rs"]
mod rest;
#[path = "intercraft/separation.rs"]
mod separation;
pub(super) use rest::Supports;

impl Flight {
    pub(super) fn insert_ship_slot(&mut self, slot: usize) {
        self.remap_bodies(|id| Some(id + usize::from(id >= slot)));
    }

    /// Retire a free suit without attributing a stale hit or support to the
    /// first fragment, whose dense ID now occupies the suit's old slot.
    pub(super) fn remove_ship_slot(&mut self, slot: usize) {
        self.remap_bodies(|id| (id != slot).then_some(id - usize::from(id > slot)));
    }

    /// Remap before moving any hulls. If a support goes away, wake
    /// its group before any new hull can inherit the old slot.
    pub(super) fn remap_bodies(&mut self, map: impl Fn(usize) -> Option<usize>) {
        self.remap_supports(&map);
        self.remap_docks(&map);
        let remap_hit = |hit: &mut Collision| {
            let [Some(a), Some(b)] = hit.bodies.map(&map) else {
                return false;
            };
            hit.bodies = [a, b];
            true
        };
        self.contacts.starts.retain_mut(remap_hit);
        if let Some(hit) = &mut self.last_collision
            && !remap_hit(hit)
        {
            self.last_collision = None;
        }
        self.contacts.index.invalidate();
        self.manifold.clear();
    }

    fn park_body(&mut self, id: usize) {
        if let Some(ship) = self.ship_mut(id) {
            ship.park_on_hardware()
        } else {
            self.piece_mut(id).park_on_hardware()
        }
    }

    pub(super) fn recheck_supports(&mut self) {
        self.contacts.index.invalidate();
        self.manifold.clear();
        self.wake_dependents();
    }

    fn large_frame(&self) -> bool {
        self.display_group().instances.len() >= crate::craft::structure::LARGE_FRAME
    }

    // A swept free coast collects the whole elastic excursion, including
    // interior reversals. Keep individual trials for driven and supported
    // motion or when a boundary might interrupt the sweep.
    fn can_sweep_rebound(&self, dt: f64) -> bool {
        self.large_frame()
            && self.status == Status::Flying
            && self.coast.is_some()
            && self.controls_idle()
            && !self.sas()
            && !self.rcs()
            && self.pack_force == Vec3::ZERO
            && !self.gear.requested()
            && !self.driving()
            && !self.ground.transmitting
            && self.stress.damage < 1.
            && self.angular_velocity().len() <= compression::ENTRY_SPIN
            && self.coast_radius_through(dt).is_some()
    }

    /// A clear vacuum interval on this primary. Use the rotation and
    /// articulation envelope even for an idle ship.
    fn coast_radius_through(&self, dt: f64) -> Option<f64> {
        let view = self.collider(0);
        let radius = view.hull.coast_radius(view.props.center);
        self.arc().clear_through(radius, 0., dt).then_some(radius)
    }

    // As in a sequence of short sweeps, sample from the immutable conic
    // epoch. A failed sample leaves the ordinary vehicle step available.
    fn sample_coast(&mut self, end: f64) -> bool {
        let Some(local) = self.coast.and_then(|c| c.at(end)) else {
            return false;
        };
        let state = local.translated_by(self.body.center(end));
        self.time = end;
        self.pos = state.r;
        self.vel = state.v;
        true
    }

    // A single inert part can be identified directly, even on restore.
    fn inert_companion(&self, dt: f64) -> bool {
        dt <= CONTROL_DT + 1e-9 && self.inert_coast(dt, 0.)
    }

    fn inert_coast(&self, dt: f64, warp_floor: f64) -> bool {
        dt > 0.
            && self.display_group().instances.len() == 1
            && !self.display_group().instances[0].part.chute()
            && self.crew.pod.is_none()
            && self.settled_companion()
            && self.passive_coast_above(dt, warp_floor)
    }

    // Require one previous full step on this orbit to clear readings
    // from the last burn or contact.
    fn settled_companion(&self) -> bool {
        self.coast.is_some_and(|c| c.epoch < self.time)
            && self.auto_orbit
            && self.gear == Gear::Missing
            && self.crew.outside.is_none()
            && self.quiet_in_vacuum()
            && self.stress.damage == 0.
            && self.load_g == 0.
            && self.attitude.aim.is_none()
            && self.attitude.stability.is_none()
            && self.attitude.drag == 0.
            && self.attitude.density == 0.
            && self.attitude.water.is_none()
            && self.attitude.wheel_fraction == 0.
            && self.open_releases() == 0
    }

    fn warp_controls_idle(&self) -> bool {
        !self.autopilot
            && self.hold == Hold::Inertial
            && !self.docking.armed
            && !self.docked()
            && self.emitters.is_empty()
            && self.compression.is_none()
            && self.release_reason().is_none()
    }

    /// After the encounter index clears the interval, at most one
    /// ship may interrupt it. Check each warp floor on its own primary.
    pub(super) fn coast_fleet(&mut self, target: f64, band: usize) -> bool {
        let dt = target - self.time;
        let mut active = None;
        for (i, ship) in self.companions.iter().enumerate() {
            if ship.time != self.time {
                return false;
            }
            if !ship.inert_at_warp(dt, band) {
                // A single companion may need full updates after an
                // impulse. Let it lead only if the pilot can coast.
                if active.is_some()
                    || !self.warp_controls_idle()
                    || !self.inert_coast(dt, self.body.time_warp_altitudes()[band])
                    || !ship.warp_controls_idle()
                    || !ship.clear_of_switches(dt, ship.body.time_warp_altitudes()[band])
                {
                    return false;
                }
                active = Some(i);
            }
        }
        if let Some(i) = active {
            let ship = &mut self.companions[i];
            ship.advance_companion(target, Some(band), false, None);
            let end = ship.time;
            if self.time < end {
                self.advance_vehicle(end, Some(band));
                assert_eq!(self.time, end);
            }
        } else {
            self.advance_vehicle(target, Some(band));
        }
        // Sample only up to the accepted epoch, including an earlier
        // pilot stop. A failed conic evaluation leaves the full step.
        for ship in &mut self.companions {
            if ship.time < self.time && !ship.sample_inert(self.time) {
                ship.advance_vehicle(self.time, Some(band));
                assert_eq!(ship.time, self.time);
            }
        }
        self.finish_pieces();
        true
    }

    // Only consecutive clear sweeps in the same control tick share
    // this suffix. New arrivals must run the ordinary step once to
    // reset steering, instruments and unloaded hull readings.
    fn passive_tail(&self, first: usize, previous: usize, target: f64) -> usize {
        let quiet = &self.companions[first..];
        let mut n = quiet.len().saturating_sub(previous);
        let remaining = target - self.time;
        while n > 0 {
            let ship = &quiet[n - 1];
            if !ship.auto_orbit
                || !ship.quiet_in_vacuum()
                || !ship.passive_coast(remaining)
                || ship.coast_radius_through(remaining).is_none()
            {
                break;
            }
            n -= 1;
        }
        quiet.len() - n
    }

    // Contacts and caches keep the IDs of the complete fleet. Only
    // endpoint reads translate a released body's slot across a suffix
    // of quiet companions that was left out of a speculative trial.
    fn trial_id(&self, end: &Flight, id: usize) -> usize {
        if id > self.companions.len() {
            end.companions.len() + (id - self.companions.len())
        } else {
            debug_assert!(id <= end.companions.len());
            id
        }
    }

    pub(super) fn collider(&self, id: usize) -> View<'_> {
        if id != 0 {
            return match self.ship(id) {
                Some(ship) => ship.collider(0),
                None => self.piece(id).collider(),
            };
        }
        let props = self.airframe.properties(&self.stages);
        let (hull, _) = self.geometry(props);
        let rest =
            self.grounded() && !self.air_starting() && self.thrust() == 0. && !self.driving();
        let basis = self.attitude.basis;
        View {
            coast: self.coast,
            stationary: self.ground.stationary(),
            field: if rest {
                Field::default()
            } else {
                Field::new(&self.structure, self.physical_row(), &self.stress)
            },
            hull,
            props,
            basis,
            pos: self.pos,
            vel: self.vel,
            body: self.body,
            gear: self.gear,
            gears: self.gears(),
            spin: if self.grounded() {
                self.body.rotation().spin()
            } else {
                basis.world(self.attitude.omega(props.inertia))
            },
            rest,
            thrust: self.thrust_bound(),
        }
    }

    /// Sum all wrenches from this patch before projecting. Opposing
    /// moments from a rim then cancel just as in the actual load history.
    #[inline(never)]
    fn pulse_share(&mut self, patch: &[Constraint]) -> f64 {
        // On large frames the auxiliary 25 ms compliance estimate can
        // exhaust the iterative solve on every tap. Use the equal-share
        // fallback when every contact stays within the normal wear speed.
        // Only the internal energy allowance depends on this estimate.
        if patch
            .iter()
            .all(|c| c.before.dot(c.before) <= NORMAL_WEAR_SPEED * NORMAL_WEAR_SPEED)
            && patch[0].ids.iter().any(|&id| {
                self.collider(id).hull.damage.len() >= crate::craft::structure::LARGE_FRAME
            })
        {
            return 0.5;
        }
        let mut work = [0.; 2];
        for (side, id) in patch[0].ids.into_iter().enumerate() {
            let view = self.collider(id);
            let mut loads = crate::scratch::Scratch::new(
                view.hull.damage.len(),
                crate::airframe::Loads::default(),
            );
            let sign = if side == 0 { -1. } else { 1. };
            for c in patch {
                let slot = c.slots[side];
                let force = view.basis.local(c.impulse()) * sign;
                let arm = if side == 0 { c.hit.arm_a } else { c.hit.arm_b };
                let r = view.props.center + view.basis.local(arm) - view.hull.load_center(slot);
                loads[slot].force = loads[slot].force + force;
                loads[slot].torque = loads[slot].torque + r.cross(force);
            }
            let response = if let Some(ship) = self.ship_mut(id) {
                let row = ship.physical_row();
                ship.structure
                    .pulse_work(row, &ship.stages[row].loads, &mut loads)
            } else {
                self.piece_mut(id).pulse_work(&mut loads)
            };
            let Some(w) = response else { return 0.5 };
            work[side] = w;
        }
        let total = work[0] + work[1];
        if total > 1e-15 { work[0] / total } else { 0.5 }
    }

    pub(super) fn deliver(&mut self, id: usize, hit: Strike) {
        if hit.impulse == Vec3::ZERO {
            return;
        }
        if let Some(ship) = self.ship_mut(id) {
            ship.strike(hit);
        } else {
            self.piece_mut(id).strike(hit);
        }
    }
}

// Compact bounds for the broad phase. The heavy shape and inertia data
// stay out of this array and are fetched only for surviving pairs.
#[cfg_attr(test, derive(Debug, PartialEq))]
struct Track {
    id: usize,
    pos: Vec3,
    vel: Vec3,
    radius: f64,
    left: f64,
    right: f64,
    fixed: Option<Body>,
}

/// Swept centre line and the full tick's radial bound for a vehicle
/// whose controls have already been sampled on an unpublished trial.
struct PilotPath {
    start: f64,
    pos: Vec3,
    vel: Vec3,
    radius: f64,
}

/// The part of a local sweep independent of the current orbital sample.
#[derive(Debug)]
struct TrackBounds {
    body: Body,
    radius: f64,
    accel: f64,
    rest: bool,
}

impl TrackBounds {
    fn new(view: &View<'_>) -> Self {
        let thrust = if view.thrust > 0. {
            4. * view.thrust / view.props.mass
        } else {
            0.
        };
        Self {
            body: view.body,
            radius: view.hull.radius(view.props.center),
            accel: (view.body.mu() / view.body.radius().powi(2)).max(12.) + thrust,
            rest: view.rest,
        }
    }

    fn track(&self, id: usize, pos: Vec3, vel: Vec3, time: f64, dt: f64) -> Track {
        let world = self.body.center(time);
        let relative = vel - world.v;
        let height = (pos - world.r).len() - self.body.radius();
        // Inflate the tangent path for gravity, support rotation, burns,
        // and possible changes of velocity in air or on a terrain strike.
        let speed = relative.len();
        let reach = (speed + 200.) * dt;
        let near_surface = height < reach + self.radius + self.body.terrain_bounds().1.max(15_000.);
        let in_air = self.body.atmosphere() > 0. && height < self.body.atmosphere() + reach;
        let mut radius = self.radius + 0.5 * dt * dt * self.accel;
        if !self.rest && (near_surface || in_air) {
            radius += 2. * dt * (speed + 200.);
        }
        Track::span(id, pos, vel, radius, dt, self.rest.then_some(self.body))
    }
}

impl Track {
    fn new(id: usize, view: &View<'_>, time: f64, dt: f64) -> Self {
        TrackBounds::new(view).track(id, view.pos, view.vel, time, dt)
    }

    fn expand(&mut self, pad: f64) {
        self.radius += pad;
        self.left -= pad;
        self.right += pad;
    }

    fn span(id: usize, pos: Vec3, vel: Vec3, radius: f64, dt: f64, fixed: Option<Body>) -> Self {
        let x = pos.x + vel.x * dt;
        Self {
            id,
            pos,
            vel,
            radius,
            left: pos.x.min(x) - radius,
            right: pos.x.max(x) + radius,
            fixed,
        }
    }
}

impl Motion {
    fn new(view: &View<'_>) -> Self {
        let basis = view.basis;
        let inverse = view.props.inertia.inverse;
        Self {
            vel: view.vel,
            mode: view.field.mode(),
            spin: view.spin,
            inv_mass: view.props.mass.recip(),
            inv_i: Tensor::symmetric(|axis| basis.world(inverse.apply(basis.local(axis)))),
        }
    }
}

#[derive(Clone, Copy)]
struct Material {
    grip: f64,
    restitution: f64,
    cushion: f64,
    max_return: f64,
}

const NORMAL_WEAR_SPEED: f64 = 2.;
const HARDWARE: Material = Material {
    grip: 0.45,
    restitution: 0.12,
    cushion: 2.,
    max_return: 2.,
};

pub(super) struct Constraint {
    ids: [usize; 2],
    slots: [usize; 2],
    features: [ContactFeature; 2],
    drive: Vec3,
    axes: [Vec3; 2],
    // Casts have nonnegative penetration. For a previous support inside
    // position slop, keep the *signed* depth so both solves can spend
    // the clearance before resisting further compression.
    hit: Touch,
    before: Vec3,
    normal_mass: f64,
    tangent_mass: f64,
    rebound: f64,
    push: f64,
    slide: Vec3,
    grip: f64,
    loss: f64,
}

impl Constraint {
    fn new(ids: [usize; 2], slots: [usize; 2], hit: Touch) -> Self {
        Self {
            ids,
            slots,
            features: [ContactFeature::default(); 2],
            drive: Vec3::ZERO,
            axes: [Vec3::ZERO; 2],
            hit,
            before: Vec3::ZERO,
            normal_mass: 0.,
            tangent_mass: 0.,
            rebound: 0.,
            push: 0.,
            slide: Vec3::ZERO,
            grip: 0.,
            loss: 0.,
        }
    }

    // Flex or a ground correction can move a fitting away from the
    // predicted plane. Recast from the exact pose before spending an
    // impulse. Ground corrections apply even to two rigid bodies.
    fn reached(&self, [a, b]: [View<'_>; 2], projected: bool) -> bool {
        if !projected && a.hull.poses().is_empty() && b.hull.poses().is_empty() {
            return true;
        }
        let [x, y] = self.features;
        let (Some((u, _)), Some((v, _))) = (a.contact_piece(x), b.contact_piece(y)) else {
            return false;
        };
        u.overlap(v, self.hit.normal) >= -encounter::GRAZE_GAP
    }

    pub(super) fn guide(
        ids: [usize; 2],
        hit: Touch,
        delta: Vec3,
        state: &[Motion],
        grip: f64,
        dt: f64,
        gap: f64,
    ) -> Self {
        let mut c = Self::new(ids, [0; 2], hit);
        c.prepare(
            delta,
            state,
            Material {
                grip,
                restitution: 0.,
                cushion: 0.,
                max_return: 0.,
            },
        );
        if gap > 0. {
            // A retained, unloaded patch may close its whole gap.
            // If the initial approach alone would reach it, leave it
            // to the cast. Never impulse a separated pair at dt = 0.
            c.rebound = if dt > 0. && c.before.dot(hit.normal) * dt > -gap {
                -gap / dt
            } else {
                f64::NEG_INFINITY
            };
        } else if dt > 0. {
            c.rebound = ((hit.penetration - 2e-6) * 0.2 / dt).clamp(0., 0.05);
        }
        c
    }
    pub(super) fn result(&self, motion: &[Motion]) -> (Vec3, f64, f64) {
        let impulse = self.impulse();
        let velocity = self.relative(motion);
        let slip = velocity - self.hit.normal * velocity.dot(self.hit.normal);
        (
            impulse,
            -impulse.dot(self.mean_for_work(motion)),
            slip.len(),
        )
    }

    fn relative(&self, motion: &[Motion]) -> Vec3 {
        let [a, b] = self.ids;
        motion[b].at(self.hit.arm_b, self.axes[1]) - motion[a].at(self.hit.arm_a, self.axes[0])
            + self.drive
    }

    fn mean_for_work(&self, motion: &[Motion]) -> Vec3 {
        let [a, b] = self.ids;
        let end = motion[b].work_end(self.hit.arm_b, self.axes[1])
            - motion[a].work_end(self.hit.arm_a, self.axes[0]);
        (self.before + end + self.drive) * 0.5
    }

    fn prepare(&mut self, d: Vec3, motion: &[Motion], material: Material) {
        let [a, b] = self.ids;
        // Re-integrating to impact includes accelerations and moving fuel
        // centers. Recover one common point, so the two torques also cancel
        // about any fixed origin. Evaluate its arms in the translating frame.
        let point = (self.hit.arm_a + self.hit.arm_b + d) * 0.5;
        self.hit.arm_a = point;
        self.hit.arm_b = point - d;
        let n = self.hit.normal;
        let (an, at) = motion[a].compliance(point, n, self.axes[0]);
        let (bn, bt) = motion[b].compliance(point - d, n, self.axes[1]);
        self.normal_mass = (an + bn).recip();
        self.tangent_mass = (at + bt).recip();
        self.incident(motion, material);
    }

    fn incident(&mut self, motion: &[Motion], material: Material) {
        self.before = self.relative(motion);
        self.grip = material.grip;
        let n = self.hit.normal;
        let vn = self.before.dot(n);
        self.rebound = if self.hit.penetration < 0. {
            let closing = self.hit.penetration / SHORT_IMPACT;
            if self.drive.dot(n) < 0. {
                closing.max(-0.8 * CLOSING)
            } else {
                closing.min(vn)
            }
        } else if self.features.iter().copied().any(ContactFeature::crushed) {
            // Failed skins stop crushing at zero normal speed.
            // Keep slide, spin and momentum exchange in the solve.
            0.
        } else {
            ((self.closing() - material.cushion) * material.restitution)
                .clamp(0., material.max_return)
        };
    }

    fn closing(&self) -> f64 {
        let normal = self.hit.normal;
        // A powered shoe advancing under load supplies work. It
        // does not turn every increment of a push into a new strike.
        -self.before.dot(normal) + self.drive.dot(normal).min(0.)
    }

    fn impulse(&self) -> Vec3 {
        self.hit.normal * self.push + self.slide
    }

    /// Pick one loaded point per body pair. Solid-to-solid impacts already
    /// have a Collision start, so only their sliding contributes here.
    fn feedback(patch: &[Self], world: &Flight, motion: &[Motion]) -> Option<feedback::Contact> {
        let [a, b] = patch[0].ids;
        let terrain = a >= world.body_count();
        let mut strongest = 0.;
        let mut sample = None;
        for c in patch {
            if c.push <= strongest || c.hit.penetration < 0. {
                continue;
            }
            let closing = if terrain { c.closing().max(0.) } else { 0. };
            if let Some(slip) =
                contact::feedback_slip(c.relative(motion), c.hit.normal, c.slide, closing)
            {
                strongest = c.push;
                sample = Some((c, slip, closing));
            }
        }
        let (c, slip, closing) = sample?;
        let view = world.collider(b);
        let mut vel = motion[a].at(c.hit.arm_a, c.axes[0]);
        let other = if terrain {
            None
        } else {
            vel = (vel + motion[b].at(c.hit.arm_b, c.axes[1])) * 0.5;
            Some(world.collider(a).hull.member(c.slots[0]).0)
        };
        Some(feedback::Contact {
            time: world.time,
            pos: view.pos + c.hit.arm_b,
            vel,
            normal: c.hit.normal,
            slip,
            closing,
            impulse: c.push,
            part: view.hull.member(c.slots[1]).0,
            other,
            cockpit: a == 0 || b == 0,
        })
    }

    /// Solve the two unilateral normal rows together for a body between
    /// opposed supports. Alternating scalar updates converge like the
    /// mass ratio there. Keep actual masses, angular arms and torque.
    fn oppose(&mut self, other: &mut Self, shared: usize, motion: &mut [Motion]) {
        if self.ids == other.ids {
            return;
        }
        let local = |c: &Self| {
            let (n, arm) = if c.ids[0] == shared {
                (c.hit.normal * -1., c.hit.arm_a)
            } else {
                (c.hit.normal, c.hit.arm_b)
            };
            (n, arm.cross(n))
        };
        let (na, ta) = local(self);
        let (nb, tb) = local(other);
        let body = &motion[shared];
        let cross = body.inv_mass * na.dot(nb) + ta.dot(body.inv_i.apply(tb));
        let xx = self.normal_mass.recip();
        let yy = other.normal_mass.recip();
        let det = xx * yy - cross * cross;
        if cross >= 0. || cross * cross < 0.16 * xx * yy || det < 1e-12 * xx * yy {
            return;
        }
        let bx = self.rebound - self.relative(motion).dot(self.hit.normal)
            + xx * self.push
            + cross * other.push;
        let by = other.rebound - other.relative(motion).dot(other.hit.normal)
            + yy * other.push
            + cross * self.push;
        // Enumerate active sets, testing a zero row for separation.
        let (x, y) = if bx <= 0. && by <= 0. {
            (0., 0.)
        } else if bx > 0. && by * xx <= bx * cross {
            (bx / xx, 0.)
        } else if by > 0. && bx * yy <= by * cross {
            (0., by / yy)
        } else {
            ((bx * yy - by * cross) / det, (by * xx - bx * cross) / det)
        };
        let dx = self.hit.normal * (x - self.push);
        let dy = other.hit.normal * (y - other.push);
        // Vibration can saturate during impact. Test the *sum* at
        // the shared body, including any withdrawal of earlier load.
        let mut net = 0.;
        for (row, impulse) in [(&*self, dx), (&*other, dy)] {
            let i = usize::from(row.ids[1] == shared);
            let outward = if i == 0 { impulse } else { impulse * -1. };
            if !motion[row.ids[1 - i]]
                .mode
                .unchanged(row.axes[1 - i].dot(outward))
            {
                return;
            }
            net -= row.axes[i].dot(outward);
        }
        if !motion[shared].mode.unchanged(net) {
            return;
        }
        self.apply(motion, dx);
        other.apply(motion, dy);
        self.push = x;
        other.push = y;
        // The next scalar pass reprojects both friction disks.
    }

    /// A light fragment trapped between much heavier supports slows
    /// sequential projection to the mass ratio. Add one scalar direction
    /// through two loaded contacts. Equal, collinear pushes cancel both
    /// linear and angular impulse on the spacer, even off center.
    fn transmit(&mut self, other: &mut Self, shared: usize, motion: &mut [Motion]) {
        let i = usize::from(self.ids[1] == shared);
        let j = usize::from(other.ids[1] == shared);
        let one = &motion[self.ids[1 - i]];
        let two = &motion[other.ids[1 - j]];
        let inverse = one.inv_mass + two.inv_mass;
        if inverse == 0.
            || motion[shared].inv_mass <= 32. * inverse
            || self.push <= 0.
            || other.push <= 0.
        {
            return;
        }
        // i and j are the spacer sides. On the outside bodies the
        // extra impulses point along d and -d respectively.
        let arms = [self.hit.arm_a, self.hit.arm_b];
        let feet = [other.hit.arm_a, other.hit.arm_b];
        let line = arms[i] - feet[j];
        if line.dot(line) < 1e-12 {
            return;
        }
        let d = line.normalized();
        let top = if i == 0 { d } else { d * -1. };
        let bottom = if j == 1 { d } else { d * -1. };
        let a = top.dot(self.hit.normal);
        let b = bottom.dot(other.hit.normal);
        // Both additions must lie in their respective friction cones.
        if a <= 0.
            || b <= 0.
            || a * a * (1. + self.grip * self.grip) < 1.
            || b * b * (1. + other.grip * other.grip) < 1.
        {
            return;
        }
        // A sideways scrape can project onto the line even when both
        // normal constraints are satisfied. Only accelerate convergence
        // when at least 90% of this speed is explained by compression.
        let v = self.relative(motion);
        let w = other.relative(motion);
        let closing = -v.dot(self.hit.normal) / a - w.dot(other.hit.normal) / b;
        let speed = -v.dot(top) - w.dot(bottom);
        if speed <= CLOSING || closing < 0.9 * speed || self.rebound < 0. || other.rebound < 0. {
            return;
        }
        let axis = self.axes[1 - i];
        let lower = other.axes[1 - j];
        // Only the outside bodies contribute rigid compliance. The
        // internal velocity field on the spacer can still do work
        // through the difference between its surface velocities.
        let k = normal_step(
            speed,
            (one.compliance(arms[1 - i], d, axis).0 + two.compliance(feet[1 - j], d, lower).0)
                .recip(),
            [
                (one.mode, axis.dot(d)),
                (two.mode, -lower.dot(d)),
                (motion[shared].mode, (other.axes[j] - self.axes[i]).dot(d)),
            ],
        );
        for (row, dir, cos) in [(self, top, a), (other, bottom, b)] {
            row.push += k * cos;
            row.slide = row.slide + (dir - row.hit.normal * cos) * k;
            row.apply(motion, dir * k);
        }
    }

    fn apply(&self, motion: &mut [Motion], impulse: Vec3) {
        let [a, b] = self.ids;
        motion[a].apply(self.hit.arm_a, self.axes[0], impulse * -1.);
        motion[b].apply(self.hit.arm_b, self.axes[1], impulse);
    }

    fn normal_impulse(&self, motion: &[Motion], speed: f64) -> f64 {
        let [a, b] = self.ids;
        let n = self.hit.normal;
        normal_step(
            speed,
            self.normal_mass,
            [
                (motion[a].mode, -self.axes[0].dot(n)),
                (motion[b].mode, self.axes[1].dot(n)),
            ],
        )
    }

    /// A mechanism uses explicit joints. Its contacts never couple to a
    /// shell vibration mode or a prescribed slip velocity. Keep the same
    /// projection order and friction law, skipping the unused coordinates.
    pub(super) fn project_rigid(&mut self, motion: &mut [Motion]) -> bool {
        debug_assert_eq!(self.axes, [Vec3::ZERO; 2]);
        debug_assert_eq!(self.drive, Vec3::ZERO);
        debug_assert!(self.ids.iter().all(|&i| !motion[i].mode.active()));
        self.project::<true>(motion)
    }

    fn project<const RIGID: bool>(&mut self, motion: &mut [Motion]) -> bool {
        let [a, b] = self.ids;
        let n = self.hit.normal;
        let relative = |state: &[Motion]| {
            if RIGID {
                (state[b].vel + state[b].spin.cross(self.hit.arm_b))
                    - (state[a].vel + state[a].spin.cross(self.hit.arm_a))
            } else {
                self.relative(state)
            }
        };
        let apply = |state: &mut [Motion], impulse: Vec3| {
            if RIGID {
                if state[a].inv_mass > 0. {
                    state[a].apply_rigid(self.hit.arm_a, impulse * -1.);
                }
                if state[b].inv_mass > 0. {
                    state[b].apply_rigid(self.hit.arm_b, impulse);
                }
            } else {
                self.apply(state, impulse);
            }
        };

        let vn = relative(motion).dot(n);
        // Normal compliance is positive even at a mode limit.
        // An unloaded, separating row cannot generate friction.
        if vn >= self.rebound && self.push == 0. && self.slide == Vec3::ZERO {
            return true;
        }
        let step = if RIGID {
            (self.rebound - vn) * self.normal_mass
        } else {
            self.normal_impulse(motion, self.rebound - vn)
        };
        let push = (self.push + step).max(0.);
        let mut dp = push - self.push;
        apply(motion, n * dp);
        let slide = friction(
            self.slide,
            relative(motion),
            n,
            self.tangent_mass,
            self.grip * push,
        );
        let mut ds = slide - self.slide;
        apply(motion, ds);
        // On a sliding, off-center hit the tangential impulse can
        // change normal speed more than the normal impulse did. A
        // full step may then alternate between a push and no contact.
        // Interpolate the combined update across that sign change.
        // Both accumulated endpoints satisfy the Coulomb cone, hence
        // so does any convex combination. This is exact for rigid rows
        // and a safeguarded secant step for saturating vibration modes.
        // Only damp friction changes tied to the normal load. An
        // independent change in slip direction must still converge,
        // even when the normal correction is already negligible.
        if dp != 0.
            && ds.dot(ds) <= (self.grip * dp).powi(2) * (1. + 1e-10)
            && self.slide.dot(self.slide) <= (self.grip * self.push).powi(2) * (1. + 1e-10)
        {
            let residual = vn - self.rebound;
            let next = relative(motion).dot(n) - self.rebound;
            if residual * next < 0. && next.abs() > 0.5 * residual.abs() {
                let fraction = residual / (residual - next);
                apply(motion, (n * dp + ds) * (fraction - 1.));
                dp *= fraction;
                ds = ds * fraction;
                self.push += dp;
                self.slide = self.slide + ds;
                return super::impulse::settled(dp, ds, self.normal_mass, self.tangent_mass);
            }
        }
        self.push = push;
        self.slide = slide;
        super::impulse::settled(dp, ds, self.normal_mass, self.tangent_mass)
    }
}

#[derive(Default)]
struct Account {
    parent: usize,
    loss: super::impulse::Loss,
}

impl Account {
    fn root(accounts: &mut [Self], mut i: usize) -> usize {
        while accounts[i].parent != i {
            let parent = accounts[i].parent;
            accounts[i].parent = accounts[parent].parent;
            i = accounts[i].parent;
        }
        i
    }

    fn connect(rows: &[Constraint], count: usize, accounts: &mut Vec<Self>) {
        accounts.clear();
        accounts.extend((0..count).map(|i| Self {
            parent: i,
            ..Self::default()
        }));
        for c in rows {
            let [a, b] = c.ids.map(|i| Self::root(accounts, i));
            if a != b {
                accounts[a.max(b)].parent = a.min(b);
            }
        }
    }

    // Prescribed moving supports participate through *relative* work.
    // A ground row is private to its moving body, so unrelated impacts
    // on the same planet cannot subsidize one another.
    fn settle(rows: &mut [Constraint], motion: &[Motion], accounts: &mut Vec<Self>) {
        Self::connect(rows, motion.len(), accounts);
        for c in rows.iter_mut() {
            let root = Self::root(accounts, c.ids[0]);
            let mid = c.mean_for_work(motion);
            let signed = -c.impulse().dot(mid);
            accounts[root].loss.add(signed);
            c.loss = signed.max(0.);
        }
        for c in rows {
            let root = Self::root(accounts, c.ids[0]);
            c.loss *= accounts[root].loss.scale();
        }
    }
}

fn solve(
    rows: &mut [Constraint],
    motion: &mut [Motion],
    iterations: usize,
    accounts: &mut Vec<Account>,
) {
    velocities(rows, motion, iterations, accounts);
    Account::settle(rows, motion, accounts);
}

fn velocities(
    rows: &mut [Constraint],
    motion: &mut [Motion],
    iterations: usize,
    accounts: &mut Vec<Account>,
) {
    if !iterate::<false>(rows, motion, iterations, accounts)
        && rows.len() > 1
        && rows
            .iter()
            .any(|r| r.rebound.min(0.) - r.relative(motion).dot(r.hit.normal) > CLOSING)
    {
        compress::<true>(rows, motion, |_| true);
    }
}

/// In a tight corner, friction on a later contact can drive an earlier
/// one closed even after the coupled iteration budget. Finish only the
/// unilateral speed limits. For each such projection the normal speed
/// rises from a negative value to at most zero, so relative work cannot
/// be positive. Holding the tangent impulse fixed while increasing
/// pressure keeps it inside the friction cone. Never repeat restitution.
pub(super) fn finish_compression(
    rows: &mut [Constraint],
    motion: &mut [Motion],
    stops: impl FnMut(&mut [Motion]) -> bool,
) {
    // A mechanism has additional unilateral rows in the stop callback.
    // Only the scalar path can check all of these constraints together.
    compress::<false>(rows, motion, stops);
}

fn compress<const FREE: bool>(
    rows: &mut [Constraint],
    motion: &mut [Motion],
    mut stops: impl FnMut(&mut [Motion]) -> bool,
) {
    // A local pass over the constraints is much cheaper than advancing
    // all vehicles again at the same epoch. Keep a finite bound even
    // for an unsatisfiable set of prescribed drives.
    for pass in 0..128 {
        // Give ordinary contacts another full set of normal passes
        // first. Only a persistent approach above CLOSING needs a block.
        if FREE && pass == 16 && contact_block::resolve(rows, motion) {
            return;
        }
        let mut clear = stops(motion);
        for row in &mut *rows {
            let n = row.hit.normal;
            // Negative targets let a previous support spend its gap.
            let speed = row.rebound.min(0.) - row.relative(motion).dot(n);
            if speed <= contact_block::SETTLED {
                continue;
            }
            let k = row.normal_impulse(motion, speed);
            row.apply(motion, n * k);
            row.push += k;
            clear = false;
        }
        if clear {
            return;
        }
    }
    // An almost settled row can close faster again as load moves to
    // another face. Check the actual final speeds at budget exhaustion.
    if FREE {
        contact_block::resolve(rows, motion);
    }
}

fn iterate<const POSITION: bool>(
    rows: &mut [Constraint],
    motion: &mut [Motion],
    iterations: usize,
    accounts: &mut Vec<Account>,
) -> bool {
    for pass in 0..iterations {
        if pass == 2 && rows.len() > 1 {
            // Only after two full passes have failed to settle. One
            // previous row per body keeps this extra pass linear. Reuse
            // the accounting scratch before building connected groups.
            accounts.clear();
            accounts.resize_with(motion.len(), || Account {
                parent: usize::MAX,
                ..Default::default()
            });
            for i in 0..rows.len() {
                let (previous, next) = rows.split_at_mut(i);
                let row = &mut next[0];
                for id in row.ids {
                    if motion[id].inv_mass == 0. {
                        continue;
                    }
                    // Floor rows come last and are contiguous per body.
                    // Try each foot against the last vehicle contact.
                    // Preserve the original normal block on the first.
                    let last = accounts[id].parent;
                    let floor = !POSITION && motion[row.ids[0]].inv_mass == 0.;
                    let first = previous.last().is_none_or(|c| c.ids != row.ids);
                    if let Some(other) = previous.get_mut(last) {
                        if !POSITION && row.ids != other.ids {
                            other.transmit(row, id, motion);
                        }
                        if !floor || first {
                            row.oppose(other, id, motion);
                        }
                    }
                    if !floor {
                        accounts[id].parent = i;
                    }
                }
            }
        }
        let mut quiet = true;
        for c in rows.iter_mut() {
            if POSITION {
                let [a, b] = c.ids;
                let n = c.hit.normal;
                let residual = c.rebound - (motion[b].vel - motion[a].vel).dot(n);
                let push = (c.push + c.normal_mass * residual).max(0.);
                let change = push - c.push;
                motion[a].vel = motion[a].vel - n * (change * motion[a].inv_mass);
                motion[b].vel = motion[b].vel + n * (change * motion[b].inv_mass);
                c.push = push;
                quiet &= change.abs() <= 1e-8 * c.normal_mass;
            } else {
                let [a, b] = c.ids;
                quiet &= if !motion[a].mode.active()
                    && !motion[b].mode.active()
                    && c.drive == Vec3::ZERO
                {
                    c.project_rigid(motion)
                } else {
                    c.project::<false>(motion)
                };
            }
        }
        if quiet {
            return true;
        }
    }
    false
}

/// With too little clearance, translating a body away from one wall
/// drives it farther through the other wall of the same assembly. The
/// two unilateral rows then have no solution. Split only the excess
/// over the available space evenly. This is the translation with the
/// smallest worst overlap. Keep the velocity and damage solves intact.
fn center_wedges(pair: &mut [Constraint]) {
    // Inspect up to three distinct compression axes per body pair,
    // keeping cost linear even in a dense pile. Other directions keep
    // their ordinary unilateral limits. Opposite means parallel within
    // rotation roundoff, not the sloping faces of a taper.
    const PARALLEL: f64 = 1. - 1e-12;
    let mut seen = [Vec3::ZERO; 3];
    let mut used = 0;
    for i in 0..pair.len() {
        let n = pair[i].hit.normal;
        if pair[i].hit.penetration <= SLOP
            || seen[..used].iter().any(|v| v.dot(n).abs() >= PARALLEL)
        {
            continue;
        }
        let mut front = pair[i].hit.penetration;
        let mut back = f64::NEG_INFINITY;
        for c in &*pair {
            let dot = n.dot(c.hit.normal);
            let depth = c.hit.penetration;
            if dot >= PARALLEL {
                front = front.max(depth);
            } else if dot <= -PARALLEL && depth >= 0. {
                back = back.max(depth);
            }
        }
        if front + back > 2. * SLOP {
            let correction = ((front - back) * 0.5).clamp(-0.1, 0.1);
            for c in &mut *pair {
                let dot = n.dot(c.hit.normal);
                if dot.abs() >= PARALLEL && c.hit.penetration >= 0. {
                    c.rebound = c
                        .rebound
                        .min(if dot > 0. { correction } else { -correction });
                }
            }
        }
        seen[used] = n;
        used += 1;
        if used == seen.len() {
            break;
        }
    }
}

/// All solids on the same body share the departure from the chord.
/// Keep it per body so shared gravity cancels before the pair bounds.
#[derive(Default, Clone)]
struct BodySweep {
    origin: Vec3,
    extent: Vec3,
    solids: Range<usize>,
    bend: Vec3,
    free: Option<swing::FreeTurn>,
    drift: Vec3,
    burn: Vec3,
    air_dv: Option<Vec3>,
    projected: bool,
    folded: bool,
    unloads: bool,
    // Upper bound on the instantaneous displacement of any surface.
    flex_jump: f64,
    excursion: f64,
}

impl BodySweep {
    // Match both endpoint velocities. With u = t/dt the correction
    // to the chord is t (1-u) [drift - u C + u (1-u) Q].
    fn drag_fit(drift: Vec3, change: Vec3, dt: f64) -> ([Vec3; 2], f64) {
        let cubic = drift * 2. + change;
        let square = cubic.dot(cubic);
        // The cubic term peaks at 4/27 of dt * |C|.
        if square * dt * dt <= (6.75 * encounter::LINK_SKIN).powi(2) {
            return ([Vec3::ZERO; 2], dt);
        }
        // For dv/dt = -k v² and x = k v₀ dt, drift ≈ v₀ x/2,
        // C ≈ v₀ x²/3 and Q ≈ -v₀ x³/4. Estimate x along the
        // deceleration, and bound the correction for other forces.
        let along = drift.dot(cubic);
        let ratio = if along > 0. {
            (along / drift.dot(drift)).min(0.125)
        } else {
            0.
        };
        let quartic = cubic * (-1.125 * ratio);
        let mut limit = dt;
        if dt > SHORT_IMPACT {
            // The leading midpoint error of the cubic alone is about
            // 9/128 dt |C|²/|drift|. Aim below half a skin per body.
            // This estimate only sets the step, never clears a pair.
            let high = dt * square;
            let low = 5. * encounter::TOL * drift.len();
            if high > low {
                limit = (dt * 0.95 * (low / high).sqrt().sqrt()).max(SHORT_IMPACT);
            }
        }
        ([cubic, quartic], limit)
    }

    fn drag_reversal(
        &self,
        other: &Self,
        d: Vec3,
        dv: Vec3,
        axes: [Vec3; 2],
        solids: &[Proxy],
        dt: f64,
    ) -> Option<([Vec3; 2], f64)> {
        let (a, b) = (self.air_dv?, other.air_dv?);
        let speed2 = dv.dot(dv);
        if speed2 * dt * dt <= encounter::LINK_SKIN.powi(2) {
            return None;
        }
        // Extrapolate to the same control tick even on a short prefix.
        let change = b - a;
        let braking = dv.dot(d) < 0. && -change.dot(dv) * CONTROL_DT >= speed2 * dt;
        // A slide across a flat cap can be faster than the closing
        // motion. The centres can already be moving apart at first
        // touch. Test both stack axes as well as the full velocity.
        let axial = |axis: Vec3| {
            let speed = axis.dot(dv);
            if speed.abs() * dt <= encounter::LINK_SKIN
                || axis.dot(d) * speed >= 0.
                || -axis.dot(change) * speed * CONTROL_DT < speed * speed * dt
            {
                return false;
            }
            // The extra fit models translation between facing caps.
            // A turn or a ground kick can also reverse the projection
            // when the hulls overlap along this axis or are too far
            // apart to slide together. Leave those casts unchanged.
            let reach = |s: &BodySweep, n: Vec3| {
                solids[s.solids.clone()]
                    .iter()
                    .map(|p| p.path.piece.support(n).dot(n))
                    .fold(f64::NEG_INFINITY, f64::max)
            };
            let n = axis * -speed.signum();
            let gap = n.dot(d) - reach(self, n) - reach(other, n * -1.);
            gap > 0. && gap <= speed.abs() * CONTROL_DT + encounter::TOL
        };
        if !braking && !axes.into_iter().any(axial) {
            return None;
        }
        let ([c, q], left) = Self::drag_fit(self.drift, a, dt);
        let ([u, v], right) = Self::drag_fit(other.drift, b, dt);
        Some(([u - c, v - q], left.min(right)))
    }

    // In vacuum a steady engine's acceleration rises as it loses fuel.
    // Estimate jerk * dt² / 6 for the cubic sweep from the change in F/m.
    // The ship records its delivered delta-v including gimbal deflection.
    // Detached engines keep their release settings and neutral gimbals.
    fn burn_curve(
        id: usize,
        start: &Flight,
        end: &Flight,
        old: &View<'_>,
        new: &View<'_>,
        dt: f64,
    ) -> Vec3 {
        let (m0, m1) = (old.props.mass, new.props.mass);
        if m0 <= m1 || old.thrust <= 0. || old.body != new.body {
            return Vec3::ZERO;
        }
        let surface = (old.body.radius() + old.body.atmosphere()).powi(2);
        let outside = |p: Vec3, t: f64| {
            let r = p - old.body.position(t);
            r.dot(r) > surface
        };
        if !outside(old.pos, start.time) || !outside(new.pos, end.time) {
            return Vec3::ZERO;
        }
        let dm = m0 - m1;
        if let Some(ship) = start.ship(id) {
            let dv = end.ship(id).unwrap().thrust_delta_v - ship.thrust_delta_v;
            dv * (dm / (3. * (m0 + m1)))
        } else {
            let impulse = start.piece(id).thrust_force() * dt;
            impulse * (dm / (6. * m0 * m1))
        }
    }

    // Combine the same start-centred intervals used by Proxy::overlaps.
    // Keep centres separate from offsets for precision far from the origin.
    #[inline]
    fn outside(&self, other: &Self) -> bool {
        let d = other.origin - self.origin;
        let h = self.extent + other.extent;
        d.x.abs() > h.x || d.y.abs() > h.y || d.z.abs() > h.z
    }
}

struct Proxy {
    path: Path,
    sag: f64,
    feature: ContactFeature,
    swinging: bool,
    vibrating: bool,
    slot: usize,
    center: Vec3,
    radius: f64,
    half: Vec3,
    rotation_speed: f64,
}

enum SweepPlan<'a> {
    Clear,
    Curved,
    Uniform(UniformSweep<'a>),
}

// Repeated close approaches amortize a second projection test in
// dense groups. Small groups seldom reuse enough planes to pay for it.
const DENSE_PAIRS: usize = 10;

impl Proxy {
    fn approach<'a>(
        &'a self,
        other: &'a Self,
        [dt, translation, travel]: [f64; 3],
        previous: &[Loaded],
        initial: impl FnOnce(Touch) -> Vec3,
    ) -> SweepPlan<'a> {
        if self.swinging || other.swinging || self.vibrating || other.vibrating {
            return SweepPlan::Curved;
        }
        let mut sweep = UniformSweep::new(&self.path, &other.path);
        let error = self.sag + other.sag + translation;
        if error <= encounter::TOL {
            return SweepPlan::Uniform(sweep);
        }
        if error > 0.5 * SLOP {
            return SweepPlan::Curved;
        }
        // Within half the admitted support slop keep a loaded pair in
        // the ordinary manifold. Two adjoining surfaces must not start
        // alternating new impacts as they carry the same sliding load.
        if previous
            .iter()
            .any(|p| p.features == [self.feature, other.feature])
        {
            return SweepPlan::Uniform(sweep);
        }
        let (h, gap) = match sweep.start() {
            encounter::Proximity::Near(h, gap) => (h, gap),
            // Travel bounds the relative translation, both tip arcs
            // and the full deviation from the chord over this trial.
            encounter::Proximity::Apart(lower) if lower > travel + encounter::SUPPORT_BAND => {
                return SweepPlan::Clear;
            }
            encounter::Proximity::Apart(_) => return SweepPlan::Curved,
        };
        if gap <= 0.
            || (!previous.is_empty()
                && gap <= encounter::GRAZE_GAP
                && error <= encounter::GRAZE_GAP)
        {
            return SweepPlan::Uniform(sweep);
        }
        // Never drop a new strike on the evidence of the initial gap
        // alone. Only a slow approach that actually reaches the final
        // contact patch can use the endpoint support path.
        // Bulk spin can be high even when this pair of surfaces
        // touch near the rotation axis. Use the witness velocity.
        let [a, b] = sweep.paths();
        if initial(h).dot(h.normal) < -CLOSING
            || !matches!(encounter::sweep(a.at(dt), b.at(dt), 0.), Cast::Hit(last) if h.normal.dot(last.normal)>0.995)
        {
            SweepPlan::Curved
        } else {
            SweepPlan::Uniform(sweep)
        }
    }

    // Bound translation and rotation independently along each axis.
    // Preserve the full neighbour band for resting constraints.
    #[inline]
    fn overlaps(&self, other: &Self, delta: Vec3, drift: Vec3, dt: f64, deviation: f64) -> bool {
        let margin =
            (self.rotation_speed + other.rotation_speed) * dt + encounter::SUPPORT_BAND + deviation;
        self.bounds_overlap(other, delta, drift, dt, margin)
    }

    // For a pulse spanning multiple material steps use the bulk
    // chord. The measured motion covers both the fitting and the
    // shift of the local mass centre. Do not count the fitting's
    // change of pose a second time as a rotation of the entire body.
    fn envelope(&self, body: &View<'_>, sweep: &BodySweep, dt: f64) -> (Vec3, f64) {
        if sweep.excursion == 0. {
            return (self.path.velocity, self.rotation_speed * dt + self.sag);
        }
        let spin = body.spin.len() + 2. * sweep.bend.len();
        let r = body.hull.radius(body.props.center);
        let speed = spin * r
            + if self.swinging {
                gear::LINK_SPEED * body.hull.linkage(self.slot).scale
            } else {
                0.
            };
        (body.vel - sweep.drift, speed * dt + 2. * sweep.excursion)
    }

    #[inline]
    fn bounds_overlap(&self, other: &Self, delta: Vec3, drift: Vec3, dt: f64, margin: f64) -> bool {
        let half = self.half + other.half;
        delta.x.abs() <= half.x + margin + drift.x.abs() * dt
            && delta.y.abs() <= half.y + margin + drift.y.abs() * dt
            && delta.z.abs() <= half.z + margin + drift.z.abs() * dt
    }
}

/// A sliding rim can change its nearest face at a corner. If it is
/// still touching, use the shallower of the two separating translations
/// when both contact speed and depth are small. A thin plate crossed
/// completely (or touched on the opposite face) still needs its cast.
fn slide_end(a: Path, b: Path, h: Touch, relative: Vec3, dt: f64) -> Option<Touch> {
    let Cast::Hit(last) = encounter::sweep(a, b, 0.) else {
        return None;
    };
    let align = h.normal.dot(last.normal);
    if align > 0.95 {
        return Some(last);
    }
    if align < -0.25 || relative.dot(relative) * dt * dt > 0.0005_f64.powi(2) {
        return None;
    }
    let depth = a.overlap(b, h.normal);
    let nearest = if depth < last.penetration {
        Touch {
            normal: h.normal,
            penetration: depth.max(0.),
            ..last
        }
    } else {
        last
    };
    (nearest.penetration <= 0.0005).then_some(nearest)
}

/// A ground correction can slide a resting pair apart, no matter how
/// short the trial. For a uniform cast, any separating axis must gain
/// at least the initial penetration. If rotation can supply less than
/// half of that, translation along this axis necessarily outpaces any
/// rotation back into contact. Require a verified gap on the original
/// side, so crossing a thin piece still triggers refinement.
fn projected_exit(a: Path, b: Path, first: Touch, bend: f64) -> bool {
    if first.penetration <= 2. * bend + encounter::TOL {
        return false;
    }
    let (normal, gap) = a.support_plane(b, first.normal);
    gap > encounter::TOL && normal.dot(first.normal) > 0.
}

// Below this normal speed a held contact can follow its face to the
// end of the step. A faster approach needs an immediate impulse.
const CLOSING: f64 = 0.025;
// Position error allowed on resting or sliding supports, in metres.
const SLOP: f64 = 0.00005;
// An open gap of SLOP can close over this interval below CLOSING.
const SHORT_IMPACT: f64 = CONTROL_DT / 8.;
const FLEX_INTERVAL: f64 = 1e-6;

/// A small displacement does not imply persistent support. A thin feature
/// can enter and leave the contact band entirely within one slow step.
/// Reserve the wider tolerance for existing, slowly closing contacts.
fn first_contact(
    pair: &UniformSweep<'_>,
    [dt, until]: [f64; 2],
    slow: bool,
    prior: impl FnOnce() -> Option<Vec3>,
    initial: impl Fn(Touch) -> Vec3,
    end: impl Fn(Touch) -> Vec3,
) -> Cast {
    let [a, b] = pair.paths();
    let sweep = |skin| pair.cast(until, skin);
    let candidate = sweep(if slow {
        encounter::SUPPORT_BAND
    } else {
        encounter::TOL
    });
    let Cast::Hit(h) = candidate else {
        return candidate;
    };
    let relative = initial(h);
    // A sliding rail can cross the contact tolerance repeatedly over
    // a few micrometres of travel. Follow the same face to the endpoint.
    if relative.dot(h.normal) >= -CLOSING
        && (h.time == 0.
            || relative.len() * h.time < 0.0005
            || encounter::support(*a, *b, encounter::SUPPORT_BAND)
                .is_some_and(|(start, _)| start.normal.dot(h.normal) > 0.995))
        && let Some(last) = slide_end(a.at(dt), b.at(dt), h, relative, dt)
    {
        if until < dt || (end(last).dot(last.normal) >= -1e-5 && last.penetration <= SLOP) {
            return Cast::Clear;
        }
        return Cast::Hit(Touch { time: dt, ..last });
    }
    let exact = if slow {
        sweep(encounter::TOL)
    } else {
        candidate
    };
    let Cast::Hit(hit) = exact else { return exact };
    let closing = -(b.velocity - a.velocity + b.spin.cross(hit.arm_b) - a.spin.cross(hit.arm_a))
        .dot(hit.normal);
    // A load can turn the local normal fast enough for its initial
    // chord to close while the actual face slides away. Only a recent
    // pressure on these faces or an adjoining ring can qualify. Keep a fast approach,
    // another face or any unresolved depth on the normal impact path.
    if hit.time < dt
        && dt < SHORT_IMPACT
        && closing * dt < SLOP
        && initial(hit).dot(hit.normal) >= -CLOSING
        && prior().is_some_and(|n| n.dot(hit.normal) > 0.995)
        && let Some((first, last)) = encounter::graze(*a, *b, hit.normal, dt, SLOP, true)
        && initial(first).dot(first.normal) >= -CLOSING
    {
        let speed = end(last).dot(last.normal);
        if speed > 0. {
            return Cast::Clear;
        }
        // A loaded face can open and close repeatedly by fractions of
        // a micrometre as the normal turns. Its whole chord is inside
        // the support tolerance. Keep the real gap in the shared solve.
        if hit.time > 0. && speed >= -CLOSING && last.penetration >= -encounter::GRAZE_GAP {
            return if until < dt {
                Cast::Clear
            } else {
                Cast::Hit(last)
            };
        }
    }
    if hit.time == 0. && initial(hit).dot(hit.normal) >= -CLOSING {
        // Acceleration can drive two touching parts right through
        // each other. Subdivide until there is an endpoint to support.
        return if closing > CLOSING {
            Cast::Unresolved(0.)
        } else {
            Cast::Clear
        };
    }
    // An accelerating graze can bring a trial chord just inside the
    // tolerance while the actual surfaces are already separating.
    // Keep the short event unless both endpoints are opening on the
    // same face and the entire chord stays within support tolerance.
    if hit.time > 0.
        && hit.time < dt / 16.
        && closing * dt < SLOP
        && initial(hit).dot(hit.normal) > 0.
        && let Some((first, last)) = encounter::graze(*a, *b, hit.normal, dt, SLOP, false)
        && initial(first).dot(first.normal) > 0.
        && end(last).dot(last.normal) > 0.
    {
        return Cast::Clear;
    }
    // A tangent counts geometrically but has no closing speed.
    if hit.time > 0. && closing <= 1e-7 && hit.penetration == 0. {
        return Cast::Clear;
    }
    exact
}

/// The normal travel of a loaded slider must fit in the support band.
/// Keep direct approaches and opening surfaces on the ordinary hit path.
fn sliding_support(
    a: Path,
    b: Path,
    hit: Touch,
    dt: f64,
    relative: Vec3,
    end: impl Fn(Touch) -> Vec3,
) -> Option<Touch> {
    const SPEED: f64 = 0.20;
    let vn = -relative.dot(hit.normal);
    if !(CLOSING..SPEED).contains(&vn)
        || vn * dt > encounter::SUPPORT_BAND
        || relative.dot(relative) <= 4. * vn * vn
    {
        return None;
    }
    let last = encounter::bounded_slide(a, b, hit, dt)?;
    (-SPEED..0.)
        .contains(&end(last).dot(last.normal))
        .then_some(last)
}

#[derive(Default)]
pub(super) struct Workspace {
    // Gentle contact can transfer momentum below the impact log's
    // 0.25 m/s threshold. Test the first actual load in that case.
    #[cfg(test)]
    first_push: Option<f64>,
    // Writer-side output at first contact. The HUD summary may select
    // just one of several simultaneous pairs and evolve during compression.
    pub(super) starts: Vec<Collision>,
    pub(super) beam_surfaces: Vec<super::beam::Surface>,
    #[cfg(test)]
    pub(super) stage_balance: Option<Box<StageBalance>>,
    index: intercept::Index,
    stats: EncounterStats,
    trial: Option<Box<Flight>>,
    spare: Option<Box<Flight>>,
    reserved: Option<PilotPath>,
    local_piece: Vec<Debris>,
    local_ship: Vec<Companion>,
    factors: [crate::craft::structure::PressureFactor; 2],
    tracks: Vec<Track>,
    pairs: Vec<[usize; 2]>,
    participants: Slots,
    sweeps: Vec<BodySweep>,
    has_fold: bool,
    solids: Vec<Proxy>,
    contacts: Vec<Constraint>,
    blows: Vec<contact::Blow>,
    folding: contact::FoldTrial,
    // Sorted body pairs that exerted pressure at this instant.
    loaded: Vec<Loaded>,
    // Earlier pressure in this advance is used only for carrying loads.
    // A fresh cast still sees just the immediately preceding contact.
    pressures: Vec<Loaded>,
    accounts: Vec<Account>,
    motion: Vec<Motion>,
    frames: Vec<manifold::Frame>,
    rest_nodes: Vec<rest::Node>,
    motors: gear_load::Motors,
}

impl std::fmt::Debug for Workspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workspace").finish_non_exhaustive()
    }
}

// A checkpoint needs the accepted coast window. A trial cannot
// recursively clone its own scratch or revive a retired work buffer.
impl serde::Serialize for Workspace {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.index.serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for Workspace {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self {
            index: intercept::Index::deserialize(deserializer)?,
            ..Self::default()
        })
    }
}

impl Clone for Workspace {
    fn clone(&self) -> Self {
        let mut copy = Self::default();
        copy.clone_from(self);
        copy
    }
    fn clone_from(&mut self, source: &Self) {
        self.index.copy_clearance(&source.index);
        self.starts.clear();
    }
}

impl Workspace {
    fn candidates(&mut self, world: &Flight, dt: f64) {
        self.build_tracks(world, dt);
        self.broad_phase(dt);
        self.pairs.retain(|&[a, b]| !world.joined_pair(a, b));
    }

    fn build_tracks(&mut self, world: &Flight, dt: f64) {
        self.stats.batches += 1;
        self.tracks.clear();
        self.pairs.clear();
        for id in 0..world.body_count() {
            // Launch clamps own a waiting ship until its first ignition.
            if world
                .ship(id)
                .is_some_and(|s| s.status == Status::Pad || s.pressure_loss())
            {
                continue;
            }
            let track = if id == 0
                && let Some(p) = &self.reserved
            {
                let pos = p.pos + p.vel * (world.time - p.start);
                Track::span(id, pos, p.vel, p.radius, dt, None)
            } else if id > 0
                && let Some(ship) = world.companions.get(id - 1)
                && let Some(track) = ship.inert_track(id, world.time, dt)
            {
                track
            } else {
                Track::new(id, &world.collider(id), world.time, dt)
            };
            self.tracks.push(track);
        }
    }

    fn broad_phase(&mut self, dt: f64) {
        let axis = intercept::sweep_axis(
            self.tracks
                .iter()
                .map(|t| (t.pos, t.pos + t.vel * dt, t.radius)),
        );
        if axis != 0 {
            for t in &mut self.tracks {
                let start = intercept::coordinate(t.pos, axis);
                let end = start + intercept::coordinate(t.vel, axis) * dt;
                t.left = start.min(end) - t.radius;
                t.right = start.max(end) + t.radius;
            }
        }
        self.tracks
            .sort_unstable_by(|a, b| a.left.total_cmp(&b.left).then(a.id.cmp(&b.id)));
        for (i, a) in self.tracks.iter().enumerate() {
            for b in &self.tracks[i + 1..] {
                if b.left > a.right {
                    break;
                }
                self.stats.swept_pairs += 1;
                if a.fixed.is_some() && a.fixed == b.fixed {
                    continue;
                }
                if sphere_window(b.pos - a.pos, b.vel - a.vel, a.radius + b.radius, dt).is_some() {
                    self.stats.candidates += 1;
                    self.pairs.push([a.id.min(b.id), a.id.max(b.id)]);
                }
            }
        }
        self.pairs.sort_unstable();
    }

    fn reset_proxies(&mut self, world: &Flight) {
        self.solids.clear();
        self.has_fold = false;
        self.sweeps.clear();
        self.sweeps.resize(world.body_count(), BodySweep::default());
    }

    #[inline]
    fn proxy(&mut self, id: usize, start: &Flight, end: &Flight, dt: f64) {
        if self.sweeps[id].solids.is_empty() {
            self.build_proxy(id, start, end, dt);
        }
    }

    fn build_proxy(&mut self, id: usize, start: &Flight, end: &Flight, dt: f64) {
        let old = start.collider(id);
        let new = end.collider(start.trial_id(end, id));
        let projected = new.hull.pushed_since(start.time);
        let collapse = new.hull.fold_center_since(start.time);
        self.has_fold |= collapse.is_some();
        let momentum = |f: &Flight| {
            let id = start.trial_id(f, id);
            if let Some(ship) = f.ship(id) {
                ship.angular_momentum()
            } else {
                f.piece(id).angular_momentum()
            }
        };
        let coast = dt > 0.
            && !projected
            && !old.rest
            && old.spin != Vec3::ZERO
            && new.coast.is_some()
            && momentum(start) == momentum(end);
        let elastic = |f: &Flight| {
            let id = start.trial_id(f, id);
            if let Some(ship) = f.ship(id) {
                !ship.ground.transmitting
                    && !ship.structure.vibrating()
                    && ship.stress.utilization <= 1.
            } else {
                f.piece(id).static_elastic()
            }
        };
        // With a static elastic response the entire step uses loads
        // evaluated at the start. Every positive prefix therefore ends
        // at the same local shape, even on a grazing approach.
        let static_flex = coast
            && start.time + FLEX_INTERVAL < end.time
            && new.coast.is_some_and(|c| c.epoch <= start.time)
            && !old.gear.requested()
            && !new.hull.poses().is_empty()
            && old.hull.poses() != new.hull.poses()
            && old.props.mass == new.props.mass
            && elastic(start)
            && elastic(end);
        let origin = if static_flex {
            new.props.center
        } else {
            old.props.center
        };
        let center = old.pos;
        let x = old.basis;
        let y = new.basis;
        let (velocity, spin, inv_dt) = if dt == 0. {
            // Preserve spin even in a snapshot. A rolling cylinder
            // needs the same contact geometry as in the moving cast.
            (old.vel, old.spin, 0.)
        } else {
            let shift = y.world(origin - collapse.unwrap_or(new.props.center));
            // Axis-angle log of the relative basis. Close-approach steps
            // bound the turn to a fraction of a radian.
            let skew = (x.right.cross(y.right)
                + x.nose.cross(y.nose)
                + x.right.cross(x.nose).cross(y.right.cross(y.nose)))
                * 0.5;
            let sin = skew.len();
            let inv_dt = dt.recip();
            let spin = if sin < 1e-11 {
                skew * inv_dt
            } else {
                skew * (sin.min(1.).asin() / (sin * dt))
            };
            ((new.pos - center + shift) * inv_dt, spin, inv_dt)
        };
        // A ground response moves the endpoint independently of any
        // smooth acceleration. Treat its position and angular correction
        // as part of the chord, never as a sudden continuous reversal.
        let bend = if projected {
            Vec3::ZERO
        } else {
            old.spin - spin
        };
        // The bulk turn integrates with the starting inertia. A new
        // elastic pose changes inertia only after that turn is complete.
        let vibrating = dt > 0.
            && !projected
            && new.coast.is_some()
            && (old.field.mode().active() || new.field.mode().active());
        let free = if coast
            && !vibrating
            && (static_flex
                || old.props.inertia == new.props.inertia && old.hull.poses() == new.hull.poses())
        {
            let final_spin = if static_flex {
                y.world(y.omega(momentum(start), old.props.inertia))
            } else {
                new.spin
            };
            swing::FreeTurn::new(&old, final_spin, momentum(start), spin, dt)
        } else {
            None
        };
        let (free_rate, deviation) = match &free {
            Some(swing::FreeTurn::Symmetric(_)) => (Some(old.spin.len()), 0.),
            Some(swing::FreeTurn::Asymmetric { speed, .. }) => (None, *speed),
            None => (None, bend.len()),
        };
        let [shift, turn] = if !projected && dt > 0. && !new.rest && new.coast.is_some() {
            new.hull.excursion
        } else {
            [0.; 2]
        };
        let mut excursion = shift;
        let mut flex_jump = 0_f64;
        let index = self.solids.len();
        let mut extent = Vec3::ZERO;
        for (index, s) in old.hull.solids().iter().enumerate() {
            let gear = if s.leg() {
                old.gears.at(s.slot)
            } else {
                Gear::Missing
            };
            if s.leg() && gear == Gear::Missing {
                continue;
            }
            let stroke = if dt > 0. && (gear.requested() || gear.blocked()) {
                gear.through(new.gears.at(s.slot), dt)
            } else {
                Gear::Missing
            };
            let old_pose = old.hull.pose(s.slot);
            let final_pose = if collapse.is_some() {
                new.hull.before_fold(old.hull, s.slot)
            } else {
                new.hull.pose(s.slot)
            };
            let shape = old.hull.member_piece(s, gear);
            if turn > 0. {
                let (p, r) = shape.bounds();
                let reach = (old_pose.point(p) - old.hull.member(s.slot).1).len()
                    + r
                    + if s.leg() {
                        gear::LINK_SPEED * dt * old.hull.linkage(s.slot).scale
                    } else {
                        0.
                    };
                excursion = excursion.max(shift + reach * turn);
            }
            let initial = if static_flex {
                let (p, r) = shape.bounds();
                let delta = (old_pose.point(p) - old.props.center) - (final_pose.point(p) - origin);
                // angle_to has magnitude 2 sin(θ/2). Multiplied by
                // the radius it bounds motion about this piece's center.
                flex_jump = flex_jump.max(delta.len() + r * old_pose.angle_to(final_pose).len());
                final_pose
            } else {
                old_pose
            };
            let piece = placed(shape, initial, origin, x);
            let (offset, radius) = piece.bounds();
            let mut path = Path {
                piece,
                center,
                velocity,
                spin,
            };
            let swinging = stroke.requested();
            if initial != final_pose || swinging {
                // Transport the exact end center of this piece, including
                // internal motion around an off-center fitting. The small
                // relative turn is superimposed on the bulk attitude arc.
                let turn = initial.angle_to(final_pose);
                let end_shape = if swinging {
                    old.hull.member_piece(s, stroke.after(dt))
                } else {
                    shape
                };
                let end_arm = y.world(final_pose.point(end_shape.bounds().0) - origin);
                path.spin = spin + x.world(turn) * inv_dt;
                // Sweep the fitting with the body. The linkage arc
                // itself is applied before that rotation at query time.
                let end_piece = if swinging {
                    placed(end_shape, initial, origin, x)
                } else {
                    piece
                };
                let rotated = Path {
                    piece: end_piece,
                    ..path
                }
                .at(dt)
                .piece
                .bounds()
                .0;
                path.velocity = velocity + (end_arm - rotated) * inv_dt;
            }
            // Tip arc length bounds the displacement of the piece center
            // from the center's tangent-free, purely translating path.
            let distance = offset.len();
            // The norm of omega stays constant in free precession,
            // even as the instantaneous spin axis changes.
            let (center_speed, angular_speed) = if let Some(rate) = free_rate {
                (rate * distance, rate)
            } else {
                (path.spin.cross(offset).len(), path.spin.len())
            };
            let speed = center_speed
                + if swinging {
                    gear::LINK_SPEED * old.hull.linkage(s.slot).scale
                } else {
                    0.
                };
            let radius = radius + speed * dt + 1e-7;
            // The endpoint chord of the rotation vector can miss the
            // interior by at most |bend| * dt / 4. Skip the curved
            // path when all points stay within the numerical skin.
            let arm = distance + radius;
            let flex = if vibrating {
                let (drift, turn) = old.flex_curve(new.field, s.slot);
                (drift.len() + turn.len() * arm) * dt * 0.25
            } else {
                0.
            };
            let sag = deviation * arm * dt * 0.25 + flex;
            let radius = radius + deviation * distance * dt * 0.25 + flex;
            let half = piece.half_extents();
            let rotation_speed = speed + radius * angular_speed;
            // Triangle inequality bounds relative translation by the sum
            // of the two absolute spans. Keep the full turn and arc error.
            let margin = rotation_speed * dt + sag;
            let cover = |s: f64, x: f64, h: f64, v: f64| s.max(x.abs() + h + v.abs() * dt + margin);
            extent.x = cover(extent.x, offset.x, half.x, path.velocity.x);
            extent.y = cover(extent.y, offset.y, half.y, path.velocity.y);
            extent.z = cover(extent.z, offset.z, half.z, path.velocity.z);
            self.solids.push(Proxy {
                path,
                sag,
                swinging,
                vibrating,
                feature: old.contact_feature(index, s.slot),
                slot: s.slot,
                center: offset,
                radius,
                half,
                rotation_speed,
            });
        }
        self.sweeps[id] = BodySweep {
            origin: center,
            extent,
            solids: index..self.solids.len(),
            bend,
            free,
            flex_jump,
            excursion,
            projected,
            air_dv: if !projected
                && collapse.is_none()
                && !old.rest
                && !new.rest
                && new.coast.is_none()
                && old.props.mass == new.props.mass
                && old.body == new.body
                && old.body.atmosphere() > 0.
                && end.time > start.time
                && dt > 0.
            {
                let r = old.pos - old.body.position(start.time);
                (r.dot(r) < (old.body.radius() + old.body.atmosphere()).powi(2))
                    .then_some(new.vel - old.vel)
            } else {
                None
            },
            folded: collapse.is_some(),
            // A static elastic deflection disappears on the first
            // unloaded step, regardless of the length of that step.
            unloads: !old.hull.poses().is_empty()
                && new.hull.poses().is_empty()
                && new.coast.is_some_and(|c| c.epoch == start.time),
            burn: if projected || dt == 0. {
                Vec3::ZERO
            } else {
                BodySweep::burn_curve(id, start, end, &old, &new, dt)
            },
            // The shape chord above carries all changes of local
            // origin. Only a fuel change moves the bulk reference
            // point. Counting a flex correction in the acceleration
            // would bow the path even as dt tends to zero.
            drift: if projected || dt == 0. {
                Vec3::ZERO
            } else {
                let mut travel = new.pos - center;
                if old.props.mass != new.props.mass {
                    travel = travel - new.hull.fuel_shift;
                }
                old.vel - travel * inv_dt
            },
        };
        let sweep = &mut self.sweeps[id];
        let cubic = sweep.air_dv.map_or(sweep.burn, |dv| sweep.drift * 2. + dv);
        // The individual bounds enclose the difference. Even with the
        // quartic, |C|·4/27 + |Q|/16 ≤ |C|/4 since |Q| ≤ |C|.
        // Keep the full support band on each side for roundoff.
        let pad =
            0.25 * dt * (sweep.drift.len() + cubic.len()) + encounter::SUPPORT_BAND + flex_jump;
        sweep.extent = extent + Vec3::new(pad, pad, pad);
    }

    // If an impact is already happening, separating rows touching the
    // same body can carry load immediately. Include them in the same
    // solve. A fresh static cast keeps the wider neighbour band out.
    fn simultaneous(&mut self, start: &Flight, end: &Flight, dt: f64) -> bool {
        self.contacts.clear();
        self.touching(start, end, dt, 0, None)
    }

    // Append the contacts at one pose. The two existing runs of rows
    // contain the direct casts and surviving supports respectively.
    // Keep their original impact times and witnesses.
    fn touching(
        &mut self,
        start: &Flight,
        end: &Flight,
        dt: f64,
        direct: usize,
        folded_since: Option<f64>,
    ) -> bool {
        let known = self.contacts.len();
        // first() already witnessed a closing contact on a positive span.
        // A snapshot needs its own witness at the current pose.
        let mut closing = dt > 0. || known != 0;
        for i in 0..self.pairs.len() {
            let ids = self.pairs[i];
            if let Some(t) = folded_since
                && !ids.iter().any(|&id| {
                    end.collider(start.trial_id(end, id))
                        .hull
                        .fold_center_since(t)
                        .is_some()
                })
            {
                continue;
            }
            let [a, b] = ids;
            self.proxy(a, start, end, dt);
            self.proxy(b, start, end, dt);
            let [one, two] = [&self.sweeps[a], &self.sweeps[b]];
            if one.outside(two) {
                continue;
            }
            let delta = two.origin - one.origin;
            let sides = [one, two].map(|s| &self.solids[s.solids.clone()]);
            let [left, right] = sweep_bounds::candidates(sides, delta, 0., 0.);
            for x in left {
                for y in right {
                    let d = delta + (y.center - x.center);
                    if d.dot(d) > (x.radius + y.radius).powi(2)
                        || !x.overlaps(y, d, Vec3::ZERO, 0., 0.)
                        || x.path.piece.bounds_separate(y.path.piece, d, 0.)
                    {
                        continue;
                    }
                    if known > 0 {
                        let key = (ids, [x.feature, y.feature]);
                        let found = |rows: &[Constraint]| {
                            rows.binary_search_by_key(&key, |c| (c.ids, c.features))
                                .is_ok()
                        };
                        if found(&self.contacts[..direct]) || found(&self.contacts[direct..known]) {
                            continue;
                        }
                    }
                    // Charge the search before consulting a hint.
                    // Warp budgets must be independent of warm caches.
                    self.stats.casts += 1;
                    if self.pairs.len() >= DENSE_PAIRS
                        && x.path
                            .piece
                            .prior_clear(&y.path.piece, d, Vec3::ZERO, 0., None)
                    {
                        continue;
                    }
                    if let Cast::Hit(hit) = encounter::sweep(x.path, y.path, 0.) {
                        if !closing {
                            let va = start.collider(a);
                            let vb = start.collider(b);
                            let speed = vb.vel - va.vel + vb.surface(y, hit.arm_b)
                                - va.surface(x, hit.arm_a);
                            closing = speed.dot(hit.normal) < -CLOSING;
                        }
                        self.contacts
                            .extend(encounter::patch(x.path, y.path, hit).map(|point| {
                                Constraint {
                                    features: [x.feature, y.feature],
                                    ..Constraint::new(ids, [x.slot, y.slot], point)
                                }
                            }));
                    }
                }
            }
        }
        closing
    }

    // Cutting a trial back to an impact can move the same ground
    // root slightly earlier on the shorter chord. Refine a tight
    // sequence on that piece alone. Only the next time limit leaves
    // this routine. The complete trial still runs before acceptance.
    fn refine_ground(&self, world: &Flight, trial: &mut Flight, mut time: f64) -> f64 {
        if let Some(&id) = self.pairs.iter().flatten().find(|&&id| {
            id > world.companions.len()
                && trial.piece(world.trial_id(trial, id)).ground_onset() == time
        }) {
            let from = world.piece(id);
            let probe = trial.piece_mut(world.trial_id(trial, id));
            for _ in 0..12 {
                probe.clone_from(from);
                probe.step_to(time, &world.terrain);
                let onset = probe.ground_onset();
                if onset <= world.time || onset >= time || time - onset > FLEX_INTERVAL {
                    break;
                }
                time = onset;
            }
        }
        time - world.time
    }

    #[cfg(test)]
    fn first(
        &mut self,
        start: &Flight,
        end: &Flight,
        dt: f64,
        supported: bool,
    ) -> Result<f64, f64> {
        let mut step = None;
        self.first_sweep(start, end, dt, supported, false, &mut step)
    }

    // Keep only the earliest simultaneous set. A resting or separating
    // contact at t=0 may need a constraint at the end (for example, a
    // motor lifting a loose stage), but must not consume the whole step.
    fn first_sweep(
        &mut self,
        start: &Flight,
        end: &Flight,
        dt: f64,
        supported: bool,
        rebound: bool,
        drag_step: &mut Option<(f64, [usize; 2])>,
    ) -> Result<f64, f64> {
        self.contacts.clear();
        // A ground impulse breaks the smooth trajectory assumed by
        // the sweep. Find the earliest such event across candidate
        // bodies before paying for any individual shape searches.
        let mut ground = end.time;
        for &id in self.pairs.iter().flatten() {
            let id = start.trial_id(end, id);
            let t = match end.ship(id) {
                Some(ship) if ship.status == Status::Pad => continue,
                Some(ship) => ship.ground.hulls[ship.stages.len() - 1].onset(),
                None => end.piece(id).ground_onset(),
            };
            if t > start.time {
                ground = ground.min(t);
            }
        }
        if ground < end.time {
            return Err(ground - start.time);
        }
        self.reset_proxies(start);
        let mut earliest = dt;
        let mut unresolved = f64::INFINITY;
        let mut support_limit = f64::INFINITY;
        for i in 0..self.pairs.len() {
            let ids = self.pairs[i];
            let [a, b] = ids;
            self.proxy(a, start, end, dt);
            self.proxy(b, start, end, dt);
            // Unloading can split the step immediately. A pulse spanning
            // material steps needs the wider shape envelope below.
            let one = &self.sweeps[a];
            let two = &self.sweeps[b];
            if !(one.unloads || two.unloads)
                && one.excursion + two.excursion == 0.
                && one.outside(two)
            {
                continue;
            }
            let av = start.collider(a);
            let bv = start.collider(b);
            let d = bv.pos - av.pos;
            let dv = bv.vel - av.vel;
            // Resolve initial elastic motion or recoil separately when
            // it could make contact. Aim for at most 1 µs and 0.5 mm
            // of relative rigid motion, down to one clock increment.
            let transition = || {
                let tip = |v: &View<'_>| v.spin.len() * v.hull.radius(v.props.center);
                let speed = dv.len() + tip(&av) + tip(&bv);
                let t = start.time + (0.0005 / speed).min(FLEX_INTERVAL);
                let t = t.max(start.time.next_up());
                (t < end.time).then_some(t - start.time)
            };
            if (self.sweeps[a].unloads || self.sweeps[b].unloads)
                && let Some(span) = transition()
            {
                return Err(span);
            }
            let excursion = self.sweeps[a].excursion + self.sweeps[b].excursion;
            let jump = self.sweeps[a].flex_jump + self.sweeps[b].flex_jump;
            let first = self.loaded.partition_point(|p| p.ids < ids);
            let rest = &self.loaded[first..];
            let previous = &rest[..rest.partition_point(|p| p.ids == ids)];
            let drift = two.drift - one.drift;
            let turns = [one, two];
            let precessing = turns.iter().any(|s| s.free.is_some());
            let drag = if previous.is_empty() {
                one.drag_reversal(two, d, dv, [av.basis.nose, bv.basis.nose], &self.solids, dt)
            } else {
                None
            };
            // A clear prefix still sets the state at the next cast.
            // Refine before discarding individual shapes. Compare epochs
            // so a rounded step cannot request the same endpoint again.
            if let Some((_, span)) = drag
                && span < dt
                && start.time + span < end.time
                && start.time + span > start.time
            {
                if drag_step.is_none_or(|(limit, _)| span < limit) {
                    *drag_step = Some((span, ids));
                }
                return Err(span);
            }
            let curve = drag.map_or([two.burn - one.burn, Vec3::ZERO], |(curve, _)| curve);
            // Each chord correction contains t * (1-u) ≤ dt/4.
            let speed = drift.len() + curve[0].len() + curve[1].len();
            let sag = speed * dt * 0.25;
            // A fresh approach can cross the support band below the
            // resting speed limit. Keep the first crossing under power
            // or drag instead of applying the load at the endpoint.
            let curved_start =
                drag.is_some() || previous.is_empty() && turns.iter().any(|s| s.burn != Vec3::ZERO);
            const STEP: f64 = crate::craft::structure::RESPONSE_STEP;
            // A grid-aligned end and start + STEP can round to
            // adjacent clock values for the same material step.
            let wide = excursion > 0. && (start.time + STEP).next_up() < end.time;
            let sides = turns.map(|s| &self.solids[s.solids.clone()]);
            let [left, right] = if wide {
                // The envelope covers the full trial even after an earlier hit.
                let views = [&av, &bv];
                sweep_bounds::with_envelope(sides, d, dt, sag.max(jump), |side, p| {
                    Some(p.envelope(views[side], turns[side], dt))
                })
            } else {
                sweep_bounds::candidates(sides, d, earliest, sag.max(jump))
            };
            for x in left {
                for y in right {
                    let v = y.path.velocity - x.path.velocity;
                    let delta = d + (y.center - x.center);
                    // Work back from the deflected poses. Only skip the
                    // initial transition if a separating plane clears
                    // the full deflection, or motion is sub-nanometre.
                    if jump > 1e-9 && x.overlaps(y, delta, Vec3::ZERO, 0., jump) {
                        let skin = jump + encounter::TOL;
                        if !matches!(encounter::proximity(x.path,y.path,skin),
                            encounter::Proximity::Apart(lower) if lower >= skin)
                            && let Some(span) = transition()
                        {
                            return Err(span);
                        }
                    }
                    // An earlier hit shortens the linear and uniform
                    // rotation sweeps. The curved departure from
                    // either chord can peak before that hit, so keep
                    // its full bound even on a prefix of the trial.
                    let turn = x.sag + y.sag;
                    if wide {
                        let (u, h) = x.envelope(&av, turns[0], dt);
                        let (w, k) = y.envelope(&bv, turns[1], dt);
                        let margin = h + k + sag + encounter::SUPPORT_BAND;
                        // Retry a potential crossing at material cadence.
                        // A resting contact can absorb motion within its
                        // position tolerance. For free rebound even a
                        // tiny excursion could hide a fresh strike.
                        if sweep_bounds::envelopes_overlap(
                            delta,
                            (w - u) * dt,
                            x.half + y.half,
                            margin,
                        ) && (rebound
                            || excursion > SLOP
                            || encounter::support(x.path, y.path, encounter::TOL).is_none())
                        {
                            return Err(STEP);
                        }
                    }
                    if !x.overlaps(y, delta, v, earliest, sag + turn)
                        || sphere_window(delta, v, x.radius + y.radius + sag, earliest).is_none()
                    {
                        continue;
                    }
                    let travel =
                        (v.len() + speed + x.rotation_speed + y.rotation_speed) * dt + turn;
                    if x.path.piece.bounds_separate(y.path.piece, delta, travel) {
                        continue;
                    }
                    let slow = travel < 0.018;
                    // Count even a cast cleared by a cached direction.
                    self.stats.casts += 1;
                    if self.pairs.len() >= DENSE_PAIRS {
                        let mut margin = sag + turn;
                        let rotations =
                            if precessing || x.swinging || y.swinging || x.vibrating || y.vibrating
                            {
                                margin += (x.rotation_speed + y.rotation_speed) * earliest;
                                None
                            } else {
                                Some(
                                    [x, y].map(|p| {
                                        (p.path.spin * earliest, p.rotation_speed * earliest)
                                    }),
                                )
                            };
                        if x.path.piece.prior_clear(
                            &y.path.piece,
                            delta,
                            v * earliest,
                            margin,
                            rotations,
                        ) {
                            continue;
                        }
                    }
                    let initial = |h: Touch| dv + bv.surface(y, h.arm_b) - av.surface(x, h.arm_a);
                    let finish = |h: Touch| {
                        let after = end.collider(start.trial_id(end, b));
                        let before = end.collider(start.trial_id(end, a));
                        after.vel - before.vel + after.surface(y, h.arm_b)
                            - before.surface(x, h.arm_a)
                    };
                    let prior = || {
                        previous
                            .iter()
                            .find(|p| p.features == [x.feature, y.feature])
                            .map(|p| p.normal)
                    };
                    // A sustained contact can straddle two bands as the load moves
                    // along a shell. Only one side may change its band here.
                    let adjoining = || {
                        previous.iter().find_map(|p| {
                            let [left, right] = p.features;
                            ((left == x.feature && bv.adjacent(y.feature, right))
                                || (right == y.feature && av.adjacent(x.feature, left)))
                            .then_some(p.normal)
                        })
                    };
                    let approach = if precessing || curved_start {
                        SweepPlan::Curved
                    } else {
                        x.approach(y, [dt, sag, travel], previous, initial)
                    };
                    let mut links = None;
                    let mut curved = || {
                        links
                            .insert(swing::Pair::new(
                                [x, y],
                                [&av, &bv],
                                end,
                                ids.map(|id| start.trial_id(end, id)),
                                dt,
                                turns,
                                curve,
                            ))
                            .first([dt, earliest], prior, initial, finish)
                    };
                    let candidate = match approach {
                        SweepPlan::Clear => continue,
                        SweepPlan::Curved => curved(),
                        SweepPlan::Uniform(pair) => {
                            // At a loaded rim the trial chord can be closing
                            // while the actual surfaces are peeling apart.
                            // Resolve that pair on the curved path before
                            // making every body retry a shorter interval.
                            let skin = || prior().or_else(adjoining);
                            match first_contact(&pair, [dt, earliest], slow, skin, initial, finish)
                            {
                                Cast::Unresolved(0.) if dt < SHORT_IMPACT && prior().is_some() => {
                                    curved()
                                }
                                hit => hit,
                            }
                        }
                    };
                    let mut hit = match candidate {
                        Cast::Clear => continue,
                        // Sampling the load can change the bearing face
                        // even as dt tends to zero. Include a moving flex
                        // response when the initial penetration exceeds
                        // the whole sweep, so there can be no intervening
                        // separation and fresh impact. Keep testing other
                        // features for earlier arrivals.
                        Cast::Unresolved(0.)
                            if transition().is_none()
                                && let Some((first, gap)) =
                                    encounter::support(x.path, y.path, 0.)
                                && gap < -encounter::TOL
                                && (jump > 0.
                                    || one.projected
                                    || two.projected
                                    || gap < -travel)
                                && initial(first).dot(first.normal) >= -CLOSING =>
                        {
                            let [u, w] = match &links {
                                Some(moving) => moving.at(dt),
                                None => [x.path.at(dt), y.path.at(dt)],
                            };
                            // A ground projection can move a deeply embedded
                            // piece across the midplane, reversing its nearest
                            // face even as dt tends to zero. For translation the
                            // overlap of convex pieces on each axis interpolates
                            // linearly. Require both depths to cover the entire
                            // non-linear motion before following a reversed face.
                            let bend = (x.rotation_speed + y.rotation_speed) * dt + turn + sag;
                            if let Some((last, final_gap)) = encounter::support(u, w, 0.)
                                && final_gap < -SLOP
                                && (last.normal.dot(first.normal) > 0.
                                    || (one.projected || two.projected)
                                        && gap.max(final_gap) < -bend)
                            {
                                if earliest < dt {
                                    continue;
                                }
                                Touch { time: dt, ..last }
                            } else if (one.projected || two.projected)
                                && links.is_none()
                                && projected_exit(u, w, first, bend)
                            {
                                continue;
                            } else if (one.projected || two.projected) && !supported {
                                // The free ground correction may drive a newly
                                // released piece through its neighbour on every
                                // positive interval. Solve their current contact
                                // with the floor, then recast the changed motion.
                                // As for a closing hit this runs once per epoch.
                                self.simultaneous(start, end, dt);
                                return Ok(0.);
                            } else {
                                unresolved = 0.;
                                continue;
                            }
                        }
                        // A projected chord can still drive two separating
                        // faces through each other at the last clock increment.
                        // A touch without deep overlap cannot certify support
                        // at the endpoint. Solve the actual initial contacts
                        // with the floor once, then sweep the new motion.
                        Cast::Unresolved(0.)
                            if !supported
                                && (one.projected || two.projected)
                                && end.time == start.time.next_up()
                                && let Some((first, _)) =
                                    encounter::support(x.path, y.path, 0.)
                                && initial(first).dot(first.normal) >= -CLOSING =>
                        {
                            self.simultaneous(start, end, dt);
                            return Ok(0.);
                        }
                        Cast::Unresolved(t) => {
                            unresolved = unresolved.min(t);
                            continue;
                        }
                        Cast::Hit(t) if supported && start.time + t.time == start.time => {
                            // All touching features at this pose were
                            // solved together. A residual in a jammed
                            // stack is a load, not another impact. Limit
                            // travel under it to the support band and
                            // recast every other feature as usual.
                            let speed = -initial(t).dot(t.normal);
                            if speed * dt > encounter::SUPPORT_BAND {
                                support_limit = support_limit.min(0.000119 / speed);
                                continue;
                            }
                            if earliest < dt {
                                continue;
                            }
                            let [u, v] = match &links {
                                Some(moving) => moving.at(dt),
                                None => [x.path.at(dt), y.path.at(dt)],
                            };
                            match encounter::sweep(u, v, 0.) {
                                Cast::Hit(last) => Touch { time: dt, ..last },
                                Cast::Clear => continue,
                                Cast::Unresolved(_) => {
                                    unresolved = 0.;
                                    continue;
                                }
                            }
                        }
                        Cast::Hit(t) if t.time == 0. => {
                            self.simultaneous(start, end, dt);
                            return Ok(0.);
                        }
                        Cast::Hit(t) => t,
                    };
                    // A load on one surface can keep reopening a nearby
                    // edge by micrometres. Keep fresh encounters at their
                    // first hit. Rejoin a sliding pair only when it pushed
                    // at the start of this interval and is still closing.
                    if slow
                        && links.is_none()
                        && hit.time > 0.
                        && hit.time < dt
                        && !previous.is_empty()
                        && let Some(last) =
                            sliding_support(x.path, y.path, hit, dt, initial(hit), finish)
                    {
                        if earliest < dt {
                            continue;
                        }
                        hit = last;
                    }
                    if hit.time < earliest - 1e-10 {
                        self.contacts.clear();
                    }
                    earliest = earliest.min(hit.time);
                    let slots = [x.slot, y.slot];
                    let time = hit.time;
                    let [u, v] = match links {
                        Some(moving) => {
                            hit.time = 0.;
                            moving.at(time)
                        }
                        None => [x.path, y.path],
                    };
                    self.contacts
                        .extend(encounter::patch(u, v, hit).map(|point| Constraint {
                            features: [x.feature, y.feature],
                            ..Constraint::new(
                                ids,
                                slots,
                                Touch {
                                    time,
                                    penetration: if hit.penetration < 0. {
                                        hit.penetration
                                    } else {
                                        point.penetration
                                    },
                                    ..point
                                },
                            )
                        }));
                }
            }
        }
        if unresolved < earliest {
            Err(unresolved.max(dt * 0.5).min(dt * 0.9).min(support_limit))
        } else if support_limit < earliest {
            Err(support_limit)
        } else {
            if earliest == dt && self.has_fold {
                // Keep other pairs' exact witnesses. A folded body can
                // uncover one neighbour and come to bear on another.
                self.contacts
                    .retain(|c| !c.ids.iter().any(|&i| self.sweeps[i].folded));
                // A fresh neighbour search needs all original slots and
                // the actual endpoint of each previously excluded ship.
                let mut full;
                let end = if end.companions.len() < start.companions.len() {
                    full = end.clone();
                    for ship in &start.companions[end.companions.len()..] {
                        let mut ship = ship.clone();
                        ship.advance_quiet(end.time, true);
                        full.companions.push(ship);
                    }
                    &full
                } else {
                    end
                };
                self.candidates(end, 0.);
                let kept = self.contacts.len();
                self.reset_proxies(end);
                self.touching(end, end, 0., kept, Some(start.time));
                if self.contacts.len() > kept && kept != 0 {
                    self.contacts.sort_unstable_by_key(|c| (c.ids, c.features));
                }
            }
            Ok(earliest)
        }
    }

    // A blow on B--C can interrupt pressure on A--B before the next
    // contact reaches B. Retain only the face, normal and time. The
    // current geometry must still pass the full support check.
    fn record_pressures(&mut self) {
        for row in &self.loaded {
            let key = (row.ids, row.features);
            match self
                .pressures
                .binary_search_by_key(&key, |p| (p.ids, p.features))
            {
                Ok(i) => self.pressures[i] = *row,
                Err(i) => self.pressures.insert(i, *row),
            }
        }
    }

    // A pair can have many contact points on one rim. Count distinct
    // body pairs, and only while the same short pressure pulse can last.
    fn recent_pairs(&mut self, time: f64) -> usize {
        self.pressures.retain(|p| time <= p.time + SHORT_IMPACT);
        self.pressures
            .chunk_by(|a, b| a.ids == b.ids)
            .take(3)
            .count()
    }

    // If two fragments hit in quick succession, the first can still
    // be bearing on the common body. Keep the second hit from driving
    // the first straight back into it. Never wake an unrelated pair.
    fn supports(&mut self, world: &Flight, dt: f64) {
        // Only old pressure can bridge a small new gap. Eight trials
        // can already span a normal tick at SHORT_IMPACT.
        let loaded = if self.recent_pairs(world.time) >= 2 {
            &self.pressures
        } else {
            &self.loaded
        };
        if self.stats.trials < 8 || loaded.is_empty() || dt <= 0. || dt >= SHORT_IMPACT {
            // A stack's top layers can be moving together under gravity,
            // with no closing speed until the base carries their load.
            if world.supports.stacking()
                && self.pairs.len() > self.contacts.chunk_by(|a, b| a.ids == b.ids).count()
            {
                self.complete_island(world, self.contacts.len());
            }
            return;
        }
        // Fresh casts are ordered by body pair, then solid indices.
        // A corner can have two different features on the same pair.
        // Retain the previous one unless this cast already covered it.
        let new = self.contacts.len();
        debug_assert!(self.contacts.is_sorted_by_key(|c| (c.ids, c.features)));
        for p in loaded {
            let [a, b] = p.ids;
            if !(self.frames[a].involved || self.frames[b].involved)
                || self.contacts[..new]
                    .binary_search_by_key(&(p.ids, p.features), |c| (c.ids, c.features))
                    .is_ok()
            {
                continue;
            }
            let (va, vb) = (world.collider(a), world.collider(b));
            let [fa, fb] = p.features;
            let (Some((x, i)), Some((y, j))) = (va.contact_piece(fa), vb.contact_piece(fb)) else {
                continue;
            };
            self.stats.casts += 1;
            let Some((mut hit, gap)) = encounter::support(x, y, SLOP) else {
                continue;
            };
            if p.normal.dot(hit.normal) < 0.995 {
                continue;
            }
            // Within the position tolerance allow the initial approach
            // and enough speed to close the gap. Only resist additional
            // compression driven by this hit. A separated pair gets one
            // unilateral limit at its nearest point, never a face patch.
            if gap > 0. {
                let v = vb.vel - va.vel + vb.surface_at(j, fb, hit.arm_b)
                    - va.surface_at(i, fa, hit.arm_a);
                let vn = v.dot(hit.normal);
                if vn.abs() > 0.25 {
                    continue;
                }
                hit.penetration = -gap;
                self.contacts.push(Constraint {
                    features: p.features,
                    ..Constraint::new(p.ids, [i, j], hit)
                });
                continue;
            }
            self.contacts
                .extend(encounter::patch(x, y, hit).map(|point| Constraint {
                    features: p.features,
                    ..Constraint::new(p.ids, [i, j], point)
                }));
        }
        self.complete_island(world, new);
    }
    fn complete_island(&mut self, world: &Flight, new: usize) {
        // The first hit can load a neighbour that was touching but
        // exerted no pressure. A correction against only the direct
        // pair would drive it into the next part of a jammed stack.
        // Include just the touching components reached by this hit.
        let known = self.contacts.len();
        self.reset_proxies(world);
        self.touching(world, world, 0., new, None);
        if self.contacts.len() == known {
            return;
        }
        Account::connect(&self.contacts, self.frames.len(), &mut self.accounts);
        for c in &self.contacts[..new] {
            self.frames[Account::root(&mut self.accounts, c.ids[0])].involved = true;
        }
        self.contacts
            .retain(|c| self.frames[Account::root(&mut self.accounts, c.ids[0])].involved);

        // A different face of a carried pair can be among the new
        // witnesses. Keep impulses and events grouped by body pair.
        if self.contacts[known..].iter().any(|c| {
            self.contacts[new..known]
                .binary_search_by_key(&c.ids, |r| r.ids)
                .is_ok()
        }) {
            self.contacts[new..].sort_unstable_by_key(|c| c.ids);
        }
    }

    fn resolve(&mut self, world: &mut Flight, dt: f64, sustained: bool) {
        // Only a clean first touch between two intact port faces can
        // override rebound. Simultaneous third-party hits keep priority.
        if let Some(c) = self.contacts.first()
            && self
                .contacts
                .iter()
                .all(|row| row.ids == c.ids && row.slots == c.slots)
            && world.capture_ports(c.ids, c.slots, c.hit.normal)
        {
            self.index.invalidate();
            self.contacts.clear();
            return;
        }
        // Only involvement flags are live until the contact island
        // is known. Body indices can change across cuts. Never reuse
        // a previous pose or inverse inertia for a participating row.
        let count = world.body_count();
        self.frames.truncate(count);
        for frame in &mut self.frames {
            frame.involved = false;
        }
        for id in self.frames.len()..count {
            self.frames.push(manifold::Frame::new(&world.collider(id)));
        }
        self.motion.resize_with(count, Motion::default);
        let direct = self.contacts.len();
        for c in &self.contacts {
            for id in c.ids {
                self.frames[id].involved = true;
            }
        }
        self.supports(world, dt);
        for c in &self.contacts[direct..] {
            for id in c.ids {
                self.frames[id].involved = true;
            }
        }
        let mutual = self.contacts.len();
        if self.contacts[direct..].iter().any(|c| {
            self.contacts[..direct]
                .binary_search_by_key(&c.ids, |row| row.ids)
                .is_ok()
        }) {
            // Reunite a newly struck face with its previous support so
            // event accounting and split corrections see the whole pair.
            self.contacts.sort_unstable_by_key(|c| c.ids);
        }
        for id in 0..count {
            if !self.frames[id].involved {
                continue;
            }
            let view = world.collider(id);
            self.motion[id] = Motion::new(&view);
            self.frames[id] = manifold::Frame::new(&view);
            self.frames[id].involved = true;
            let body = view.body;
            let origin = body.center(world.time);
            let arc = Arc::new(body, world.time, view.pos, view.vel, None);
            let ground = self.motion.len();
            view.hull.footprint(
                arc,
                &world.terrain,
                view.basis,
                view.props.center,
                view.gears,
                |slot, arm, n, drive| {
                    if self.motion.len() == ground {
                        // Ground velocities are expressed about this
                        // vehicle center, using the same contact arms.
                        self.frames.push(manifold::Frame::new(&view));
                        self.motion.push(Motion {
                            vel: origin.v + body.surface_velocity(view.pos - origin.r),
                            spin: body.rotation().spin(),
                            mode: impulse::Mode::default(),
                            inv_mass: 0.,
                            inv_i: Tensor::default(),
                        });
                    }
                    self.contacts.push(Constraint {
                        features: [
                            ContactFeature::default(),
                            ContactFeature::new(0, slot, view.hull.damage[slot] == 100, None),
                        ],
                        drive,
                        ..Constraint::new(
                            [ground, id],
                            [0, slot],
                            Touch {
                                time: 0.,
                                normal: n,
                                arm_a: arm,
                                arm_b: arm,
                                penetration: 0.,
                            },
                        )
                    });
                },
            );
        }
        self.motors.clear();
        for (index, c) in self.contacts.iter_mut().enumerate() {
            let [a, b] = c.ids;
            let delta = self.frames[b].pos - self.frames[a].pos;
            if a < count && (self.frames[a].gear.moving() || self.frames[b].gear.moving()) {
                let va = world.collider(a).drive(c.features[0], c.hit.arm_a);
                let vb = world.collider(b).drive(c.features[1], c.hit.arm_b);
                self.motors.bind(index, a, c.slots[0], va * -1.);
                self.motors.bind(index, b, c.slots[1], vb);
                c.drive = vb - va;
            } else if a >= count {
                self.motors.bind(index, b, c.slots[1], c.drive);
            }
            if self.motion[a].mode.active() || self.motion[b].mode.active() {
                let point = (c.hit.arm_a + c.hit.arm_b + delta) * 0.5;
                for (side, arm) in [point, point - delta].into_iter().enumerate() {
                    let id = c.ids[side];
                    let mode = self.motion[id].mode;
                    if mode.active() {
                        c.axes[side] = mode.axis(world.collider(id).internal(c.slots[side], arm));
                    }
                }
            }
            c.prepare(delta, &self.motion, HARDWARE);
        }
        if self.start_compression(world) {
            return;
        }
        if self.motors.active() {
            self.motors.save(&self.motion, &self.frames);
        }
        // Seed a face impact uniformly. A sequential first iterate on a
        // tall stack would use most of its normal impulse at the first rim.
        let mut seeded = false;
        if mutual == 4 && self.contacts.len() >= mutual + 3 && !self.motors.active() {
            let [a, b] = self.contacts[0].ids;
            let [fixed, lower] = self.contacts[mutual].ids;
            let (upper, sign) = if a == lower { (b, 1.) } else { (a, -1.) };
            let normal = self.contacts[0].hit.normal * sign;
            let ground = self.motion[fixed].vel;
            let u = self.motion[upper];
            let l = self.motion[lower];
            let aligned = self.contacts[..mutual]
                .iter()
                .all(|c| c.ids == [a, b] && c.hit.normal.dot(normal) * sign > 0.9999)
                && self.contacts[mutual..]
                    .iter()
                    .all(|c| c.ids == [fixed, lower] && c.hit.normal.dot(normal) > 0.9999);
            if aligned {
                // Exact normal block for a stack on a light support. The
                // foot reaction must also carry the mass *above* the cut.
                // With a 25:1 ratio isolated point iterations converge
                // too slowly and the spurious spin topples a level stack.
                let top = ((ground - u.vel).dot(normal) + self.contacts[0].rebound) / u.inv_mass;
                let bottom = top + (ground - l.vel).dot(normal) / l.inv_mass;
                if top >= 0. && bottom >= 0. {
                    let n = self.contacts.len() - mutual;
                    for (i, c) in self.contacts.iter_mut().enumerate() {
                        c.push = if i < mutual {
                            top / 4.
                        } else {
                            bottom / n as f64
                        };
                        c.apply(&mut self.motion, c.hit.normal * c.push);
                    }
                    seeded = true;
                }
            }
        }
        let analytical = seeded;
        if !seeded
            && world.manifold.seed(
                &mut self.contacts,
                &self.frames,
                &mut self.motion,
                world.time,
                dt,
            )
        {
            self.stats.warm_starts += 1;
            seeded = true;
        }
        if !seeded {
            let mut i = 0;
            while i < self.contacts.len() {
                let group = &self.contacts[i];
                let mut end = i + 1;
                while end < self.contacts.len()
                    && group.ids == self.contacts[end].ids
                    && group.slots == self.contacts[end].slots
                {
                    end += 1
                }
                let [a, b] = group.ids;
                let total = (self.motion[a].inv_mass + self.motion[b].inv_mass).recip();
                let share = total / (end - i) as f64;
                for c in &mut self.contacts[i..end] {
                    c.push = (c.rebound - c.before.dot(c.hit.normal)).max(0.) * share;
                    c.apply(&mut self.motion, c.hit.normal * c.push);
                }
                i = end;
            }
        }
        let iterations = if self.contacts.len() == mutual {
            16
        } else if world.supports.stacking() {
            // Give pressure time to propagate through several layers.
            64
        } else {
            48
        };
        if self.motors.active() {
            self.limit_drives(world, if sustained { dt } else { 0. }, iterations);
        } else {
            solve(
                &mut self.contacts,
                &mut self.motion,
                iterations,
                &mut self.accounts,
            );
        }
        if analytical {
            world.manifold.clear_points();
        } else {
            world
                .manifold
                .store(&self.contacts, &self.frames, &self.motion, world.time, dt);
        }
        #[cfg(test)]
        let before = self
            .stage_balance
            .as_ref()
            .map(|_| StageMotion::sample(world));
        self.transmit(world, count);
        #[cfg(test)]
        if let (Some(balance), Some(before)) = (&mut self.stage_balance, before) {
            balance.check(before, StageMotion::sample(world), world.time);
        }
        // All rows from one body pair are contiguous. Keep a single
        // event with the full impulse and loss. The strongest point
        // identifies the contact position and the participating parts.
        self.loaded.clear();
        for patch in self.contacts[..mutual].chunk_by(|a, b| a.ids == b.ids) {
            if let Some(c) = patch
                .iter()
                .filter(|c| c.push > 0.)
                .max_by(|x, y| x.push.total_cmp(&y.push))
            {
                #[cfg(test)]
                self.first_push.get_or_insert(world.time);
                // A single collision can load several seams on both craft.
                // Each feature carries one normal, even on a four-point
                // patch. Recheck its pose and gap before reuse.
                for face in patch.chunk_by(|a, b| a.features == b.features) {
                    if let Some(row) = face.iter().find(|p| p.push > 0.) {
                        self.loaded.push(Loaded::at(row, world.time));
                    }
                }
                // A short handoff can need several ordinary projections
                // as the face unloads and tilts. Keep the event only while
                // this very same pair of features carries the load on
                // consecutive trials, even below the impact threshold.
                if let Some(h) = &mut world.manifold.handoff
                    && h.time == world.time - dt
                    && h.bodies == c.ids
                    && h.features == c.features
                    && (dt == 0. || c.hit.penetration > 0.)
                    && let Some(old) = &mut world.last_collision
                    && old.bodies == c.ids
                {
                    for p in patch {
                        old.dissipated += p.loss;
                        old.impulse = old.impulse + p.impulse();
                    }
                    h.time = world.time;
                    continue;
                }
            } else if let Some(h) = &mut world.manifold.handoff
                && h.time == world.time - dt
                && h.bodies == patch[0].ids
                && patch
                    .iter()
                    .any(|p| p.features == h.features && p.hit.penetration > SLOP)
            {
                // An unloading rim can still need a position correction
                // without a velocity impulse. The same overlap can push
                // again at the corrected pose, even at this very epoch.
                h.time = world.time;
            }
            let Some(c) = patch
                .iter()
                .filter(|c| c.push > 0. && c.closing() > 0.25)
                .max_by(|a, b| a.push.total_cmp(&b.push))
            else {
                continue;
            };
            let [a, b] = c.ids.map(|id| world.collider(id));
            let [x, y] = c.slots;
            let event = Collision {
                time: world.time,
                bodies: c.ids,
                parts: [a.hull.member(x).0, b.hull.member(y).0],
                position: a.pos + c.hit.arm_a,
                closing_speed: c.closing(),
                impulse: patch.iter().fold(Vec3::ZERO, |sum, p| sum + p.impulse()),
                dissipated: patch.iter().map(|p| p.loss).sum(),
            };
            if world
                .last_collision
                .is_none_or(|old| old.time != world.time || old.dissipated < event.dissipated)
            {
                world.last_collision = Some(event);
            }
            self.starts.push(event);
            world.collision_count += 1;
        }
        if direct != mutual {
            // A carried face can be interleaved with the new rows when
            // they are regrouped by body pair for impulse accounting.
            self.loaded.sort_unstable_by_key(|p| (p.ids, p.features));
            self.loaded.dedup_by_key(|p| (p.ids, p.features));
        }
        if count > 2 {
            self.record_pressures();
        }
        // Moving the witnesses again at the very same instant can
        // recreate closing velocity on a rapidly rotating piece.
        if dt > 0. {
            self.separate(world, mutual);
        }
        self.settle(world, mutual);
    }

    // Transfer momentum first. A change in inertia at fixed angular
    // momentum also adjusts the loss reported by each collision.
    fn transmit(&mut self, world: &mut Flight, count: usize) {
        // Settle each field exactly once, even for multiple simultaneous
        // contacts. A zero-mass terrain proxy has no internal field.
        for (id, body) in self.motion[..count].iter().enumerate() {
            if !self.frames[id].involved {
                continue;
            }
            let factor = body.mode.factor();
            if factor < 1. {
                if let Some(ship) = world.ship_mut(id) {
                    ship.structure
                        .attenuate(ship.physical_row(), &mut ship.stress, factor);
                } else {
                    world.piece_mut(id).attenuate(factor);
                }
            }
        }
        let mut first_row = 0;
        for patch in self.contacts.chunk_by(|a, b| a.ids == b.ids) {
            if let Some(sample) = Constraint::feedback(patch, world, &self.motion) {
                world.feedback.contact(sample);
                for (i, ship) in world.companions.iter_mut().enumerate() {
                    ship.observations().contact(feedback::Contact {
                        cockpit: patch[0].ids.contains(&(i + 1)),
                        ..sample
                    });
                }
            }
            // Quiet supports and sliding corrections should not pay for
            // two frame solves. Only an actual approach can start a pulse.
            let share = if patch[0].ids[0] < count
                && patch.iter().any(|c| c.loss > 1e-6 && c.closing() > 0.25)
            {
                world.pulse_share(patch)
            } else {
                0.5
            };
            let start = first_row;
            first_row += patch.len();
            for (offset, c) in patch.iter().enumerate() {
                let [a, b] = c.ids;
                let [x, y] = c.slots;
                let n = c.hit.normal;
                let impulse = c.impulse();
                if a >= count {
                    world.deliver(
                        b,
                        Strike {
                            slot: y,
                            arm: c.hit.arm_b,
                            impulse,
                            joules: c.loss,
                            work: 0.,
                        },
                    );
                    continue;
                }
                let closing = c.closing();
                let mid = c.mean_for_work(&self.motion);
                let slip = c.before - n * c.before.dot(n);
                let normal_loss = if closing > NORMAL_WEAR_SPEED {
                    (-c.push * n.dot(mid)).max(0.) * (1. - (NORMAL_WEAR_SPEED / closing).powi(2))
                } else {
                    0.
                };
                let slide_loss = if slip.dot(slip) > 16. {
                    (-c.slide.dot(mid)).max(0.) * (1. - 16. / slip.dot(slip))
                } else {
                    0.
                };
                // Charge the two struck members at most the work actually
                // dissipated. No damage for quiet support or a tangent.
                let work = 0.5 * c.loss.min(normal_loss + slide_loss);
                let first = c.loss * share;
                if work > 0. && impulse != Vec3::ZERO {
                    let normal = c.loss.min(normal_loss);
                    let axial = normal * share;
                    self.blows.push(contact::Blow {
                        body: a,
                        row: start + offset,
                        spin_cost: 0.,
                        slot: x,
                        fin: c.features[0].fin,
                        arm: c.hit.arm_a,
                        normal: n * -1.,
                        push: c.push,
                        wear: (work, 0.5 * normal),
                        normal_work: axial,
                        joules: first,
                    });
                    self.blows.push(contact::Blow {
                        body: b,
                        row: start + offset,
                        spin_cost: 0.,
                        slot: y,
                        fin: c.features[1].fin,
                        arm: c.hit.arm_b,
                        normal: n,
                        push: c.push,
                        wear: (work, 0.5 * normal),
                        normal_work: normal - axial,
                        joules: c.loss - first,
                    });
                }
                world.deliver(
                    a,
                    Strike {
                        slot: x,
                        arm: c.hit.arm_a,
                        impulse: impulse * -1.,
                        joules: first,
                        work: 0.,
                    },
                );
                world.deliver(
                    b,
                    Strike {
                        slot: y,
                        arm: c.hit.arm_b,
                        impulse,
                        joules: c.loss - first,
                        work: 0.,
                    },
                );
            }
        }
        // Every bulk impulse used the original contact arms. Only now
        // can a collapsed collar change the mass centre or the footprint.
        if !self.blows.is_empty() {
            self.blows.sort_unstable_by_key(|b| (b.body, b.slot, b.row));
            for rows in self.blows.chunk_by_mut(|a, b| a.body == b.body) {
                let id = rows[0].body;
                if let Some(ship) = world.ship_mut(id) {
                    ship.receive_blows(rows, &mut self.folding);
                } else if world.piece_mut(id).receive_blows(rows, &mut self.folding) {
                    world.manifold.clear();
                }
                for paid in rows {
                    let loss = &mut self.contacts[paid.row].loss;
                    *loss = (*loss - paid.spin_cost).max(0.);
                }
            }
            self.blows.clear();
        }
    }

    /// Split position correction. Recycle the velocity rows once all
    /// physical impulses and damage have been delivered. The auxiliary
    /// velocities are translations in metres, without friction or
    /// strain. This keeps a loose spacer from being pushed through
    /// one neighbour when correcting penetration into the other.
    fn separate(&mut self, world: &mut Flight, mutual: usize) {
        use separation::MAX_SHIFT;
        if !self.contacts[..mutual]
            .iter()
            .any(|c| c.hit.penetration > SLOP)
        {
            return;
        }
        for m in &mut self.motion {
            m.vel = Vec3::ZERO;
            m.spin = Vec3::ZERO;
            m.mode = impulse::Mode::default();
            m.inv_i = Tensor::default();
        }
        for row in &mut self.contacts {
            // No actuator or angular velocity in a translation-only solve.
            row.drive = Vec3::ZERO;
            let [a, b] = row.ids;
            row.normal_mass = (self.motion[a].inv_mass + self.motion[b].inv_mass).recip();
            let depth = row.hit.penetration;
            row.rebound = if depth < 0. {
                depth
            } else {
                (depth - SLOP).clamp(0., MAX_SHIFT)
            };
            row.push = 0.;
        }
        for pair in self.contacts[..mutual].chunk_by_mut(|a, b| a.ids == b.ids) {
            if pair.len() > 1 {
                center_wedges(pair);
            }
        }
        // A loose spacer can be clear of a wall before the split but
        // pressed through it afterwards. Constrain translation by each
        // available gap. The velocity solve has already handled contact.
        let real = self.contacts.len();
        let fixed = world.body_count();
        for id in 0..fixed {
            if !self.frames[id].involved {
                continue;
            }
            let view = world.collider(id);
            let arc = Arc::new(view.body, world.time, view.pos, view.vel, None);
            let center = view.props.center;
            let supported = self.contacts[mutual..real].iter().any(|c| c.ids[1] == id);
            let mut limit = |normal: Vec3, gap: f64| {
                if self.motion.len() == fixed {
                    self.motion.push(Motion {
                        inv_mass: 0.,
                        ..self.motion[0]
                    });
                }
                let mut floor = Constraint::new(
                    [fixed, id],
                    [0; 2],
                    Touch {
                        time: 0.,
                        normal,
                        arm_a: Vec3::ZERO,
                        arm_b: Vec3::ZERO,
                        penetration: 0.,
                    },
                );
                floor.normal_mass = self.motion[id].inv_mass.recip();
                floor.rebound = (-gap).min(MAX_SHIFT);
                self.contacts.push(floor);
            };
            if !supported
                && let Some(patch) = arc.contact_patch(view.hull.radius(center), &world.terrain)
            {
                let gap = view
                    .hull
                    .clearance(patch, arc.local.r, view.basis, center, view.gears);
                if gap < MAX_SHIFT {
                    limit(patch.tangent(arc.local.r).0, gap);
                }
            }
            view.hull
                .wall_limits(arc, view.basis, center, view.gears, MAX_SHIFT, limit);
        }
        iterate::<true>(&mut self.contacts, &mut self.motion, 12, &mut self.accounts);
        separation::preserve_spin(world, &self.contacts, mutual, &mut self.motion);
        // These clearance limits are neither impacts nor load-bearing feet.
        self.contacts.truncate(real);
        for (id, m) in self.motion[..world.body_count()].iter().enumerate() {
            let Some(shift) = separation::shift(m.vel) else {
                continue;
            };
            if let Some(ship) = world.ship_mut(id) {
                ship.displace(shift);
            } else {
                world.piece_mut(id).displace(shift);
            }
        }
    }

    fn snapshot(&mut self, world: &Flight) -> Box<Flight> {
        if let Some(mut trial) = self.trial.take() {
            trial.as_mut().clone_from(world);
            trial
        } else {
            Box::new(world.clone())
        }
    }

    // Leave a quiet suffix in place on the published side of a trial.
    // Keep the prefix through the last participating ship, and every
    // fragment. Restore the suffix before accepting a hit or a cut.
    fn motion_snapshot(
        &mut self,
        world: &Flight,
        step: &VehicleStep<'_>,
        warp: Option<usize>,
        passive: usize,
    ) -> Box<Flight> {
        if world.companions.is_empty()
            || warp.is_some()
            || world.target.is_some()
            || !world.supports.is_empty()
            || world.eva().is_some()
            // sync_docks can disarm a port when its control bus goes dark.
            || world.ships().any(|s| s.docked() || s.docking.armed)
        {
            return self.snapshot(world);
        }
        let (end, last) = match step {
            VehicleStep::Free(t) => (*t, 0),
            VehicleStep::Sweep(t) | VehicleStep::Rebound(t) => {
                let last = self
                    .pairs
                    .iter()
                    .flatten()
                    .copied()
                    .filter(|&id| id <= world.companions.len())
                    .max()
                    .unwrap_or(0);
                (**t, last)
            }
            VehicleStep::Contact(..) => unreachable!(),
        };
        let dt = end - world.time;
        let mut n = world.companions.len();
        if dt <= CONTROL_DT + 1e-9 {
            // The previous clear sweep already certified these ships
            // to the end of this tick. Any new candidate still belongs
            // to the trial, even when it was passive on the last sweep.
            n = last.max(n - passive);
            while n > last {
                let ship = &world.companions[n - 1];
                if ship.time != world.time
                    || !ship.quiet_in_vacuum()
                    || ship.coast_radius_through(dt).is_none()
                {
                    break;
                }
                n -= 1;
            }
        }
        if n == world.companions.len() {
            return self.snapshot(world);
        }
        let mut trial = if let Some(mut trial) = self.trial.take() {
            trial.copy_vehicle(world);
            trial.companions.truncate(n);
            trial
        } else {
            // First contact and a cold restore have no reusable trial.
            // Clone the same participating prefix as on a warm step.
            Box::new(world.clone_vehicle())
        };
        trial.debris.clone_from(&world.debris);
        let reused = trial.companions.len();
        trial
            .companions
            .clone_from_slice(&world.companions[..reused]);
        trial
            .companions
            .extend_from_slice(&world.companions[reused..n]);
        trial
    }

    fn accept_motion(world: &mut Flight, trial: &mut Flight, sweep: bool, passive: usize) -> usize {
        let mut carried = 0;
        let n = trial.companions.len();
        if n < world.companions.len() {
            // A retry at an earlier interruption may have already
            // restored the full roster. Only advance the missing ships.
            let (active, quiet) = world.companions.split_at_mut(n);
            let full = quiet.len().saturating_sub(passive);
            for (i, ship) in quiet.iter_mut().enumerate() {
                if i >= full && ship.sample_coast(trial.time) {
                    carried += 1;
                } else {
                    carried = 0;
                    ship.advance_quiet(trial.time, sweep);
                }
            }
            active.swap_with_slice(&mut trial.companions);
            std::mem::swap(&mut world.companions, &mut trial.companions);
        }
        std::mem::swap(world, trial);
        carried
    }

    #[cfg(test)]
    fn trial(&mut self, world: &Flight, target: f64, warp: Option<usize>) -> Box<Flight> {
        self.trial_until(world, VehicleStep::Free(target), warp)
    }

    fn pair_step<'a>(&self, world: &Flight, until: &'a mut f64) -> VehicleStep<'a> {
        // Pairs are sorted. Only a local pilot encounter needs
        // to stop at the first actual fuel source change.
        if self.pairs[0][0] <= world.companions.len() {
            VehicleStep::Sweep(until)
        } else {
            VehicleStep::Free(*until)
        }
    }

    fn advance_pilot(&self, trial: &mut Flight, step: VehicleStep<'_>, warp: Option<usize>) {
        if self.reserved.is_none() {
            trial.advance_forces(step, warp, self.participants.contains(0));
            return;
        }
        let VehicleStep::Free(time) = step else {
            unreachable!("a reserved pilot cannot participate in a contact")
        };
        trial.time = time;
    }

    #[cfg(test)]
    fn trial_until(
        &mut self,
        world: &Flight,
        step: VehicleStep<'_>,
        warp: Option<usize>,
    ) -> Box<Flight> {
        let mut trial = self.snapshot(world);
        self.advance_trial(world, &mut trial, step, warp, false)
            .expect("only a speculative sweep can stop at a floor limit");
        trial
    }

    // Only the speculative shape search may discard a partial advance.
    // A replay to an already selected contact must run to completion.
    fn advance_trial(
        &mut self,
        world: &Flight,
        trial: &mut Flight,
        step: VehicleStep<'_>,
        warp: Option<usize>,
        probe_floor: bool,
    ) -> Result<(), f64> {
        // The pilot advances even for two colliding companions. Only
        // participants of this particular sweep use the coarser response.
        let mut rebound = None;
        let mut common = match step {
            VehicleStep::Rebound(t) => {
                let pair = self.pairs[0];
                rebound = Some(pair);
                let pilot = if pair[0] == 0 {
                    VehicleStep::Rebound(t)
                } else {
                    VehicleStep::Sweep(t)
                };
                self.advance_pilot(trial, pilot, warp);
                Some(t)
            }
            VehicleStep::Sweep(t) => {
                self.advance_pilot(trial, VehicleStep::Sweep(t), warp);
                Some(t)
            }
            other => {
                self.advance_pilot(trial, other, warp);
                None
            }
        };
        let sweep = common.is_some();
        loop {
            let until = trial.advance_companions(
                warp,
                common.as_deref_mut().map(|end| (&self.participants, end)),
                rebound.take(),
            );
            let earlier = if probe_floor
                && until == trial.time
                && trial.time > world.time
                && trial.debris.len() == world.debris.len()
                && !trial.has_docks()
            {
                // The pilot and participating companions already stopped
                // at their first ground impulse in advance_loaded.
                debug_assert!(sweep || !self.participants.contains(0));
                trial.probe_floor(world, &self.participants)?
            } else {
                trial.advance_debris(until, Some(world))
            };
            let Some(earlier) = earlier else { break };
            if earlier == world.time {
                // Guidance can stage or a newly requested jet pulse can
                // interrupt a coast immediately. The first ship still at
                // the start is the one that shortened the trial to zero.
                let i = trial
                    .companions
                    .iter()
                    .position(|s| s.time == earlier)
                    .expect("zero-duration vehicle transition");
                let changed = trial.companions.swap_remove(i);
                trial.clone_from(world);
                trial.companions[i] = changed;
                trial.gather_releases();
                break;
            }
            assert!(earlier > world.time && earlier < trial.time);
            self.stats.refinements += 1;
            trial.clone_from(world);
            let mut end = earlier;
            let step = if sweep {
                VehicleStep::Sweep(&mut end)
            } else {
                VehicleStep::Free(end)
            };
            self.advance_pilot(trial, step, warp);
        }
        Ok(())
    }

    fn forward(&mut self, world: &mut Flight, step: VehicleStep<'_>, warp: Option<usize>) {
        // Even a single dry part can interrupt the step to excavate terrain.
        // Only parked pieces are guaranteed to follow the pilot's clock here.
        if !world.companions.is_empty() || !world.debris.iter().all(Debris::parked) {
            let sweep = matches!(step, VehicleStep::Sweep(_));
            let mut trial = self.motion_snapshot(world, &step, warp, 0);
            self.advance_trial(world, &mut trial, step, warp, false)
                .expect("only a speculative sweep can stop at a floor limit");
            Self::accept_motion(world, &mut trial, sweep, 0);
            self.trial = Some(trial);
        } else {
            self.advance_pilot(world, step, warp);
            assert!(world.advance_pieces(warp).is_none());
        }
    }

    /// Once the active vehicle is clear of all swept tracks, a collision
    /// *between* pieces should not cost another guidance update. Keep the
    /// full pilot step speculative until all pieces reach the same time.
    fn advance_apart(&mut self, world: &mut Flight, target: f64) -> bool {
        // A second pilot can interrupt the step or enter a contact sweep.
        // Only a single pilot can reserve an uninterrupted path.
        if !world.companions.is_empty()
            || world.status != Status::Flying
            || world.tracking_target()
            || world.ground.transmitting
            || world.supports.involves(0)
            || self.pairs.is_empty() && world.debris.iter().all(Debris::parked)
        {
            return false;
        }
        let mut next = self.snapshot(world);
        next.advance_vehicle(target, None);
        // The ordinary one-pass case needs neither a second world copy
        // nor a separate pass over the tracks.
        if self.pairs.is_empty() && next.time == target && next.advance_pieces(None).is_none() {
            std::mem::swap(world, &mut next);
            self.trial = Some(next);
            world.commit_piece_cuts();
            return true;
        }
        if next.time != target
            || next.status != world.status
            || next.topology != world.topology
            || next.debris.len() != world.debris.len()
            || next.ground.transmitting
            || next.rupture_count() > 0
        {
            self.trial = Some(next);
            return false;
        }
        if self.pairs.is_empty() {
            next.debris.clone_from(&world.debris);
        }
        // Only the pieces' clock moves during the private solve. Guard the
        // whole pilot path throughout, including after every rebound or cut.
        let pilot = self.tracks.iter().find(|p| p.id == 0).unwrap();
        let end = next.collider(0);
        let drift = (end.pos - pilot.pos - pilot.vel * (target - world.time)).len();
        let radius = pilot.radius.max(drift + end.hull.radius(end.props.center));
        self.reserved = Some(PilotPath {
            start: world.time,
            pos: pilot.pos,
            vel: pilot.vel,
            radius,
        });
        next.time = world.time;
        let count = self.starts.len();
        let stats = self.stats;
        self.trial = self.spare.take();
        self.propagate(
            &mut next,
            target,
            None,
            0,
            false,
            !world.emitters.is_empty(),
        );
        self.reserved = None;
        self.spare = self.trial.take();
        let complete = next.time == target && !self.stats.limited;
        if complete {
            std::mem::swap(world, &mut next);
        } else {
            // A redirected or newly released piece can enter the pilot's
            // path. Retry on the common clock from the original state.
            self.starts.truncate(count);
            self.stats = stats;
            self.loaded.clear();
            self.pressures.clear();
            self.candidates(world, target - world.time);
        }
        self.trial = Some(next);
        complete
    }

    pub fn advance(
        &mut self,
        world: &mut Flight,
        target: f64,
        warp: Option<usize>,
        burning: usize,
        firing: bool,
    ) {
        // Several tank pulses can divide one requested interval. Preserve
        // the accepted contacts and charge them to the same warp budget.
        self.stats = world.encounters;
        #[cfg(test)]
        {
            self.first_push = None;
        }
        self.propagate(world, target, warp, burning, true, firing);
        world.encounters = self.stats;
    }

    fn propagate(
        &mut self,
        world: &mut Flight,
        target: f64,
        warp: Option<usize>,
        burning: usize,
        mut allow_apart: bool,
        firing: bool,
    ) {
        use intercept::Screen;
        let began = world.time;
        let pieces = world.debris.len();
        let initial_hits = world.collision_count;
        let long = target - world.time > CONTROL_DT + 1e-9;
        self.loaded.clear();
        self.pressures.clear();
        let mut budget = if warp.is_some() {
            4096usize.saturating_sub(self.stats.curved_intervals)
        } else {
            usize::MAX
        };
        let mut limit = 2_f64;
        // Keep a shorter trial for every clear prefix. Remember which
        // pair set the limit so another impact cannot release it.
        let mut drag_step: Option<(f64, [usize; 2])> = None;
        #[derive(Clone, Copy, PartialEq)]
        enum Phase {
            Free,
            JustHit,
            Supported,
        }
        let mut phase = Phase::Free;
        // Local to this advance. A cut or a new pair starts a fresh run.
        let mut stalled = None;
        let mut repeats = 0;
        let mut short = false;
        let mut local_through = if self.reserved.is_some() {
            target
        } else {
            world.time
        };
        let mut passive = 0;
        while world.time < target {
            // The old ray ends at a fracture, including cuts accepted
            // by a compression step or a private sweep of just the pieces.
            if firing && world.debris.len() != pieces {
                break;
            }
            // A retry, topology change or pressure step ends the run.
            let previous = std::mem::take(&mut passive);
            // Only accepted common epochs reach this point. Return before
            // another sweep can carry a new source past its neighbours.
            if (world.time != began || world.collision_count != initial_hits)
                && (world.rock_event_pending()
                    || world.earthworks_interrupt(long)
                    || world.rupture_count() > burning
                    || (long && world.time > began && world.collision_count != initial_hits))
            {
                break;
            }
            if let Some(pulse) = world.compression.take() {
                phase = Phase::Free;
                if self.compress(world, pulse, target) {
                    continue;
                }
                world.last_collision.as_mut().unwrap().dissipated += pulse.stored;
                // Retain substep resolution for the first ordinary solve.
                // Releasing the mode at t=0 can still close a new rim
                // before the end of a whole tick.
                limit = compression::STEP;
                world.manifold.handoff = Some(manifold::Handoff {
                    time: world.time,
                    bodies: pulse.bodies,
                    features: pulse.features,
                });
                local_through = world.time + CONTROL_DT;
            } else if world.manifold.handoff.is_some_and(|h| h.time != world.time) {
                world.manifold.handoff = None;
            }
            if !world.supports.is_empty() {
                world.wake_dependents();
            }
            // No relative motion can create a new contact between fixed
            // poses. Carry each anchor directly to the requested epoch,
            // without building swept pairs or copying a trial world.
            if self.reserved.is_none()
                && world.ships().all(|ship| {
                    (ship.ground.stationary().is_some() && !ship.driving())
                        || (ship.status == Status::Pad && !ship.gear.moving())
                })
                && world.debris.iter().all(Debris::parked)
            {
                world.advance_vehicle(target, warp);
                assert!(world.advance_pieces(warp).is_none());
                break;
            }
            let start = world.time;
            let count = world.debris.len();
            let impacts = world.collision_count;
            if warp.is_some()
                && (self.stats.trials >= 128
                    || self.stats.batches >= 2048
                    || self.stats.casts >= 16384)
            {
                self.stats.limited = true;
                break;
            }
            // Direction and relative-velocity holds sample the target
            // from the same accepted epoch as the pilot. Do not run
            // several servo updates against an old target pose.
            let linked = world.has_docks();
            let end = if linked || world.tracking_target() {
                target.min(start + CONTROL_DT)
            } else {
                target
            };
            let mut until = end.min(start + limit);
            let mut local = true;
            if !linked && start >= local_through && limit >= CONTROL_DT {
                match self.index.screen(world, end, &mut self.stats, &mut budget) {
                    Screen::ClearTo(t) => {
                        until = t;
                        local = false;
                    }
                    Screen::Local => local_through = start + 0.25,
                    Screen::Limit(t) => {
                        if t > start {
                            self.forward(world, VehicleStep::Free(t), warp);
                            world.commit_piece_cuts();
                        }
                        self.stats.limited = true;
                        break;
                    }
                }
            }
            if local {
                self.candidates(world, until - start);
                // Under guidance a long inertial screen cannot promise a
                // burn-free interval. Recheck a shorter bound before taking
                // the costly contact path. At two seconds the two gravity
                // margins alone can overlap across a 48 m separation.
                if warp.is_some()
                    && world.autopilot
                    && until - start > 0.25
                    && !self.pairs.is_empty()
                {
                    until = start + 0.25;
                    self.candidates(world, until - start);
                }
                if self.pairs.first().is_some_and(|pair| pair[0] == 0) {
                    if self.reserved.is_some() {
                        return;
                    }
                } else if allow_apart
                    && !linked
                    && start == began
                    && until == target
                    && warp.is_none()
                    && !long
                    && burning == 0
                    && impacts == initial_hits
                    && self.advance_apart(world, target)
                {
                    return;
                }
            } else {
                self.pairs.clear();
            }
            allow_apart = false;
            // One impact can drive a loose part into another surface
            // already touching it. Check that exact pose before advancing
            // every other body on a trial which would be discarded. Only
            // try once at this epoch. All positive times still need a cast.
            if phase == Phase::JustHit && !self.pairs.is_empty() && warp.is_none() {
                phase = Phase::Free;
                self.reset_proxies(world);
                if self.simultaneous(world, world, 0.) {
                    self.resolve(world, 0., false);
                    phase = Phase::Supported;
                    continue;
                }
            }
            let mut next_phase = Phase::Free;
            let mut grow_from_prefix = false;
            let mut short_pair = None;
            let mut prefix_floor = FLEX_INTERVAL;
            if self.pairs.is_empty() {
                if local
                    || !self
                        .index
                        .advance_clear(world, until, warp, &mut self.stats)
                {
                    self.forward(world, VehicleStep::Free(until), warp);
                }
            } else {
                // A sixth of a tick keeps the fall from rest on Earth (38 um)
                // within the 50 um position tolerance while a stack settles.
                let mut max_turn = if self.stats.trials >= 4 && self.recent_pairs(start) >= 3 {
                    // Three or more loaded pairs can interrupt one another.
                    // After repeated trials, predict only to the next elastic
                    // response to keep a changing contact face in view.
                    crate::craft::structure::RESPONSE_STEP
                } else if world.supports.stacking() {
                    CONTROL_DT / 6.
                } else {
                    CONTROL_DT
                };
                let mut track_material = false;
                let mut driven_flex = false;
                self.participants.clear();
                for &id in self.pairs.iter().flatten() {
                    if !self.participants.insert(id) {
                        continue;
                    }
                    let view = world.collider(id);
                    if id > world.companions.len() && view.thrust > 0. {
                        let change = world.piece(id).feed_change();
                        if change > start {
                            until = until.min(change);
                        }
                    }
                    if !view.rest {
                        let driving = view.gear.requested();
                        let vibrating = view.field.mode().active();
                        track_material |= driving || vibrating && view.coast.is_some();
                        driven_flex |= driving && vibrating;
                    }
                    let rate = view.spin.len();
                    if rate * max_turn > 0.12 {
                        max_turn = 0.12 / rate;
                    }
                }
                // Limit a free pair's elastic envelope to one nominal
                // physics tick. After a possible crossing, take a short
                // grid-aligned step. Give an opening pair one more wide
                // sweep before staying on the material clock.
                const STEP: f64 = crate::craft::structure::RESPONSE_STEP;
                let rebound = track_material
                    && self.stats.refinements < 2
                    && (start + 2. * STEP).next_up() < until
                    && until - start <= CONTROL_DT + 1e-9
                    && warp.is_none()
                    && world.supports.is_empty()
                    && self.pairs.len() == 1
                    && self.pairs[0].iter().all(|&id| {
                        world
                            .ship(id)
                            .is_some_and(|ship| ship.can_sweep_rebound(until - start))
                    });
                if rebound {
                    if until - start > 0.5 * CONTROL_DT + 1e-9 {
                        until = start + 0.5 * CONTROL_DT;
                    }
                } else if track_material {
                    // Flex can unload the foot and let the drive recover
                    // between impulses. Resolve that cycle at half steps,
                    // still aligned to the frame clock after a partial hit.
                    let step = if driven_flex { 0.5 * STEP } else { STEP };
                    let next = ((start / step + 1e-7).floor() + 1.) * step;
                    if next > start && next + 1e-9 < until {
                        until = next;
                    }
                }
                if !long {
                    max_turn = max_turn.min(drag_step.map_or(CONTROL_DT, |(limit, _)| limit));
                }
                until = until.min(start + max_turn);
                if until <= start {
                    break;
                }
                self.stats.trials += 1;
                // A candidate involving the pilot must use the same
                // pre-cut geometry on the trial and any shorter replay.
                let step = if rebound {
                    VehicleStep::Rebound(&mut until)
                } else {
                    self.pair_step(world, &mut until)
                };
                let mut trial = self.motion_snapshot(world, &step, warp, previous);
                // Avoid the extra pass on ordinary first attempts. A
                // repeated floor strike can reject a sweep before all
                // the loose parts have reached the trial endpoint.
                let check = self.stats.refinements > 0;
                let mut probe = self.advance_trial(world, &mut trial, step, warp, check);
                let dt = trial.time - start;
                if rebound
                    && probe.is_ok()
                    && (start + STEP).next_up() < trial.time
                    && self.pairs[0].iter().any(|&id| {
                        let end = trial.collider(world.trial_id(&trial, id));
                        end.coast.is_none() || end.hull.pushed_since(start) || end.rest
                    })
                {
                    // A projection or interrupted coast invalidates the
                    // elastic envelope recorded during this trial.
                    probe = Err(STEP);
                }
                // A commanded stage can release at the initial epoch.
                // A free pilot outside the candidate set can also shed
                // hardware mid-step. Limit the unswept span in that case.
                if trial.debris.len() != count && dt > 1e-6 {
                    self.stats.refinements += 1;
                    self.trial = Some(trial);
                    limit = dt * 0.5;
                    continue;
                }
                if dt <= 0. || trial.debris.len() != count {
                    Self::accept_motion(world, &mut trial, true, 0);
                } else {
                    match probe.and_then(|()| {
                        self.first_sweep(
                            world,
                            &trial,
                            dt,
                            phase == Phase::Supported,
                            rebound,
                            &mut drag_step,
                        )
                    }) {
                        Err(shorter) => {
                            self.stats.refinements += 1;
                            // A real ground strike can be closer than the
                            // simultaneous-contact tolerance. Retry it if
                            // the clock can represent a strictly shorter step.
                            let retry = start + shorter;
                            let progress = retry > start && retry < trial.time;
                            limit = if progress && trial.time - retry <= FLEX_INTERVAL {
                                self.refine_ground(world, &mut trial, retry)
                            } else {
                                shorter
                            };
                            self.trial = Some(trial);
                            if !progress {
                                self.stats.limited = true;
                                break;
                            }
                            continue;
                        }
                        Ok(t) => {
                            if t >= dt {
                                let first = trial.companions.len();
                                let carried =
                                    Self::accept_motion(world, &mut trial, true, previous);
                                if !long && world.time < target && self.contacts.is_empty() {
                                    passive = world.passive_tail(first, carried, target);
                                }
                            } else if start + t > start {
                                self.trial = Some(trial);
                                let mut end = start + t;
                                let step = self.pair_step(world, &mut end);
                                self.forward(world, step, warp);
                                trial = self.trial.take().unwrap();
                                if world.time < start + t {
                                    self.contacts.clear();
                                } else if world.debris.len() == count {
                                    until = world.time;
                                    let first = self.contacts.first().map(|c| (c.ids, c.features));
                                    self.contacts.retain(|c| {
                                        let pair = c.ids.map(|id| world.collider(id));
                                        let pushed =
                                            pair.iter().any(|v| v.hull.pushed_since(start));
                                        let projected = pushed
                                            || c.ids.iter().any(|&i| self.sweeps[i].projected);
                                        if c.reached(pair, projected) {
                                            return true;
                                        }
                                        // A ground correction at the trial end
                                        // can predict a hit that vanishes on
                                        // replay. After repeated misses bisect
                                        // even a sub-microsecond trial. Keeping
                                        // that floor can repeat a picosecond
                                        // prefix thousands of times.
                                        if projected && !pushed {
                                            prefix_floor = prefix_floor.min(0.5 * dt);
                                        }
                                        grow_from_prefix |= pushed;
                                        false
                                    });
                                    grow_from_prefix &= self.contacts.is_empty();
                                    // Repeated misses after support projection, or a
                                    // grazing edge that keeps consuming only a tiny
                                    // fraction of the trial. Keep fresh impacts exact.
                                    if grow_from_prefix || (t <= FLEX_INTERVAL && t < dt / 16.) {
                                        short_pair = first;
                                    }
                                    grow_from_prefix &= t < dt / 16.;
                                }
                            }
                            if !self.contacts.is_empty() && world.debris.len() == count {
                                // A new touch ends the unloaded motion. It cannot
                                // spend the motor's torque for the preceding gap.
                                self.resolve(world, world.time - start, t >= dt);
                                if world.time == start {
                                    debug_assert!(phase != Phase::Supported);
                                    phase = Phase::Supported;
                                    self.trial = Some(trial);
                                    if warp.is_some() && impacts != world.collision_count {
                                        break;
                                    }
                                    continue;
                                }
                                // A sliding pair can keep closing along a stack axis.
                                // Drop its limit only when the relative velocity no
                                // longer calls for a drag fit, even for a full tick.
                                if let Some((_, ids)) = drag_step
                                    && self.contacts.iter().any(|c| c.ids == ids)
                                {
                                    let [a, b] = ids.map(|id| {
                                        world
                                            .ship(id)
                                            .map_or_else(|| world.piece(id).vel, |s| s.vel)
                                    });
                                    let dv = b - a;
                                    if dv.dot(dv) * CONTROL_DT.powi(2)
                                        <= encounter::LINK_SKIN.powi(2)
                                    {
                                        drag_step = None;
                                    }
                                }
                                // Probe short contact chains only. A second
                                // static pass seldom pays on long intervals.
                                if world.time - start < SHORT_IMPACT {
                                    next_phase = Phase::JustHit;
                                }
                                until = until.min(start + t);
                            }
                        }
                    }
                }
                self.trial = Some(trial);
            }
            world.commit_piece_cuts();
            // If an event consumed a tiny fraction of a full sweep,
            // shorten the following chord. Otherwise the same grazing
            // feature may appear to cross thousands of times as the
            // accelerated path peels away from that chord.
            let advanced = world.time - start;
            // A rolling support may change edges halfway along a chord.
            // If the replay still bears on the ground but misses a very
            // early predicted hit, even the usual minimum chord can span
            // that change again. Grow from the confirmed prefix instead.
            // All pairs are swept again with the original contact skin.
            const MIN_CHORD: f64 = CONTROL_DT / 96.;
            if let Some(pair) = short_pair
                && impacts == world.collision_count
            {
                if stalled != Some(pair) {
                    stalled = Some(pair);
                    repeats = 0;
                }
                repeats += 1;
                // After two retries on the same features, let this
                // prefix grow below the usual chord floor as well.
                grow_from_prefix |= repeats >= 3;
            }
            // Tiny accepted steps can alternate between different edges
            // of the same sliding assembly. After two such steps with
            // no new impacts or cuts, let the next sweep grow from a
            // shorter chord. All pairs still get their ordinary casts.
            const SMALL: f64 = MIN_CHORD / 8.;
            let tiny = count == world.debris.len()
                && impacts == world.collision_count
                && !self.pairs.is_empty()
                && advanced > 0.
                && advanced < SMALL;
            limit = if grow_from_prefix && advanced * 2. < MIN_CHORD {
                (advanced * 2.).max(prefix_floor)
            } else if tiny && short {
                (advanced * 4.).max(SMALL)
            } else if advanced < SHORT_IMPACT && !self.pairs.is_empty() {
                (advanced * 4.).max((0.25 * limit).clamp(MIN_CHORD, CONTROL_DT / 12.))
            } else {
                2.
            };
            short = tiny;
            phase = next_phase;
            if phase == Phase::Free || count != world.debris.len() {
                world.manifold.handoff = None;
                self.loaded.clear();
            }
            if count != world.debris.len() {
                self.pressures.clear();
                stalled = None;
                continue;
            }
            if world.time < until
                || world.time == start
                || warp
                    .is_some_and(|i| impacts != world.collision_count || world.below_warp_band(i))
            {
                break;
            }
        }
    }
}

#[cfg(test)]
#[path = "intercraft/sleep.rs"]
mod sleep;

#[cfg(test)]
#[path = "intercraft/fast_pair.rs"]
mod fast_pair;

// Sample the two bodies immediately around impulse delivery. They can
// both be burning, so comparing consecutive ticks would include exhaust,
// external forces and spin changes from moving centres of mass.
#[cfg(test)]
struct StageMotion {
    mass: [f64; 2],
    pos: [Vec3; 2],
    vel: [Vec3; 2],
    spin: [Vec3; 2],
}

#[cfg(test)]
impl StageMotion {
    fn sample(f: &Flight) -> Self {
        let [b] = f.debris.as_slice() else {
            panic!("expected one released stage");
        };
        Self {
            mass: [f.mass(), b.mass()],
            pos: [f.pos, b.pos],
            vel: [f.vel, b.vel],
            spin: [f.angular_momentum(), b.angular_momentum()],
        }
    }
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct StageBalance {
    pub pushes: usize,
    pub impulse: f64,
    pub peak_spin: f64,
    pub linear: f64,
    pub angular: f64,
}

#[cfg(test)]
impl StageBalance {
    fn check(&mut self, before: StageMotion, after: StageMotion, time: f64) {
        assert_eq!(before.mass, after.mass);
        assert_eq!(before.pos, after.pos);
        let [a, b] = [0, 1].map(|i| (after.vel[i] - before.vel[i]) * before.mass[i]);
        let [x, y] = [0, 1].map(|i| after.spin[i] - before.spin[i]);
        // About the pilot's centre, only the stage has orbital momentum.
        let r = before.pos[1] - before.pos[0];
        let dp = (a + b).len();
        let dl = (x + y + r.cross(b)).len();
        assert!(
            dp < 1e-7 && dl < 1e-6,
            "at {time} s: {dp:e} N s, {dl:e} N m s"
        );
        self.linear = self.linear.max(dp);
        self.angular = self.angular.max(dl);
        self.peak_spin = self.peak_spin.max(x.len()).max(y.len());
        if b.len() > 1e-6 {
            self.pushes += 1;
            self.impulse += b.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_high_vesta_strike_can_deflect_a_track_outside_its_tangent() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        let b = Body::Vesta;
        f.orbit_test_at(b);
        let height = f.terrain().height(b, Vec3::Y, 0.);
        assert!(height > 25_000.);
        f.pos = b.position(0.) + Vec3::Y * (b.radius() + height + 50.);
        f.vel = b.velocity(0.) - Vec3::Y * 500.;
        let view = f.collider(0);
        let track = Track::new(0, &view, 0., 0.25);
        // Drift along Y alone would miss this off-axis neighbour.
        assert!(track.left < f.pos.x - 100. && track.right > f.pos.x + 100.);
    }

    #[test]
    fn t02_short_free_trials_keep_docking_and_instant_releases_on_the_common_clock() {
        let orbit = |craft: &Craft| {
            let mut ship = Flight::formation(craft, Site::Orbit).unwrap();
            ship.set_sas(false);
            ship.set_rcs(false);
            ship
        };
        let tank = orbit(&Craft::decode("KSP7 0 Ba").unwrap());
        let mut f = tank.clone();
        let mut station = orbit(&Craft::solar_station());
        station.pos = station.pos * -1.;
        station.vel = station.vel * -1.;
        station.displace(Vec3::ZERO);
        assert!(station.dock_command(DockState::Armed));
        station.bus.drain_test();
        assert!(!station.has_control() && station.quiet_in_vacuum());
        f.companions = vec![tank.clone().into(), station.into(), tank.clone().into()];
        let mut w = Workspace {
            trial: Some(Box::new(f.clone())),
            ..Workspace::default()
        };
        w.forward(&mut f, VehicleStep::Free(CONTROL_DT), None);
        assert!(!f.companions[1].docking.armed);
        assert!(f.ships().all(|s| s.time == CONTROL_DT));

        // A spent lower row can stage at the initial epoch. Neither the
        // other pilots nor the new release can go on to the trial end.
        for pilot in [0, 2] {
            let mut f = tank.clone();
            f.companions = vec![tank.clone().into(); 3];
            let s = f.ship_mut(pilot).unwrap();
            s.copy_vehicle(&orbit(&Craft::decode("KSP7 0 BaEa").unwrap()));
            s.set_autopilot(true);
            let reference = Workspace::default().trial(&f, CONTROL_DT, None);
            w.forward(&mut f, VehicleStep::Free(CONTROL_DT), None);
            assert_eq!(f.debris.len(), 1);
            assert_eq!(f.debris[0].time, 0.);
            assert_eq!(f.companions.len(), 3);
            for (s, r) in f.ships().zip(reference.ships()) {
                assert_eq!(s.time, 0.);
                assert!(bincode::serialize(s).unwrap() == bincode::serialize(r).unwrap());
            }
        }
    }

    #[test]
    fn t02_inert_companions_match_full_steps_and_recheck_activity() {
        let orbit = |code| {
            let mut ship = Flight::formation(&Craft::decode(code).unwrap(), Site::Orbit).unwrap();
            ship.set_sas(false);
            ship.displace(Vec3::Z * 10.);
            assert!(!ship.inert_companion(CONTROL_DT));
            ship.advance_vehicle(CONTROL_DT, None);
            ship
        };
        let mut full = orbit("KSP7 0 Ba");
        let mut tank = Companion::from(full.clone());
        for i in 1..=32 {
            let end = CONTROL_DT + (i as f64) * CONTROL_DT / 8.;
            assert!(tank.inert_companion(end - tank.time));
            tank.advance_companion(end, None, i % 2 == 0, None);
            full.advance_vehicle(end, None);
            assert!(bincode::serialize(&tank).unwrap() == bincode::serialize(&full).unwrap());
            if i == 16 {
                tank = bincode::deserialize(&bincode::serialize(&tank).unwrap()).unwrap();
            }
        }
        assert!(!orbit("KSP7 0 La").inert_companion(CONTROL_DT));
        assert!(!tank.inert_companion(2. * CONTROL_DT));
        tank.attitude.momentum = Vec3::X;
        assert!(!tank.inert_companion(CONTROL_DT));
        tank.attitude.momentum = Vec3::ZERO;
        tank.ground.pending[0].torque = Vec3::Y * 1e-12;
        assert!(!tank.inert_companion(CONTROL_DT));
        tank.ground.pending[0].torque = Vec3::ZERO;
        tank.crew.strain = 0.1;
        assert!(!tank.inert_companion(CONTROL_DT));
    }

    #[test]
    fn t02_short_sweeps_keep_a_changing_passive_suffix_on_its_original_orbit() {
        let orbit = |code| {
            let mut ship = Flight::formation(&Craft::decode(code).unwrap(), Site::Orbit).unwrap();
            ship.set_sas(false);
            ship
        };
        let mut f = orbit("KSP7 0 Ba");
        for i in 1..=7 {
            let mut ship = match i {
                3 => orbit("KSP7 0 PaWa"),
                4 | 5 => {
                    let mut moon = Flight::try_new(&Craft::decode("KSP7 0 Ba").unwrap()).unwrap();
                    moon.orbit_test_at(Body::Moon);
                    moon.set_sas(false);
                    if i == 4 {
                        // Change navball reference during the third sweep.
                        let body = moon.body;
                        let center = body.center(0.);
                        let r = body.radius()
                            + body.navball_altitudes().0
                            + 100. * CONTROL_DT * 2.5 / 8.;
                        moon.pos = center.r + Vec3::Y * r;
                        moon.vel = center.v - Vec3::Y * 100.;
                        assert!(moon.auto_orbit);
                    }
                    moon
                }
                6 => orbit("KSP7 0 BaBa"),
                _ => orbit("KSP7 0 Ba"),
            };
            ship.displace(Vec3::Z * ((i as f64 - 4.) * 150.));
            f.companions.push(ship.into());
        }
        // First use must trim the same quiet tail as later warm trials.
        let mut w = Workspace::default();
        let mut passive = 0;
        let mut baseline = f.clone();
        for (j, last) in [1, 1, 6, 2, 1, 7, 1, 1].into_iter().enumerate() {
            let mut end = (j + 1) as f64 * CONTROL_DT / 8.;
            let dt = end - f.time;
            let expected =
                Workspace::default().trial_until(&baseline, VehicleStep::Sweep(&mut end), None);
            w.pairs = vec![[0, last]];
            let step = VehicleStep::Sweep(&mut end);
            let mut trial = w.motion_snapshot(&f, &step, None, passive);
            let first = trial.companions.len();
            assert_eq!(first, last);
            w.advance_trial(&f, &mut trial, step, None, false).unwrap();
            assert_eq!(w.first(&f, &trial, dt, false), Ok(dt));
            assert!(w.contacts.is_empty());
            let carried = Workspace::accept_motion(&mut f, &mut trial, true, passive);
            assert_eq!(carried, passive.min(7 - last));
            passive = f.passive_tail(first, carried, CONTROL_DT);
            assert_eq!(f.companions[3].auto_orbit, j < 2, "sweep {j}");
            assert_eq!(passive, 7 - last.max(4));
            for (s, r) in f.ships().zip(expected.ships()) {
                assert_eq!(s.time, end);
                assert!(bincode::serialize(s).unwrap() == bincode::serialize(r).unwrap());
            }
            w.trial = Some(trial);
            baseline = *expected;
        }
    }

    #[test]
    fn t02_short_trials_keep_released_body_ids_across_a_quiet_suffix() {
        let mut tank =
            Flight::formation(&Craft::decode("KSP7 0 Ba").unwrap(), Site::Orbit).unwrap();
        tank.set_sas(false);
        let mut w = Workspace::default();
        // Change both the length of the retained prefix and the number of
        // fragments while reusing the same trial allocation.
        for pair in [[0, 5], [2, 5], [5, 6], [0, 5]] {
            let mut f = crossing(0.);
            for i in 1..=4 {
                let mut guest = tank.clone();
                guest.displace(Vec3::Z * (200. * i as f64));
                f.companions.push(guest.into());
            }
            let [a, b] = pair;
            if a == 2 {
                f.companions[1] = f.clone_vehicle().into();
                f.displace(Vec3::Z * -500.);
            } else if a == 5 {
                let mut left = f.debris[0].clone();
                left.pos = f.pos;
                left.vel = f.vel;
                f.debris.insert(0, left);
                f.displace(Vec3::Z * -500.);
            }
            let dt = 0.5 * CONTROL_DT;
            w.candidates(&f, dt);
            assert_eq!(w.pairs, [pair]);
            let mut end = dt;
            let step = w.pair_step(&f, &mut end);
            let mut trial = w.motion_snapshot(&f, &step, None, 0);
            assert_eq!(trial.companions.len(), if a == 2 { 2 } else { 0 });
            assert_eq!(f.trial_id(&trial, b), trial.body_count() - 1);
            w.advance_trial(&f, &mut trial, step, None, false).unwrap();
            let first = w.first(&f, &trial, dt, false).unwrap();
            assert!(first > 0. && first < dt);
            assert!(!w.contacts.is_empty() && w.contacts.iter().all(|c| c.ids == pair));
            let mut full = Workspace::default();
            full.candidates(&f, dt);
            let mut target = dt;
            let step = full.pair_step(&f, &mut target);
            let reference = full.trial_until(&f, step, None);
            assert_eq!(full.first(&f, &reference, dt, false), Ok(first));
            Workspace::accept_motion(&mut f, &mut trial, a < 5, 0);
            for (ship, expected) in f.ships().zip(reference.ships()) {
                assert!(bincode::serialize(ship).unwrap() == bincode::serialize(expected).unwrap());
            }
            w.trial = Some(trial);
        }
    }

    #[test]
    fn t02_short_trials_keep_high_ship_ids_and_replay_a_remote_cutoff() {
        let orbit = |code| {
            let mut ship = Flight::formation(&Craft::decode(code).unwrap(), Site::Orbit).unwrap();
            ship.set_sas(false);
            ship
        };
        let tank = orbit("KSP7 0 Ba");
        let mut formation = tank.clone();
        for i in 1..=70 {
            let mut s = if i == 70 {
                orbit("KSP7 0 PaWa")
            } else {
                tank.clone()
            };
            s.pos = formation.pos + Vec3::Z * (i as f64 * 150.);
            formation.companions.push(s.into());
        }
        let mut w = Workspace {
            trial: Some(Box::new(formation.clone())),
            // The highest participating ID need not be in the final pair.
            pairs: vec![[0, 65], [1, 2]],
            ..Workspace::default()
        };
        for cutoff in [false, true] {
            let mut f = formation.clone();
            if cutoff {
                let mut rocket = orbit("KSP7 0 BaDa");
                rocket.set_throttle(1.);
                let full = rocket.layout.routing.pulse(0, 1.);
                rocket.consume(&full, full.duration - 0.5 * CONTROL_DT);
                rocket.pos = f.companions[67].pos;
                f.companions[67] = rocket.into();
            }
            let mut until = CONTROL_DT;
            let mut end = until;
            let reference =
                Workspace::default().trial_until(&f, VehicleStep::Sweep(&mut end), None);
            let step = VehicleStep::Sweep(&mut until);
            let mut trial = w.motion_snapshot(&f, &step, None, 0);
            assert_eq!(trial.companions.len(), if cutoff { 68 } else { 65 });
            w.advance_trial(&f, &mut trial, step, None, false).unwrap();
            assert_eq!(w.first(&f, &trial, trial.time, false), Ok(trial.time));
            assert!(w.contacts.is_empty() && f.ships().all(|s| s.time == 0.));
            if cutoff {
                assert!((trial.time - 0.5 * CONTROL_DT).abs() < 1e-12);
                assert_eq!(trial.companions.len(), 70);
            }
            Workspace::accept_motion(&mut f, &mut trial, true, 0);
            w.trial = Some(trial);
            assert_eq!(f.companions.len(), 70);
            for (s, r) in f.ships().zip(reference.ships()) {
                assert_eq!(s.time, reference.time);
                assert!(bincode::serialize(s).unwrap() == bincode::serialize(r).unwrap());
            }
        }

        // A coasting last ship near the atmosphere must stay on the
        // synchronized path even if it is outside every candidate pair.
        let last = formation.companions.last_mut().unwrap();
        last.pos = Vec3::Y * (EARTH_RADIUS + last.body.atmosphere() + 3.);
        last.vel = Vec3::Y * -1000.;
        last.displace(Vec3::ZERO);
        let trial = w.motion_snapshot(&formation, &VehicleStep::Free(CONTROL_DT), None, 0);
        assert_eq!(trial.companions.len(), 70);
    }

    #[test]
    fn t02_single_part_warps_match_vehicle_steps_on_both_primaries() {
        for body in [Body::Earth, Body::Moon] {
            let mut checked = 0;
            let mut tanks = 0;
            // Include the scenario-only tanks absent from the editor tiles.
            for part in (0..=u16::MAX).filter_map(Part::from_code) {
                let mut craft = Craft::empty();
                if craft.insert(part, 0).is_err() {
                    continue;
                }
                let Ok(mut ship) = Flight::formation(&craft, Site::Orbit) else {
                    continue;
                };
                ship.set_sas(false);
                ship.body = body;
                let center = body.center(ship.time);
                let r = body.radius() + 1_200_000.;
                ship.pos = center.r + Vec3::Y * r;
                ship.vel = center.v + Vec3::Z * (body.mu() / r).sqrt();
                ship.displace(Vec3::ZERO);
                ship.advance_vehicle(CONTROL_DT, None);
                let mut reference = ship.clone();
                let mut ship = Companion::from(ship);
                for (band, dt) in [(0, 20. * CONTROL_DT), (5, 64.), (7, 63.75)] {
                    if !ship.inert_at_warp(dt, band) {
                        continue;
                    }
                    let end = ship.time + dt;
                    assert!(ship.sample_inert(end));
                    reference.advance_vehicle(end, Some(band));
                    assert!(
                        bincode::serialize(&ship).unwrap()
                            == bincode::serialize(&reference).unwrap(),
                        "{body:?} part {} at {end}",
                        part.spec().code
                    );
                    checked += 1;
                    tanks += usize::from(part == Part::Tank);
                }
            }
            eprintln!("{body:?}: {checked} inert advances");
            assert_eq!(tanks, 3);
        }
    }

    #[test]
    fn t02_clear_warp_honors_the_first_ships_altitude_stop() {
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let band = TIME_WARP_RATES.len() - 1;
        let warp = Some(band);
        let end = 1.;
        let ship = |altitude| {
            let mut s = Flight::formation(&tank, Site::Orbit).unwrap();
            s.set_sas(false);
            s.pos = Vec3::Y * (EARTH_RADIUS + altitude);
            s.vel = Vec3::Z * (EARTH_MU / s.pos.len()).sqrt() - Vec3::Y * 10.;
            s.displace(Vec3::ZERO);
            assert!(!s.inert_coast(end, 0.));
            s.advance_vehicle(CONTROL_DT, None);
            s
        };
        let floor = Body::Earth.time_warp_altitudes()[band];
        let low = floor + 5.;
        for descending in [None, Some(0), Some(2)] {
            let mut f = ship(if descending == Some(0) {
                low
            } else {
                floor + 10_000.
            });
            f.companions.push(ship(1_220_000.).into());
            f.companions.push(
                ship(if descending == Some(2) {
                    low
                } else {
                    1_240_000.
                })
                .into(),
            );
            let mut w = Workspace::default();
            let mut budget = usize::MAX;
            assert!(matches!(
                w.index.screen(&f, end, &mut w.stats, &mut budget),
                intercept::Screen::ClearTo(t) if t == end
            ));
            let reference = w.trial(&f, end, warp);
            let accepted = w.index.advance_clear(&mut f, end, warp, &mut w.stats);
            assert_eq!(accepted, descending != Some(2));
            if !accepted {
                assert!(f.ships().all(|s| s.time == CONTROL_DT));
                w.forward(&mut f, VehicleStep::Free(end), warp);
            }
            if descending.is_some() {
                assert!((0.49..0.51).contains(&f.time));
            } else {
                assert_eq!(f.time, end);
            }
            for (s, r) in f.ships().zip(reference.ships()) {
                assert_eq!(s.time, f.time);
                assert!(bincode::serialize(s).unwrap() == bincode::serialize(r).unwrap());
            }
        }
    }

    #[test]
    fn t02_clear_fleet_keeps_vehicle_updates_and_rechecks_controls() {
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let probe = Craft::decode("KSP7 0 PaWa").unwrap();
        let mut f = Flight::formation(&tank, Site::Orbit).unwrap();
        for craft in [&tank, &probe, &probe] {
            let id = f.add_ship(craft, Site::Orbit).unwrap();
            f.ship_mut(id).unwrap().set_sas(false);
        }
        let mut w = Workspace::default();
        let charge = f.companions[1].electricity().charge;
        for tick in 1..=4 {
            let t = tick as f64 * CONTROL_DT;
            let mut budget = usize::MAX;
            assert!(matches!(
                w.index.screen(&f, t, &mut w.stats, &mut budget),
                intercept::Screen::ClearTo(end) if end == t
            ));
            let expected = w.trial(&f, t, None);
            assert!(w.index.advance_clear(&mut f, t, None, &mut w.stats));
            // Companions are serialized individually in a flight save.
            for (ship, ordinary) in f.ships().zip(expected.ships()) {
                assert_eq!(ship.time, t);
                assert!(bincode::serialize(ship).unwrap() == bincode::serialize(ordinary).unwrap());
            }
        }
        assert!(f.companions[1].electricity().charge < charge);
        assert!(w.stats.cache_hits > 0);

        let t = f.time + CONTROL_DT;
        let mut budget = usize::MAX;
        assert!(matches!(
            w.index.screen(&f, t, &mut w.stats, &mut budget),
            intercept::Screen::ClearTo(end) if end == t
        ));
        assert!(!w.index.advance_clear(&mut f, t, Some(1), &mut w.stats));
        let mut hot = f.clone();
        hot.companions[0].thermal.illuminate(0, [0.125; 8]);
        assert!(!w.index.advance_clear(&mut hot, t, None, &mut w.stats));

        // Steering can change without invalidating the enclosing sphere.
        // The cached clearance alone cannot authorize an in-place step.
        f.companions[2].steer(1., 0., 0.);
        assert!(matches!(
            w.index.screen(&f, t, &mut w.stats, &mut budget),
            intercept::Screen::ClearTo(end) if end == t
        ));
        assert!(!w.index.advance_clear(&mut f, t, None, &mut w.stats));
        assert!(f.ships().all(|s| s.time < t));
        f.step_to(t);
        assert!(f.ships().all(|s| s.time == t));
        assert_ne!(f.companions[2].angular_momentum(), Vec3::ZERO);
    }

    #[test]
    fn persistent_stack_wakes_when_its_base_is_culled_after_pilot_change() {
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let mut f = Flight::formation(&tank, Site::Orbit).unwrap();
        f.add_ship(&tank, Site::Orbit).unwrap();
        let remote = f.add_ship(&tank, Site::Orbit).unwrap();
        f.debris.push(debris::release_whole(&f));
        for i in [0, 1, 3] {
            f.park_body(i);
        }
        f.supports
            .sleeping
            .extend([0, 1, 3].map(|member| rest::Link { member, group: 0 }));
        f.focus_ship(remote).unwrap();
        assert!(!f.grounded() && f.companions.iter().all(|s| s.grounded()));
        f.remove_debris(&[0]).unwrap();
        assert!(f.ships().all(|s| !s.grounded()));
        assert!(f.supports.is_empty());
    }

    #[test]
    fn a_ground_projection_can_slide_a_resting_pair_apart() {
        let a = Path {
            center: Vec3::ZERO,
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
            piece: encounter::Piece::sphere(Vec3::ZERO, 0.5),
        };
        let b = Path {
            center: Vec3::X * (1. - SLOP),
            ..a
        };
        let (first, _) = encounter::support(a, b, 0.).unwrap();
        // The chord initially closes on X while the projection along
        // Y lifts the piece clear. A far-side exit or enough rotation
        // to close the gap again cannot use this shortcut.
        let end = Path {
            center: Vec3::new(0.99, 0.2, 0.),
            ..b
        };
        assert!(projected_exit(a, end, first, 1e-6));
        assert!(!projected_exit(a, b, first, 1e-6));
        assert!(!projected_exit(a, end, first, SLOP));
        let through = Path {
            center: Vec3::X * -1.1,
            ..b
        };
        assert!(!projected_exit(a, through, first, 1e-6));
    }

    #[test]
    fn a_ground_projection_can_reverse_the_nearest_face_of_embedded_debris() {
        let mut f = Flight::try_new(&Craft::lunar()).unwrap();
        f.tear_test();
        let height = f.center_altitude() - f.altitude();
        f.pos = Vec3::Y * (Body::Earth.radius() + height + 1.);
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 200.;
        // One piece is projected over two metres out of the ground.
        // Halving the interval used to repeat that same displacement
        // down to the last representable clock increment at 0.132586 s.
        for _ in 0..10 {
            let target = f.time + CONTROL_DT;
            f.step(CONTROL_DT);
            assert_eq!(f.time, target);
            assert!(!f.encounters.limited);
            assert!(f.debris().iter().all(|d| d.time == f.time));
        }
        assert!(!f.debris().is_empty());
    }

    #[test]
    fn t05_a_tank_folds_at_touchdown() {
        let dt = 0.001;
        let impact = |craft: &Craft, speed: f64, angle: f64| {
            let mut start = Flight::try_new(craft).unwrap();
            start.launch();
            start.set_throttle(0.);
            start.attitude.basis = start.attitude.basis.turn(Vec3::X * angle);
            start.pos = start.pos + Vec3::Y * (dt * speed - start.altitude());
            start.vel = start.body.surface_velocity(start.pos) - Vec3::Y * speed;
            let mut end = start.clone();
            end.time += dt;
            end.pos = end.pos - Vec3::Y * (speed * dt + 1e-8);
            end.contact_step(dt, Vec3::ZERO, false, None);
            let mut w = Workspace::default();
            w.reset_proxies(&start);
            w.proxy(0, &start, &end, dt);
            let swept = w.solids[0].path;
            let drop = swept.at(dt).center.y - swept.center.y;
            assert!((drop + speed * dt).abs() < 1e-6, "{drop}");
            (end, swept.at(dt))
        };

        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let (end, swept) = impact(&tank, 18., 0.);
        assert!(end.part_crush()[0].axial > 0. && end.part_crush()[0].axial <= (18. * dt) as f32);
        let after = end.collider(0).test_piece(0);
        let tip = |p: Path| p.center.y + p.piece.support(Vec3::Y).y;
        // Centre of mass is continuous. The moving tip jumps only as
        // the shell shortens, by half the new crush depth for a lone tank.
        let jump = tip(swept) - tip(after);
        assert!((jump - 0.5 * f64::from(end.part_crush()[0].axial)).abs() < 1e-6);
        let mut w = Workspace::default();
        w.reset_proxies(&end);
        w.proxy(0, &end, &end, 0.);
        assert_eq!(tip(w.solids[0].path), tip(after));

        // The adapter is as wide as the uncrushed tank. As the tank
        // caves in sideways the adapter must stay above the ground,
        // without changing the swept approach to the impact.
        let mut stack = Craft::empty();
        for part in [Part::Adapter, Part::Core] {
            stack.insert(part, stack.stack_len()).unwrap();
        }
        let (end, swept) = impact(&stack, 12., std::f64::consts::FRAC_PI_2);
        assert!(end.part_crush()[1].radial() > 0.05);
        assert!(end.pos.y - swept.center.y > 0.01);
        assert!(end.altitude().abs() < 1e-6);
    }

    // The formation target starts horizontal. Keep the pilot in orbit.
    fn part_above_apron(design: &Craft, gap: f64, speed: f64) -> Flight {
        let mut f = Flight::try_new(design).unwrap();
        f.rendezvous_test(design, Approach::Formation).unwrap();
        f.set_sas(false);
        let piece = &mut f.debris[0];
        let width = f64::from(piece.instances()[0].part.spec().width);
        let floor = f.body.radius() + f.terrain.height(f.body, Vec3::Y, f.time);
        piece.pos = Vec3::Y * (floor + 0.5 * width + gap);
        piece.vel = f.body.surface_velocity(piece.pos) - Vec3::Y * speed;
        f
    }

    // Keep the ground strike isolated from a fuel pulse at impact.
    fn dry_tank_above_apron(speed: f64) -> Flight {
        let mut tank = Craft::decode("KSP7 0 ~FF03a").unwrap();
        tank.set_config(
            0,
            crate::craft::Config {
                fuel: 0,
                oxidizer: 0,
                ..Default::default()
            },
        )
        .unwrap();
        part_above_apron(&tank, 0.025, speed)
    }

    #[test]
    fn a_projection_through_a_neighbour_first_loads_the_floor_and_both_pieces() {
        let mut f = dry_tank_above_apron(1.);
        let width = f64::from(f.debris[0].instances()[0].part.spec().width);
        f.debris[0].pos.y -= 0.026;
        let mut above = f.debris[0].clone();
        above.pos.y += width - 0.001;
        f.debris.push(above);

        let dt = FLEX_INTERVAL * 0.5;
        let mut w = Workspace::default();
        w.candidates(&f, dt);
        let mut trial = w.trial(&f, f.time + dt, None);
        assert!(trial.collider(1).hull.pushed_since(f.time));
        // Model a correction large enough to cross the entire upper
        // piece. The two started in contact with no relative speed.
        trial.debris[0].pos = trial.debris[1].pos + Vec3::Y * (width + 0.1);
        assert_eq!(w.first(&f, &trial, dt, false), Ok(0.));
        assert!(w.contacts.iter().any(|c| c.ids == [1, 2]));
        assert!(w.first(&f, &trial, dt, true).is_err());
    }

    #[test]
    fn shallow_touch_above_buried_debris_does_not_stall_the_fleet() {
        // Model the steep ground tangent left by an impact. Its correction
        // would move the lower tank into its slightly separating neighbour,
        // changing the nearest face even on a one-increment trial.
        let mut f = dry_tank_above_apron(5.);
        f.step(0.001);
        let width = f64::from(Part::ReferenceTank.spec().width);
        let lower = &mut f.debris[0];
        lower.pos.y = Body::Earth.radius() - 0.25 * width;
        let mut above = lower.clone();
        above.pos = lower.pos + Vec3::new(0., 0.8, 0.6) * (width - 1e-8);
        above.vel.y += 0.1;
        f.debris.push(above);

        let mut w = Workspace::default();
        let dt = f.time.next_up() - f.time;
        w.candidates(&f, dt);
        let trial = w.trial(&f, f.time + dt, None);
        assert!(trial.collider(1).hull.pushed_since(f.time));
        assert!(w.first(&f, &trial, dt, true).is_err());
        assert_eq!(w.first(&f, &trial, dt, false), Ok(0.));
        let touch = w.contacts.iter().find(|c| c.ids == [1, 2]).unwrap();
        assert!(touch.hit.penetration > 0. && touch.hit.penetration < encounter::TOL);
        let mut solved = f.clone();
        w.resolve(&mut solved, 0., false);
        for pair in [[1, 2], [f.body_count(), 1]] {
            assert!(w.contacts.iter().any(|c| c.ids == pair && c.push > 0.));
        }
        let end = f.time + CONTROL_DT;
        f.step(CONTROL_DT);
        assert_eq!(f.time, end);
        assert!(!f.encounters.limited);
        assert_eq!(f.debris.len(), 2);
        assert!(f.debris.iter().all(|d| d.time == end));
        assert!(f.debris[0].vel.y > 0.);
        assert!(f.debris[1].vel.y > -4.);
    }

    #[test]
    fn t05_dry_debris_excavates_during_a_warped_step() {
        let mut f = dry_tank_above_apron(160.);
        let end = 8. * CONTROL_DT;
        f.step_to(end);
        assert_eq!(f.time, end);
        assert_eq!(f.debris[0].time, end);
        assert_eq!(f.terrain.revision(), 1);
        assert!(!f.earthworks_pending());
    }

    #[test]
    fn t05_dry_debris_interrupts_a_floor_probe_with_or_without_a_pair() {
        let f = dry_tank_above_apron(160.);
        let mut probe = f.clone();
        probe.time = CONTROL_DT;
        let result = probe.probe_floor(&f, &Slots::new());
        let hit = probe.debris[0].time;
        assert!((0.00015..0.00016).contains(&hit));
        assert_eq!(result, Ok(Some(hit)));
        assert_eq!(probe.terrain.revision(), 0);

        probe.clone_from(&f);
        probe.time = CONTROL_DT;
        assert_eq!(probe.probe_floor(&f, &Slots::all(2)), Err(hit));
        assert_eq!(probe.terrain.revision(), 0);
    }

    #[test]
    fn interrupted_fragment_batches_match_serial_order_in_both_directions() {
        let mut start = dry_tank_above_apron(160.);
        start.companions.push(start.clone_vehicle().into());
        let first = 1 + start.companions.len();
        let tank = start.debris[0].clone();
        // Two tied impacts, then a later one, with clear pieces on either
        // side. The reverse probe stops at the later one. The forward
        // pass must shorten the target for everything after the first hit.
        start.debris.resize(16, tank);
        for (i, piece) in start.debris.iter_mut().enumerate() {
            piece.pos.y += match i {
                3 | 4 => 0.,
                11 => 0.02,
                _ => 10.,
            };
        }
        let participants = Slots::all(start.body_count());
        let trial = |probe: bool| {
            let mut trial = start.clone();
            trial.companions.clear();
            trial.time = CONTROL_DT;
            let stop = if probe {
                trial.probe_floor(&start, &participants)
            } else {
                Ok(trial.advance_debris(CONTROL_DT, Some(&start)))
            };
            (stop, trial.debris)
        };
        for probe in [false, true] {
            let (stop, expected) = trial(probe);
            if probe {
                assert_eq!(stop, Err(expected[11].time));
                assert_eq!(expected[4].time, start.time);
                assert_eq!(expected[12].time, CONTROL_DT);
            } else {
                assert_eq!(stop, Ok(Some(expected[3].time)));
                assert!(expected[3].time < CONTROL_DT);
                assert_eq!(expected[15].time, expected[3].time);
            }
            if let Some(pool) = debris::workers(&start.debris) {
                for _ in 0..4 {
                    let (cut, found) = pool.install(|| trial(probe));
                    assert_eq!(cut, stop);
                    for (i, (a, b)) in expected.iter().zip(&found).enumerate() {
                        assert!(
                            bincode::serialize(a).unwrap() == bincode::serialize(b).unwrap(),
                            "probe {probe} body {}",
                            first + i
                        );
                        assert_eq!(a.earthworks.len(), b.earthworks.len());
                    }
                }
            }
        }
    }

    #[test]
    fn fleet_probe_rechecks_an_earlier_strike_before_publishing() {
        let mut f = dry_tank_above_apron(160.);
        let mut later = f.debris[0].clone();
        later.pos.y += 0.02;
        f.debris.push(later);
        f.companions.push(f.clone_vehicle().into());
        let mut trial = f.clone();
        // A quiet companion omitted from the trial still occupies an ID.
        trial.companions.clear();
        trial.time = CONTROL_DT;
        let participants = Slots::one(3);
        let stop = trial.probe_floor(&f, &participants).unwrap_err();
        assert!((0.00028..0.00029).contains(&stop));
        assert_eq!(trial.debris[0].time, f.time);
        assert_eq!(f.terrain.revision(), 0);

        // The skipped fragment arrives first. Retrying at the proposed
        // limit must still stop for its crater before accepting either.
        trial.clone_from(&f);
        trial.time = stop;
        let first = trial.probe_floor(&f, &participants).unwrap().unwrap();
        assert!((0.00015..0.00016).contains(&first));
        let mut workspace = Workspace::default();
        workspace.forward(&mut f, VehicleStep::Free(first), None);
        assert_eq!(f.time, first);
        assert!(f.ships().all(|s| s.time == first));
        assert!(f.debris.iter().all(|d| d.time == first));
        assert!(f.earthworks_pending());
    }

    #[test]
    fn t05_dry_debris_stops_a_sweep_without_a_new_ground_impulse_onset() {
        let ring = Craft::decode("KSP7 0 ~0197a").unwrap();
        let mut f = part_above_apron(&ring, 0., 0.);
        f.step_to(0.001);
        // Drive the rigid S-IC collar into the soil while still in contact.
        // A crater exercises the same early stop even with troughs disabled.
        f.debris[0].vel = f.body.surface_velocity(f.debris[0].pos) - Vec3::Y * 160.;
        let mut probe = f.clone();
        probe.time += CONTROL_DT;
        let result = probe.probe_floor(&f, &Slots::all(2));
        let piece = &probe.debris[0];
        assert!(probe.earthworks_pending());
        assert!(piece.ground_onset() <= f.time);
        assert!(piece.time > f.time && piece.time < probe.time);
        assert_eq!(result, Err(piece.time - f.time));
    }

    #[test]
    fn grazing_debris_ignores_unreachable_troughs_and_craters_in_the_same_cell() {
        // Recreate the first chord of benchmarks/terrain/skid-stall.md
        // with a dry tank. The height and normal samples miss both edits.
        let mut start = dry_tank_above_apron(0.38);
        let body = start.body;
        let p = Vec3::new(2105.7690, 6371008.0351, -464.5581);
        let up = p.normalized();
        let normal = start.terrain.survey(body, up, 0.).normal;
        let chord = Vec3::new(1.2577, 0., -0.2535);
        let tangent = (chord - normal * chord.dot(normal)).normalized();
        let gap = |piece: &Debris| {
            let v = piece.collider();
            let arc = Arc::new(body, 0., v.pos, v.vel, None);
            let center = v.props.center;
            let patch = arc
                .contact_patch(v.hull.radius(center), &start.terrain)
                .unwrap();
            v.hull
                .clearance(patch, arc.local.r, v.basis, center, v.gear)
        };
        let piece = &mut start.debris[0];
        let radius = 0.5 * f64::from(Part::ReferenceTank.spec().width);
        piece.pos = up * (body.radius() + start.terrain.height(body, up, 0.) + radius + 14e-9);
        for _ in 0..4 {
            piece.pos = piece.pos + up * (14e-9 - gap(piece));
        }
        assert!((12e-9..16e-9).contains(&gap(piece)));
        piece.vel = body.surface_velocity(piece.pos) + tangent * 209.45 - normal * 0.38;

        let skim = |terrain| {
            let mut f = start.clone();
            f.set_terrain(terrain);
            let end = 0.006125508;
            let mut probe = f.clone();
            probe.time = end;
            let touch = probe.probe_floor(&f, &Slots::all(2)).unwrap_err();
            assert!((1e-8..1e-7).contains(&touch), "{touch}");
            f.step_to(end);
            assert_eq!(f.time, end);
            assert_eq!(f.debris[0].time, end);
            assert!(!f.earthworks_pending() && !f.encounters.limited);
            (touch, f.debris[0].sample())
        };
        let clean = skim(start.terrain.clone());
        let mut trough = start.terrain.clone();
        trough
            .trough(
                body,
                Vec3::new(2113.8112, 6371008.0323, -466.4690),
                Vec3::new(2115.4627, 6371008.0317, -466.8149),
                2.,
                0.32,
            )
            .unwrap();
        assert_eq!(skim(trough), clean);
        let mut crater = start.terrain.clone();
        crater.crater(body, Vec3::new(2096., p.y, p.z), 2.).unwrap();
        assert_eq!(skim(crater), clean);
    }

    #[test]
    fn t05_floor_strike_precedes_a_rebound_into_a_second_tank() {
        let mut f = dry_tank_above_apron(20.);
        // Two horizontal tanks above the apron start 2 mm apart
        // and moving away from each other. The lower tank takes
        // damage before bouncing back into the upper tank.
        let d = f64::from(Part::ReferenceTank.spec().width);
        let lower = f.debris[0].pos;
        f.pos = lower + Vec3::Y * (d + 0.002);
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 18.;

        // A second pair hits the floor first even though its dense
        // indices come last. Both pairs must still reach the tick end.
        let mut both = f.clone();
        let shift = Vec3::Z * 8.;
        for (height, speed) in [(0., 20.), (d + 0.002, 18.)] {
            let mut piece = f.debris[0].clone();
            piece.pos = lower + shift + Vec3::Y * (height - 0.015);
            piece.vel = f.body.surface_velocity(piece.pos) - Vec3::Y * speed;
            both.debris.push(piece);
        }
        let mut w = Workspace::default();
        let span = 0.003;
        w.candidates(&both, span);
        assert!(
            w.pairs.contains(&[0, 1]) && w.pairs.contains(&[2, 3]),
            "{:?}",
            w.pairs
        );
        let trial = w.trial(&both, span, None);
        let earlier = trial.collider(2).hull.onset();
        assert!((0.00049..0.00051).contains(&earlier), "{earlier}");
        assert!(trial.collider(1).hull.onset() > earlier);
        assert_eq!(w.first(&both, &trial, span, false), Err(earlier));
        // The same strike must win after compacting away distant ships.
        // Keep the original fragment IDs through the ground retry too.
        let mut fleet = both.clone();
        fleet.target = None;
        let mut tank =
            Flight::formation(&Craft::decode("KSP7 0 Ba").unwrap(), Site::Orbit).unwrap();
        tank.set_sas(false);
        fleet.companions.push(tank.into());
        let mut compact = Workspace::default();
        compact.candidates(&fleet, span);
        let mut until = span;
        let step = VehicleStep::Sweep(&mut until);
        let mut short = compact.motion_snapshot(&fleet, &step, None, 0);
        assert!(short.companions.is_empty());
        compact.participants = Slots::all(fleet.body_count());
        // An ordinary trial completes the chord and the shape search
        // rejects it. The retry can now reject that same chord earlier.
        compact
            .advance_trial(&fleet, &mut short, step, None, false)
            .unwrap();
        assert_eq!(compact.first(&fleet, &short, span, false), Err(earlier));
        let mut until = span;
        let step = VehicleStep::Sweep(&mut until);
        let mut short = compact.motion_snapshot(&fleet, &step, None, 0);
        assert_eq!(
            compact.advance_trial(&fleet, &mut short, step, None, true),
            Err(earlier)
        );
        assert_eq!(
            compact.refine_ground(&fleet, &mut short, earlier),
            w.refine_ground(&both, &mut trial.clone(), earlier)
        );
        // The speculative pass may leave an inert piece at the first
        // strike. It must reject exactly the same chord as a full trial.
        let mut probe = both.clone();
        w.participants = Slots::all(both.body_count());
        let mut until = span;
        assert_eq!(
            w.advance_trial(
                &both,
                &mut probe,
                VehicleStep::Sweep(&mut until),
                None,
                true
            ),
            Err(earlier)
        );
        assert_eq!(probe.piece(2).time, earlier);
        assert_eq!(probe.time, span);
        // A strike exactly at the endpoint is publishable. It still
        // needs the normal settling and damage response on every part.
        probe.clone_from(&both);
        until = earlier;
        w.advance_trial(
            &both,
            &mut probe,
            VehicleStep::Sweep(&mut until),
            None,
            true,
        )
        .unwrap();
        let reference = w.trial(&both, earlier, None);
        assert!(bincode::serialize(&probe).unwrap() == bincode::serialize(&*reference).unwrap());

        // Put the pilot at the bottom of the first pair, just 5 mm
        // above the apron. Its impulse now precedes either loose tank.
        let mut pilot_first = both.clone();
        pilot_first.pos = lower - Vec3::Y * 0.020;
        pilot_first.vel = f.body.surface_velocity(pilot_first.pos) - Vec3::Y * 20.;
        pilot_first.debris[0].pos = f.pos;
        pilot_first.debris[0].vel = f.vel;
        until = span;
        let full = w.trial_until(&pilot_first, VehicleStep::Sweep(&mut until), None);
        let pilot_hit = full.collider(0).hull.onset();
        assert!(pilot_hit > 0. && pilot_hit < earlier);
        assert_eq!(until, pilot_hit);
        probe.clone_from(&pilot_first);
        until = span;
        w.advance_trial(
            &pilot_first,
            &mut probe,
            VehicleStep::Sweep(&mut until),
            None,
            true,
        )
        .unwrap();
        assert_eq!(until, pilot_hit);
        assert!(bincode::serialize(&probe).unwrap() == bincode::serialize(&*full).unwrap());
        both.step_to(CONTROL_DT);
        assert!(both.time == CONTROL_DT && !both.encounters.limited);
        assert!(both.debris.iter().all(|d| d.time == both.time));

        let mut reference = None::<(f64, f64)>;
        for n in [1, 2, 4, 8, 32] {
            let mut g = f.clone();
            let mut first = None;
            for i in 1..=n {
                let time = CONTROL_DT * f64::from(i) / f64::from(n);
                g.step_to(time);
                assert!(g.time == time && !g.encounters.limited);
                if first.is_none()
                    && let Some(hit) = g.collision_starts().first()
                {
                    assert!(g.debris[0].impact_damage()[0] > 0);
                    first = Some((hit.time, hit.closing_speed));
                }
            }
            let (at, speed) = first.expect("missing rebound");
            // At 1.25 ms the dry tank has lost 36/128 of its 475 mm
            // side stroke. About its mass centre, its radius decreases
            // by 66.8 mm. This and the 4.5 mm gap close at 19.5 m/s.
            assert!((0.004895..0.004915).contains(&at) && (19.4..19.6).contains(&speed));
            let (t, v) = *reference.get_or_insert((at, speed));
            assert!((at - t).abs() < 1e-6 && (speed - v).abs() < 1e-5);
        }

        // Reverse the roles. At 20 m/s this last 1.5 nm takes
        // about 75 ps. The ground strike still precedes the rebound.
        f.pos = lower;
        f.pos.y += 1.5e-9 - f.altitude();
        f.debris[0].pos = f.pos + Vec3::Y * (d + 0.002);
        std::mem::swap(&mut f.vel, &mut f.debris[0].vel);
        assert!((1e-9..2e-9).contains(&f.altitude()));
        let mut end = CONTROL_DT;
        let approach = w.trial_until(&f, VehicleStep::Sweep(&mut end), None);
        assert!((0.0..1e-10).contains(&end) && end > 0.);
        assert_eq!(approach.ground.hulls[0].onset(), end);
        assert_eq!(approach.time, end);
        assert_eq!(approach.debris[0].time, end);
        f.step_to(CONTROL_DT);
        assert!(f.time == CONTROL_DT && !f.encounters.limited);
        let hit = f.collision_starts().first().expect("missing rebound");
        // The same radius change leaves 68.8 mm to close here.
        assert!((0.003528..0.003529).contains(&hit.time));
        assert!((19.4..19.6).contains(&hit.closing_speed));
    }

    #[test]
    fn rigid_guide_matches_the_general_projection() {
        let moving = |inv_mass: f64, vel: Vec3| Motion {
            mode: Default::default(),
            vel,
            spin: Vec3::new(0.4, 0.2, -0.7),
            inv_mass,
            inv_i: Tensor::symmetric(|v| v * (inv_mass * 2.)),
        };
        let hit = Touch {
            time: 0.,
            normal: Vec3::Y,
            arm_a: Vec3::new(-0.4, 0.5, 0.1),
            arm_b: Vec3::new(-0.4, -0.5, 0.1),
            penetration: 0.,
        };
        for [a, b] in [[0., 1.], [0.25, 1.], [1., 0.]] {
            for (h, gap) in [(0., 0.), (0., 1e-5), (0.004, 0.), (0.004, 1e-5)] {
                let mut general = [moving(a, Vec3::Z), moving(b, Vec3::new(2., -3., 5.))];
                let mut rigid = general;
                let make = || Constraint::guide([0, 1], hit, Vec3::Y, &general, 0.8, h, gap);
                let (mut reference, mut row) = (make(), make());
                for i in 0..40 {
                    if i == 20 {
                        // A second joint unloads the patch mid-solve.
                        general[1].vel = Vec3::Y * 30.;
                        rigid[1].vel = general[1].vel;
                    }
                    assert_eq!(
                        reference.project::<false>(&mut general),
                        row.project_rigid(&mut rigid)
                    );
                    assert_eq!(reference.result(&general), row.result(&rigid));
                    for j in 0..2 {
                        assert_eq!(general[j].vel, rigid[j].vel);
                        assert_eq!(general[j].spin, rigid[j].spin);
                    }
                }
            }
        }
    }

    fn crossing(z: f64) -> Flight {
        tank_crossing(z, true)
    }

    fn tank_crossing(z: f64, fueled: bool) -> Flight {
        let mut c = Craft::empty();
        for part in [Part::Tank, Part::Split, Part::Tank] {
            c.insert(part, c.stack_len()).unwrap();
        }
        if !fueled {
            for slot in [0, 2] {
                c.set_config(
                    slot,
                    crate::craft::Config {
                        fuel: 0,
                        oxidizer: 0,
                        ..Default::default()
                    },
                )
                .unwrap();
            }
        }
        let mut f = Flight::try_new(&c).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.ground.release();
        // Parallel test targets have no inherited planetary spin.
        f.attitude.momentum = Vec3::ZERO;
        assert!(f.stage());
        f.pos = Vec3::Y * (EARTH_RADIUS + 665_000.);
        f.vel = Vec3::X * 10_000.;
        f.debris[0].pos = f.pos + Vec3::new(100., 0.45, z);
        f.debris[0].vel = Vec3::X * (-10_000.);
        f
    }

    #[test]
    fn remote_fragment_rocking_limits_warp_until_clear_or_parked() {
        let mut f = crossing(0.);
        f.set_autopilot(false);
        let normal = f.time_warp_limit();
        assert!(normal.0 > 10.);
        let p = Vec3::Y * (EARTH_RADIUS + 1.);
        f.debris[0].pos = p;
        f.debris.push(f.debris[0].clone());
        f.debris[1].pos = p + Vec3::X;
        let event = Collision {
            time: f.time,
            bodies: [1, 2],
            parts: [Part::Tank; 2],
            position: p,
            closing_speed: 0.3,
            impulse: Vec3::X,
            dissipated: 1.,
        };
        f.last_collision = Some(event);
        f.contacts.starts.push(event);
        assert_eq!(f.time_warp_limit(), (10., "Debris contact"));
        assert!(!f.remote_settling(None));
        assert!(!f.remote_settling(Some([0, 1])));
        assert!(f.remote_settling(Some([1, 2])));
        f.contacts.starts[0].closing_speed = 1.;
        assert!(!f.remote_settling(Some([1, 2])));
        f.contacts.starts[0] = event;
        f.contacts.starts.push(Collision {
            bodies: [0, 1],
            ..event
        });
        assert!(!f.remote_settling(Some([1, 2])));
        f.contacts.starts.pop();
        let pilot = f.pos;
        f.pos = p;
        assert!(!f.remote_settling(Some([1, 2])));
        assert_eq!(f.time_warp_limit().0, 1.);
        f.pos = pilot;
        f.debris[1].pos = p + Vec3::X * 200.;
        assert_eq!(f.time_warp_limit(), normal);
        f.debris[0].pos = pilot;
        f.debris[1].pos = pilot + Vec3::X;
        assert_eq!(f.time_warp_limit(), normal);
        f.debris[0].pos = p;
        f.debris[1].pos = p + Vec3::X;
        for d in &mut f.debris {
            d.park_on_hardware();
        }
        assert_eq!(f.time_warp_limit(), normal);
    }

    #[test]
    fn sliding_hulls_report_the_loaded_patch_in_the_common_frame() {
        let mut f = crossing(0.);
        let width = f64::from(Part::Tank.spec().width);
        f.debris[0].pos = f.pos + Vec3::X * (width + 0.0001);
        f.debris[0].vel = f.vel + Vec3::new(-0.1, 6., 0.);
        f.step(0.0005);
        assert!(f.events().is_empty());
        f.step(0.001);
        let sample = f
            .events()
            .iter()
            .find(|event| matches!(event.cue, Cue::Slide { .. }))
            .expect("loaded sliding contact");
        let Cue::Slide {
            normal,
            slip,
            part,
            other,
        } = sample.cue
        else {
            unreachable!()
        };
        assert_eq!((part, other), (Part::Tank, Some(Part::Tank)));
        assert!(sample.cockpit && normal.x > 0.999 && slip.y > 5.);
        assert!(slip.dot(normal).abs() < 1e-8);
        assert!((sample.vel.x - 10_000.).abs() < 1.);
        assert!((sample.pos.x - sample.time * 10_000. - width * 0.5).abs() < 0.001);
    }

    // Total momentum, moment about a fixed point, and kinetic energy.
    fn conserved(f: &Flight, origin: Vec3) -> (Vec3, Vec3, f64) {
        let (mut p, mut l, mut e) = (Vec3::ZERO, Vec3::ZERO, 0.);
        for id in 0..=f.debris.len() {
            let v = f.collider(id);
            let linear = v.vel * v.props.mass;
            let spin = v
                .basis
                .world(v.props.inertia.body.apply(v.basis.local(v.spin)));
            p = p + linear;
            l = l + spin + (v.pos - origin).cross(linear);
            e += 0.5 * (spin.dot(v.spin) + linear.dot(v.vel));
        }
        (p, l, e)
    }

    fn dry_tank() -> Flight {
        let mut tank = Craft::empty();
        tank.insert(Part::Tank, 0).unwrap();
        // A dry tank has no escaping fuel or secondary blast.
        tank.set_config(
            0,
            crate::craft::Config {
                fuel: 0,
                oxidizer: 0,
                ..Default::default()
            },
        )
        .unwrap();
        let mut ship = Flight::try_new(&tank).unwrap();
        ship.launch();
        ship.set_sas(false);
        ship.ground.release();
        ship.attitude.momentum = Vec3::ZERO;
        ship.pos = Vec3::Y * (EARTH_RADIUS + 665_000.);
        ship
    }

    fn separate(f: &mut Flight, bodies: [usize; 2], hits: &[([usize; 2], Vec3, f64)]) {
        f.manifold.handoff = Some(manifold::Handoff {
            time: f.time,
            bodies,
            features: [ContactFeature::default(); 2],
        });
        let mut w = Workspace::default();
        let count = f.body_count();
        for i in 0..count {
            let view = f.collider(i);
            w.motion.push(Motion::new(&view));
            let mut frame = manifold::Frame::new(&view);
            frame.involved = true;
            w.frames.push(frame);
        }
        let mutual = hits.partition_point(|(ids, _, _)| ids[0] < count);
        if mutual < hits.len() {
            w.motion.push(Motion::default());
        }
        for &(ids, normal, penetration) in hits {
            w.contacts.push(Constraint::new(
                ids,
                [0; 2],
                Touch {
                    time: 0.,
                    normal,
                    arm_a: normal,
                    arm_b: normal * -1.,
                    penetration,
                },
            ));
        }
        w.separate(f, mutual);
    }

    #[test]
    fn t04_unequal_pair_keeps_its_mass_centre_at_the_shift_limit() {
        let mut f = dry_tank();
        let origin = f.pos;
        let mut heavy = Flight::try_new(&Craft::decode("KSP7 0 Ba").unwrap()).unwrap();
        heavy.launch();
        heavy.ground.release();
        heavy.pos = origin + Vec3::X * 2.;
        heavy.vel = Vec3::Y * 7500.;
        heavy.attitude.momentum = Vec3::Z * 50.;
        f.vel = heavy.vel + Vec3::Y * 0.05;
        f.attitude.momentum = Vec3::Z * -50.;
        assert!(heavy.mass() > f.mass() * 3.);
        f.companions.push(heavy.into());
        let total = |world: &Flight| {
            let mut first = Vec3::ZERO;
            let mut turn = Vec3::ZERO;
            for ship in world.ships() {
                let arm = (ship.pos - origin) * ship.mass();
                first = first + arm;
                turn = turn + arm.cross(ship.vel) + ship.angular_momentum();
            }
            (first, turn)
        };
        let (first, turn) = total(&f);
        // Two perpendicular supports would move the lighter body
        // further than the individual 10 cm limit.
        separate(
            &mut f,
            [0, 1],
            &[([0, 1], Vec3::X, 0.2), ([0, 1], Vec3::Z, 0.2)],
        );
        let (after, angular) = total(&f);
        assert!(((f.pos - origin).len() - separation::MAX_SHIFT).abs() < 1e-12);
        assert!((after - first).len() < 1e-10, "{:?}", after - first);
        assert!((angular - turn).len() < 1e-7, "{:?}", angular - turn);
    }

    #[test]
    fn t04_pressure_handoff_is_isolated_from_other_contacts() {
        // Two disjoint strikes. Give the first a duplicate witness
        // and optionally a third neighbour or a supporting floor.
        for (bodies, extra) in [
            ([0, 1], None),
            ([2, 3], None),
            ([0, 1], Some([1, 2])),
            ([0, 1], Some([4, 1])),
            ([2, 3], Some([4, 1])),
        ] {
            let mut f = dry_tank();
            for i in 0..4 {
                if i > 0 {
                    f.companions.push(dry_tank().into());
                }
                let sign = if i % 2 == 0 { -1. } else { 1. };
                let ship = f.ship_mut(i).unwrap();
                // A 1 mm correction rounds appreciably at this distance.
                ship.pos = ship.pos + Vec3::X * (1.5e11 + sign) + Vec3::Z * (i / 2) as f64 * 10.;
                ship.vel = Vec3::X * 7500. + Vec3::Y * (0.5 * sign);
                ship.attitude.momentum = Vec3::Z * (3. * sign);
            }
            let mut hits = vec![
                ([0, 1], Vec3::X, SLOP + 0.002),
                ([0, 1], Vec3::X, SLOP + 0.002),
                ([2, 3], Vec3::X, SLOP + 0.002),
            ];
            if let Some(ids) = extra {
                hits.push((ids, Vec3::Z, 0.));
            }
            let before = f.clone();
            separate(&mut f, bodies, &hits);
            let totals = |world: &Flight, i| {
                let [a, b] = [i, i + 1].map(|id| world.collider(id));
                let [l, r] = [i, i + 1].map(|id| world.ship(id).unwrap().angular_momentum());
                let orbit = (b.pos - a.pos).cross(b.vel - a.vel) * (0.5 * a.props.mass);
                (orbit + l + r, l.dot(a.spin) + r.dot(b.spin))
            };
            for i in [0, 2] {
                let compensated = i == bodies[0] && (extra.is_none() || i == 2);
                for id in [i, i + 1] {
                    let a = before.ship(id).unwrap();
                    let b = f.ship(id).unwrap();
                    assert_eq!(a.vel, b.vel);
                    assert_ne!(a.pos, b.pos);
                    assert_eq!(a.angular_momentum() != b.angular_momentum(), compensated);
                }
                let (l0, e0) = totals(&before, i);
                let (l1, e1) = totals(&f, i);
                assert!((e1 - e0).abs() < 1e-12);
                if compensated {
                    assert!((l1 - l0).len() < 1e-10);
                }
            }
        }
    }

    #[test]
    fn t05_gentle_large_frame_strike_shares_one_loss_and_both_impulses() {
        use crate::craft::structure::LARGE_FRAME;

        // An axial column keeps the exact hard-contact work solve cheap.
        let craft = Craft::decode(&format!("KSP7 0 {}", "Ba".repeat(LARGE_FRAME))).unwrap();
        let mut f = Flight::formation(&craft, Site::Orbit).unwrap();
        let mut small = dry_tank();
        let origin = f.pos;
        f.vel = Vec3::ZERO;
        f.attitude.momentum = Vec3::ZERO;
        small.pos = origin + Vec3::X * 2.;
        small.vel = Vec3::X * -2.;
        let masses = [f.mass(), small.mass()];
        let small_before = small.vel;
        assert!(masses[0] > masses[1]);
        f.companions.push(small.into());
        assert_eq!(f.collider(0).hull.damage.len(), LARGE_FRAME);

        // Feed one off-center witness to the normal impulse and pulse
        // delivery paths without letting gravity advance either body.
        let arm = Vec3::new(0.75, 0.25, -0.125);
        let row = Constraint::new(
            [0, 1],
            [0; 2],
            Touch {
                time: 0.,
                normal: Vec3::X,
                arm_a: arm,
                arm_b: arm - (f.companions[0].pos - origin),
                penetration: 0.,
            },
        );
        let mut w = Workspace::default();
        w.contacts.push(row);
        w.resolve(&mut f, 0., false);
        let hit = f.last_collision.unwrap();
        assert_eq!(f.collision_count, 1);
        assert_eq!(hit.closing_speed, 2.);
        assert!(hit.dissipated > 1. && hit.impulse.len() > 1.);

        let small = &f.companions[0];
        let pa = f.vel * masses[0];
        let pb = (small.vel - small_before) * masses[1];
        assert!((pa + hit.impulse).len() < 1e-8);
        assert!((pa + pb).len() < 1e-8);
        assert!(f.angular_momentum().len() > 1. && small.angular_momentum().len() > 1.);
        let angular =
            f.angular_momentum() + small.angular_momentum() + (small.pos - origin).cross(pb);
        assert!(angular.len() < 1e-8, "{angular:?}");
        assert!((f.pending_work() + small.pending_work() - hit.dissipated).abs() < 1e-8);
        assert!((f.pending_work() - 0.5 * hit.dissipated).abs() < 1e-8);

        // A patch with even one harder row still uses the elastic share.
        // The small singleton has no internal elastic mode.
        let mut hard = w.contacts.pop().unwrap();
        let mut soft = Constraint::new(hard.ids, hard.slots, hard.hit);
        soft.before = hard.before;
        soft.push = hard.push;
        soft.slide = hard.slide;
        hard.before = Vec3::X * -2.01;
        assert_eq!(f.pulse_share(&[soft, hard]), 1.);
    }

    #[test]
    fn t05_fin_hits_spend_span_before_loading_the_motor() {
        let mut craft = Craft::empty();
        craft.insert(Part::TestFinnedEngine, 0).unwrap();
        let mut ship = Flight::try_new(&craft).unwrap();
        ship.launch();
        ship.set_throttle(0.);
        ship.set_sas(false);
        ship.ground.release();
        ship.attitude.momentum = Vec3::ZERO;
        ship.pos = Vec3::Y * (EARTH_RADIUS + 665_000.);
        let tip = ship
            .attitude
            .basis
            .world(Vec3::new(1., 0., 1.).normalized());
        let span = ship.collider(0).reach(tip);
        let width = span + ship.collider(0).reach(tip * -1.);
        for (speed, swipe) in [(20., false), (35., false), (20., true)] {
            let mut f = ship.clone();
            let mut other = ship.clone();
            let dir = if swipe {
                tip.cross(ship.attitude.basis.nose)
            } else {
                tip
            };
            // Overlap only the outer 25 cm of the two opposite fins
            // during a swipe. Close the same 4 cm gap in both setups.
            let offset = if swipe {
                tip * (width - 0.25) + dir * 0.11
            } else {
                tip * (width + 0.04)
            };
            other.pos = ship.pos + offset;
            f.vel = dir * speed;
            other.vel = dir * -speed;
            f.debris.push(debris::release_whole(&other));
            let mut free = f.clone();
            f.time_warp_to(1., 1_000.);
            let hit = f.last_collision.unwrap();
            assert!(free.unopposed(f.time, None).is_none());
            let (p, l, e) = conserved(&free, ship.pos);
            let (q, k, after) = conserved(&f, ship.pos);
            assert!((p - q).len() < 1e-6 && (l - k).len() < 1e-5);
            assert!((e - after - hit.dissipated).abs() < 1e-3);
            if swipe {
                assert!(f.part_crush().is_empty() && f.debris[0].part_crush().is_empty());
                assert!(f.impact_damage()[0] > 0 && f.pending_work() > 0.);
                continue;
            }
            let depth = f.part_crush()[0].fins[0];
            assert_eq!(f.part_crush()[0].fins, [depth, 0, 0, 0]);
            assert_eq!(f.debris[0].part_crush()[0].fins, [0, 0, depth, 0]);
            let shrink = span - f.collider(0).reach(tip);
            let share = hit.dissipated * 0.5;
            if speed == 20. {
                assert!((0.26..0.30).contains(&shrink));
                assert_eq!(f.impact_damage()[0], 0);
                let cushion = share * (HARDWARE.cushion / hit.closing_speed).powi(2);
                assert!((f.pending_work() - cushion).abs() < 1e-5);
            } else {
                assert_eq!(depth, 255);
                assert!(f.impact_damage()[0] > 0);
                let capacity = Part::TestFinnedEngine.spec().impact * 0.5;
                assert!((share - f.pending_work() - capacity).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn t05_side_strikes_draw_down_the_same_wall_as_touchdown() {
        let ship = dry_tank();
        let right = ship.attitude.basis.right;
        let spec = Part::Tank.spec();
        for (speed, offset) in [(1., 0.), (20., 0.), (90., 1.)] {
            let mut f = ship.clone();
            f.vel = right * speed;
            let mut other = ship.clone();
            other.pos = ship.pos
                + right * (f64::from(spec.width) + 0.04)
                + ship.attitude.basis.nose * offset;
            other.vel = right * -speed;
            f.debris.push(debris::release_whole(&other));
            let mut free = f.clone();
            f.time_warp_to(1., 1_000.);
            let hit = f.last_collision.unwrap();
            assert!(free.unopposed(f.time, None).is_none());
            let (p, l, e) = conserved(&free, ship.pos);
            let (q, k, after) = conserved(&f, ship.pos);
            assert!((p - q).len() < 1e-6 && (l - k).len() < 1e-5);
            assert!((e - after - hit.dissipated).abs() < 1e-3);
            if speed == 1. {
                assert!(f.part_crush().is_empty() && f.debris[0].part_crush().is_empty());
                continue;
            }
            let dent = f.part_crush()[0];
            let other = f.debris[0].part_crush()[0];
            assert_eq!(dent.axial, 0.);
            assert!(dent.inset[0] < 0. && other.inset[0] == -dent.inset[0]);
            let shrink = free.collider(0).reach(right) - f.collider(0).reach(right);
            assert!((shrink - f64::from(dent.radial())).abs() < 1e-6);
            if offset == 0. {
                let share = hit.dissipated * 0.5;
                assert!(
                    (f.pending_work() - share * (HARDWARE.cushion / hit.closing_speed).powi(2))
                        .abs()
                        < 1e-5
                );
            } else {
                assert!(f.angular_momentum().len() > 1. && f.pending_work() > spec.impact);
            }
            f.step(CONTROL_DT);
            let second = f.part_crush()[0];
            if offset == 0. {
                assert_eq!(second, dent);
                assert_eq!(f.debris[0].part_crush(), [other]);
            } else {
                assert!(second.radial() > dent.radial());
                assert_eq!(f.debris[0].part_crush()[0].inset[0], -second.inset[0]);
                f.step_to(hit.time + 0.1);
                let final_dent = f.part_crush()[0].radial();
                assert!(final_dent > second.radial());
                assert!(conserved(&f, ship.pos).2 < e);
            }
        }
    }

    #[test]
    fn t05_opposing_tank_ends_share_the_crush_work() {
        let ship = dry_tank();
        let up = ship.attitude.basis.nose;
        let spec = Part::Tank.spec();
        // The offset strike spins up both shortened tanks. The last
        // strike spends all available travel and has to pass work on.
        for (speed, offset) in [(20., 0.), (60., 1.), (250., 1.2)] {
            let mut f = ship.clone();
            f.vel = up * -speed;
            let mut other = ship.clone();
            other.attitude.basis = other.attitude.basis.turn(Vec3::Z * std::f64::consts::PI);
            other.vel = up * speed;
            other.pos = ship.pos + Vec3::X * offset - up * (f64::from(spec.height) + 0.04);
            f.debris.push(debris::release_whole(&other));
            let mut free = f.clone();
            f.time_warp_to(1., 1000.);
            let event = f.last_collision.unwrap();
            assert!(free.unopposed(f.time, None).is_none());
            let (p, l, e) = conserved(&free, ship.pos);
            let (q, k, after) = conserved(&f, ship.pos);
            assert!((p - q).len() < 1e-6 && (l - k).len() < 1e-5);
            assert!((e - after - event.dissipated).abs() < 1e-3);
            let fold = f.part_crush()[0];
            let depth = fold.axial;
            assert!(depth > 0. && depth < 0.1 * spec.crush_depth);
            assert_eq!(f.debris[0].part_crush(), [fold]);
            let shorten = free.collider(0).reach(up * -1.) - f.collider(0).reach(up * -1.);
            assert!((shorten - 0.5 * f64::from(depth)).abs() < 1e-6);
            if offset == 0. {
                let share = 0.5 * event.dissipated;
                let absorbed = share - f.pending_work();
                let pressure = 3. * spec.impact / f64::from(spec.crush_depth);
                let through = (pressure * crate::craft::structure::RESPONSE_STEP
                    / event.impulse.len())
                .powi(2);
                let available = share * (1. - (HARDWARE.cushion / event.closing_speed).powi(2));
                assert!(
                    (absorbed - available * (1. - through)).abs() < 1e-5,
                    "{absorbed} {through} {available}"
                );
            }
            if speed == 250. {
                assert!(f.pending_work() > spec.impact);
            }
            f.step(CONTROL_DT);
            let second = f.part_crush()[0].axial;
            assert!(second > depth);
            f.step_to(event.time + 0.1);
            let last = f.part_crush()[0].axial;
            assert_eq!(last, f.debris[0].part_crush()[0].axial);
            if speed == 250. {
                assert!(last > second && last > spec.crush_depth);
            }
            assert!(conserved(&f, ship.pos).2 < e);
        }
    }

    #[test]
    fn t05_capsule_creases_continue_after_the_collision_clock_stops() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
        f.launch();
        f.set_sas(false);
        f.ground.release();
        f.attitude.momentum = Vec3::ZERO;
        f.pos = Vec3::Y * (EARTH_RADIUS + 665_000.);
        let axis = f.attitude.basis.nose;
        for d in [axis, axis * (-1.), f.attitude.basis.right] {
            let mut pair = f.clone();
            let mut other = f.clone();
            if d.dot(axis).abs() > 0.5 {
                other.attitude.basis = other.attitude.basis.turn(Vec3::Z * std::f64::consts::PI);
            }
            pair.vel = d * 80.;
            other.vel = d * -80.;
            let spacing = pair.collider(0).reach(d) + other.collider(0).reach(d * (-1.));
            other.pos = f.pos + d * (spacing + 0.04);
            pair.debris.push(debris::release_whole(&other));
            pair.time_warp_to(1., 1000.);
            let t = pair.last_collision.unwrap().time;
            assert_eq!(pair.time, t);
            let measure = |s: &Flight| {
                let x = s.part_crush()[0];
                if d.dot(axis).abs() > 0.5 {
                    x.axial
                } else {
                    x.radial()
                }
            };
            let first = measure(&pair);
            pair.step_to(t + 0.01);
            let mid = measure(&pair);
            pair.step_to(t + 0.10);
            let last = measure(&pair);
            let other = pair.debris[0].part_crush()[0];
            if d.dot(axis).abs() > 0.5 {
                assert!(last > Part::Capsule.spec().crush_depth);
                assert_eq!(last, other.axial);
                let fold = pair.part_crush()[0];
                assert_eq!(fold.pod_floor, other.pod_floor);
                assert_eq!(fold.pod_floor > 0, d.dot(axis) < 0.);
            } else {
                assert_eq!(last, other.radial());
            }
            assert!(first > 0. && first < mid && mid < last);
        }
    }

    #[test]
    fn warp_stops_on_a_fast_off_center_hit_and_preserves_the_momentum_budget() {
        // Use dry tanks for a closed system. The fueled crossing below
        // exports mass and momentum in two distinct bursts.
        let mut f = tank_crossing(0., false);
        let mut before = f.clone();
        let origin = f.pos;
        f.time_warp_to(20., 1000.);
        let event = f.last_collision.expect("missed a 20 km/s crossing");
        assert_eq!(f.time, event.time);
        assert!((f.time - (100. - f64::from(Part::Tank.spec().width)) / 20_000.).abs() < 1e-8);
        assert_eq!(event.parts, [Part::Tank; 2]);
        assert!((event.closing_speed - 20_000.).abs() < 1e-4);
        assert!(before.unopposed(f.time, None).is_none());
        let (p, l, e) = conserved(&before, origin);
        let (q, k, after) = conserved(&f, origin);
        assert!((p - q).len() < 1e-6 && (l - k).len() < 1e-5);
        assert!((e - after - event.dissipated).abs() < 0.01);
        assert!(f.angular_momentum().len() > 1.);
        assert_eq!(f.impact_damage(), [100]);
        assert_eq!(f.debris[0].impact_damage(), [0, 100]);
        // At this offset the increase in spin energy would exceed
        // the entire wall budget. Reject both proposed folds.
        assert!(f.part_crush().is_empty() && f.debris[0].part_crush().is_empty());
        f.step(CONTROL_DT);
        assert!(f.time > event.time && f.debris[0].time == f.time);
    }

    #[test]
    fn t05_only_a_loaded_slider_can_defer_a_shallow_second_touch() {
        // Adjacent bands of one booster meet at a rim. A band across
        // the mount or two rings away cannot inherit the old pressure.
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        craft.attach(Part::Booster, 0, 90, 0, 1).unwrap();
        let ship = Flight::try_new(&craft).unwrap();
        let view = ship.collider(0);
        let feature = |i: usize| view.contact_feature(i, view.hull.solids()[i].slot);
        assert!(view.adjacent(feature(1), feature(2)));
        assert!(view.adjacent(feature(2), feature(1)));
        assert!(!view.adjacent(feature(0), feature(1)));
        assert!(!view.adjacent(feature(1), feature(3)));

        // Glance through a fraction of a micrometre and slide clear.
        // A fresh pair, another face and a faster approach still hit.
        let a = Path {
            center: Vec3::ZERO,
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
            piece: encounter::Piece::sphere(Vec3::ZERO, 0.5),
        };
        let glance = |prior, closing: f64| {
            let b = Path {
                center: Vec3::X * (1. + 8e-8),
                velocity: Vec3::new(-closing, 12., 0.),
                ..a
            };
            first_contact(
                &UniformSweep::new(&a, &b),
                [0.00025; 2],
                true,
                || prior,
                |_| b.velocity,
                |_| b.velocity,
            )
        };
        assert!(matches!(glance(None, 0.01), Cast::Hit(_)));
        assert!(matches!(glance(Some(Vec3::Y), 0.01), Cast::Hit(_)));
        assert!(matches!(glance(Some(Vec3::X), 0.01), Cast::Clear));
        assert!(matches!(glance(Some(Vec3::X), 0.04), Cast::Hit(_)));

        let mut f = crossing(0.);
        let width = f64::from(Part::Tank.spec().width);
        f.vel = Vec3::ZERO;
        f.debris[0].pos = f.pos + Vec3::X * (width + 0.000003);
        f.debris[0].vel = Vec3::new(-0.06, 0., 0.8);
        let mut w = Workspace::default();
        w.candidates(&f, 0.004);
        let trial = w.trial(&f, 0.001, None);
        let fresh = w.first(&f, &trial, 0.001, false).unwrap();
        assert!((fresh - 0.00005).abs() < 1e-6, "{fresh}");
        let c = &w.contacts[0];
        w.loaded.push(Loaded::at(c, f.time));
        assert_eq!(w.first(&f, &trial, 0.001, false), Ok(0.001));
        assert!(
            w.contacts
                .iter()
                .any(|c| c.hit.penetration > 0. && c.hit.penetration < encounter::SUPPORT_BAND)
        );
        // Four milliseconds of this approach would exceed the band.
        let longer = w.trial(&f, 0.004, None);
        let deep = w.first(&f, &longer, 0.004, false).unwrap();
        assert!((deep - fresh).abs() < 1e-6);
    }

    #[test]
    fn t05_new_contact_on_the_same_assembly_keeps_the_loaded_face() {
        // Two parallel two-tank stacks meet at several locations.
        // One of the faces was loaded just before the next hit.
        let mut craft = Craft::empty();
        for p in [Part::Tank, Part::Tank, Part::Split, Part::Tank, Part::Tank] {
            craft.insert(p, craft.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.ground.release();
        f.attitude.momentum = Vec3::ZERO;
        assert!(f.stage());
        let origin = Vec3::Y * (EARTH_RADIUS + 665_000.);
        f.pos = origin;
        f.vel = Vec3::ZERO;
        f.debris[0].pos = origin + Vec3::X * (f64::from(Part::Tank.spec().width) - 0.00001);
        f.debris[0].vel = Vec3::X * (-0.8);
        let (p, l, e) = conserved(&f, origin);
        let mut w = Workspace::default();
        w.candidates(&f, CONTROL_DT);
        w.reset_proxies(&f);
        assert!(w.simultaneous(&f, &f, 0.));
        let old = Loaded::at(&w.contacts[0], f.time);
        let previous = old.features;
        // This plate still carries the prior load after partial wear.
        // A failed fitting at the same index must instead be recast.
        let active = f.stages.len() - 1;
        let member = f.ground.hulls[active].id(w.contacts[0].slots[0]);
        let mut wear = vec![0.; f.ground.loss.len()];
        wear[member] = 0.37;
        assert!(f.ground.hulls[active].apply_damage(&wear));
        assert!(f.collider(0).contact_piece(previous[0]).is_some());
        let all = w.contacts.len();
        w.contacts.retain(|c| c.features != previous);
        assert!(!w.contacts.is_empty());
        w.loaded.push(old);
        w.stats.trials = 8;
        w.resolve(&mut f, 0.0005, true);
        assert_eq!(w.contacts.len(), all);
        assert!(w.contacts.iter().any(|c| c.features == previous));
        assert!(w.loaded.len() >= 2);
        for c in &w.contacts {
            assert_eq!(
                w.loaded.iter().filter(|p| p.features == c.features).count(),
                usize::from(
                    w.contacts
                        .iter()
                        .any(|p| p.features == c.features && p.push > 0.)
                )
            );
        }
        assert_eq!(f.collision_count, 1);
        let (q, k, after) = conserved(&f, origin);
        assert!((p - q).len() < 1e-7 && (l - k).len() < 1e-7 && after <= e);
        wear[member] = 1.;
        assert!(f.ground.hulls[active].apply_damage(&wear));
        assert!(f.collider(0).contact_piece(previous[0]).is_none());
    }

    #[test]
    fn t23_two_simultaneous_hits_survive_the_same_hud_update() {
        let mut f = crossing(0.);
        let width = f64::from(Part::Tank.spec().width);
        let offset = Vec3::X * (width - 0.00001);
        f.vel = Vec3::ZERO;
        f.debris[0].pos = f.pos + offset;
        f.debris[0].vel = Vec3::X * -0.8;
        let mut left = f.debris[0].clone();
        left.pos = f.pos - offset;
        left.vel = Vec3::X * 1.2;
        f.debris.push(left);
        let mut replay = f.clone();
        for world in [&mut f, &mut replay] {
            world.time_warp_to(1., 1000.);
            let events = world.collision_starts();
            assert_eq!(events.len(), 2);
            assert_eq!(world.collision_count, 2);
            assert_eq!([events[0].bodies, events[1].bodies], [[0, 1], [0, 2]]);
            assert_eq!(events[0].time, events[1].time);
            assert_eq!(events[0].time, world.time);
            assert!(events[0].impulse.x > 0. && events[1].impulse.x < 0.);
            assert!(events.contains(&world.last_collision.unwrap()));
        }
        assert_eq!(f.collision_starts(), replay.collision_starts());
        assert!(replay.clone().collision_starts().is_empty());
        replay.clone_from(&f);
        assert!(replay.collision_starts().is_empty());
        assert_eq!(replay.last_collision, f.last_collision);
        f.step_to(f.time);
        assert!(f.collision_starts().is_empty());
        assert_eq!(f.collision_count, 2);
    }

    #[test]
    fn t05_a_failed_skin_transfers_momentum_without_springing_back() {
        for failed in [false, true] {
            let mut f = dry_tank();
            f.vel = Vec3::ZERO;
            let origin = f.pos;
            let mut other = debris::release_whole(&f);
            other.pos = origin + Vec3::X * f64::from(Part::Tank.spec().width);
            other.vel = Vec3::X * -8.;
            f.debris.push(other);
            if failed {
                f.ground.loss[0] = 1.;
                assert!(f.ground.hulls[0].apply_damage(&f.ground.loss));
            }
            let (momentum, _, energy) = conserved(&f, origin);
            let mut w = Workspace::default();
            w.candidates(&f, CONTROL_DT);
            w.reset_proxies(&f);
            assert!(w.simultaneous(&f, &f, 0.));
            w.resolve(&mut f, CONTROL_DT, false);
            let (after, _, remaining) = conserved(&f, origin);
            assert!((after - momentum).len() < 1e-7 && remaining < energy);
            let separation = f.debris[0].vel.x - f.vel.x;
            if failed {
                assert!(separation.abs() < 1e-4, "{separation}");
            } else {
                assert!(separation > 0.5, "{separation}");
            }
        }
    }

    #[test]
    fn t05_separating_tanks_respects_a_nearby_stationary_wall() {
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let mut f = Flight::try_new(&tank).unwrap();
        f.launch();
        f.ground.release();
        f.attitude.momentum = Vec3::ZERO;
        let width = f64::from(Part::Tank.spec().width);
        // The tank farm ends at z = -7 m. A free split would move each
        // tank 4 cm, but only 1 cm is available behind the first shell.
        let wall = -7. + 0.5 * width;
        f.pos = Vec3::new(22., EARTH_RADIUS + 5., wall + 0.01);
        f.vel = f.body.surface_velocity(f.pos);
        let mut other = debris::release_whole(&f);
        other.pos = f.pos + Vec3::Z * (width - 0.08);
        other.vel = f.vel - Vec3::Z * 0.5;
        f.debris.push(other);
        let mut w = Workspace::default();
        w.candidates(&f, CONTROL_DT);
        w.reset_proxies(&f);
        assert!(w.simultaneous(&f, &f, 0.));
        assert!(w.contacts.iter().all(|c| c.ids == [0, 1]));
        w.resolve(&mut f, CONTROL_DT, true);
        let gap = f.pos.z - wall;
        let between = f.debris[0].pos.z - f.pos.z - width;
        assert!((-1e-8..SLOP).contains(&gap), "{gap} {between}");
        assert!(between >= -2. * SLOP, "{gap} {between}");
        // No wall impulse or damage until actual contact.
        assert!((f.vel.z + f.debris[0].vel.z + 0.5).abs() < 1e-9);
        assert_eq!(f.impact_damage(), [0]);
    }

    #[test]
    fn t05_a_squeezed_tank_transmits_the_hit_to_its_resting_neighbour() {
        let mut f = crossing(0.);
        let origin = f.pos;
        let offset = Vec3::X * (f64::from(Part::Tank.spec().width) - 0.0001);
        f.vel = Vec3::ZERO;
        let mut left = f.debris[0].clone();
        left.pos = origin - offset;
        left.vel = Vec3::ZERO;
        f.debris[0].pos = origin + offset;
        f.debris[0].vel = Vec3::X * -0.8;
        f.debris.push(left);
        let (p, l, e) = conserved(&f, origin);
        let mut w = Workspace::default();
        w.candidates(&f, CONTROL_DT);
        w.reset_proxies(&f);
        assert!(w.simultaneous(&f, &f, 0.));
        let touching = w.contacts.len();
        let trial = w.trial(&f, CONTROL_DT, None);
        assert_eq!(w.first(&f, &trial, CONTROL_DT, false), Ok(0.));
        assert_eq!(w.contacts.len(), touching);
        assert!(w.contacts.iter().any(|c| c.ids == [0, 2]));
        // Move the previous support just clear. Only that same loaded
        // feature within position slop may resist the next impact.
        let contact = w.contacts.iter().find(|c| c.ids == [0, 2]).unwrap();
        for (gap, loaded, age, carry) in [
            (2e-5, false, 0., false),
            (2e-5, true, 0., true),
            (6e-5, true, 0., false),
            (0.002, true, 0., false),
            (2e-5, true, SHORT_IMPACT * 0.5, true),
            (2e-5, true, SHORT_IMPACT * 1.5, false),
            (6e-5, true, SHORT_IMPACT * 0.5, false),
        ] {
            let mut chain = f.clone();
            let width = f64::from(Part::Tank.spec().width);
            // Give the right-hand hit enough overlap to spend the gap
            // in the split position solve as well as the velocity solve.
            let depth = if carry { 3. * SLOP } else { 0. };
            chain.debris[0].pos = origin + Vec3::X * (width - depth);
            chain.debris[1].pos = origin - Vec3::X * (width + gap);
            let mut recent = Workspace::default();
            if loaded {
                recent.loaded.push(Loaded::at(contact, chain.time - age));
            }
            if age > 0. {
                // A different pair has carried pressure since then.
                // Recheck the earlier face without seeding the next cast.
                recent.record_pressures();
                recent.loaded.clear();
                let front = w.contacts.iter().find(|c| c.ids == [0, 1]).unwrap();
                recent.loaded.push(Loaded::at(front, chain.time));
                recent.record_pressures();
            }
            recent.stats.trials = 8;
            recent.candidates(&chain, CONTROL_DT);
            recent.reset_proxies(&chain);
            assert!(recent.simultaneous(&chain, &chain, 0.));
            assert!(recent.contacts.iter().all(|c| c.ids == [0, 1]));
            let at_hit = [chain.pos, chain.debris[0].pos, chain.debris[1].pos];
            recent.resolve(&mut chain, 0.0005, true);
            let back = chain.debris[1].vel.x;
            assert_eq!(
                back < -0.05,
                carry,
                "gap={gap} loaded={loaded} age={age} v={back}"
            );
            if carry {
                let remaining = chain.pos.x - chain.debris[1].pos.x - width;
                assert!(remaining.abs() < 1e-7, "gap {remaining}");
            } else {
                assert_eq!(back, 0.);
            }
            assert_eq!(chain.collision_count, 1);
            let (q, mut k, after) = conserved(&chain, origin);
            // Compare moments at the impulse positions, before the
            // separate translation changes the orbital moment arms.
            for (id, r) in at_hit.into_iter().enumerate() {
                let v = chain.collider(id);
                k = k - (v.pos - r).cross(v.vel * v.props.mass);
            }
            assert!((p - q).len() < 1e-7 && (l - k).len() < 1e-7 && after <= e);
        }
        // Only the middle seam carried load previously. A second
        // stationary tank touches its far side without carrying load.
        // A separate touching pair must stay out of this solve.
        let mut chain = f.clone();
        for i in [-2., 5., 6.] {
            let mut piece = chain.debris[1].clone();
            piece.pos = origin + offset * i;
            chain.debris.push(piece);
        }
        let mut recent = Workspace::default();
        recent.loaded.push(Loaded::at(contact, chain.time));
        recent.stats.trials = 8;
        recent.candidates(&chain, CONTROL_DT);
        recent.reset_proxies(&chain);
        assert!(recent.simultaneous(&chain, &chain, 0.));
        for pair in [[0, 1], [0, 2], [2, 3], [4, 5]] {
            assert!(recent.contacts.iter().any(|c| c.ids == pair), "{pair:?}");
        }
        recent.contacts.retain(|c| c.ids == [0, 1]);
        let at_rest = [chain.debris[3].pos, chain.debris[4].pos];
        let (before, _, energy) = conserved(&chain, origin);
        recent.resolve(&mut chain, 0.0005, true);
        let (after, _, remaining) = conserved(&chain, origin);
        assert!((after - before).len() < 1e-7 && remaining <= energy);
        assert!(chain.debris[2].vel.x < -0.05);
        for (body, pos) in chain.debris[3..].iter().zip(at_rest) {
            assert_eq!((body.pos, body.vel), (pos, Vec3::ZERO));
        }
        w.resolve(&mut f, 0., false);
        assert!(f.debris[1].vel.x < -0.05);
        let (q, k, after) = conserved(&f, origin);
        assert!((p - q).len() < 1e-7 && (l - k).len() < 1e-7 && after <= e);
        f.step(CONTROL_DT);
        assert_eq!(f.time, CONTROL_DT);
        assert!(!f.encounters.limited && f.encounters.trials < 8);
    }

    #[test]
    fn separating_overlapping_stages_spends_only_the_gap_under_the_lower_one() {
        let mut f = crossing(0.);
        let floor = |f: &Flight, id| {
            let v = f.collider(id);
            v.hull.clearance(
                contact::GroundPatch::level(Body::Earth),
                v.pos,
                v.basis,
                v.props.center,
                v.gear,
            )
        };
        let height = f.debris[0]
            .instances()
            .iter()
            .map(|p| f64::from(p.part.spec().height))
            .sum::<f64>();
        f.debris[0].pos = Vec3::Y * EARTH_RADIUS;
        f.pos = f.debris[0].pos;
        // One millimetre above the pad with four centimetres of overlap.
        f.debris[0].pos = f.debris[0].pos + Vec3::Y * (0.001 - floor(&f, 1));
        f.pos = f.pos + Vec3::Y * (0.001 + height - 0.04 - floor(&f, 0));
        f.vel = Body::Earth.surface_velocity(f.pos);
        f.debris[0].vel = Body::Earth.surface_velocity(f.debris[0].pos);
        let mut w = Workspace::default();
        w.candidates(&f, CONTROL_DT);
        assert_eq!(w.first(&f, &f, CONTROL_DT, false), Ok(CONTROL_DT));
        assert!(!w.contacts.is_empty());
        let before = f.pos;
        w.resolve(&mut f, CONTROL_DT, true);
        assert!(floor(&f, 1) >= -1e-7, "remaining gap {}", floor(&f, 1));
        assert!(f.pos.y - before.y > 0.038);
    }

    #[test]
    fn clear_tracks_keep_their_epoch_and_released_bodies_can_hit_each_other() {
        let mut f = crossing(f64::from(Part::Tank.spec().width) + 0.002);
        f.time_warp_to(0.05, 1000.);
        assert_eq!(f.time, 0.05);
        assert!(f.last_collision.is_none());
        assert_eq!(f.coast_epoch(), Some(0.));
        let mut g = crossing(0.);
        let mut b = g.debris[0].clone();
        b.pos = g.pos;
        b.vel = g.vel;
        g.debris.push(b);
        g.pos.z += 10_000.;
        let mass: f64 = g.debris.iter().map(Debris::mass).sum();
        let supply = g.debris[0].propellants(1).unwrap();
        let origin = g.debris[1].pos;
        let (_, _, energy) = conserved(&g, origin);
        let mut solo = g.clone();
        solo.debris.clear();
        solo.step(CONTROL_DT);
        g.step(CONTROL_DT);
        // A freed fitting can be hit in the remainder of the same step.
        assert_eq!(g.collision_starts()[0].bodies, [1, 2]);
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e.cue, Cue::Explosion { .. })
                    && e.time == g.collision_starts()[0].time
                    && e.time < g.time)
        );
        assert_eq!(g.time, CONTROL_DT);
        assert_eq!(g.pos, solo.pos);
        assert_eq!(g.vel, solo.vel);
        assert_eq!(g.debris.len(), 4);
        eprintln!(
            "post-cut {:?}, cut energy {:.3} J",
            g.encounters, g.cut_energy
        );
        assert!(!g.encounters.limited && g.encounters.refinements < 8);
        let lost = 2. * supply.iter().sum::<f64>();
        assert_eq!(g.debris.iter().map(Debris::mass).sum::<f64>(), mass - lost);
        assert_eq!(
            g.events()
                .iter()
                .filter(|e| !e.cockpit && matches!(e.cue, Cue::Explosion { .. }))
                .count(),
            2
        );
        assert!(conserved(&g, origin).2 < energy);
        assert!(g.cut_energy > 0.);
        for (i, piece) in g.debris.iter().enumerate() {
            assert_eq!(piece.time, g.time);
            assert_eq!(piece.instances().len(), 1);
            if i < 2 {
                assert_eq!(piece.instances()[0].part, Part::Split);
                // A freed fitting may itself be struck during the tick.
            } else {
                assert_eq!(piece.instances()[0].part, Part::Tank);
                assert_eq!(piece.impact_damage(), [100]);
                assert_eq!(piece.propellants(0).unwrap(), [0.; 3]);
            }
        }
    }

    #[test]
    fn t10_guest_and_fragment_collide_away_from_the_powered_host() {
        let craft = Craft::decode("KSP7 0 BaDa").unwrap();
        let mut f = Flight::formation(&craft, Site::Orbit).unwrap();
        f.set_throttle(1.);
        f.companions.push(tank_crossing(0., false).into());
        f.gather_releases();

        f.step(CONTROL_DT);
        assert_eq!(f.collision_starts()[0].bodies, [1, 2]);
        assert!(!f.encounters.limited);
        assert!(f.ships().all(|s| s.time == f.time));
        assert!(f.debris.iter().all(|p| p.time == f.time));
    }

    #[test]
    fn t05_debris_ricochet_can_rejoin_a_powered_pilot() {
        let mut tank = Craft::decode("KSP7 0 Ba").unwrap();
        tank.set_config(
            0,
            crate::craft::Config {
                fuel: 0,
                oxidizer: 0,
                ..Default::default()
            },
        )
        .unwrap();
        let mut source = Flight::try_new(&tank).unwrap();
        source.orbit_test();
        source.set_sas(false);
        let width = f64::from(Part::Tank.spec().width);
        let mut pilot = Flight::try_new(&Craft::decode("KSP7 0 BaDa").unwrap()).unwrap();
        pilot.orbit_test();
        pilot.set_sas(false);
        pilot.set_throttle(1.);
        let mut alone = pilot.clone();
        alone.step(CONTROL_DT);

        // A glancing collision between two dry tanks scatters one
        // toward the pilot. Neither original trajectory intersects it.
        let side = 0.46_f64;
        let n = Vec3::new(0., side, (1. - side * side).sqrt());
        for range in [1000., 6.] {
            let mut f = pilot.clone();
            let mut b = debris::release_whole(&source);
            b.pos = f.pos - (n + Vec3::Y * 0.3).normalized() * range;
            let mut a = b.clone();
            a.pos = b.pos - n * width - Vec3::Y;
            a.vel = f.vel + Vec3::Y * 1800.;
            f.debris.extend([a, b]);
            let mut w = Workspace::default();
            w.candidates(&f, CONTROL_DT);
            assert_eq!(w.pairs, [[1, 2]]);
            let mut shared = f.clone();
            f.step(CONTROL_DT);
            assert!(!f.encounters.limited);
            assert_eq!(f.collision_starts()[0].bodies, [1, 2]);
            if range > 10. {
                assert_eq!(f.collision_count, 1);
                assert_eq!((f.time, f.pos, f.vel), (alone.time, alone.pos, alone.vel));
                assert_eq!(f.fuel_fraction(), alone.fuel_fraction());
            } else {
                let mut ordinary = Workspace::default();
                ordinary.propagate(&mut shared, CONTROL_DT, None, 0, false, false);
                // The piloted tank ruptures at the second contact.
                // Apply the same post-contact pulse as Flight::step.
                if shared.rupturing() {
                    shared.combust(0.);
                }
                assert_eq!(f.collision_count, 2);
                assert_eq!(f.collision_starts()[1].bodies, [0, 2]);
                assert_eq!(f.collision_starts(), ordinary.starts);
                assert_eq!(
                    (f.time, f.pos, f.vel),
                    (shared.time, shared.pos, shared.vel)
                );
                assert_eq!(f.angular_momentum(), shared.angular_momentum());
                f.step_to(CONTROL_DT);
                assert_eq!(f.time, CONTROL_DT);
            }
            assert!(f.debris.iter().all(|p| p.time == f.time));
        }
    }

    #[test]
    fn t05_sweep_through_pilot_fracture() {
        let mut tanks = Craft::empty();
        tanks.insert(Part::Tank, 0).unwrap();
        let mut other = Flight::try_new(&tanks).unwrap();
        other.orbit_test();
        tanks.insert(Part::Tank, 1).unwrap();
        let mut f = Flight::try_new(&tanks).unwrap();
        f.orbit_test();
        f.set_sas(false);

        f.attitude.momentum = Vec3::Z * 1_000.;
        // Apply a transverse pulse to one tank. A nearby vehicle
        // clears both swept walls by 65 cm, but overlaps their bounds.
        let mut neighbour = debris::release_whole(&other);
        neighbour.pos = f.pos + Vec3::Y * (f64::from(Part::Tank.spec().width) + 0.65);
        let impulse = Vec3::Z * 500_000.;
        f.strike(Strike {
            slot: 1,
            arm: Vec3::ZERO,
            impulse,
            joules: 0.5 * impulse.dot(impulse) / f.mass(),
            work: 0.,
        });
        // First locate the failing sample. Match its endpoint in all
        // three runs, even if it falls between control updates.
        let mut end = CONTROL_DT;
        f.clone().advance_loaded(VehicleStep::Sweep(&mut end), None);
        let mut solo = f.clone();
        solo.advance_loaded(VehicleStep::Sweep(&mut end), None);
        assert!(solo.stress.damage >= 1.);
        // A hot fore collar and a cold aft collar must follow their
        // respective pieces. Each half retains half of the tank capacity.
        let fuel = solo.stages[0].loads[1];
        let capacity = Part::Tank.spec().dry * 850. + fuel * 1_500.;
        let dose = std::array::from_fn(|i| if i & 2 == 0 { 0. } else { 100. * capacity / 8. });
        assert_eq!(solo.thermal.deposit(0, 1, fuel, dose), 0);
        let whole = solo.part_heat(1).unwrap();
        let (origin, vel, spin) = (solo.pos, solo.vel, solo.angular_momentum());
        solo.break_attachments();
        // The load peaks in the second tank. Its fore half stays
        // attached. Check momentum before either new leak can fire.
        use super::super::ShellSection;
        assert_eq!(solo.debris.len(), 1);
        let free = &solo.debris[0];
        assert_eq!(solo.part_crush()[1].section, ShellSection::Fore);
        assert_eq!(free.part_crush()[0].section, ShellSection::Aft);
        let fore = solo.part_heat(1).unwrap();
        let aft = free.part_heat(0).unwrap();
        assert!((fore.coldest_kelvin() - aft.kelvin - 100.).abs() < 1e-9);
        assert!((fore.mean_kelvin() + aft.mean_kelvin() - 2. * whole.mean_kelvin()).abs() < 1e-9);
        assert_eq!(solo.mass() + free.mass(), f.mass());
        assert_eq!(free.mass(), 0.25 * f.mass());
        let p = solo.vel * solo.mass() + free.vel * free.mass();
        assert!((p.z - impulse.z).abs() < 1e-3);
        let carried = |r: Vec3, v: Vec3, m: f64| (r - origin).cross((v - vel) * m);
        let after = solo.angular_momentum()
            + free.angular_momentum()
            + carried(solo.pos, solo.vel, solo.mass())
            + carried(free.pos, free.vel, free.mass());
        let momentum = (solo.vel - vel).len() * solo.mass() + (free.vel - vel).len() * free.mass();
        assert!((after - spin).len() < 1e-6 + origin.len() * f64::EPSILON * momentum);
        assert!((p - vel * f.mass()).len() < 1e-6);
        solo.combust(0.);
        assert_eq!(solo.debris[0].mass(), 0.5 * Part::Tank.spec().dry);
        assert_eq!(
            solo.mass() + solo.debris[0].mass(),
            f.mass() - Part::Tank.spec().fuel
        );
        // Emptying a ruptured tank leaves half the original dry heat
        // capacity in each ragged section.
        let before = solo.part_heat(1).unwrap().kelvin;
        solo.thermal
            .deposit(0, 1, 0., [0.5 * Part::Tank.spec().dry * 850. / 8.; 8]);
        assert!((solo.part_heat(1).unwrap().kelvin - before - 1.).abs() < 1e-8);
        // The same split on a guest must transfer its free section
        // exactly once to the common list.
        other.pos = neighbour.pos;
        other.companions.push(f.clone().into());
        other.step_to(solo.time);
        assert_eq!(other.time, solo.time);
        assert_eq!(other.debris.len(), 1);
        assert!(other.companions[0].debris.is_empty());
        assert_eq!(other.companions[0].vel, solo.vel);
        assert_eq!(other.debris[0].vel, solo.debris[0].vel);

        f.debris.push(neighbour);
        let mut near = f.clone();
        near.step_to(solo.time);
        assert_eq!(near.encounters.trials, 1);
        assert_eq!(near.collision_count, 0);
        assert_eq!(near.debris.len(), 2);
        assert_eq!(
            (near.time, near.pos, near.vel),
            (solo.time, solo.pos, solo.vel)
        );
        assert_eq!(near.cut_energy, solo.cut_energy);
        assert_eq!(near.debris[1].vel, solo.debris[0].vel);
        assert_eq!(near.debris[1].mass(), solo.debris[0].mass());

        // A genuine earlier arrival must discard the proposed cut.
        f.debris[0].vel.y -= 325.;
        f.step_to(solo.time);
        let hit = f
            .collision_starts()
            .first()
            .expect("missing earlier impact");
        assert_eq!(hit.bodies, [0, 1]);
        assert!(hit.time > 0. && hit.time < solo.time);
        assert!(!f.encounters.limited);
        assert!(f.debris.iter().all(|piece| piece.time == f.time));
    }

    #[test]
    fn an_earlier_remote_fracture_rewinds_the_unpublished_pilot() {
        let mut f = crossing(2000.);
        let mut solo = f.clone();
        solo.debris.clear();
        solo.step(CONTROL_DT);
        // A local impulse on a detached tank. Its fitting can fail
        // during a step with no possible encounter with the pilot.
        let d = &mut f.debris[0];
        let kg = d.mass();
        let pre = d.vel;
        let impulse = Vec3::Z * 5_000_000.;
        d.strike(Strike {
            slot: 1,
            arm: Vec3::ZERO,
            impulse,
            joules: 0.5 * impulse.dot(impulse) / kg,
            work: 0.,
        });
        f.step(CONTROL_DT);
        eprintln!(
            "remote fracture {:?}, cut energy {:.3} J",
            f.encounters, f.cut_energy
        );
        assert_eq!(f.debris.len(), 2);
        assert!(f.encounters.refinements > 0 && !f.encounters.limited);
        assert_eq!((f.pos, f.vel, f.time), (solo.pos, solo.vel, solo.time));
        let mut total = Vec3::ZERO;
        for piece in &f.debris {
            assert_eq!(piece.time, f.time);
            total = total + (piece.vel - pre) * piece.mass();
        }
        // The common z component has almost no orbital acceleration.
        assert!((total.z - impulse.z).abs() < kg * 1e-4, "{total:?}");
    }

    #[test]
    fn warp_reuses_only_a_matching_clear_interval_and_stops_before_unresolved_work() {
        let mut f = crossing(2000.);
        f.time_warp_to(0.1, 1000.);
        f.time_warp_to(0.2, 1000.);
        assert_eq!(f.time, 0.2);
        assert_eq!(f.encounters.cache_hits, 1);
        assert_eq!(f.encounters.casts, 0);
        // A new crossing appears inside that previously clear horizon.
        let mut incoming = crossing(0.).debris.remove(0);
        incoming.time = f.time;
        incoming.pos = f.pos + Vec3::X * 100.;
        f.debris.push(incoming);
        f.time_warp_to(1., 1000.);
        assert_eq!(f.encounters.invalidations, 1);
        assert_eq!(f.last_collision.unwrap().bodies, [0, 2]);
        assert!((0.2..0.206).contains(&f.time));
        // Two nearby but separated parallel coasters must not lock up the
        // worker even if the requested interval spans 100,000x warp.
        let mut close = crossing(2.);
        // Stay short of the quarter orbit where inclined tracks converge.
        close.pos = Vec3::Y * 20_000_000.;
        close.debris[0].pos = close.pos + Vec3::Z * 2.;
        close.debris[0].vel = close.vel;
        close.set_sas(false);
        let mut steady = close.clone();
        steady.time_warp_to(1600., 100_000.);
        eprintln!("fixed {} {:?}", steady.time, steady.encounters);
        assert_eq!(steady.time, 1600.);
        assert!(steady.encounters.hull_gaps > 0 && steady.encounters.casts == 0);
        assert!(steady.last_collision.is_none());
        // Change only the angular momentum after caching a tight gap.
        close.time_warp_to(0.1, 100_000.);
        assert_eq!(close.encounters.hull_gaps, 1);
        close.attitude.momentum = Vec3::X;
        close.time_warp_to(1600., 100_000.);
        eprintln!("rotating {} {:?}", close.time, close.encounters);
        assert_eq!(close.encounters.invalidations, 1);
        assert!(close.encounters.limited && close.time > 1. && close.time < 3.);
        assert!(close.last_collision.is_none());
        let prefix = close.time;
        close.step(CONTROL_DT);
        assert_eq!(close.time, prefix + CONTROL_DT);
        assert_eq!(close.coast_epoch(), Some(0.));

        // A faster turn reaches a neighbouring tank on the first
        // quarter-turn. The centres alone still follow the same tracks.
        let mut turning = crossing(1.4);
        turning.set_sas(false);
        turning.debris[0].pos = turning.pos + Vec3::Z * 1.4;
        turning.debris[0].vel = turning.vel;
        turning.time_warp_to(0.1, 1000.);
        assert_eq!(turning.encounters.hull_gaps, 1);
        // Restoring an interval must keep the per-pair rotation checks.
        turning = turning.clone();
        let view = turning.collider(0);
        turning.attitude.momentum = view
            .basis
            .world(view.props.inertia.body.apply(view.basis.local(Vec3::X)));
        turning.time_warp_to(0.15, 1000.);
        assert_eq!(turning.encounters.invalidations, 1);
        assert!(turning.last_collision.is_none());
        turning.time_warp_to(2., 1000.);
        let hit = turning.last_collision.unwrap();
        assert_eq!(hit.parts, [Part::Tank; 2]);
        let spec = Part::Tank.spec();
        let (s, c) = (hit.time - 0.1).sin_cos();
        let reach = 0.5 * (f64::from(spec.height) * s + f64::from(spec.width) * (1. + c));
        let separation = (turning.debris[0].pos - turning.pos).z;
        eprintln!("turn {} reach {reach} separation {separation}", hit.time);
        assert!((reach - separation).abs() < 1e-5);
    }
}

#[cfg(test)]
#[path = "impact_fixture.rs"]
mod fixture;
