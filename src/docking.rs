//! One occupied port per vessel. Keep both vehicles' per-part state and
//! integrate the relative constraint at accepted common simulation epochs.
//! A trial includes the joint so a rejected contact cannot commit a capture.
use super::{intercraft::View, rotation::Basis, *};
use crate::inertia::Tensor;

/// Pilot commands are absolute. Only an explicit release opens a locked port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DockState {
    Closed,
    Armed,
    Release,
}

#[derive(Debug, Clone, Copy)]
pub struct DockTelemetry {
    pub armed: bool,
    pub connected: bool,
    pub passenger: bool,
    pub releasing: bool,
    pub captures: u32,
    pub dissipated_j: f64,
    /// Combined mated load, relative to the failure surface.
    pub load_ratio: f64,
}

#[derive(Debug, Default, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Docking {
    pub armed: bool,
    release: bool,
    joint: Option<Joint>,
    passenger: Option<usize>,
    captures: u32,
    dissipated_j: f64,
    load_ratio: f64,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Joint {
    peer: usize,
    // Both dense slot and immutable member id must match after damage.
    slots: [usize; 2],
    hardware: [usize; 2],
    axes: [Basis; 2],
    spin: Vec3,
    time: f64,
}

#[derive(Clone, Copy)]
struct End {
    mass: f64,
    pos: Vec3,
    vel: Vec3,
    axis: Vec3,
    arm: Vec3,
    inertia: Tensor,
    basis: Basis,
    spin: Vec3,
    hardware: usize,
    diameter_um: i32,
}

impl End {
    fn from_view(v: &View<'_>, slot: usize) -> Option<Self> {
        let (hardware, at, axis, diameter_um) = v.hull.port(slot)?;
        Some(Self {
            hardware,
            diameter_um,
            arm: at - v.props.center,
            axis,
            mass: v.props.mass,
            pos: v.pos,
            vel: v.vel,
            basis: v.basis,
            inertia: v.props.inertia.body,
            spin: v.spin,
        })
    }

    fn face(self) -> Vec3 {
        self.basis.world(self.arm)
    }

    fn normal(self) -> Vec3 {
        self.basis.world(self.axis)
    }

    fn tensor(self, basis: Basis) -> Tensor {
        Tensor::symmetric(|v| basis.world(self.inertia.apply(basis.local(v))))
    }

    fn momentum(self) -> Vec3 {
        self.tensor(self.basis).apply(self.spin)
    }
}

/// Instantaneous geometry of the two closest working port faces. Positive
/// closing brings them together. For a forward port the plane coordinates
/// point along the pilot's right (+X) and up (+Z) translation controls.
#[derive(Clone, Copy, Debug)]
pub struct PortAlignment {
    pub gap: f64,
    pub closing: f64,
    pub offset: [f64; 2],
    pub lateral: [f64; 2],
    pub drift: f64,
    pub spin: f64,
    pub forward: bool,
    /// Roster slot of a nearby solo ship. An explicit rendezvous or LAN
    /// target keeps its own identity and never falls through to proximity.
    pub nearby_ship: Option<usize>,
    depth: f64,
    facing: f64,
}

impl PortAlignment {
    pub const SIGHT_RANGE: f64 = 100.;
    pub const GAP_LIMIT: f64 = 0.08;
    pub const DRIFT_LIMIT: f64 = 0.08;
    pub const SPIN_LIMIT: f64 = 0.08;
    pub const CLOSING_MIN: f64 = 0.001;
    pub const CLOSING_MAX: f64 = 0.5;
    const FACING_MIN: f64 = 0.9986;

    fn between(a: End, b: End) -> Self {
        let n = a.normal();
        let d = (b.pos - a.pos) + b.face() - a.face();
        let v = (b.vel - a.vel) + b.spin.cross(b.face()) - a.spin.cross(a.face());
        // A side-facing ring can be parallel to the ship's right axis.
        // Use a tangent along the stack for those mounts.
        let reference = if a.axis.x.abs() < 0.98 {
            a.basis.right
        } else {
            a.basis.nose * -a.axis.x.signum()
        };
        let up = reference.cross(n).normalized();
        let right = n.cross(up).normalized();
        let project = |p: Vec3| [p.dot(right), p.dot(up)];
        Self {
            gap: d.len(),
            closing: -v.dot(n),
            offset: project(d),
            lateral: project(v),
            drift: v.cross(n).len(),
            spin: (b.spin - a.spin).len(),
            forward: a.axis.y > 0.9999,
            nearby_ship: None,
            depth: d.dot(n),
            facing: -n.dot(b.normal()),
        }
    }

    pub fn offset_magnitude(self) -> f64 {
        self.offset[0].hypot(self.offset[1])
    }

    pub fn tilt(self) -> f64 {
        self.facing.clamp(-1., 1.).acos()
    }

    pub fn facing(self) -> bool {
        self.facing >= Self::FACING_MIN
    }

    pub fn closing_in_range(self) -> bool {
        (Self::CLOSING_MIN..=Self::CLOSING_MAX).contains(&self.closing)
    }

