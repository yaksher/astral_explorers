//! Joints between independent rigid bodies in a shared local frame.
//! A joint and a motor are separate. Cutting drive never deletes a
//! constraint, zeroes an angular velocity or welds a moving body.
use super::{
    Vec3,
    impulse::{Mode, Motion},
    rotation::Basis,
};
use crate::inertia::{Inertia, Tensor};
use std::f64::consts::{PI, TAU};
#[path = "guide.rs"]
mod guide;
pub use guide::{ContactId, ContactReading, ImpactId, Unresolved};
use guide::{Contacts, Pair};
#[path = "motion_checkpoint.rs"]
pub(crate) mod motion_checkpoint;
pub use motion_checkpoint::{FrameKey, MotionError};
#[path = "float_joint.rs"]
mod float_joint;
#[cfg(test)]
#[path = "motion_replay.rs"]
mod motion_replay;
use float_joint::Wetted;
pub use float_joint::{FloatId, WaterReading};
#[path = "joint_row.rs"]
mod joint_row;
use joint_row::{Axis, Row};
#[path = "wheels.rs"]
mod wheels;
pub use wheels::{RunningGear, Wheel};

const LOCK: [f64; 2] = [f64::NEG_INFINITY, f64::INFINITY];
const SUBSTEP: f64 = 1. / 240.;

/// Stable handles in an append-only assembly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyId(usize);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JointId(usize);

/// Integrated load transmitted by a joint. The linear impulse is on
/// the second body. Its negative acts on the first. Angular impulses
/// are about each moving mass center, in the common nonrotating axes.
#[derive(Debug, Clone, Copy, Default)]
pub struct Transmitted {
    pub push: Vec3,
    pub angular: [Vec3; 2],
}

/// Totals for the accepted portion of the last step, in N s and N m s.
/// Keep instantaneous strikes distinct from ordinary support and drive.
#[derive(Debug, Clone, Copy, Default)]
pub struct Reaction {
    pub support: Transmitted,
    pub impact: Transmitted,
}

#[derive(Debug, Clone, Copy)]
struct Mass {
    kg: f64,
    inertia: Inertia,
}

/// A translation inside one nonrotating working frame. All origins
/// move with its bulk velocity. Subtract the bulk velocity before
/// inserting bodies. Do not flatten fine detail into these offsets.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Origin(Vec3);

impl Origin {
    pub fn new(offset: Vec3) -> Self {
        assert!(offset.x.is_finite() && offset.y.is_finite() && offset.z.is_finite());
        Self(offset)
    }
}

/// Local position of the mass center. Velocities share a single
/// nonrotating parent basis and epoch. Spin is in rad/s.
#[derive(Debug, Clone, Copy)]
pub struct Rigid {
    mass: Option<Mass>,
    origin: Origin,
    center: Vec3,
    basis: Basis,
    velocity: Vec3,
    spin: Vec3,
}

impl Rigid {
    pub fn fixed(center: Vec3) -> Self {
        Self::support(center, Vec3::ZERO, Vec3::ZERO)
    }

    /// A prescribed platform in the local inertial frame. Gravity,
    /// joint reactions and impacts never change either rate. Contact
    /// slip and loss include the velocity of the point on the platform.
    pub fn support(center: Vec3, velocity: Vec3, spin: Vec3) -> Self {
        assert!(velocity.dot(velocity).is_finite() && spin.dot(spin).is_finite());
        Self {
            mass: None,
            origin: Origin::default(),
            center,
            basis: Basis {
                right: Vec3::X,
                nose: Vec3::Y,
            },
            velocity,
            spin,
        }
    }

    pub(super) fn free(center: Vec3, kg: f64, tensor: Tensor) -> Self {
        assert!(kg > 0. && kg.is_finite());
        Self {
            mass: Some(Mass {
                kg,
                inertia: Inertia::new(tensor),
            }),
            ..Self::fixed(center)
        }
    }

    /// A uniform block, with full lengths in metres.
    pub fn block(center: Vec3, size: Vec3, kg: f64) -> Self {
        assert!(size.x > 0. && size.y > 0. && size.z > 0. && size.dot(size).is_finite());
        let Vec3 { x, y, z } = size;
        let diagonal = Vec3::new(y * y + z * z, x * x + z * z, x * x + y * y) * (kg / 12.);
        let tensor =
            Tensor::symmetric(|v| Vec3::new(v.x * diagonal.x, v.y * diagonal.y, v.z * diagonal.z));
        Self::free(center, kg, tensor)
    }

    /// Uniform solid sphere.
    pub fn sphere(center: Vec3, radius: f64, kg: f64) -> Self {
        assert!(radius > 0. && radius.is_finite());
        Self::free(
            center,
            kg,
            Tensor::symmetric(|v| v * (0.4 * kg * radius * radius)),
        )
    }

    /// Solid cylindrical inertia, including the two transverse moments.
    pub fn disk(center: Vec3, axle: Vec3, radius: f64, width: f64, kg: f64) -> Self {
        let axis = axle.normalized();
        assert!(
            axis.dot(axis) > 0.9999 && radius > 0. && width > 0. && (radius + width).is_finite()
        );
        let mut tensor = Tensor::default();
        tensor.accumulate(Tensor::cylinder(axis, radius, width), kg);
        Self::free(center, kg, tensor)
    }