    fn within_envelope(self) -> bool {
        self.facing()
            && self.gap <= Self::GAP_LIMIT
            && self.spin <= Self::SPIN_LIMIT
            && self.closing_in_range()
            && self.drift <= Self::DRIFT_LIMIT
    }

    pub fn behind(self) -> bool {
        self.depth < 0.
    }

    /// Linear estimate at the pilot's face plane, with no future thrust
    /// or turn. Suppress a solution beyond a minute or behind the ring.
    pub fn intercept(self) -> Option<(f64, [f64; 2])> {
        if self.closing < Self::CLOSING_MIN {
            return None;
        }
        let eta = self.depth / self.closing;
        (0.0..=60.).contains(&eta).then(|| {
            (
                eta,
                std::array::from_fn(|i| self.offset[i] + eta * self.lateral[i]),
            )
        })
    }
}

#[derive(Clone, Copy)]
struct Solution {
    axes: [Basis; 2],
    spin: Vec3,
    shifts: [Vec3; 2],
    velocities: [Vec3; 2],
    loss: f64,
}

impl Solution {
    /// Resolve the impulse and couple at the common face. Subtract the
    /// moment of a face force before measuring bending in the fitting.
    fn load_ratio(&self, a: End, dt: f64) -> f64 {
        let axis = self.axes[0].world(a.axis);
        let arm = self.axes[0].world(a.arm);
        let impulse = (self.velocities[0] - a.vel) * a.mass;
        let couple = a.tensor(self.axes[0]).apply(self.spin) - a.momentum() - arm.cross(impulse);
        // IDSS reference component loads from the docking survey, combined
        // here with an estimated quadratic interaction for the game.
        let axial = impulse.dot(axis) / 17_700.;
        let shear = impulse.cross(axis).len() / 16_700.;
        let bend = couple.cross(axis).len() / 68_700.;
        let twist = couple.dot(axis) / 15_000.;
        (axial * axial + shear * shear + bend * bend + twist * twist).sqrt() / dt
    }
}

/// Resolve in an origin translating with the two centres of mass. This
/// avoids subtracting the orbital kinetic energy of two massive vehicles
/// to find the small amount of work done by the latches.
fn constrain([a, b]: [End; 2], joint: Joint, t: f64) -> Solution {
    let mass = a.mass + b.mass;
    let reduced = a.mass * b.mass / mass;
    let offset = b.pos - a.pos;
    let drift = b.vel - a.vel;
    let l = a.momentum() + b.momentum() + offset.cross(drift) * reduced;
    let solve = |axes: [Basis; 2]| {
        let span = axes[0].world(a.arm) - axes[1].world(b.arm);
        let mut tensor = a.tensor(axes[0]);
        tensor.accumulate(b.tensor(axes[1]), 1.);
        tensor.accumulate(Tensor::shift(span), reduced);
        (span, tensor.inverse().apply(l))
    };
    // Drive the common orientation with the inertia about the *combined*
    // centre, not the free angular velocities of the individual vehicles.
    let dt = t - joint.time;
    let (_, pred) = solve(joint.axes);
    let turn = (joint.spin + pred) * (0.5 * dt);
    let axes = joint.axes.map(|basis| basis.turn(turn));
    let (span, spin) = solve(axes);
    let relative = spin.cross(span);
    let shifts = [
        (offset - span) * (b.mass / mass),
        (span - offset) * (a.mass / mass),
    ];
    let velocities = [
        a.vel + (drift - relative) * (b.mass / mass),
        b.vel + (relative - drift) * (a.mass / mass),
    ];
    let loss = 0.5
        * (reduced * drift.dot(drift) + a.spin.dot(a.momentum()) + b.spin.dot(b.momentum())
            - spin.dot(l));
    Solution {
        axes,
        spin,
        shifts,
        velocities,
        loss,
    }
}

impl Flight {
    /// Use actual face positions in both live and passive target views.
    pub fn port_alignment(&self) -> Option<PortAlignment> {
        if !self.docking.armed && !self.docked() {
            return None;
        }
        let a = self.collider(0);
        if let Some(t) = self.live_target() {
            return Self::closest_ports(&a, &t.collider(0));
        }
        if let Some(t) = self.target() {
            return Self::closest_ports(&a, &t.collider());
        }
        if self.target.is_some() || self.tracked_ship.is_some() || self.eva().is_some() {
            return None;
        }

        // Advisory only. This never creates a steering reference or
        // arms an unattended craft. Roster order breaks an exact tie.
        let mut best = None;
        let mut range = PortAlignment::SIGHT_RANGE;
        let radius = a.hull.radius(a.props.center);
        for (id, ship) in self.ships().enumerate().skip(1) {
            // Occupied rings only report their own partner.
            if (self.docked() || ship.docked()) && !self.joined_pair(0, id) {
                continue;
            }
            if ship.body != self.body
                || ship.status != Status::Flying
                || ship.grounded()
                || ship.eva().is_some()
            {
                continue;
            }
            let b = ship.collider(0);
            if (b.pos - a.pos).len() > range + radius + b.hull.radius(b.props.center) {
                continue;
            }
            if let Some(mut reading) = Self::closest_ports(&a, &b)
                && (reading.gap < range || best.is_none() && reading.gap == range)
                && ship.has_control()
            {
                reading.nearby_ship = Some(id);
                range = reading.gap;
                best = Some(reading);
            }
        }
        best
    }

    fn closest_ports(a: &View<'_>, b: &View<'_>) -> Option<PortAlignment> {
        if a.body != b.body {
            return None;
        }
        let mut best = None;
        for i in 0..a.hull.damage.len() {
            let Some(left) = End::from_view(a, i) else {
                continue;
            };
            for j in 0..b.hull.damage.len() {
                let Some(right) = End::from_view(b, j) else {
                    continue;
                };
                if left.diameter_um != right.diameter_um {
                    continue;
                }
                let reading = PortAlignment::between(left, right);
                if best.is_none_or(|other: PortAlignment| reading.gap < other.gap) {
                    best = Some(reading);
                }
            }
        }
        best
    }

    pub fn docked(&self) -> bool {
        self.docking.joint.is_some() || self.dock_passenger()
    }

    pub fn dock_passenger(&self) -> bool {
        self.docking.passenger.is_some()
    }

    pub fn dock_telemetry(&self) -> Option<DockTelemetry> {
        let d = self.docking;
        if !self.docked()
            && !self
                .display_group()
                .instances
                .iter()
                .any(|i| i.part.docking_port())
        {
            return None;
        }
        Some(DockTelemetry {
            armed: d.armed,
            connected: self.docked(),
            passenger: self.dock_passenger(),
            releasing: d.release,
            captures: d.captures,
            dissipated_j: d.dissipated_j,
            load_ratio: d.load_ratio,
        })
    }

    pub fn dock_command(&mut self, intent: DockState) -> bool {
        if self.docked() {
            if intent == DockState::Release && !self.docking.release {
                self.docking.release = true;
                return true;
            }
            return false;
        }
        if intent == DockState::Release
            || self.dock_telemetry().is_none()
            || self.status != Status::Flying
            || !self.has_control()
        {
            return false;
        }
        // The practice laboratory has no second pilot. Each re-approach
        // still needs a fresh consent check on its own powered controller.
        if intent == DockState::Armed
            && self.target == Some(TargetSlot::Station)
            && !self.companions[0].dock_command(intent)
        {
            return false;
        }
        self.docking.load_ratio = 0.;
        self.docking.armed = intent == DockState::Armed;
        true
    }

    /// Align the actual port origins. Bounding spheres for a station's
    /// solar wings would put the nose far beyond the intended approach.
    pub(super) fn start_docking_run(&mut self) -> Result<(), &'static str> {
        if self.ships().any(|s| {
            let bus = s.electricity();
            bus.seats == 0 && bus.probes == 0
        }) {
            return Err("Station practice needs a command module or probe on both vehicles");
        }
        let b = &mut self.companions[0];
        b.attitude.basis = Basis {
            nose: Vec3::X * -1.,
            right: Vec3::Y,
        };
        b.coast = None;
        if !b.dock_command(DockState::Armed) || !self.dock_command(DockState::Armed) {
            return Err("Station practice needs a powered port on each vehicle");
        }
        let end = |id| {
            let view = self.collider(id);
            (0..view.hull.damage.len())
                .find_map(|slot| End::from_view(&view, slot))
                .ok_or("Station practice needs two exposed rings")
        };
        let (a, b) = (end(0)?, end(1)?);
        let station = &mut self.companions[0];
        station.pos = a.pos + (a.face() - b.face()) + a.normal() * 1.5;
        station.vel = a.vel - a.normal() * 0.075;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn docking_fixture(&mut self) {
        let offset =
            self.collider(0).props.center.y.abs() + self.collider(1).props.center.y.abs() + 1.;
        let p = self.pos + self.direction() * offset;
        let v = self.vel - self.direction() * 0.3;
        let b = self.ship_mut(1).unwrap();
        b.pos = p;
        b.vel = v;
        b.attitude.basis = Basis {
            nose: Vec3::X * -1.,
            right: Vec3::Y,
        };
        b.coast = None;
    }