    pub fn rotated(mut self, axis_angle: Vec3) -> Self {
        self.basis = self.basis.turn(axis_angle);
        self
    }
    pub fn moving(mut self, velocity: Vec3, spin: Vec3) -> Self {
        assert!(self.mass.is_some());
        self.velocity = velocity;
        self.spin = spin;
        self
    }
    /// Interpret the constructor's center in a supplied local frame.
    pub fn based_at(mut self, origin: Origin) -> Self {
        self.origin = origin;
        self
    }
    pub fn center_in(&self, origin: Origin) -> Vec3 {
        (self.origin.0 - origin.0) + self.center
    }
    /// For local scenes. For distant scenes choose a nearby origin
    /// explicitly with center_in to avoid rounding away small changes.
    pub fn center(&self) -> Vec3 {
        self.center_in(Origin::default())
    }
    pub fn velocity(&self) -> Vec3 {
        self.velocity
    }
    pub fn spin(&self) -> Vec3 {
        self.spin
    }
    pub fn direction(&self, local: Vec3) -> Vec3 {
        self.basis.world(local)
    }
    pub fn point(&self, local: Vec3) -> Vec3 {
        self.center() + self.direction(local)
    }
    pub fn momentum(&self) -> Vec3 {
        self.mass.map_or(Vec3::ZERO, |m| self.velocity * m.kg)
    }
    pub fn angular_momentum(&self) -> Vec3 {
        self.mass.map_or(Vec3::ZERO, |m| {
            self.direction(m.inertia.body.apply(self.basis.local(self.spin)))
        })
    }
    pub fn energy(&self) -> f64 {
        0.5 * (self.velocity.dot(self.momentum()) + self.spin.dot(self.angular_momentum()))
    }

    fn motion(&self) -> Motion {
        let mut m = Motion {
            mode: Mode::default(),
            vel: self.velocity,
            spin: self.spin,
            inv_mass: 0.,
            inv_i: Tensor::default(),
        };
        if let Some(mass) = self.mass {
            m.inv_mass = mass.kg.recip();
            m.inv_i = Tensor::symmetric(|a| {
                self.direction(mass.inertia.inverse.apply(self.basis.local(a)))
            });
        }
        m
    }

    // At fixed angular momentum the instantaneous drift of angular
    // velocity is I⁻¹(L × ω). Predict it for the velocity constraints
    // so a steering axle can react during the turn. Remove that same
    // predictor before transporting momentum with the rotated tensor.
    fn precession(&self, v: &Motion, h: f64) -> Vec3 {
        v.inv_i.apply(self.angular_momentum().cross(self.spin)) * h
    }