    pub(super) fn valid_docks(&self) -> bool {
        self.ships().enumerate().all(|(id, s)| {
            let d = s.docking;
            if !d.load_ratio.is_finite()
                || d.load_ratio < 0.
                || !d.dissipated_j.is_finite()
                || d.dissipated_j < 0.
                || d.armed && s.docked()
                || d.release && !s.docked()
            {
                return false;
            }
            if let Some(j) = d.joint {
                if j.peer >= self.body_count()
                    || id == j.peer
                    || d.passenger.is_some()
                    || j.time != self.time
                    || !j.spin.len().is_finite()
                    || j.axes.iter().any(|b| {
                        !(0.99999..1.00001).contains(&b.nose.len())
                            || !(0.99999..1.00001).contains(&b.right.len())
                            || b.nose.dot(b.right).abs() > 1e-5
                    })
                {
                    return false;
                }
                if let Some(passenger) = self.ship(j.peer) {
                    if passenger.docking.passenger != Some(id) {
                        return false;
                    }
                } else if id != 0
                    || self.target != Some(TargetSlot::Debris(j.peer - 1 - self.companions.len()))
                {
                    return false;
                }
                for (i, b) in [id, j.peer].into_iter().enumerate() {
                    if self.collider(b).hull.port(j.slots[i]).map(|p| p.0) != Some(j.hardware[i]) {
                        return false;
                    }
                }
            }
            d.passenger.is_none_or(|peer| {
                self.ship(peer)
                    .is_some_and(|p| p.docking.joint.is_some_and(|j| j.peer == id))
            })
        })
    }

    pub(super) fn has_docks(&self) -> bool {
        self.ships().any(Self::docked)
    }

    pub(super) fn joined_pair(&self, a: usize, b: usize) -> bool {
        self.ship(a).is_some_and(|s| {
            s.docking.joint.is_some_and(|j| j.peer == b) || s.docking.passenger == Some(b)
        })
    }

    pub(super) fn remap_docks(&mut self, map: impl Fn(usize) -> Option<usize>) {
        for i in 0..=self.companions.len() {
            let s = self.ship_mut(i).unwrap();
            let lost = if let Some(j) = &mut s.docking.joint {
                map(j.peer).map(|new| j.peer = new).is_none()
            } else if let Some(p) = &mut s.docking.passenger {
                map(*p).map(|new| *p = new).is_none()
            } else {
                false
            };
            if lost {
                s.clear_joint();
            }
        }
    }

    fn ready(&self) -> bool {
        self.docking.armed
            && !self.docked()
            && self.status == Status::Flying
            && self.has_control()
            && !self.grounded()
            && self.stress.damage < 1.
            && self.eva().is_none()
    }

    pub(super) fn capture_ports(
        &mut self,
        ids: [usize; 2],
        slots: [usize; 2],
        normal: Vec3,
    ) -> bool {
        let [first, second] = ids;
        let Some(owner) = self.ship(first) else {
            return false;
        };
        if !owner.ready() {
            return false;
        }
        if let Some(partner) = self.ship(second) {
            if !partner.ready() {
                return false;
            }
        } else if first != 0
            || self.target != Some(TargetSlot::Debris(second - self.companions.len() - 1))
        {
            // The unfired practice target is receptive. A released stage
            // or a broken-off ring has no standing consent.
            return false;
        }
        let [one, two] = ids.map(|id| self.collider(id));
        if one.body != two.body || two.rest {
            return false;
        }
        let (Some(a), Some(b)) = (
            End::from_view(&one, slots[0]),
            End::from_view(&two, slots[1]),
        ) else {
            return false;
        };
        let n = a.normal();
        // A side scrape, bounce or simultaneous hard hit goes through
        // the ordinary compression and damage solver.
        if a.diameter_um != b.diameter_um
            || n.dot(normal) < 0.96
            || !PortAlignment::between(a, b).within_envelope()
        {
            return false;
        }
        let mut joint = Joint {
            peer: second,
            slots,
            hardware: [a.hardware, b.hardware],
            axes: [a.basis, b.basis],
            spin: Vec3::ZERO,
            time: self.time,
        };
        // Swing the second ring onto the first without changing its roll.
        let axis = b.normal().cross(n * -1.);
        if axis.len() > 1e-12 {
            joint.axes[1] = b.basis.turn(axis.normalized() * axis.len().asin());
        }
        let result = constrain([a, b], joint, self.time);
        if result.loss < -1e-8 {
            return false;
        }
        joint.spin = result.spin;
        self.set_joint_pose(ids, [a, b], result);
        for id in ids {
            if let Some(s) = self.ship_mut(id) {
                s.docking.armed = false;
                s.docking.load_ratio = 0.;
                s.docking.captures += 1;
                s.docking.dissipated_j += result.loss.max(0.);
                s.topology += 1;
                s.neutralize();
                if id == first {
                    s.docking.joint = Some(joint);
                } else {
                    s.docking.passenger = Some(first);
                }
            }
        }
        self.manifold.clear();
        true
    }

    fn write_motion(&mut self, id: usize, pos: Vec3, vel: Vec3, basis: Basis, momentum: Vec3) {
        if let Some(ship) = self.ship_mut(id) {
            ship.coast = None;
            ship.pos = pos;
            ship.vel = vel;
            ship.attitude.basis = basis;
            ship.attitude.momentum = momentum;
        } else {
            self.piece_mut(id).dock_pose(pos, vel, basis, momentum);
        }
    }

    fn set_joint_pose(&mut self, ids: [usize; 2], ends: [End; 2], result: Solution) {
        for i in 0..2 {
            let basis = result.axes[i];
            self.write_motion(
                ids[i],
                ends[i].pos + result.shifts[i],
                result.velocities[i],
                basis,
                ends[i].tensor(basis).apply(result.spin),
            );
        }
    }

    fn clear_joint(&mut self) {
        self.docking.joint = None;
        self.docking.passenger = None;
        self.docking.release = false;
        if self.docking.load_ratio <= 1. {
            self.docking.load_ratio = 0.;
        }
        self.topology += 1;
    }

    fn release_joint(&mut self, ids: [usize; 2], eject: Option<[End; 2]>) {
        for id in ids {
            if let Some(s) = self.ship_mut(id) {
                s.clear_joint();
            }
        }
        if let Some([a, b]) = eject {
            // Equal and opposite spring impulses at one point account for
            // angular momentum even when the two centres are offset.
            let impulse = a.normal() * (0.2 / (a.mass.recip() + b.mass.recip()));
            for (id, e, p) in [(ids[0], a, impulse * -1.), (ids[1], b, impulse)] {
                self.write_motion(
                    id,
                    e.pos,
                    e.vel + p * e.mass.recip(),
                    e.basis,
                    e.momentum() + (a.pos - e.pos + a.face()).cross(p),
                );
            }
        }
        self.manifold.clear();
        self.recheck_supports();
    }

    /// This runs after every common substep, including speculative ones.
    /// The stored orientation, time and both vehicle states roll back as one.
    pub(super) fn sync_docks(&mut self) {
        for first in 0..=self.companions.len() {
            let s = self.ship(first).unwrap();
            if s.docking.armed && (!s.ready() || s.dock_telemetry().is_none()) {
                self.ship_mut(first).unwrap().docking.armed = false;
            }
            let Some(mut joint) = self.ship(first).unwrap().docking.joint else {
                continue;
            };
            let ids = [first, joint.peer];
            let valid = ids.iter().all(|&id| {
                id < self.body_count()
                    && self
                        .ship(id)
                        .is_none_or(|s| s.status == Status::Flying && s.stress.damage < 1.)
            });
            let ends = valid
                .then(|| {
                    let [a, b] = ids.map(|id| self.collider(id));
                    if a.body != b.body || a.rest || b.rest {
                        return None;
                    }
                    let left = End::from_view(&a, joint.slots[0])?;
                    let right = End::from_view(&b, joint.slots[1])?;
                    (joint.hardware == [left.hardware, right.hardware]).then_some([left, right])
                })
                .flatten();
            let Some(ends) = ends else {
                self.release_joint(ids, None);
                continue;
            };
            if ids
                .iter()
                .any(|&id| self.ship(id).is_some_and(|s| s.docking.release))
            {
                self.release_joint(ids, Some(ends));
                continue;
            }
            if self.time <= joint.time {
                continue;
            }
            let result = constrain(ends, joint, self.time);
            // A step split at a command boundary can end in a few ulps
            // of coast. At orbital speeds that velocity increment may round
            // to zero. Preserve the gauge while still checking impulse spikes.
            const RESOLUTION: f64 = 1e-6;
            let dt = self.time - joint.time;
            let ratio = result.load_ratio(ends[0], dt.max(RESOLUTION));
            if dt >= RESOLUTION || ratio > 1. {
                for id in ids {
                    if let Some(s) = self.ship_mut(id) {
                        s.docking.load_ratio = ratio;
                    }
                }
            }
            if ratio > 1. || result.shifts[0].len().max(result.shifts[1].len()) > 0.05 {
                self.release_joint(ids, None);
                continue;
            }
            self.set_joint_pose(ids, ends, result);
            joint.time = self.time;
            joint.axes = result.axes;
            joint.spin = result.spin;
            self.ship_mut(first).unwrap().docking.joint = Some(joint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approach() -> Flight {
        let c = Craft::docking_trainer();
        let mut ship = Flight::try_new(&c).unwrap();
        ship.rendezvous_test(&c, Approach::Dock).unwrap();
        assert!(ship.dock_telemetry().unwrap().armed);
        ship
    }

    #[test]
    fn union_port_matches_only_its_installed_seal() {
        use crate::craft::Part;
        let make = |um| {
            let mut c = Craft::docking_trainer().removed(0).unwrap();
            c.insert(Part::UnionPort, 0).unwrap();
            let mut cfg = c.config(0).unwrap();
            let mut t = cfg.tank_shape(Part::UnionPort).unwrap();
            t.top_um = um;
            t.bottom_um = um;
            cfg.tank = Some(t);
            c.set_config(0, cfg).unwrap();
            let loaded = Craft::decode(&c.encode()).unwrap();
            Flight::try_new(&loaded).unwrap()
        };
        let a = make(1_125_300);
        for (um, matched) in [(1_125_300, true), (1_126_300, false)] {
            let b = make(um);
            assert_eq!(
                Flight::closest_ports(&a.collider(0), &b.collider(0)).is_some(),
                matched
            );
        }
    }

    fn fly(f: &mut Flight, dt: f64) {
        let end = f.time + dt;
        while f.time < end {
            let t = f.time;
            f.step_to((t + CONTROL_DT).min(end));
            assert!(f.time > t, "{} {:?}", f.time, f.encounters);
        }
    }

    fn face_gap(ship: &Flight) -> f64 {
        let [a, b] = [0, 1].map(|id| End::from_view(&ship.collider(id), 0).unwrap());
        ((b.pos - a.pos) + b.face() - a.face()).len()
    }

    fn station_approach() -> Flight {
        let mut f = Flight::try_new(&Craft::station_visitor()).unwrap();
        f.rendezvous_test(&Craft::solar_station(), Approach::Station)
            .unwrap();
        f
    }

    #[test]
    fn dock_sight_projects_both_face_velocities_into_the_pilot_plane() {
        let f = approach();
        let mut a = End::from_view(&f.collider(0), 0).unwrap();
        let mut b = End::from_view(&f.collider(1), 0).unwrap();
        a.basis = a.basis.turn(a.basis.nose * 0.65);
        let n = a.normal();
        let x = a.basis.right;
        let z = x.cross(n);
        let d = n * 1. + x * 0.16 + z * -0.04;
        let v = n * -0.1 + x * -0.015 + z * 0.005;
        b.pos = a.pos + (a.face() - b.face()) + d;
        a.spin = z * 0.01;
        b.spin = x * 0.02;
        b.vel = a.vel + a.spin.cross(a.face()) - b.spin.cross(b.face()) + v;
        let p = PortAlignment::between(a, b);
        let (eta, [mx, my]) = p.intercept().unwrap();
        assert!((eta - 10.).abs() < 1e-6);
        assert!((p.offset[0] - 0.16).abs() < 1e-6 && (p.offset[1] + 0.04).abs() < 1e-6);
        assert!((mx - 0.01).abs() < 1e-6 && (my - 0.01).abs() < 1e-6);
        assert!((p.spin - 0.01_f64.hypot(0.02)).abs() < 1e-9);
        assert!((p.drift - 0.015_f64.hypot(0.005)).abs() < 1e-9);
        assert!(p.facing() && p.closing_in_range() && !p.within_envelope());
        b.basis = b.basis.turn(x * 0.06);
        assert!(!PortAlignment::between(a, b).facing());
    }

    #[test]
    fn dock_sight_hides_unreachable_intercepts_and_handles_side_mounts() {
        let f = approach();
        let mut a = End::from_view(&f.collider(0), 0).unwrap();
        let mut b = End::from_view(&f.collider(1), 0).unwrap();
        a.axis = Vec3::X;
        for (depth, speed, visible) in [
            (1., 0.2, true),
            (1., -0.1, false),
            (1., 0., false),
            (-0.5, 0.2, false),
            (0.01, 0.0005, false),
            (6.5, 0.1, false),
        ] {
            b.pos = a.pos + (a.face() - b.face()) + a.normal() * depth + a.basis.nose * 0.05;
            b.vel = a.vel - a.normal() * speed;
            let p = PortAlignment::between(a, b);
            assert!(!p.forward);
            assert_eq!(p.intercept().is_some(), visible);
            assert!((p.offset[0] + 0.05).abs() < 1e-6);
        }
    }

    #[test]
    fn station_release_then_return_under_power() {
        let mut f = station_approach();
        fly(&mut f, 21.);
        assert!(f.docked());
        assert!(f.dock_command(DockState::Release));
        fly(&mut f, 4.);
        assert!(f.dock_command(DockState::Armed));
        let here = f.port_alignment().unwrap();
        assert!((here.gap - 0.8).abs() < 0.01 && here.closing < -0.19);
        f.set_throttle(0.1);
        fly(&mut f, 1.);
        f.set_throttle(0.);
        let v = f.port_alignment().unwrap();
        assert!((0.05..0.2).contains(&v.closing), "{v:?}");
        fly(&mut f, 12.);
        assert!(
            f.docked(),
            "{:?} {:?}",
            f.port_alignment(),
            f.last_collision
        );
        for s in f.ships() {
            assert_eq!(s.dock_telemetry().unwrap().captures, 2);
            assert_eq!(s.parts_lost, 0);
        }
    }

    #[test]
    fn station_approach_rejects_an_uncontrolled_ring_and_an_incompatible_launch() {
        let mut f = Flight::try_new(&Craft::station_visitor()).unwrap();
        let initial = f.sample();
        assert!(
            f.rendezvous_test(&Craft::rcs_target(), Approach::Station)
                .is_err()
        );
        assert_eq!(initial, f.sample());
        assert_eq!(f.ships().count(), 1);
        assert_eq!(f.status, Status::Pad);

        let mut f = station_approach();
        // Put the whole encounter in Earth's shadow while keeping its
        // relative velocity and docking attitudes unchanged.
        let shift = f.pos * 2.;
        let drift = f.vel * 2.;
        f.pos = f.pos - shift;
        f.vel = f.vel - drift;
        f.coast = None;
        let station = &mut f.companions[0];
        station.pos = station.pos - shift;
        station.vel = station.vel - drift;
        station.bus.drain_test();
        assert!(!station.has_control());
        assert!(f.has_control());
        assert!(f.dock_command(DockState::Closed));
        assert!(!f.dock_command(DockState::Armed));
        fly(&mut f, 21.);
        assert!(!f.docked() && f.last_collision.is_some());
    }

    #[test]
    fn docking_joint_resolves_four_loads_at_the_mating_face() {
        let f = approach();
        let a = End::from_view(&f.collider(0), 0).unwrap();
        let n = a.normal();
        let side = n.cross(a.basis.right);
        for (force, torque, ratio) in [
            (n * 17_700., Vec3::ZERO, 1.),
            (n * -17_700., Vec3::ZERO, 1.),
            (side * 16_700., Vec3::ZERO, 1.),
            (Vec3::ZERO, n * 15_000., 1.),
            (Vec3::ZERO, side * 68_700., 1.),
            (side * 8_350., n * -7_500., 0.5_f64.sqrt()),
        ] {
            let dt = CONTROL_DT;
            let couple = (torque + a.face().cross(force)) * dt;
            let projected = Solution {
                velocities: [a.vel + force * (dt / a.mass); 2],
                spin: a.spin + a.tensor(a.basis).inverse().apply(couple),
                shifts: [Vec3::ZERO; 2],
                axes: [a.basis; 2],
                loss: 0.,
            };
            let actual = projected.load_ratio(a, dt);
            assert!((actual - ratio).abs() < 1e-8, "{actual} != {ratio}");
        }
    }

    #[test]
    fn docking_station_port_shares_the_vehicle_seal_and_releases_under_excess_load() {
        let capsule = Craft::station_visitor();
        let station = Craft::solar_station();
        let visitor = capsule.check().instances()[0].part;
        let adapter = station.check().instances()[0].part;
        assert_eq!(visitor, Part::DragonDockingPort);
        assert_eq!(adapter, Part::StationDockingAdapter);
        let face = &Part::DockingRing.spec().wall_profile[..3];
        for port in [visitor, adapter] {
            let spec = port.spec();
            assert_eq!(face, &spec.wall_profile[..3]);
            assert_eq!(spec.wall_profile[4], [spec.height, spec.width * 0.5]);
        }
        let mut f = Flight::try_new(&capsule).unwrap();
        f.rendezvous_test(&station, Approach::Dock).unwrap();
        let eta = f.port_alignment().unwrap().gap / 0.3;
        fly(&mut f, eta + 2.);
        assert!(
            f.docked(),
            "{:?} {:?}",
            f.port_alignment(),
            f.last_collision
        );
        assert!(face_gap(&f) < 1e-6);
        f.set_throttle(0.5);
        fly(&mut f, 0.5);
        assert!(f.docked());
        let load = f.dock_telemetry().unwrap().load_ratio;
        let station_mass = f.target().unwrap().mass();
        let expected =
            0.5 * Part::LMAPS.spec().thrust * station_mass / (station_mass + f.mass()) / 17_700.;
        assert!(
            (load - expected).abs() < 1e-4,
            "loaded at {load} vs {expected}"
        );
        f.step_to(f.time + 1e-12);
        assert_eq!(f.dock_telemetry().unwrap().load_ratio, load);
        // A sudden separating impulse exceeds the load at less than 1 cm gap.
        let kick = f.direction() * 0.3;
        f.debris[0].vel = f.debris[0].vel + kick;
        f.time += CONTROL_DT;
        f.sync_docks();
        assert!(!f.docked() && f.dock_telemetry().unwrap().load_ratio > 1.);
        assert!(f.dock_command(DockState::Armed));
        assert_eq!(f.dock_telemetry().unwrap().load_ratio, 0.);
    }

    #[test]
    fn nearby_port_prefers_closest_working_face_without_displacing_a_selected_target() {
        let c = Craft::docking_trainer();
        let mut f = Flight::formation(&c, Site::Orbit).unwrap();
        f.add_ship(&c, Site::Orbit).unwrap();
        f.add_ship(&c, Site::Orbit).unwrap();
        f.docking_fixture();
        f.dock_command(DockState::Armed);
        let p = f.port_alignment().unwrap();
        assert_eq!(p.nearby_ship, Some(1));
        assert!(p.gap < 2. && !f.companions[0].docking.armed);
        let right = f.attitude.basis.right;
        f.companions[0].pos = f.pos + right * 98.;
        assert_eq!(f.port_alignment().unwrap().nearby_ship, Some(2));
        f.target = Some(TargetSlot::Station);
        let explicit = f.port_alignment().unwrap();
        assert!(explicit.gap >= 98. && explicit.nearby_ship.is_none());
        f.target = None;
        f.companions[1].body = Body::Moon;
        assert_eq!(f.port_alignment().unwrap().nearby_ship, Some(1));
        f.companions[0].pos = f.pos + right * 110.;
        assert!(f.port_alignment().is_none());
    }

    #[test]
    fn docking_needs_both_pilots_and_remaps_across_a_handoff() {
        let c = Craft::docking_trainer();
        let mut f = Flight::formation(&c, Site::Orbit).unwrap();
        f.add_ship(&c, Site::Orbit).unwrap();
        f.docking_fixture();
        f.dock_command(DockState::Armed);
        let mut refused = f.clone();
        fly(&mut refused, 6.);
        assert!(!refused.docked() && refused.collision_count > 0);
        f.companions[0].dock_command(DockState::Armed);
        fly(&mut f, 6.);
        assert!(f.valid_docks() && f.docked());
        f.focus_ship(1).unwrap();
        assert!(f.valid_docks() && f.dock_passenger());
        let p = f.port_alignment().unwrap();
        assert!(p.gap < 1e-6 && p.nearby_ship == Some(1));
        fly(&mut f, 3.);
        assert!(face_gap(&f) < 1e-6);
        f.remove_ship(1).unwrap();
        assert!(!f.docked() && f.valid_docks());
    }

    #[test]
    fn docking_capture_preserves_momenta_and_accounts_for_spin_and_loss() {
        let mut f = approach();
        let a = End::from_view(&f.collider(0), 0).unwrap();
        let b = End::from_view(&f.collider(1), 0).unwrap();
        f.debris[0].pos = a.pos + (a.face() - b.face()) + Vec3::Z * 0.035;
        f.attitude.momentum = Vec3::new(1., -2., 0.5);
        let totals = |ship: &Flight| {
            let mut p = Vec3::ZERO;
            let mut l = Vec3::ZERO;
            let mut k = 0.;
            for id in 0..=1 {
                let e = End::from_view(&ship.collider(id), 0).unwrap();
                let v = e.vel - a.vel;
                p = p + v * e.mass;
                l = l + (e.pos - a.pos).cross(v * e.mass) + e.momentum();
                k += 0.5 * (e.mass * v.dot(v) + e.momentum().dot(e.spin));
            }
            (p, l, k)
        };
        let (p, l, k) = totals(&f);
        assert!(f.capture_ports([0, 1], [0, 0], Vec3::X));
        let after = totals(&f);
        assert!((p - after.0).len() < 1e-7);
        assert!((l - after.1).len() < 1e-6);
        assert!((k - after.2 - f.docking.dissipated_j).abs() < 1e-7);
        assert!(f.dock_command(DockState::Release));
        f.sync_docks();
        let free = totals(&f);
        assert!((p - free.0).len() < 1e-7 && (l - free.1).len() < 1e-6);
    }

    #[test]
    fn docking_approach_capture_powered_flight_and_release() {
        let mut f = approach();
        let rev = f.topology;
        fly(&mut f, 30.);
        assert!(
            f.docked(),
            "{:?} {:?} {:?}",
            f.relative_motion(),
            f.last_collision,
            f.docking
        );
        assert_eq!(f.collision_count, 0);
        assert_eq!(f.topology, rev + 1);
        assert!((10. ..150.).contains(&f.docking.dissipated_j));
        assert!(face_gap(&f) < 1e-6);
        assert!(!f.stage());
        assert!(f.port_alignment().unwrap().gap < 1e-6);
        f.time_warp_to(50., 50.);
        assert_eq!(f.time, 50.);
        assert!(f.docked() && face_gap(&f) < 1e-6);
        let mut coast = f.clone();
        fly(&mut coast, 3.);
        let mass = f.mass() + f.target().unwrap().mass();
        let expected = 0.32 * Part::LMAPS.spec().thrust * 3. / mass;
        f.set_throttle(0.32);
        fly(&mut f, 3.);
        f.set_throttle(0.);
        assert!(f.docked() && face_gap(&f) < 1e-6);
        let delta_v = f.target().unwrap().vel - coast.target().unwrap().vel;
        eprintln!(
            "docked Δv {delta_v:?}, constant-mass estimate {expected:.4} m/s, dissipated {:.2} J",
            f.docking.dissipated_j
        );
        assert!((delta_v - Vec3::X * expected).len() < 0.005 * expected);
        assert!(delta_v.x > 1.);
        assert!(f.dock_command(DockState::Release));
        assert!(!f.dock_command(DockState::Release));
        fly(&mut f, 2.);
        assert!(!f.docked());
        assert_eq!(f.topology, rev + 2);
        assert!((0.39..0.41).contains(&face_gap(&f)));
        assert_eq!(f.collision_count, 0);
        assert!(!f.docking.armed);
    }

    #[test]
    fn docking_fast_closed_and_offset_approaches_remain_collisions() {
        for mode in 0..3 {
            let mut f = approach();
            match mode {
                0 => f.debris[0].vel.x -= 0.8,
                1 => assert!(f.dock_command(DockState::Closed)),
                _ => f.debris[0].pos.y += 0.25,
            }
            fly(&mut f, 32.);
            assert_eq!(f.docking.captures, 0);
            assert!(f.collision_count > 0, "{mode} {:?}", f.relative_motion());
        }
    }
}