    fn integrate(&mut self, v: &Motion, h: f64) {
        let Some(mass) = self.mass else {
            self.center = self.center + self.velocity * h;
            if self.spin != Vec3::ZERO {
                self.basis = self.basis.turn(self.spin * h);
            }
            return;
        };
        // Center the applied impulse in the interval. For constant
        // acceleration the motor work now equals effort times travel.
        self.center = self.center + (self.velocity + v.vel) * (0.5 * h);
        self.velocity = v.vel;
        let kicked = v.spin - self.precession(v, h);
        let average = (self.spin + kicked) * 0.5;
        self.spin = kicked;
        if average != Vec3::ZERO {
            let l = self.angular_momentum();
            let half = self.direction(mass.inertia.body.apply(self.basis.local(average)));
            let mid = self.basis.turn(average * (0.5 * h));
            self.basis = self
                .basis
                .turn(mid.world(mid.omega(half, mass.inertia)) * h);
            self.spin = self.basis.world(self.basis.omega(l, mass.inertia));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JointKind {
    Hinge,
    Slider,
    /// Translation along the guide, with an independently powered
    /// rotation about the perpendicular axle. Limits and springs act
    /// on the guide. Commands act on the axle.
    Wheel {
        axle: Vec3,
    },
}

#[derive(Clone, Copy, Debug, Default)]
pub enum Drive {
    #[default]
    Off,
    /// Direct effort in N or N m, clamped to the installed motor rating.
    Effort(f64),
    /// Relative rate in m/s or rad/s. Zero requests active braking.
    Rate(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Socket {
    local: Vec3,
    axis: Vec3,
    guide: Vec3,
}
impl Socket {
    fn new(body: &Rigid, (origin, anchor): (Origin, Vec3), axis: Vec3, guide: Vec3) -> Self {
        Self {
            local: body.basis.local(anchor - body.center_in(origin)),
            axis: body.basis.local(axis),
            guide: body.basis.local(guide),
        }
    }
    fn at(self, body: &Rigid, origin: Origin) -> (Vec3, [Vec3; 3]) {
        let n = body.direction(self.axis);
        let u = body.direction(self.guide);
        (
            body.center_in(origin) + body.direction(self.local),
            [n, u, n.cross(u)],
        )
    }
}

#[derive(Clone, Copy, Debug)]
struct Spring {
    rest: f64,
    k: f64,
    damping: f64,
    row: usize,
}
impl Spring {
    fn energy(&self, travel: f64) -> f64 {
        0.5 * self.k * (travel - self.rest).powi(2)
    }
}

const SKIN: f64 = 1e-9;
// Threshold for a second pass on a loaded limit, in metres or radians.
// The geometric cast still uses the full precision of the stop.
const DRIFT: f64 = 20e-6;

#[derive(Clone, Copy, Debug)]
struct Stops {
    low: f64,
    high: f64,
    row: usize,
}
impl Stops {
    fn range(self, x: f64) -> [f64; 2] {
        if x <= self.low + SKIN {
            [0., f64::INFINITY]
        } else if x >= self.high - SKIN {
            [f64::NEG_INFINITY, 0.]
        } else {
            [0.; 2]
        }
    }
    fn closing(self, x: f64, rate: f64) -> bool {
        (x <= self.low + SKIN && rate < -1e-8) || (x >= self.high - SKIN && rate > 1e-8)
    }
    /// First encounter for the constant-acceleration trial. A reversal
    /// can touch a stop even if both sampled endpoints are in bounds.
    fn duration(self, x: f64, start: f64, end: f64, h: f64) -> f64 {
        let mut until = h;
        for (direction, gap) in [(1., self.high - x), (-1., x - self.low)] {
            if gap <= SKIN {
                continue;
            }
            let speed = direction * start;
            let accel = direction * (end - start) / h;
            if speed <= 0. && accel <= 0. {
                continue;
            }
            let discriminant = speed * speed + 2. * gap * accel;
            if discriminant < 0. {
                continue;
            }
            let root = discriminant.sqrt();
            let time = if speed >= 0. {
                2. * gap / (speed + root)
            } else {
                (root - speed) / accel
            };
            until = until.min(time);
        }
        until
    }
}

#[derive(Clone, Copy, Debug)]
struct Joint {
    steering: Option<wheels::Steering>,
    stops: Option<Stops>,
    stop_loss: f64,
    spring: Option<Spring>,
    damping_loss: f64,
    release_loss: f64,
    pair: [usize; 2],
    sockets: [Socket; 2],
    kind: JointKind,
    rating: f64,
    drive: Drive,
    attached: bool,
    span: [usize; 2],
    motor_row: Option<usize>,
    motor_work: f64,
    effort: f64,
    travel: f64,
    rotation: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Reading {
    /// Metres for a slider or wheel, unwrapped radians for a hinge.
    pub travel: f64,
    /// Unwrapped shaft angle in radians. Zero for a linear drive.
    pub rotation: f64,
    pub steering: f64,
    pub steering_work: f64,
    pub error: f64,
    pub misalignment: f64,
    pub effort: f64,
    pub motor_work: f64,
    pub spring_energy: f64,
    pub damping_loss: f64,
    pub release_loss: f64,
    pub stop_loss: f64,
}

impl Joint {
    fn frames(&self, bodies: &[Rigid]) -> [(Vec3, [Vec3; 3]); 2] {
        let origin = bodies[self.pair[0]].origin;
        std::array::from_fn(|i| self.sockets[i].at(&bodies[self.pair[i]], origin))
    }
    fn axle(&self, n: Vec3, u: Vec3, v: Vec3, guide: Vec3) -> (Vec3, Vec3) {
        if self.steering.is_some() {
            let spindle = guide - n * n.dot(guide);
            if spindle.dot(spindle) > 1e-9 {
                let direction = spindle.normalized();
                return (direction, n.cross(direction));
            }
        }
        (u, v)
    }
    fn measure(&self, bodies: &[Rigid]) -> Reading {
        let [(a, [n, u, v]), (b, [axis, guide, third])] = self.frames(bodies);
        let gap = b - a;
        let steering = if self.steering.is_some() {
            v.dot(guide).atan2(u.dot(guide))
        } else {
            0.
        };
        let unwrap = |angle: f64| self.rotation + (angle - self.rotation + PI).rem_euclid(TAU) - PI;
        let (travel, rotation, error, misalignment) = match self.kind {
            JointKind::Slider => {
                let d = n.dot(gap);
                (
                    d,
                    0.,
                    (gap - n * d).len(),
                    0.5 * (n.cross(axis) + u.cross(guide) + v.cross(third)).len(),
                )
            }
            JointKind::Hinge => {
                let angle = unwrap(v.dot(guide).atan2(u.dot(guide)));
                (angle, angle, gap.len(), n.cross(axis).len())
            }
            JointKind::Wheel { .. } => {
                let d = n.dot(gap);
                let (u, v) = self.axle(n, u, v, guide);
                let angle = unwrap((-v.dot(axis)).atan2(n.dot(axis)));
                (d, angle, (gap - n * d).len(), u.cross(guide).len())
            }
        };
        Reading {
            travel,
            rotation,
            steering,
            steering_work: self.steering.map_or(0., |s| s.work),
            error,
            misalignment,
            effort: self.effort,
            motor_work: self.motor_work,
            spring_energy: self.spring.map_or(0., |s| s.energy(travel)),
            damping_loss: self.damping_loss,
            release_loss: self.release_loss,
            stop_loss: self.stop_loss,
        }
    }

    fn refresh_coordinates(&mut self, bodies: &[Rigid]) {
        let state = self.measure(bodies);
        self.travel = state.travel;
        self.rotation = state.rotation;
        if let Some(s) = &mut self.steering {
            s.angle = state.steering;
        }
    }

    /// Check the actual sockets at this instant, never the trial's
    /// predicted half-step levers. A resting assembly can be rotating.
    fn strikes_stop(&self, bodies: &[Rigid]) -> bool {
        let Some(s) = self.stops else {
            return false;
        };
        if self.travel > s.low + SKIN && self.travel < s.high - SKIN {
            return false;
        }
        let [a, b] = self.pair.map(|i| &bodies[i]);
        let n = a.direction(self.sockets[0].axis);
        let speed = match self.kind {
            JointKind::Hinge => (b.spin - a.spin).dot(n),
            JointKind::Slider | JointKind::Wheel { .. } => {
                let p = b.center_in(a.origin) + b.direction(self.sockets[1].local);
                let at =
                    |item: &Rigid| item.velocity + item.spin.cross(p - item.center_in(a.origin));
                (at(b) - at(a)).dot(n)
            }
        };
        s.closing(self.travel, speed)
    }

    fn emit(&mut self, bodies: &[Rigid], state: &[Motion], rows: &mut Vec<Row>, h: f64) {
        self.motor_row = None;
        if h > 0. {
            self.effort = 0.;
        }
        if !self.attached {
            return;
        }
        let [(a, [n, u, v]), (b, [axis, guide, third])] = self.frames(bodies);
        let origin = bodies[self.pair[0]].origin;
        let arms = self.pair.map(|i| b - bodies[i].center_in(origin));
        let gap = b - a;
        let hinge = self.kind == JointKind::Hinge;
        let wheel = matches!(self.kind, JointKind::Wheel { .. });
        let (u, v) = self.axle(n, u, v, guide);
        let turn = match self.kind {
            JointKind::Hinge => n.cross(axis),
            JointKind::Wheel { .. } => u.cross(guide),
            JointKind::Slider => (n.cross(axis) + u.cross(guide) + v.cross(third)) * 0.5,
        };
        // Predict the common line of action at mid-step. A rotating
        // lever needs a centripetal change of velocity even with zero
        // initial constraint error. Tie the correction to the same lever
        // used for the impulse so an ideal pivot does no angular work.
        let [left, right] = self.pair.map(|i| &state[i]);
        let half = 0.5 * h;
        let swing = right.spin.cross(arms[1]);
        let mid_arms = [
            arms[0] + (right.vel - left.vel + swing) * half,
            arms[1] + swing * half,
        ];
        let middle = |d| (d + left.spin.cross(d) * half).normalized();
        // Correct position drift on the nominal constraint timescale.
        // An impact can leave a picosecond tail. Dividing a pre-existing
        // joint error by that interval would turn it into a huge kick.
        let gain = if h > 0. { -0.25 / SUBSTEP } else { 0. };
        let mut lock = |start: Axis, mid: Axis, error: f64| {
            let turn = mid.speed(left, right) - start.speed(left, right);
            rows.push(Row::new(self.pair, mid, state, gain * error - turn, LOCK));
        };
        // A suspended wheel eliminates the carrier, which would
        // otherwise put a very small rotational inertia in series
        // with both motor and suspension. Keep the two free axes.
        let (um, vm) = if self.steering.is_some() {
            let yaw = n.dot(right.spin - left.spin) * half;
            (middle(u + v * yaw), middle(v - u * yaw))
        } else {
            (middle(u), middle(v))
        };
        lock(Axis::line(u, arms), Axis::line(um, mid_arms), gap.dot(u));
        if !wheel {
            lock(Axis::couple(u), Axis::couple(um), turn.dot(u));
        }
        lock(Axis::line(v, arms), Axis::line(vm, mid_arms), gap.dot(v));
        lock(Axis::couple(v), Axis::couple(vm), turn.dot(v));
        let nm = middle(n);
        let along = Axis::line(nm, mid_arms);
        let spin = Axis::couple(nm);
        let free = if hinge {
            lock(Axis::line(n, arms), along, gap.dot(n));
            spin
        } else {
            if self.steering.is_none() {
                lock(Axis::couple(n), spin, turn.dot(n));
            }
            along
        };
        // A zero-duration projection removes incoming motion without
        // applying gravity, drive, damping or stabilization impulses.
        if h > 0. {
            if let Some(s) = &mut self.spring {
                s.row = rows.len();
                let base = Row::new(self.pair, free, state, 0., LOCK);
                rows.push(base.suspension(self.travel - s.rest, s.k, s.damping, h));
            }
            if let Some(rack) = &mut self.steering
                && let Some(target) = rack.target
            {
                rack.row = rows.len();
                let speed = (20. * (target - rack.angle)).clamp(-rack.rate, rack.rate);
                let torque = rack.torque * h;
                rows.push(Row::new(self.pair, spin, state, speed, [-torque, torque]));
            }
            let capacity = self.rating * h;
            let motor = match self.drive {
                Drive::Off => None,
                Drive::Effort(request) => Some((0., [(request * h).clamp(-capacity, capacity); 2])),
                Drive::Rate(request) => Some((request, [-capacity, capacity])),
            };
            if let Some((goal, limit)) = motor {
                self.motor_row = Some(rows.len());
                let drive = if wheel { Axis::couple(um) } else { free };
                rows.push(Row::new(self.pair, drive, state, goal, limit));
            }
        }
        if let Some(stops) = &mut self.stops {
            stops.row = rows.len();
            rows.push(Row::new(
                self.pair,
                free,
                state,
                0.,
                stops.range(self.travel),
            ));
        }
    }
}

#[derive(Default)]
struct Scratch {
    contacts: Contacts,
    motion: Vec<Motion>,
    rows: Vec<Row>,
}

// Neither scratch array belongs to the physical snapshot.
impl Clone for Scratch {
    fn clone(&self) -> Self {
        Self::default()
    }
    fn clone_from(&mut self, _: &Self) {
        self.contacts.invalidate();
    }
}

/// An island of rigid parts, including closed kinematic chains.
#[derive(Default)]
pub struct Mechanism {
    bodies: Vec<Rigid>,
    joints: Vec<Joint>,
    reactions: Vec<Reaction>,
    pairs: Vec<Pair>,
    impact_cursor: u64,
    floats: Vec<Wetted>,
    scratch: Scratch,
}
reuse_clone!(Mechanism {
    bodies,
    joints,
    reactions,
    pairs,
    impact_cursor,
    floats,
    scratch
});

impl Mechanism {
    pub fn insert(&mut self, body: Rigid) -> BodyId {
        let key = BodyId(self.bodies.len());
        self.bodies.push(body);
        key
    }
    pub fn body(&self, id: BodyId) -> &Rigid {
        &self.bodies[id.0]
    }

    /// Re-express one member between accepted steps. Sockets, cached
    /// impulses and velocities stay in their original physical frames.
    pub fn recenter(&mut self, id: BodyId, origin: Origin) {
        let body = &mut self.bodies[id.0];
        body.center = body.center_in(origin);
        body.origin = origin;
    }

    /// Match a newly fitted collider to fixed supports before publishing
    /// it. Any incoming speed is resolved at the next step's time zero.
    pub(crate) fn refit(&mut self) -> bool {
        self.scratch
            .contacts
            .refresh(&mut self.pairs, &mut self.bodies, &self.joints)
    }

    /// Define coincident sockets in the present configuration. A zero
    /// rating creates a passive joint. Geometry and commands are independent.
    pub fn connect(
        &mut self,
        pair: [BodyId; 2],
        kind: JointKind,
        anchor: Vec3,
        axis: Vec3,
        rating: f64,
    ) -> JointId {
        self.connect_at(pair, kind, (Origin::default(), anchor), axis, rating)
    }

    /// Place both sockets relative to a nearby working origin.
    pub fn connect_at(
        &mut self,
        pair: [BodyId; 2],
        kind: JointKind,
        anchor: (Origin, Vec3),
        axis: Vec3,
        rating: f64,
    ) -> JointId {
        let [a, b] = pair.map(|id| self.body(id));
        assert!(pair[0] != pair[1] && (a.mass.is_some() || b.mass.is_some()));
        assert!(rating >= 0. && rating.is_finite());
        let n = axis.normalized();
        assert!(n.dot(n) > 0.9999);
        let guide = if let JointKind::Wheel { axle } = kind {
            let u = axle.normalized();
            assert!(u.dot(u) > 0.9999 && n.dot(u).abs() < 1e-9);
            u
        } else {
            n.cross(if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X })
                .normalized()
        };
        let id = JointId(self.joints.len());
        let sockets = [a, b].map(|b| Socket::new(b, anchor, n, guide));
        self.reactions.push(Reaction::default());
        self.joints.push(Joint {
            pair: pair.map(|id| id.0),
            sockets,
            kind,
            rating,
            drive: Drive::Off,
            attached: true,
            steering: None,
            stops: None,
            stop_loss: 0.,
            spring: None,
            damping_loss: 0.,
            release_loss: 0.,
            span: [0; 2],
            motor_row: None,
            motor_work: 0.,
            effort: 0.,
            travel: 0.,
            rotation: 0.,
        });
        id
    }
    /// Set hard bounds in metres or unwrapped radians relative to the
    /// installation pose. Both inward directions remain free to move.
    pub fn limit(&mut self, id: JointId, low: f64, high: f64) {
        let joint = &mut self.joints[id.0];
        assert!(joint.attached && low.is_finite() && high.is_finite() && high - low > 2. * SKIN);
        assert!((low..=high).contains(&joint.travel));
        joint.stops = Some(Stops { low, high, row: 0 });
    }

    /// Add a spring and damper to the joint's free coordinate. Linear
    /// units are N/m and N s/m. Hinge units are N m/rad and N m s/rad.
    pub fn suspend(&mut self, id: JointId, rest: f64, k: f64, damping: f64) {
        let j = &mut self.joints[id.0];
        assert!(j.attached && j.spring.is_none());
        assert!(
            rest.is_finite() && k.is_finite() && k > 0. && damping.is_finite() && damping >= 0.
        );
        j.spring = Some(Spring {
            rest,
            k,
            damping,
            row: 0,
        });
    }

    pub fn command(&mut self, id: JointId, drive: Drive) {
        if let Drive::Rate(x) | Drive::Effort(x) = drive {
            assert!(x.is_finite());
        }
        self.joints[id.0].drive = drive;
    }
    pub fn release(&mut self, id: JointId) {
        let joint = &mut self.joints[id.0];
        if let Some(s) = joint.spring.take() {
            joint.release_loss += s.energy(joint.travel);
        }
        joint.stops = None;
        joint.attached = false;
        joint.effort = 0.;
        joint.drive = Drive::Off;
    }
    pub(crate) fn attached(&self, id: JointId) -> bool {
        self.joints[id.0].attached
    }
    pub fn reading(&self, id: JointId) -> Reading {
        self.joints[id.0].measure(&self.bodies)
    }
    pub fn reaction(&self, id: JointId) -> &Reaction {
        &self.reactions[id.0]
    }

    pub fn energy(&self) -> f64 {
        self.bodies.iter().map(Rigid::energy).sum::<f64>()
            + self
                .joints
                .iter()
                .filter_map(|j| j.spring.map(|s| s.energy(j.travel)))
                .sum::<f64>()
    }

    /// Advance to a requested duration. A failed cast or exhausted impact
    /// sequence reports the accepted prefix and the pending contact.
    pub fn step(&mut self, dt: f64, gravity: Vec3) -> Result<(), Unresolved> {
        assert!(dt >= 0. && dt.is_finite());
        Contacts::reset(&mut self.pairs);
        self.reactions.fill(Reaction::default());
        for f in &mut self.floats {
            f.reset();
        }
        if dt == 0. {
            return Ok(());
        }
        if self.refit() || self.joints.iter().any(|j| j.strikes_stop(&self.bodies)) {
            self.impact()
                .map_err(|pair| Unresolved { pair, elapsed: 0. })?;
        }
        let steps = (dt / SUBSTEP).ceil() as usize;
        let h = dt / steps as f64;
        for i in 0..steps {
            self.advance(h, gravity, i as f64 * h)?;
        }
        Ok(())
    }

    fn advance(&mut self, dt: f64, gravity: Vec3, at: f64) -> Result<(), Unresolved> {
        let mut remaining = dt;
        while remaining > 0. {
            let mut h = remaining;
            for f in &mut self.floats {
                h = h.min(f.sample(&self.bodies, gravity));
            }
            let mut shortened_stop = false;
            loop {
                self.solve(h, gravity);
                let Scratch {
                    motion,
                    rows,
                    contacts,
                } = &self.scratch;
                let mut earliest = contacts
                    .horizon(&self.pairs, &self.bodies, motion, h)
                    .map_err(|pair| Unresolved {
                        pair,
                        elapsed: at + (dt - remaining),
                    })?;
                let collision = earliest;
                for j in &self.joints {
                    if let Some(s) = j.stops {
                        let r = &rows[s.row];
                        earliest =
                            earliest.min(s.duration(j.travel, r.initial(), r.speed(motion), h));
                    }
                }
                if earliest < h - 1e-13 {
                    // The velocity solution depends on h. Near a loaded
                    // stop the new hit time can converge almost one for
                    // one with the trial duration. After a repeated small
                    // reduction, try a shorter prefix and recheck both
                    // the limit and every collision from the same pose.
                    let stop = earliest < collision;
                    h = if stop && shortened_stop && earliest > 0.9 * h {
                        0.75 * earliest
                    } else {
                        earliest
                    };
                    shortened_stop = stop;
                } else {
                    break;
                }
            }
            self.commit(h).map_err(|pair| Unresolved {
                pair,
                elapsed: at + (dt - remaining) + h,
            })?;
            remaining -= h;
        }
        Ok(())
    }

    fn solve(&mut self, h: f64, gravity: Vec3) {
        let Scratch {
            motion,
            rows,
            contacts,
        } = &mut self.scratch;
        motion.clear();
        motion.extend(self.bodies.iter().map(Rigid::motion));
        rows.clear();
        for joint in &mut self.joints {
            let first = rows.len();
            joint.emit(&self.bodies, motion, rows, h);
            joint.span = [first, rows.len()];
        }
        contacts.prepare(&self.pairs, motion, h);
        // The work integral starts at the original velocity, including
        // when a motor must hold its carriage against gravity.
        for (m, body) in motion.iter_mut().zip(&self.bodies) {
            if m.inv_mass > 0. && h > 0. {
                m.vel = m.vel + gravity * h;
                m.spin = m.spin + body.precession(m, h);
            }
        }
        if h > 0. {
            for f in &self.floats {
                f.push(motion, h);
            }
        }
        for _ in 0..40 {
            let mut peak: f64 = 0.;
            for joint in &self.joints {
                let [start, end] = joint.span;
                peak = peak.max(Row::solve_joint(&mut rows[start..end], motion));
            }
            if contacts.project(motion) && peak < 1e-10 {
                return;
            }
        }
        // A wheel wedged between another vehicle and the floor can
        // still be moving into its stop after the full friction solve.
        contacts.finish_limits(&self.joints, &self.pairs, rows, motion);
    }

    // Projection changes a row many times. Record only the final
    // impulse and its actual half-step lever, once on acceptance.
    fn record(&mut self, impact: bool) {
        for (j, result) in self.joints.iter().zip(&mut self.reactions) {
            let [start, end] = j.span;
            let target = if impact {
                &mut result.impact
            } else {
                &mut result.support
            };
            for row in &self.scratch.rows[start..end] {
                row.add_to(target);
            }
        }
    }

    fn impact(&mut self) -> Result<(), ContactId> {
        if self.impact_cursor == u64::MAX
            && let Some(pair) = self.scratch.contacts.first_pair()
        {
            return Err(pair);
        }
        self.solve(0., Vec3::ZERO);
        self.record(true);
        let Scratch {
            motion,
            rows,
            contacts,
        } = &self.scratch;
        contacts.record(&mut self.pairs, motion, Some(&mut self.impact_cursor));
        for (body, m) in self.bodies.iter_mut().zip(motion.iter()) {
            body.velocity = m.vel;
            body.spin = m.spin;
        }
        for joint in &mut self.joints {
            if let Some(stops) = joint.stops {
                joint.stop_loss -= rows[stops.row].work(motion);
            }
        }
        Ok(())
    }

    fn commit(&mut self, h: f64) -> Result<(), ContactId> {
        self.record(false);
        for f in &mut self.floats {
            f.commit(h, &self.bodies, &self.scratch.motion);
        }
        let Scratch {
            motion,
            rows,
            contacts,
        } = &mut self.scratch;
        contacts.record(&mut self.pairs, motion, None);
        for (body, m) in self.bodies.iter_mut().zip(motion.iter()) {
            body.integrate(m, h);
        }
        let mut impact = contacts.refresh(&mut self.pairs, &mut self.bodies, &self.joints);
        for j in &mut self.joints {
            if let Some(i) = j.motor_row {
                j.effort = rows[i].impulse / h;
                j.motor_work += rows[i].work(motion);
            }
            if let Some(s) = j.spring {
                j.damping_loss += s.damping * h * rows[s.row].mean(motion).powi(2);
            }
            j.refresh_coordinates(&self.bodies);
            if let Some(s) = &mut j.steering
                && j.attached
                && s.target.is_some()
            {
                s.work += rows[s.row].work(motion);
            }
            impact |= j.strikes_stop(&self.bodies);
        }
        if impact {
            self.impact()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mass(at: Vec3) -> Rigid {
        Rigid::block(at, Vec3::new(0.05, 0.05, 0.05), 1.)
    }

    #[test]
    fn t01a_slow_drift_survives_recenter_and_restore() {
        const DT: f64 = 1. / 120.;
        // An f32 position accumulator at 100 m loses every 0.833 µm step.
        assert_eq!(100_f32 + (1e-4 * DT) as f32, 100.);
        let half_ulp = f64::from(100_f32.next_up() - 100.) * 0.5;
        let mut worst = 0_f64;
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let parent = Origin::new(axis * 150_000_000_000.);
            for speed in [0., 7500.] {
                let bulk = axis * speed;
                let mut rig = Mechanism::default();
                let pair = [-1., 1.].map(|sign| {
                    let velocity = axis * (speed + sign * 1e-4) - bulk;
                    rig.insert(
                        mass(axis * 100.)
                            .based_at(parent)
                            .moving(velocity, Vec3::ZERO),
                    )
                });
                for _ in 0..300 {
                    rig.step(DT, Vec3::ZERO).unwrap();
                }
                // Compare an uninterrupted run, a local origin change, and
                // a restore from the same physical state without solver scratch.
                let mut fixed_origin = rig.clone();
                for id in pair {
                    rig.recenter(id, Origin::new(parent.0 + axis * 100.));
                }
                let key = FrameKey { id: 1, revision: 3 };
                let frame = crate::flight::OrbitalState {
                    primary: crate::flight::Body::Earth,
                    epoch: crate::epoch::Epoch::ZERO.at_tick(300, 120).unwrap(),
                    position: Vec3::ZERO,
                    velocity: bulk,
                };
                let record = rig.save_motion(key, frame).unwrap();
                let mut restored = Mechanism::default();
                for _ in pair {
                    restored.insert(mass(Vec3::ZERO));
                }
                assert_eq!(restored.restore_motion(key, &record), Ok(frame));
                assert_eq!(restored.save_motion(key, frame).unwrap(), record);
                for tick in 301..=600 {
                    for world in [&mut rig, &mut fixed_origin, &mut restored] {
                        world.step(DT, Vec3::ZERO).unwrap();
                    }
                    for (id, sign) in pair.into_iter().zip([-1., 1.]) {
                        let body = rig.body(id);
                        let pos = body.center_in(parent);
                        assert_eq!(pos, restored.body(id).center_in(parent));
                        assert_eq!(body.velocity(), restored.body(id).velocity());
                        let expected = 100. + sign * f64::from(tick) * 1e-4 / 120.;
                        for p in [pos, fixed_origin.body(id).center_in(parent)] {
                            let error = (p - axis * expected).len();
                            assert!(error < 1e-6);
                            worst = worst.max(error);
                            let view = p.dot(axis) as f32;
                            assert!((f64::from(view) - expected).abs() <= half_ulp);
                        }
                    }
                }
            }
        }
        eprintln!("worst slow drift error {worst:e} m, f32 half spacing {half_ulp:e} m");
    }

    #[test]
    fn slider_saturates_then_coasts_after_cutoff_and_support_release() {
        let mut rig = Mechanism::default();
        let base = rig.insert(Rigid::fixed(Vec3::ZERO));
        let slider = rig.insert(mass(Vec3::ZERO));
        let joint = rig.connect([base, slider], JointKind::Slider, Vec3::ZERO, Vec3::X, 2.);
        let gravity = Vec3::Y * (-9.81);
        rig.command(joint, Drive::Rate(100.));
        rig.step(0.5, gravity).unwrap();
        let first = rig.reading(joint);
        assert!((first.effort - 2.).abs() < 1e-12);
        assert!((first.travel - 0.25).abs() < 1e-10);
        assert!((first.motor_work - 0.5).abs() < 1e-10);
        assert!((rig.energy() - first.motor_work).abs() < 1e-10);
        rig.command(joint, Drive::Off);
        rig.step(5., gravity).unwrap();
        let cut = rig.reading(joint);
        assert_eq!(cut.motor_work, first.motor_work);
        assert_eq!(cut.effort, 0.);
        assert!(cut.error < 1e-8 && ((cut.travel - first.travel) - 5.).abs() < 1e-8);
        rig.release(joint);
        rig.step(0.5, gravity).unwrap();
        assert!((rig.body(slider).velocity() - Vec3::new(1., -4.905, 0.)).len() < 1e-9);
    }

    #[test]
    fn stroke_events_stop_and_reverse_without_phantom_motor_work() {
        for kind in [JointKind::Hinge, JointKind::Slider] {
            let mut rig = Mechanism::default();
            let a = rig.insert(Rigid::fixed(Vec3::ZERO));
            let size = if kind == JointKind::Hinge {
                6_f64.sqrt()
            } else {
                0.1
            };
            let b = rig.insert(Rigid::block(Vec3::ZERO, Vec3::new(size, size, size), 1.));
            let id = rig.connect([a, b], kind, Vec3::ZERO, Vec3::X, 18.);
            rig.limit(id, -0.05, 0.13);
            rig.command(id, Drive::Effort(18.));
            rig.step(0.3, Vec3::ZERO).unwrap();
            let forward = rig.reading(id);
            let select = |r: Transmitted| match kind {
                JointKind::Hinge => r.angular[1].x,
                _ => r.push.x,
            };
            let reaction = rig.reaction(id);
            let strike = select(reaction.impact);
            assert!((strike + (2_f64 * 18. * 0.13).sqrt()).abs() < 1e-7);
            assert!((select(reaction.support) + strike).abs() < 1e-8);
            eprintln!("{kind:?} forward {forward:?}");
            assert!((forward.travel - 0.13).abs() < 1e-9 && rig.energy() < 1e-14);
            assert!((forward.stop_loss - 18. * 0.13).abs() < 1e-8);
            assert!((forward.motor_work - forward.stop_loss).abs() < 1e-9);
            rig.command(id, Drive::Rate(3.));
            rig.step(0.1, Vec3::ZERO).unwrap();
            assert_eq!(rig.reading(id).motor_work, forward.motor_work);
            rig.command(id, Drive::Effort(-18.));
            rig.step(0.3, Vec3::ZERO).unwrap();
            let reverse = rig.reading(id);
            assert!((reverse.travel + 0.05).abs() < 1e-9 && rig.energy() < 1e-14);
            assert!((reverse.stop_loss - 18. * 0.31).abs() < 1e-8);
            assert!((reverse.motor_work - reverse.stop_loss).abs() < 1e-9);
        }
    }

    #[test]
    fn driven_lever_reaches_its_stop_with_the_correct_work() {
        let mut rig = Mechanism::default();
        let a = rig.insert(Rigid::fixed(Vec3::ZERO));
        let b = rig.insert(Rigid::block(Vec3::X * 0.4, Vec3::new(0.8, 0.05, 0.05), 1.));
        let id = rig.connect([a, b], JointKind::Hinge, Vec3::ZERO, Vec3::Z, 1.);
        rig.limit(id, -1., 0.45);
        rig.command(id, Drive::Effort(1.));
        rig.step(0.5, Vec3::ZERO).unwrap();
        let read = rig.reading(id);
        eprintln!("lever {read:?}, E {}", rig.energy());
        assert!((read.travel - 0.45).abs() < 1e-6 && read.error < 2e-5);
        assert!((read.motor_work - read.stop_loss).abs() < 0.00045 && rig.energy() < 1e-6);
    }

    #[test]
    fn suspension_balances_weight_and_accounts_for_stored_and_dissipated_work() {
        for damping in [0., 50.] {
            let mut rig = Mechanism::default();
            let base = rig.insert(Rigid::fixed(Vec3::ZERO));
            let carriage = rig.insert(mass(Vec3::ZERO));
            let joint = rig.connect([base, carriage], JointKind::Slider, Vec3::ZERO, Vec3::Y, 0.);
            rig.suspend(joint, 0., 1000., damping);
            let mut worst: f64 = 0.;
            let mut peak: f64 = 0.;
            for _ in 0..300 {
                rig.step(1. / 60., Vec3::Y * (-10.)).unwrap();
                let state = rig.reading(joint);
                peak = peak.max(-state.travel);
                let gravity_work = -state.travel * 10.;
                worst = worst.max((rig.energy() + state.damping_loss - gravity_work).abs());
            }
            let read = rig.reading(joint);
            eprintln!(
                "damping {damping}, travel {:.8}, peak {peak:.8}, residual {worst:e}",
                read.travel
            );
            assert!(worst < 1e-10);
            if damping == 0. {
                assert!(peak > 0.0199 && peak <= 0.02001);
            } else {
                assert!((read.travel + 0.010).abs() < 1e-9);
                assert!((read.damping_loss - 0.05).abs() < 1e-9);
                let before = rig.body(carriage).velocity();
                rig.release(joint);
                rig.release(joint);
                assert_eq!(rig.reading(joint).release_loss, read.spring_energy);
                assert_eq!(rig.body(carriage).velocity(), before);
            }
        }
    }

    #[test]
    fn internal_motor_accelerates_both_bodies_without_external_torque() {
        let mut rig = Mechanism::default();
        let axis = Vec3::new(1., -2., 3.).normalized();
        let block = |kg| Rigid::block(Vec3::ZERO, Vec3::new(1., 1., 1.), kg);
        let a = rig.insert(block(6.));
        let b = rig.insert(block(12.));
        let id = rig.connect([a, b], JointKind::Hinge, Vec3::ZERO, axis, 4.);
        rig.command(id, Drive::Effort(8.));
        rig.step(1., Vec3::ZERO).unwrap();
        let motor = rig.reading(id);
        assert!((motor.travel - 3.).abs() < 1e-8);
        assert!((motor.motor_work - 12.).abs() < 1e-8);
        rig.command(id, Drive::Off);
        rig.step(3., Vec3::ZERO).unwrap();
        let output = rig.reading(id);
        assert_eq!(output.motor_work, motor.motor_work);
        assert!((output.travel - 21.).abs() < 1e-8);
        assert!((rig.energy() - 12.).abs() < 1e-8);
        let l = rig.body(a).angular_momentum() + rig.body(b).angular_momentum();
        assert!(l.len() < 1e-8);
    }

    #[test]
    fn passive_four_bar_closes_and_keeps_its_motion() {
        let mut rig = Mechanism::default();
        let d = Vec3::X * 0.6;
        let r = (Vec3::X + Vec3::Y).normalized() * 0.4;
        let pivot = rig.insert(Rigid::fixed(Vec3::ZERO));
        let w = Vec3::Z * 0.5;
        let side = |at| {
            Rigid::block(at + r * 0.5, Vec3::new(0.4, 0.05, 0.05), 1.)
                .rotated(Vec3::Z * (PI * 0.25))
                .moving(w.cross(r) * 0.5, w)
        };
        let left = rig.insert(side(Vec3::ZERO));
        let right = rig.insert(side(d));
        let beam = rig.insert(
            Rigid::block(d * 0.5 + r, Vec3::new(0.6, 0.05, 0.05), 1.)
                .moving(w.cross(r), Vec3::ZERO),
        );
        let joints = [
            ([pivot, left], Vec3::ZERO),
            ([pivot, right], d),
            ([left, beam], r),
            ([right, beam], d + r),
        ]
        .map(|(pair, at)| rig.connect(pair, JointKind::Hinge, at, Vec3::Z, 0.));
        let energy = rig.energy();
        let mut gap: f64 = 0.;
        let mut drift: f64 = 0.;
        for _ in 0..300 {
            rig.step(1. / 60., Vec3::ZERO).unwrap();
            for id in joints {
                let s = rig.reading(id);
                gap = gap.max(s.error);
                assert_eq!(s.motor_work, 0.);
            }
            drift = drift.max((rig.energy() / energy - 1.).abs());
        }
        eprintln!(
            "four bar gap {gap:e} drift {drift:e} angle {}",
            rig.reading(joints[0]).travel
        );
        assert!(gap < 2e-4 && drift < 1e-3);
        assert!((rig.reading(joints[0]).travel - 2.5).abs() < 0.002);
    }
}
