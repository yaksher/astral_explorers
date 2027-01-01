//! Flight in a right-handed Earth inertial frame (SI units).
//! +Y goes through the launch site at t=0, +X is east there, -Z is north.
#[path = "beam.rs"]
mod beam;
pub use beam::Beam;
#[path = "jettison.rs"]
mod jettison;
pub use jettison::FairingRelease;
#[path = "recovery.rs"]
mod recovery;
pub use recovery::Parachute;
#[cfg(test)]
mod bay_shield;
#[path = "electric.rs"]
mod electric;
mod engine_control;
mod lunar_impact;
mod moon_landing;
#[cfg(test)]
mod spool_interruptions;
pub use lunar_impact::LunarApproach;
pub use moon_landing::MoonLanding;
mod part_control;
pub use part_control::PartAction;
mod separation;
pub use electric::Electricity;
#[path = "astronaut.rs"]
pub mod astronaut;
#[path = "atmosphere.rs"]
mod atmosphere;
pub use crate::airframe::{ControlSurface, FinCondition};
pub use crate::craft::routing::{PartSupply, PropellerOutput};
pub use crate::thermal::PartHeat;
use atmosphere::air_density;
pub use atmosphere::{AeroProbe, AeroSample, AerodynamicLoad, AirData, EntryHeating};
pub use rotation::GimbalReading;
#[path = "closest.rs"]
mod closest;
pub use closest::{ClosestPass, PassError};
#[path = "contact.rs"]
mod contact;
#[path = "ground_damage.rs"]
mod ground_damage;
pub use contact::{PartCrush, ShellSection};
#[path = "panel_sweep.rs"]
mod panel_sweep;
pub use panel_sweep::{HingeLimit, PanelClearance};
#[cfg(test)]
#[path = "cutoff_fixture.rs"]
mod cutoff_fixture;
#[path = "debris.rs"]
mod debris;
#[path = "feedback.rs"]
mod feedback;
#[cfg(test)]
#[path = "refresh_fixture.rs"]
mod refresh_fixture;
pub use feedback::{Cue, Event, relative_density};
#[path = "blast.rs"]
mod blast;
pub use blast::ReleaseEnergy;
#[path = "combustion.rs"]
mod combustion;
#[path = "leak.rs"]
mod leak;
#[path = "wind.rs"]
pub mod wind;
pub use debris::Debris;
#[path = "rendezvous.rs"]
mod rendezvous;
use rendezvous::TargetSlot;
pub use rendezvous::{Approach, RelativeMotion};
#[path = "ground.rs"]
mod ground;
use ground::{Ground, Sweep};
#[path = "guidance.rs"]
mod guidance;
#[path = "impulse.rs"]
mod impulse;
#[path = "intercept.rs"]
mod intercept;
#[path = "mechanism.rs"]
pub mod mechanism;
#[path = "robotics.rs"]
mod robotics;
pub use robotics::{DriveStatus, JointReading, JointTravel, MountTravel};
#[path = "road.rs"]
pub mod road;
#[path = "rover.rs"]
mod rover;
pub use intercept::EncounterStats;
#[path = "docking.rs"]
mod docking;
pub use docking::{DockState, DockTelemetry, PortAlignment};
#[path = "fleet.rs"]
mod fleet;
#[path = "fleet_snapshot.rs"]
pub(crate) mod fleet_snapshot;
#[path = "intercraft.rs"]
mod intercraft;
#[cfg(all(test, target_os = "macos"))]
use crate::thread_clock;
pub use fleet::Site;
pub use intercraft::Collision;
use intercraft::Companion;
#[cfg(test)]
#[path = "orbit_fixture.rs"]
mod orbit_fixture;
#[path = "orbital_state.rs"]
mod orbital_state;
pub use orbital_state::{LocalState, OrbitalState, PackedState};
#[path = "phase.rs"]
mod phase;
#[path = "prediction.rs"]
mod prediction;
#[path = "rcs.rs"]
mod rcs;
#[path = "rotation.rs"]
mod rotation;
#[path = "splash.rs"]
mod splash;
mod steering_limits;
pub use crate::craft::structure::{
    Actuator, AttachmentLoad, Deflection, IgnitionLimit, IgnitionLoads, Loss, PartPose, PathLink,
    Stress, WallBand, WallLoad,
};
use crate::{
    airframe::Airframe,
    craft::{
        Craft, Group, Part, Report, Slots,
        routing::{Pulse, log_mass_ratio},
        structure::{Impact, Momentum, Structure},
    },
    terrain::Terrain,
};
pub use prediction::{Apsides, Forecast, ForecastInput, Maneuver, NodeState, Patch, Sample};
use rotation::{Air, Attitude};
pub use splash::Immersion;
use std::{
    f64::consts::TAU,
    ops::{Add, Mul, Sub},
};
pub const EARTH_RADIUS: f64 = Body::Earth.radius();
pub const EARTH_G: f64 = EARTH_MU / (EARTH_RADIUS * EARTH_RADIUS);
pub const MOON_RADIUS: f64 = Body::Moon.radius();
pub const MOON_G: f64 = MOON_MU / (MOON_RADIUS * MOON_RADIUS);
pub const MOON_ORBIT: f64 = Body::Moon.orbit_radius();
pub const MOON_SOI: f64 = Body::Moon.soi();
pub const ATMOSPHERE: f64 = Body::Earth.atmosphere();
// Ignore radial speed noise on a coast grazing the atmosphere.
const RADIAL_DOT_EPS: f64 = 1e-3;
pub const TIME_WARP_RATES: [f64; 9] =
    [1., 5., 10., 50., 100., 1000., 10_000., 100_000., 1_000_000.];
pub const LAND_VERTICAL: f64 = 6.;
pub const LAND_HORIZONTAL: f64 = 4.;
pub const SAFE_G: f64 = 5.5;
pub const G0: f64 = 9.80665;
const EARTH_MU: f64 = Body::Earth.mu();
const MOON_MU: f64 = Body::Moon.mu();
const CONTROL_DT: f64 = 1. / 60.;
// Keep local control on final approach even where a summit stands
// above one or more of the radial warp and navball thresholds.
const APPROACH: f64 = 1000.;
const ORBIT_TEST_RADIUS: f64 = EARTH_RADIUS + ATMOSPHERE + 30_000.;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}
impl Add for Vec3 {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        Self {
            x: self.x + r.x,
            y: self.y + r.y,
            z: self.z + r.z,
        }
    }
}
impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        Self {
            x: self.x - r.x,
            y: self.y - r.y,
            z: self.z - r.z,
        }
    }
}
impl Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self {
            x: self.x * k,
            y: self.y * k,
            z: self.z * k,
        }
    }
}
impl Vec3 {
    pub const ZERO: Self = Self::new(0., 0., 0.);
    pub const X: Self = Self::new(1., 0., 0.);
    pub const Y: Self = Self::new(0., 1., 0.);
    pub const Z: Self = Self::new(0., 0., 1.);
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
    pub fn cross(self, b: Self) -> Self {
        Self::new(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }
    /// Rodrigues rotation about a unit axis.
    pub fn rotated(self, axis: Self, angle: f64) -> Self {
        let (s, c) = angle.sin_cos();
        self * c + axis.cross(self) * s + axis * (axis.dot(self) * (1. - c))
    }
    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn dot(self, b: Self) -> f64 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }
    pub fn normalized(self) -> Self {
        let n = self.len();
        if n > 0. { self * (1. / n) } else { Self::ZERO }
    }
    pub fn clockwise(self) -> Self {
        Self {
            x: self.y,
            y: -self.x,
            z: 0.,
        }
    }
}
#[path = "system.rs"]
mod system;
pub use system::{Body, TerrainStyle};

pub fn moon_pos(time: f64) -> Vec3 {
    Body::Moon.position(time)
}
pub fn moon_vel(time: f64) -> Vec3 {
    Body::Moon.velocity(time)
}

/// Clockwise rotation about -Z. Offsets include altitude and are
/// measured from the primary, never from the inertial world origin.
#[derive(Clone, Copy)]
pub(crate) struct SurfaceRotation(f64);

impl SurfaceRotation {
    fn velocity(self, offset: Vec3) -> Vec3 {
        offset.clockwise() * self.0
    }
    pub(crate) fn spin(self) -> Vec3 {
        Vec3::new(0., 0., -self.0)
    }
    pub(crate) fn carry(self, offset: Vec3, elapsed: f64) -> Vec3 {
        offset.rotated(Vec3::Z, -self.0 * elapsed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Status {
    Pad,
    Flying,
    Landed,
    Crashed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Fracture {
    Seam(Part),
    Detached(Part),
    Torn(Part),
}

#[path = "gear.rs"]
pub mod gear;
pub use gear::Gear;
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Stage {
    /// A deliberate pause in the original sequence still takes one press.
    had_action: bool,
    /// The following activation drops a radial group, leaving the core.
    pub radial: bool,
    /// Hardware and resources unavailable to the current engines.
    pub dry: f64,
    /// Burnable fuel plus corresponding oxidizer and active solid charges.
    pub fuel: f64,
    pub(crate) capacity: f64,
    // Physical slots in Group.instances order. Each symmetry copy has
    // its own inventory, thrust rating and potential impact damage.
    pub(crate) loads: Vec<f64>,
    pub(crate) outputs: Vec<f64>,
    pub(crate) solid_mask: Slots,
    pub(crate) reaction_mask: Slots,
    pub(crate) solid_thrust: f64,
    pub(crate) solid_vertical: f64,
    /// Installed ion motors at full command, before electrical limits.
    pub(crate) ion_thrust: f64,
    pub(crate) ion_kw: f64,
    pub(crate) cut_throttle: bool,
    /// Resultant in vehicle axes per newton of rated engine thrust.
    pub(crate) axis: Vec3,
    pub thrust: f64,
    pub isp: f64,
}
impl Stage {
    pub(crate) fn new(radial: bool, cut_throttle: bool) -> Self {
        Self {
            had_action: false,
            radial,
            cut_throttle,
            loads: Vec::new(),
            outputs: Vec::new(),
            solid_mask: Slots::new(),
            reaction_mask: Slots::new(),
            dry: 0.,
            fuel: 0.,
            capacity: 0.,
            solid_thrust: 0.,
            solid_vertical: 0.,
            ion_thrust: 0.,
            ion_kw: 0.,
            thrust: 0.,
            isp: 0.,
            axis: Vec3::ZERO,
        }
    }
    pub(crate) fn resize(&mut self, n: usize) {
        self.loads.resize(n, 0.);
        self.outputs.resize(n, 0.);
    }
    pub fn propellant_mass(&self, slot: usize) -> f64 {
        self.loads.get(slot).copied().unwrap_or_default()
    }
    /// Installed shared or reaction-only nozzle, including dry and idle
    /// motors. The renderer can retain the bell mesh between commands.
    pub fn reaction_motor(&self, slot: usize) -> bool {
        self.reaction_mask.contains(slot)
    }
    pub fn engine_output(&self, slot: usize, throttle: f64) -> f64 {
        self.outputs.get(slot).map_or(0., |force| {
            force
                * if self.solid_mask.contains(slot) {
                    1.
                } else {
                    throttle
                }
        })
    }
    pub fn fuel_fraction(&self, capacity: f64) -> f64 {
        if capacity > 0. {
            self.fuel / capacity
        } else {
            0.
        }
    }
    pub fn available_thrust(&self) -> f64 {
        if self.fuel > 0. { self.thrust } else { 0. }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct State {
    r: Vec3,
    v: Vec3,
}
impl State {
    fn eccentricity(self, mu: f64) -> Vec3 {
        self.v.cross(self.r.cross(self.v)) * (1. / mu) - self.r.normalized()
    }
    fn periapsis_above(self, mu: f64, floor: f64) -> bool {
        let h = self.r.cross(self.v);
        h.dot(h) > floor * mu * (1. + self.eccentricity(mu).len())
    }
    fn inverse_axis(self, mu: f64) -> f64 {
        2. / self.r.len() - self.v.dot(self.v) / mu
    }
}

/// Immutable-epoch universal variable Kepler propagation, including radial flight.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Coast {
    epoch: f64,
    initial: State,
    mu: f64,
}
fn stumpff(z: f64) -> (f64, f64) {
    // Direct 1 - cos(u) and 1 - sin(u)/u lose significant digits
    // near escape speed. At |z| <= 0.1 the first omitted terms are
    // bounded by 0.1^6 / 14! and 0.1^6 / 15!, respectively.
    if z.abs() <= 0.1 {
        let c = -1. / 40320. + z * (1. / 3628800. - z / 479001600.);
        let s = -1. / 362880. + z * (1. / 39916800. - z / 6227020800.);
        (
            0.5 + z * (-1. / 24. + z * (1. / 720. + z * c)),
            1. / 6. + z * (-1. / 120. + z * (1. / 5040. + z * s)),
        )
    } else if z > 0. {
        let u = z.sqrt();
        ((1. - u.cos()) / z, (1. - u.sin() / u) / z)
    } else {
        let u = (-z).sqrt();
        ((1. - u.cosh()) / z, (1. - u.sinh() / u) / z)
    }
}
impl Coast {
    fn at(self, time: f64) -> Option<State> {
        self.initial
            .propagated(self.mu, phase::Pair::sum(time, -self.epoch))
    }
}
impl State {
    fn propagated(self, mu: f64, span: phase::Pair) -> Option<State> {
        let State { r: r0, v: v0 } = self;
        let radius = r0.len();
        let root_mu = mu.sqrt();
        let mut alpha = 2. / radius - v0.dot(v0) / mu;
        let mut dt = span.0;
        if !dt.is_finite()
            || !radius.is_finite()
            || !alpha.is_finite()
            || mu <= 0.
            || !mu.is_finite()
        {
            return None;
        }
        if alpha.abs() * radius < 1e-4
            || (alpha > 0. && dt.abs() * root_mu * alpha * alpha.sqrt() > TAU * 0.5)
        {
            (alpha, dt) = self.refined_phase(mu, span)?;
        }
        if dt == 0. {
            return Some(self);
        }
        // Solve on a positive bracket. Time reversal changes the sign of
        // the initial radial velocity and the two odd Lagrange coefficients.
        let sign = dt.signum();
        let dt = dt.abs();
        let q = sign * r0.dot(v0) / root_mu;
        let target = dt * root_mu;
        let mut lo = 0.;
        let mut hi = f64::INFINITY;
        let mut x = (target / radius).min(2. / alpha.abs().sqrt());
        for _ in 0..64 {
            let z = alpha * x * x;
            let (c, s) = stumpff(z);
            let x2c = x * x * c;
            let x3s = x * x * x * s;
            let error = q * x2c + (1. - alpha * radius) * x3s + radius * x - target;
            if error.abs() <= 2e-13 * target.max(1.) || hi - lo <= 1e-13 * x.abs() {
                let f = 1. - x2c / radius;
                // Substitute the time equation to avoid subtracting two
                // nearly equal flight times on long near-parabolic arcs.
                let g = sign * (q * x2c + radius * x * (1. - z * s)) / root_mu;
                let r = r0 * f + v0 * g;
                let d = r.len();
                if d == 0. || !d.is_finite() {
                    return None;
                }
                let fd = sign * root_mu * (alpha * x3s - x) / (d * radius);
                let gd = 1. - x2c / d;
                let v = r0 * fd + v0 * gd;
                return v.len().is_finite().then_some(State { r, v });
            }
            if error > 0. || !error.is_finite() {
                hi = x
            } else {
                lo = x
            }
            let derivative = q * x * (1. - z * s) + (1. - alpha * radius) * x2c + radius;
            let next = x - error / derivative;
            x = if next > lo && next < hi && next.is_finite() {
                // On a fast escape the residual grows exponentially. Until
                // bracketed, avoid a Newton jump far into the cosh tail.
                if alpha < 0. && hi.is_infinite() {
                    next.min(2. * x)
                } else {
                    next
                }
            } else if hi.is_finite() {
                (lo + hi) * 0.5
            } else {
                x * 2.
            };
        }
        None
    }
}

#[derive(Clone, Copy, Debug)]
enum FluidForce {
    Sample,
    // Measured at the initial state, shared by all trials from that state.
    Initial(Vec3),
    // Initial and predicted drag one control tick apart.
    Linear(Vec3, Vec3),
    // Water and exposed air are held over the entire rate-limited step.
    Immersed(Vec3),
}

#[derive(Clone, Copy, Debug)]
struct Burn<'a> {
    air: Air<'a>,
    fluid: FluidForce,
    direction: Vec3,
    force: f64,
    mass: f64,
    flow: f64,
}
impl Burn<'_> {
    // Evaluating all overlapping wakes dominates a short low-speed
    // trajectory on a large hull. Keep the full initial loads for
    // torque, heat and joint stress. For translation sample one more
    // pose, at a fixed offset so every shorter trial sees the same line.
    fn prepare_drag(&mut self, body: Body, start: State, dt: f64) {
        let FluidForce::Initial(first) = self.fluid else {
            return;
        };
        if dt <= 0.
            || dt > CONTROL_DT + 1e-9
            || !self.air.can_interpolate_drag()
            || self.flow * CONTROL_DT > 0.01 * self.mass
        {
            return;
        }
        let wind = start.v - body.surface_velocity(start.r);
        let radius = start.r.len();
        if !(1.0..=80. * 80.).contains(&wind.dot(wind))
            || radius + 10. >= body.radius() + body.atmosphere()
        {
            return;
        }
        let gravity = start.r * (-body.mu() / radius.powi(3));
        let dv = (gravity + (self.direction * self.force + first) * self.mass.recip()) * CONTROL_DT;
        if dv.dot(dv) > 0.75 * 0.75 {
            return;
        }
        let predicted = State {
            r: start.r + (start.v + dv * 0.5) * CONTROL_DT,
            v: start.v + dv,
        };
        let last = self.air.force(body, predicted);
        // Reject rapid changes between samples. A wake may still pass
        // between the two endpoints.
        if (last - first).len() * CONTROL_DT <= self.mass * 0.01 {
            self.fluid = FluidForce::Linear(first, last);
        }
    }

    /// Bound every prefix of an atmospheric step, including its four
    /// Runge-Kutta stages. An endpoint check alone could miss a brief
    /// excursion through the top before the trajectory turns inward.
    fn can_exit(self, body: Body, start: State, dt: f64, radius: f64) -> bool {
        let r = start.r.len();
        let clearance = (body.radius() + body.atmosphere() - r).min(r - 0.5 * body.radius());
        let inverse_mass = (self.mass - self.flow * dt).max(1.).recip();
        let (k, offset, held) = if let FluidForce::Immersed(force) = self.fluid {
            (0., 0., force.len())
        } else {
            let (k, offset) = self.air.force_bound(body, radius);
            // Enclose both the interpolant and any direct fallback.
            let extra = match self.fluid {
                FluidForce::Linear(a, b) => a.len().max(b.len()),
                _ => 0.,
            };
            (k, offset, extra)
        };
        let applied = self.force * self.direction.len() + held;
        let speed = start.v.len();
        let mut bound = speed;
        // All four RK velocities start from v0 with a kick of at most
        // dt. While their displacements stay within clearance, gravity
        // is ≤ 4 g. The final displacement is a convex combination.
        for _ in 0..3 {
            if dt * bound >= clearance {
                return true;
            }
            let force = applied + k * (bound + offset).powi(2);
            bound = speed + dt * (4. * (body.mu() / body.radius().powi(2)) + force * inverse_mass);
        }
        dt * bound >= clearance
    }

    fn proper(self, body: Body, s: State, dt: f64) -> Vec3 {
        let drag = match self.fluid {
            FluidForce::Immersed(force) => force,
            FluidForce::Initial(force) | FluidForce::Linear(force, _) if dt == 0. => {
                #[cfg(test)]
                assert_eq!(force, self.air.force(body, s));
                force
            }
            FluidForce::Linear(a, b) => {
                let drag = a + (b - a) * (dt / CONTROL_DT).clamp(0., 1.);
                // A change of wind direction must not turn drag into thrust.
                if drag.dot(s.v - body.surface_velocity(s.r)) < 0. {
                    drag
                } else {
                    self.air.force(body, s)
                }
            }
            _ if body.atmosphere() > 0. => self.air.force(body, s),
            _ => Vec3::ZERO,
        };
        (self.direction * self.force + drag) * (1. / (self.mass - self.flow * dt).max(1.))
    }
    fn integrate(self, body: Body, start: State, dt: f64) -> State {
        start.integrate(body.mu(), dt, |s, t| self.proper(body, s, t))
    }
}

impl State {
    fn integrate(self, mu: f64, dt: f64, proper: impl Fn(State, f64) -> Vec3) -> State {
        let (r, velocity) = self.rk4(mu, dt, proper);
        State { r, v: velocity() }
    }

    // RK4's last force contributes only to velocity. A trial location
    // inside a clearance search needs the same three earlier stages
    // as the accepted path, but need not evaluate the last air load.
    fn rk4(
        self,
        mu: f64,
        dt: f64,
        proper: impl Fn(State, f64) -> Vec3,
    ) -> (Vec3, impl FnOnce() -> Vec3) {
        let start = self;
        let acceleration = move |s: State, t: f64| s.r * (-mu / s.r.len().powi(3)) + proper(s, t);
        let h = dt * 0.5;
        let a = acceleration(start, 0.);
        let b = State {
            r: start.r + start.v * h,
            v: start.v + a * h,
        };
        let ab = acceleration(b, h);
        let c = State {
            r: start.r + b.v * h,
            v: start.v + ab * h,
        };
        let ac = acceleration(c, h);
        let d = State {
            r: start.r + c.v * dt,
            v: start.v + ac * dt,
        };
        let r = start.r + (start.v + (b.v + c.v) * 2. + d.v) * (dt / 6.);
        (r, move || {
            let ad = acceleration(d, dt);
            start.v + (a + (ab + ac) * 2. + ad) * (dt / 6.)
        })
    }
}

// Actual and forecast paths share the same motion and patch transition code.
#[derive(Clone, Copy, Debug)]
struct Arc {
    body: Body,
    time: f64,
    local: State,
    coast: Option<Coast>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Boundary {
    Ground,
    Pressure,
    Radial(Shell),
}
/// Radius alone cannot locate a terrain crossing. Those queries go
/// through the simultaneous hull and terrain sweep.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shell {
    Sphere(Body),
    Air,
    WarpAltitude(f64),
}
#[derive(Debug)]
struct InvalidCoast;

// Physical inputs for one patch. Both the sphere search and the frame
// change must evaluate the same moving origin at the accepted epoch.
#[derive(Clone, Copy)]
struct Gravity<F> {
    mu: f64,
    air_radius: Option<f64>,
    edge: f64,
    sphere: fn(Body) -> f64,
    children: &'static [Body],
    satellite: F,
}

impl Body {
    fn clear_radius(self, reach: f64) -> f64 {
        self.radius() + self.atmosphere().max(self.terrain_bounds().1 + reach)
    }
    fn gravity(self) -> Gravity<impl Fn(Body, f64) -> State + Copy> {
        Gravity {
            mu: self.mu(),
            edge: self.edge_tolerance(),
            air_radius: (self.atmosphere() > 0.).then_some(self.radius() + self.atmosphere()),
            sphere: Body::soi,
            children: self.children(),
            satellite: Body::orbit,
        }
    }
}

impl Arc {
    fn new(body: Body, time: f64, pos: Vec3, vel: Vec3, coast: Option<Coast>) -> Self {
        let c = body.center(time);
        Self {
            body,
            time,
            local: State { r: pos, v: vel }.relative_to(c),
            coast,
        }
    }
    fn world(self) -> State {
        let c = self.body.center(self.time);
        self.local.translated_by(c)
    }
    fn patch_time(self, reach: impl Fn(f64, f64) -> f64) -> f64 {
        let speed = self.local.v.len();
        let mut t = if self.body.parent().is_some() {
            reach(self.body.soi() - self.local.r.len(), speed)
        } else {
            f64::INFINITY
        };
        for &child in self.body.children() {
            let gap = self.gap(Shell::Sphere(child));
            t = t.min(reach(
                gap,
                speed + child.mean_motion() * child.orbit_radius(),
            ));
        }
        t
    }
    fn gap(self, event: Shell) -> f64 {
        self.body.gravity().gap(self, event)
    }
    fn in_air(self) -> bool {
        self.body.gravity().in_air(self.local)
    }
    /// Retain the previous reference throughout the gap between switches.
    fn automatic_orbit(self, was_orbit: bool, terrain: &Terrain) -> bool {
        let (low, high) = self.body.navball_altitudes();
        let radius = self.body.radius();
        let distance = self.local.r.len();
        if was_orbit {
            distance >= radius + low
                && self.ground_bound(0.95 * APPROACH, terrain) >= 0.95 * APPROACH
        } else {
            distance > radius + high && self.ground_bound(APPROACH, terrain) > APPROACH
        }
    }
    // Accept an absolute endpoint. Reconstructing it from a duration can
    // skip a maneuver timestamp by one floating-point increment.
    fn advance_to(
        &mut self,
        target: f64,
        burn: Burn<'_>,
        step_cap: f64,
        sweep: &Sweep<'_>,
        warp_floor: Option<f64>,
    ) -> Result<Option<Boundary>, InvalidCoast> {
        self.advance_probed(target, burn, step_cap, sweep, warp_floor, &mut None)
    }

    fn advance_probed(
        &mut self,
        target: f64,
        burn: Burn<'_>,
        step_cap: f64,
        sweep: &Sweep<'_>,
        warp_floor: Option<f64>,
        endpoint: &mut Option<ground::Endpoint>,
    ) -> Result<Option<Boundary>, InvalidCoast> {
        *endpoint = None;
        let start = *self;
        let sweep = sweep.for_motion(start, burn.mass);
        let field = start.body.gravity();
        let air = field.in_air(start.local);
        let active = burn.force > 0. || air;
        let until = if active {
            target.min(start.time + step_cap)
        } else {
            target
        };
        let approach =
            warp_floor.is_some_and(|floor| floor < start.body.terrain_bounds().1 + APPROACH);
        let until = sweep.limit(start, until, !active, approach);
        let proper = |s, t| burn.proper(start.body, s, t);
        let sample = field.sampler(start, active, proper);
        let position = |time| {
            if active {
                Ok(start.local.rk4(field.mu, time - start.time, proper).0)
            } else {
                sample(time).map(|arc| arc.local.r)
            }
        };
        let (end, ground) =
            sweep.advance_path(start, sample(until)?, sample, position, endpoint)?;
        let warp_boundary = warp_floor
            .filter(|&floor| floor > start.body.atmosphere())
            .map(Shell::WarpAltitude);
        let (end, radial) = field.radial_step(start, end, sample, air, warp_boundary, |dt| {
            burn.can_exit(start.body, start.local, dt, sweep.radius)
        })?;
        // A prefix or radial crossing uses its own pose and terrain.
        if end.time != until || radial.is_some() {
            *endpoint = None;
        }
        *self = end;
        Ok(radial.map(Boundary::Radial).or(ground))
    }

    fn crossing(
        self,
        mut end: Self,
        sample: impl Fn(f64) -> Result<Self, InvalidCoast>,
        gap: impl Fn(Self) -> f64,
    ) -> Result<Self, InvalidCoast> {
        let mut lo = self.time;
        for _ in 0..36 {
            let mid = (lo + end.time) * 0.5;
            if mid == lo || mid == end.time {
                break;
            }
            let s = sample(mid)?;
            if gap(s) <= 0. {
                end = s;
            } else {
                lo = mid;
            }
        }
        Ok(end)
    }
}

impl<F: Fn(Body, f64) -> State + Copy> Gravity<F> {
    fn gap(self, arc: Arc, event: Shell) -> f64 {
        match event {
            Shell::Sphere(child) if child == arc.body => (self.sphere)(child) - arc.local.r.len(),
            Shell::Sphere(child) => {
                (arc.local.r - (self.satellite)(child, arc.time).r).len() - (self.sphere)(child)
            }
            Shell::Air => arc.local.r.len() - self.air_radius.expect("air boundary"),
            // Commit just inside the slower band so a round trip through
            // world coordinates cannot put a crossing back on the limit.
            Shell::WarpAltitude(altitude) => {
                arc.local.r.len() - arc.body.radius() - altitude + self.edge.max(1e-6)
            }
        }
    }

    // Derivative of half the squared radius, signed like the shell gap.
    // The child sphere moves in the parent frame. In the child frame an
    // outward crossing ends the patch, so the sign reverses.
    fn radial_rate(self, arc: Arc, shell: Shell) -> f64 {
        let State { r, v } = arc.local;
        match shell {
            Shell::Sphere(child) if child == arc.body => -r.dot(v),
            Shell::Sphere(child) => {
                let center = (self.satellite)(child, arc.time);
                (r - center.r).dot(v - center.v)
            }
            _ => r.dot(v),
        }
    }

    fn in_air(self, state: State) -> bool {
        let Some(top) = self.air_radius else {
            return false;
        };
        let h = state.r.len() - top;
        if h.abs() > self.edge {
            return h < 0.;
        }
        let radial = state.r.dot(state.v);
        if radial.abs() > RADIAL_DOT_EPS {
            return radial < 0.;
        }
        // At a turning point d(r·v)/dt = v² - μ/r. An apoapsis on
        // the boundary stays in air, a periapsis or circle stays out.
        state.v.dot(state.v) < (1. - 1e-12) * self.mu / top
    }

    fn sampler(
        self,
        start: Arc,
        active: bool,
        proper: impl Fn(State, f64) -> Vec3 + Copy,
    ) -> impl Fn(f64) -> Result<Arc, InvalidCoast> + Copy {
        let coast = (!active).then(|| {
            start.coast.unwrap_or(Coast {
                epoch: start.time,
                mu: self.mu,
                initial: start.local,
            })
        });
        move |time| {
            let local = match coast {
                Some(segment) => segment.at(time).ok_or(InvalidCoast)?,
                None => start.local.integrate(self.mu, time - start.time, proper),
            };
            Ok(Arc {
                time,
                local,
                coast,
                ..start
            })
        }
    }

    fn radial_step(
        self,
        start: Arc,
        mut end: Arc,
        sample: impl Fn(f64) -> Result<Arc, InvalidCoast> + Copy,
        air: bool,
        warp_boundary: Option<Shell>,
        can_exit: impl Fn(f64) -> bool,
    ) -> Result<(Arc, Option<Shell>), InvalidCoast> {
        // Every child sphere lies outside the atmosphere throughout its
        // orbit, as do the parent boundary and any requested warp floor.
        // A bounce can reverse the range rate to a distant moon. Avoid
        // bisecting that turn when no radial boundary can be reached.
        // Keep the endpoint test for the directional air-edge tolerance.
        if air && self.in_air(end.local) && !can_exit(end.time - start.time) {
            return Ok((end, None));
        }
        let mut boundary = None;
        // Narrow the interval after every crossing so the earliest event wins.
        let boundaries = self
            .children
            .iter()
            .copied()
            .map(Shell::Sphere)
            .chain(start.body.parent().map(|_| Shell::Sphere(start.body)))
            .chain(self.air_radius.map(|_| Shell::Air))
            .chain(warp_boundary);
        for kind in boundaries {
            let sign = if kind == Shell::Air && air { -1. } else { 1. };
            let gap = |arc| sign * self.gap(arc, kind);
            let rate = |arc| sign * self.radial_rate(arc, kind);
            let margin = match kind {
                Shell::Sphere(child) => {
                    32. * f64::EPSILON * child.orbit_radius().max((self.sphere)(child))
                }
                Shell::Air => self.edge,
                Shell::WarpAltitude(_) => 0.,
            };
            let same_side = match kind {
                Shell::Air => air == self.in_air(end.local),
                Shell::Sphere(_) => {
                    let distance = gap(end);
                    distance > 0. || (distance >= -margin && rate(end) >= -RADIAL_DOT_EPS)
                }
                _ => gap(end) >= 0.,
            };
            if same_side {
                // A brief visit can begin and end between samples. Bracket
                // the minimum signed gap, then search only its inbound leg.
                if rate(end) <= RADIAL_DOT_EPS || rate(start) >= -RADIAL_DOT_EPS {
                    continue;
                }
                let turn = start.crossing(end, sample, |arc| -rate(arc))?;
                if gap(turn) >= -margin {
                    continue;
                }
                end = turn;
            }
            end = start.crossing(end, sample, gap)?;
            boundary = Some(kind);
        }
        if let Some(Shell::Sphere(child)) = boundary {
            let center = (self.satellite)(child, end.time);
            if start.body == child {
                end.body = child.parent().expect("root has no outer sphere");
                end.local = end.local.translated_by(center);
            } else {
                end.body = child;
                end.local = end.local.relative_to(center);
            }
            end.coast = None;
        }
        Ok((end, boundary))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Reference {
    #[default]
    Auto,
    Orbit,
    Surface,
    Target,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Hold {
    #[default]
    Inertial,
    Stability,
    Maneuver,
    Target,
    AntiTarget,
    Prograde,
    Retrograde,
    Normal,
    AntiNormal,
    RadialOut,
    RadialIn,
    Upright,
}
/// One crew for the retained vehicle. Gameplay tuning uses seconds of
/// simulated time, including the finite impulse response on touchdown.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Crew {
    // Physical hardware ID, independent of the compact slot after a cut.
    pod: Option<usize>,
    outside: Option<astronaut::Eva>,
    // Only pilots who have taken a reading need a field notebook.
    survey: Option<Box<astronaut::FieldSurvey>>,
    // A gripped suit rides its support. A free one joins the contact group.
    #[serde(skip)]
    supported: Option<Box<Flight>>,
    strain: f64,
    blackout: bool,
}

reuse_clone!(Crew {
    pod,
    outside,
    survey,
    supported,
    strain,
    blackout
});

impl Crew {
    fn advance(&mut self, g: f64, dt: f64) {
        if let Some(eva) = &self.outside {
            // A free pilot receives the suit's loads. Only a handhold
            // transmits the capsule's acceleration to an outside pilot.
            if matches!(
                eva.motion,
                astronaut::Motion::Jetpack | astronaut::Motion::Falling
            ) {
                return;
            }
            if !eva.rides_hull() {
                self.expose(0., dt);
                return;
            }
        }
        self.expose(g, dt);
    }

    fn expose(&mut self, g: f64, dt: f64) {
        if g > SAFE_G {
            // One second at 10 g over the sustained limit fills the meter.
            self.strain = (self.strain + dt * ((g - SAFE_G) * 0.1).powi(2)).min(1.);
            self.blackout |= self.strain >= 1.;
        } else if self.strain > 0. {
            // Less relief near the limit. Hysteresis keeps control stable.
            self.strain = (self.strain - dt * 0.15 * (1. - g / SAFE_G)).max(0.);
            self.blackout &= self.strain > 0.25;
        }
    }
}

/// A collision sweep needs a single thrust interval and keeps the
/// loaded structure intact through the trial endpoint. Free advancement
/// can integrate several intervals. Coupled contact adds its own load.
enum VehicleStep<'a> {
    Free(f64),
    Sweep(&'a mut f64),
    /// A swept, isolated pair can use longer unloaded vibration steps.
    Rebound(&'a mut f64),
    Contact(f64, &'a intercraft::ContactLoad),
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Flight {
    pub time: f64,
    pub pos: Vec3,
    pub vel: Vec3,
    pub body: Body,
    pub status: Status,
    stages: Vec<Stage>,
    pub throttle: f64,
    reaction: rcs::Reaction,
    rover: [i8; 2],
    attitude: Attitude,
    airframe: Airframe,
    steering_limits: Vec<crate::airframe::SteeringLimits>,
    pub autopilot: bool,
    pub reference: Reference,
    // Keep Auto's history even while the pilot selects a manual reference.
    auto_orbit: bool,
    hold: Hold,
    maneuver_direction: Option<Vec3>,
    pub peak_g: f64,
    pub load_g: f64,
    /// Integrated inertial velocity change from the active craft's engines.
    /// Differences between samples exclude gravity, drag and separation.
    pub thrust_delta_v: Vec3,
    /// Inertial newtons from the personal jetpack through the suit's centre.
    pack_force: Vec3,
    crew: Crew,
    bus: electric::Bus,
    drives: Vec<robotics::Drive>,
    recovery: recovery::Recovery,
    fairing_release: Option<Box<FairingRelease>>,
    emitters: Vec<beam::Emitter>,
    spent_beams: Slots,
    ground: Ground,
    // Saved once for the whole fleet, alongside the flat companion list.
    #[serde(skip)]
    terrain: Terrain,
    thermal: crate::thermal::Thermal,
    structure: Structure,
    pub stress: Stress,
    pub touchdown_speed: f64,
    layout: Report,
    /// Most recent structural failure and count of whole parts lost.
    pub last_break: Option<Fracture>,
    pub parts_lost: usize,
    topology: u64,
    /// Joules dissipated at opened seams throughout the flight.
    pub cut_energy: f64,
    // During a fleet step, additional piloted hulls precede all fragments.
    #[serde(skip)]
    pub(crate) companions: Vec<Companion>,
    debris: Vec<Debris>,
    // Released bodies keep their slot through later staging and cuts.
    target: Option<TargetSlot>,
    pub(crate) tracked_ship: Option<Sample>,
    contacts: intercraft::Workspace,
    manifold: intercraft::History,
    supports: intercraft::Supports,
    compression: Option<intercraft::Compression>,
    pub last_collision: Option<Collision>,
    pub collision_count: u64,
    feedback: feedback::History,
    #[serde(skip)]
    earthworks: Vec<ground_damage::Mark>,
    pub encounters: EncounterStats,
    pad_mass: f64,
    launch_stands: crate::craft::LaunchStands,
    runway_hold: bool,
    gear: Gear,
    gear_groups: gear::GearGroups,
    coast: Option<Coast>,
    guide: guidance::Guidance,
    docking: docking::Docking,
}

// The solver snapshots the entire formation. A pilot display copies only
// its own hull and receives the shared fragments once, from the root.
macro_rules! vehicle_fields {
    ($($field:ident),+ $(,)?) => {
        reuse_clone!(Flight { $($field,)+ companions, debris });

        impl Flight {
            fn clone_vehicle(&self) -> Self {
                Self {
                    $($field: self.$field.clone(),)+
                    companions: Vec::new(),
                    debris: Vec::new(),
                }
            }

            fn copy_vehicle(&mut self, from: &Self) {
                $(self.$field.clone_from(&from.$field);)+
            }
        }
    };
}

vehicle_fields!(
    time,
    pos,
    vel,
    body,
    status,
    stages,
    throttle,
    reaction,
    rover,
    attitude,
    airframe,
    steering_limits,
    autopilot,
    reference,
    auto_orbit,
    hold,
    maneuver_direction,
    peak_g,
    load_g,
    thrust_delta_v,
    pack_force,
    crew,
    bus,
    drives,
    recovery,
    fairing_release,
    emitters,
    spent_beams,
    ground,
    terrain,
    thermal,
    structure,
    stress,
    touchdown_speed,
    layout,
    last_break,
    parts_lost,
    topology,
    cut_energy,
    target,
    tracked_ship,
    contacts,
    manifold,
    supports,
    compression,
    last_collision,
    collision_count,
    feedback,
    earthworks,
    encounters,
    pad_mass,
    launch_stands,
    runway_hold,
    gear,
    gear_groups,
    coast,
    docking,
    guide,
);
impl Flight {
    pub fn try_new(craft: &Craft) -> Result<Self, &'static str> {
        let report = craft.check();
        let stages = report.stages()?;
        let airframe = Airframe::new(&report);
        let has_gear = report.instances().iter().any(|p| p.part.deployable_gear());
        let structure = Structure::new(craft, &report);
        let pod = report
            .instances()
            .iter()
            .position(|v| v.part.crewed_command());
        let mut flight = Self {
            ground: Ground::new(&report, &structure),
            terrain: Terrain::default(),
            time: 0.,
            pos: Vec3::Y * EARTH_RADIUS,
            vel: Body::Earth.surface_velocity(Vec3::Y * EARTH_RADIUS),
            body: Body::Earth,
            status: Status::Pad,
            pad_mass: report.mass,
            launch_stands: craft.stands().clone(),
            runway_hold: false,
            gear_groups: Default::default(),
            gear: if has_gear {
                Gear::Stowed
            } else {
                Gear::Missing
            },
            stages,
            throttle: 0.,
            reaction: rcs::Reaction::default(),
            rover: [0; 2],
            attitude: Attitude::new(craft.count()),
            thermal: crate::thermal::Thermal::new(&report, &structure),
            structure,
            bus: electric::Bus::new(&report),
            drives: robotics::Drive::install(&report),
            recovery: recovery::Recovery::new(report.instances()),
            fairing_release: None,
            emitters: Vec::new(),
            spent_beams: Slots::new(),
            layout: report,
            last_break: None,
            parts_lost: 0,
            topology: 0,
            cut_energy: 0.,
            companions: Vec::new(),
            debris: Vec::new(),
            target: None,
            tracked_ship: None,
            contacts: intercraft::Workspace::default(),
            manifold: intercraft::History::default(),
            supports: Default::default(),
            compression: None,
            last_collision: None,
            collision_count: 0,
            feedback: Default::default(),
            earthworks: Vec::new(),
            encounters: EncounterStats::default(),
            airframe,
            steering_limits: Vec::new(),
            autopilot: false,
            reference: Reference::Auto,
            auto_orbit: false,
            hold: Hold::Inertial,
            maneuver_direction: None,
            peak_g: 0.,
            load_g: 0.,
            thrust_delta_v: Vec3::ZERO,
            pack_force: Vec3::ZERO,
            crew: Crew {
                pod,
                ..Default::default()
            },
            stress: Stress::default(),
            touchdown_speed: 0.,
            coast: None,
            guide: guidance::Guidance::default(),
            docking: Default::default(),
        };
        for row in 0..flight.stages.len() - 1 {
            flight.stages[row].had_action = flight.has_stage_action(row);
        }
        flight.initial_pad()?;
        flight.refresh_pressure();
        Ok(flight)
    }
    pub fn group(&self, row: usize) -> &Group {
        &self.layout.groups[row]
    }

    /// Geometry of this vehicle, including a distinct pad assembly
    /// before its first staging action.
    pub fn display_group(&self) -> &Group {
        if self.status == Status::Pad
            && let Some(group) = &self.layout.pad
        {
            return group;
        }
        self.group(self.stages.len() - 1)
    }

    /// The original pad ordinal survives staging and breaks. Symmetric
    /// copies have different ordinals even when their editor index matches.
    pub fn part_id(&self, slot: usize) -> Option<usize> {
        self.display_group().instances.get(slot)?;
        Some(self.hardware_id(slot))
    }

    pub fn nozzle(&self, slot: usize) -> crate::craft::Nozzle {
        self.layout.routing.nozzle(self.hardware_id(slot))
    }

    /// Full healthy rating at the current pressure, in display slot order.
    pub fn engine_rating(&self, slot: usize) -> crate::craft::Rating {
        self.layout.routing.rating(self.hardware_id(slot))
    }

    /// Normalized spool or combustor state, including unpowered decay.
    /// A closed valve or missing supply can yield zero delivered thrust
    /// even while this is positive.
    pub fn engine_response(&self, slot: usize) -> Option<f64> {
        self.layout.routing.response(self.part_id(slot)?, self.time)
    }

    /// Propeller azimuth in radians, including the unpowered coast.
    pub fn propeller_angle(&self, slot: usize) -> Option<f64> {
        self.layout
            .routing
            .rotor_angle(self.part_id(slot)?, self.time)
    }

    /// Shaft revolutions per second at the same instant as propeller_angle.
    pub fn propeller_hz(&self, slot: usize) -> Option<f64> {
        self.layout.routing.rotor_hz(self.part_id(slot)?, self.time)
    }

    /// Live installed propeller output in display slot order.
    pub fn propeller_output(&self, slot: usize) -> Option<PropellerOutput> {
        let id = self.part_id(slot)?;
        self.layout
            .routing
            .propeller_output(
                id,
                slot,
                self.physical_row(),
                self.valves(),
                Some(self.time),
            )
            .map(|out| {
                if self.status == Status::Pad {
                    PropellerOutput::default()
                } else {
                    out
                }
            })
    }

    /// Display slots can include hardware discarded by the first staging
    /// event. Look up the original inventory even before that event.
    pub fn part_supply(&self, slot: usize) -> Option<PartSupply> {
        let id = self.part_id(slot)?;
        let live = (self.status != Status::Pad).then(|| (self.valves(), self.time));
        Some(
            self.layout
                .routing
                .supply_reading(id, self.physical_row(), live),
        )
    }

    fn physical_row(&self) -> usize {
        if self.status == Status::Pad && self.layout.pad.is_some() {
            self.stages.len()
        } else {
            self.stages.len() - 1
        }
    }

    /// Small motion relative to the rigid vehicle pose, by physical slot.
    pub fn deflection(&self, slot: usize) -> Option<Deflection> {
        self.structure.deflection(self.physical_row(), slot)
    }

    pub fn attachment_loads(&self) -> impl ExactSizeIterator<Item = AttachmentLoad> + '_ {
        self.structure.reactions(self.physical_row())
    }

    /// Intact struts in the current layout, with their undeformed anchor points.
    pub fn struts(&self) -> impl Iterator<Item = ([usize; 2], [Vec3; 2])> + Clone + '_ {
        self.structure.struts(self.physical_row())
    }

    /// Other links in a loop through the selected attachment, if any.
    /// Indices apply only to the current attachment_loads snapshot.
    pub fn alternate_path(&self, index: usize) -> Option<impl Iterator<Item = PathLink> + '_> {
        self.structure.alternate_path(self.physical_row(), index)
    }

    /// Potential bearing surfaces within the retained craft, including
    /// pairs still separated. Does not rebuild any geometry.
    pub fn wall_loads(&self) -> impl ExactSizeIterator<Item = WallLoad> + '_ {
        self.structure.wall_loads(self.physical_row())
    }

    pub fn stages(&self) -> &[Stage] {
        &self.stages
    }

    fn has_stage_action(&self, row: usize) -> bool {
        self.group(row + 1).count > 0
            || self.layout.routing.can_ignite(row)
            || self.arms_chutes(row)
            || self.stages_fairing(row)
            || self.fires_beam(row)
            || self.stages_charge(row)
    }

    /// Each row describes the vehicle *after* that activation. When the
    /// activation becomes inert, keep the preceding vehicle and its live
    /// contact, heat and flex state. Only its next cut changes.
    fn prune_stages(&mut self) {
        for row in (0..self.stages.len() - 1).rev() {
            if !self.stages[row].had_action || self.has_stage_action(row) {
                continue;
            }
            let groups = std::sync::Arc::make_mut(&mut self.layout.groups);
            let removed = groups.remove(row);
            let retained = &mut groups[row];
            retained.count = removed.count;
            retained.parts = removed.parts;
            self.stages.remove(row);
            for stage in [&mut retained.stage, &mut self.stages[row]] {
                stage.radial = removed.stage.radial;
                stage.cut_throttle = removed.stage.cut_throttle;
            }
            self.layout.routing.remove_stage(row);
            self.structure.remove_stage(row);
            self.ground.hulls.remove(row);
            self.airframe.remove_stage(row);
            self.thermal.remove_stage(row);
        }
    }

    pub fn crew_strain(&self) -> f64 {
        self.crew.strain
    }
    pub fn blacked_out(&self) -> bool {
        self.crew.blackout
    }
    pub fn gear(&self) -> Gear {
        self.gear
    }
    fn apply_failures(&mut self, burned: &Slots) {
        if !burned.is_empty() {
            self.layout.routing.isolate(burned);
            self.check_control();
        }
        if self.stress.seized != 0 || !burned.is_empty() {
            self.layout
                .routing
                .seize(&std::mem::take(&mut self.stress.seized));
            for (i, stage) in self.stages.iter_mut().enumerate() {
                self.layout.routing.update(i, stage);
                self.airframe.set_outputs(i, &stage.outputs);
                if !burned.is_empty() {
                    self.airframe.lock_fins(i, |slot| {
                        self.thermal.part(Some(i), slot).unwrap().damage == 1.
                    });
                }
            }
            self.prune_stages();
            self.refresh_valves();
        }
    }

    pub fn overheated(&self, slot: usize) -> bool {
        !self.thermal.failed().is_empty()
            && self.part_heat(slot).is_some_and(|cell| cell.damage == 1.)
    }

    pub fn jammed(&self, slot: usize) -> bool {
        self.structure.jammed(self.stages.len() - 1, slot)
            && !self.stages.last().unwrap().solid_mask.contains(slot)
    }

    pub fn gear_jammed(&self) -> bool {
        self.gear.jammed()
            || self.gear != Gear::Missing
                && self
                    .group(self.stages.len() - 1)
                    .instances
                    .iter()
                    .enumerate()
                    .any(|(i, v)| {
                        v.part.deployable_gear() && (self.jammed(i) || self.overheated(i))
                    })
    }

    pub fn toggle_gear(&mut self) {
        self.command_gear(None);
    }

    fn wake_gear(&mut self) {
        self.wake();
        self.ground.hulls[self.stages.len() - 1].invalidate_contact();
        self.recheck_supports();
    }

    // Called after ignition, separation and changes of contact shape.
    // The retained component is always a flight row, even on the deck.
    fn refit_gear(&mut self) {
        if self.airframe.has_gear(&self.stages) {
            let row = self.stages.len() - 1;
            self.gear_groups = self
                .gear_groups
                .retained(self.gear, &self.group(row).instances);
            self.gear_groups
                .fit(&mut self.gear, &self.ground.hulls[row], &self.structure.rig);
        } else {
            self.gear = Gear::Missing;
            self.gear_groups = Default::default();
        }
    }

    pub fn mass(&self) -> f64 {
        if self.status == Status::Pad {
            return self.pad_mass;
        }
        let stage = self.stages.last().unwrap();
        stage.dry + stage.fuel
    }
    /// Remaining ideal burns, in the same order as the VAB rows.
    pub fn stage_delta_v(&self) -> Vec<f64> {
        self.layout
            .routing
            .forecast(self.stages.len(), self.pressure_atm())
    }
    pub fn delta_v(&self) -> f64 {
        self.stage_delta_v().iter().sum()
    }
    /// Ideal full-power time to deliver an impulse without staging. Includes
    /// individual motor cutoffs and changes of feed. Returns None if short.
    pub fn burn_time(&self, dv: f64) -> Option<f64> {
        self.layout
            .routing
            .burn_time(self.stages.len() - 1, dv, self.pressure_atm())
    }

    /// Kilograms of liquid fuel, oxidizer and local charge (solid or xenon) in the
    /// active group's physical slot. A cut never moves fuel between tanks.
    pub fn propellants(&self, slot: usize) -> Option<[f64; 3]> {
        self.layout.routing.amounts(self.stages.len() - 1, slot)
    }
    /// Return the propellant mass used over the accepted interval.
    fn consume(&mut self, burn: &Pulse, elapsed: f64) -> f64 {
        if burn.flow <= 0. {
            return 0.;
        }
        // An absolute cutoff epoch may round down, especially after a long
        // coast. Debit the exact final interval once we reach that epoch.
        let dt = if self.time + elapsed >= self.time + burn.duration {
            burn.duration
        } else {
            elapsed
        };
        self.layout.routing.rotate(burn, self.time, dt);
        self.layout.routing.consume(burn, dt);
        for (row, stage) in self.stages.iter_mut().enumerate() {
            self.layout.routing.update(row, stage);
        }
        if dt == burn.duration {
            self.prune_stages();
            self.refresh_valves();
        }
        dt * burn.flow
    }
    pub fn fuel_fraction(&self) -> f64 {
        let stage = self.stages.last().unwrap();
        stage.fuel_fraction(stage.capacity)
    }
    fn arc(&self) -> Arc {
        Arc::new(self.body, self.time, self.pos, self.vel, self.coast)
    }
    pub fn speed(&self) -> f64 {
        self.arc().local.v.len()
    }
    pub fn up(&self) -> Vec3 {
        self.arc().local.r.normalized()
    }
    pub fn east(&self) -> Vec3 {
        let e = self.up().clockwise();
        if e.dot(e) < 1e-22 {
            Vec3::X
        } else {
            e.normalized()
        }
    }
    pub fn direction(&self) -> Vec3 {
        self.attitude.basis.nose
    }
    pub fn right(&self) -> Vec3 {
        self.attitude.basis.right
    }
    pub fn tilt(&self) -> f64 {
        self.attitude
            .basis
            .nose
            .dot(self.up())
            .clamp(-1., 1.)
            .acos()
            .to_degrees()
    }
    pub fn surface_velocity(&self) -> Vec3 {
        let s = self.arc().local;
        s.v - self.body.surface_velocity(s.r)
    }
    pub fn orbital_reference(&self) -> bool {
        match self.reference {
            Reference::Target if self.target_sample().is_some() => false,
            Reference::Auto | Reference::Target => {
                self.arc().automatic_orbit(self.auto_orbit, &self.terrain)
            }
            Reference::Orbit => true,
            Reference::Surface => false,
        }
    }
    pub fn reference_velocity(&self) -> Vec3 {
        if self.reference == Reference::Target
            && let Some(target) = self.target_sample()
        {
            return self.vel - target.vel;
        }
        if self.orbital_reference() {
            self.arc().local.v
        } else {
            self.surface_velocity()
        }
    }
    pub fn hold(&self) -> Hold {
        self.hold
    }
    /// The planner supplies an inertial burn vector. A disappearing cue
    /// should leave the vehicle steady without steering toward a stale node.
    pub fn set_maneuver_target(&mut self, delta_v: Option<Vec3>) {
        self.maneuver_direction = delta_v.and_then(|v| {
            let speed = v.len();
            (speed.is_finite() && speed > 1e-6).then(|| v * (1. / speed))
        });
        if self.hold == Hold::Maneuver && self.maneuver_direction.is_none() {
            self.set_hold(Hold::Stability);
        }
    }
    pub fn set_hold(&mut self, hold: Hold) {
        if !self.has_control()
            || matches!(hold, Hold::Target | Hold::AntiTarget) && self.target_sample().is_none()
            || hold == Hold::Maneuver && self.maneuver_direction.is_none()
        {
            return;
        }
        if self.hold != hold {
            self.wake();
        }
        self.autopilot = false;
        self.hold = hold;
        self.attitude.stability = (hold == Hold::Stability).then_some(self.attitude.basis);
    }
    /// Unit pointing target for both the navball and the attitude servo.
    /// Without a reliable direction, SAS damps spin until the axis returns.
    pub fn hold_direction(&self, hold: Hold) -> Option<Vec3> {
        let vector = match hold {
            Hold::Inertial => return None,
            Hold::Maneuver => return self.maneuver_direction,
            Hold::Target | Hold::AntiTarget => self.target_sample()?.pos - self.pos,
            Hold::Stability => return self.attitude.stability.map(|target| target.nose),
            Hold::Upright => return Some(self.up()),
            Hold::Prograde | Hold::Retrograde => self.reference_velocity(),
            Hold::Normal | Hold::AntiNormal => self.up().cross(self.reference_velocity()),
            Hold::RadialOut | Hold::RadialIn => {
                // Match the maneuver basis. Radial out lies in the orbital
                // plane perpendicular to prograde, even during a climb.
                let v = self.reference_velocity();
                v.normalized().cross(self.up().cross(v))
            }
        };
        // Normal and radial magnitudes are the transverse speed in m/s.
        let speed = vector.len();
        if speed <= 0.1 {
            return None;
        }
        let reverse = matches!(
            hold,
            Hold::Retrograde | Hold::AntiNormal | Hold::RadialIn | Hold::AntiTarget
        );
        Some(vector * if reverse { -1. / speed } else { 1. / speed })
    }
    pub fn vertical_speed(&self) -> f64 {
        self.arc().local.v.dot(self.up())
    }
    pub fn horizontal_speed(&self) -> f64 {
        self.up().cross(self.surface_velocity()).len()
    }
    /// Set a pointing demand. The actual rotation always goes through torque.
    fn point_to(&mut self, dir: Vec3) {
        if dir.len() > 1e-10 {
            self.attitude.aim = Some(dir.normalized());
        }
    }
    pub fn angular_velocity(&self) -> Vec3 {
        self.center_and_spin().1
    }
    /// Center in the local assembly frame and body rates in rad/s.
    /// Share the mass and inertia pass when a controller needs both.
    pub fn center_and_spin(&self) -> (Vec3, Vec3) {
        let props = self.airframe.properties(&self.stages);
        (self.geometry(props).1, self.attitude.omega(props.inertia))
    }
    pub fn angular_momentum(&self) -> Vec3 {
        self.attitude.momentum
    }
    /// Physical slots and movable nozzle directions in craft axes. A fixed
    /// centre chamber retains its mount direction when the outer ring turns.
    pub fn gimbal_axes(&self) -> &[(usize, Vec3)] {
        &self.attitude.gimbals
    }
    /// Physical slots and live hinge angles of the attached control panels.
    pub fn control_surfaces(&self) -> impl Iterator<Item = ControlSurface> + '_ {
        let row = self.stages.len() - 1;
        // A first-activation cut can change every physical slot. On the
        // pad those parts are still present with the controls at rest.
        let pad = self
            .layout
            .pad
            .as_ref()
            .filter(|_| self.status == Status::Pad);
        self.airframe
            .control_surfaces(row, Vec3::ZERO, Default::default())
            .take_while(move |_| pad.is_none())
            .chain(pad.into_iter().flat_map(|g| {
                g.instances
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.movable_panel())
                    .map(|(slot, p)| ControlSurface::on_pad(slot, p))
            }))
    }
    /// Signed hinge demand in radians on the last accepted steering step.
    pub fn panel_target(&self, slot: usize) -> Option<f64> {
        if self.status == Status::Pad {
            return None;
        }
        self.airframe.panel_target(self.stages.len() - 1, slot)
    }
    /// Largest remaining angle in radians among the working engine fins.
    pub fn fin_travel(&self) -> Option<f64> {
        if self.status == Status::Pad {
            return None;
        }
        self.airframe.fin_travel(self.stages.len() - 1)
    }
    /// The active thrust frame only.
    pub fn fin_condition(&self) -> Option<FinCondition> {
        self.airframe.fin_condition(self.stages.len() - 1)
    }
    pub fn fin_angles(&self) -> [f32; 4] {
        self.airframe
            .fin_angles(self.stages.len() - 1, Default::default())
    }
    /// One bit per fin in fin_angles order. At least one spanwise
    /// station exceeded its pressure peak during the last active tick.
    pub fn stalled_fins(&self) -> u8 {
        if self.has_fins()
            && !self.grounded()
            && self.body.atmosphere() > 0.
            && self.center_altitude() < self.body.atmosphere()
        {
            self.attitude.stalled & 0x0f
        } else {
            0
        }
    }
    /// The wing model reports one stall flag across fixed and movable panels.
    pub fn panels_stalled(&self) -> bool {
        self.airframe
            .panels_stalled(self.stages.len() - 1, self.attitude.stalled)
            && !self.grounded()
            && self.in_atmosphere()
    }
    pub fn has_fins(&self) -> bool {
        self.fin_condition().is_some_and(FinCondition::can_steer)
    }
    /// Live stores use the same slots as impact damage and rendering.
    pub fn part_heat(&self, slot: usize) -> Option<PartHeat> {
        let row = (self.status != Status::Pad).then_some(self.stages.len() - 1);
        self.thermal.part(row, slot)
    }
    pub fn hottest_kelvin(&self) -> f64 {
        self.thermal.hottest(&self.stages)
    }
    pub fn heat_damage(&self) -> f64 {
        self.thermal.damage(&self.stages)
    }
    pub fn drag(&self) -> f64 {
        self.attitude.drag
    }
    pub fn sas(&self) -> bool {
        self.attitude.sas || self.autopilot || self.hold != Hold::Inertial
    }
    pub fn set_sas(&mut self, on: bool) {
        self.set_hold(Hold::Inertial);
        let enabled = on && self.has_control();
        if enabled != self.attitude.sas {
            self.wake();
        }
        self.attitude.sas = enabled;
    }
    pub fn launch(&mut self) {
        if self.status != Status::Pad || !self.has_control() {
            return;
        }
        if self.throttle == 0. || self.autopilot {
            self.throttle = 1.;
        }
        self.ignite();
    }

    /// Drop the stock liquid stack onto its side from 1 mm above the deck.
    pub fn broadside_test(&mut self) {
        self.drop_test(TAU * 0.25, 16.);
    }

    /// A harder broadside strike through the tank section.
    pub fn tear_test(&mut self) {
        self.drop_test(TAU * 0.25, 25.);
    }

    /// Turn the stack nose down with the cap just clear of the deck.
    /// Use the same control and contact path as a live flight.
    pub fn nose_test(&mut self) {
        self.drop_test(TAU * 0.5, 32.);
    }

    fn drop_test(&mut self, angle: f64, speed: f64) {
        if self.status != Status::Pad || !self.has_control() {
            return;
        }
        self.set_autopilot(false);
        self.launch();
        self.set_throttle(0.);
        self.set_sas(false);
        self.attitude.basis = self.attitude.basis.turn(Vec3::Z * angle);
        self.attitude.momentum = Vec3::ZERO;
        let props = self.airframe.properties(&self.stages);
        let gap = self.sweep(props, Some(Vec3::ZERO)).gap(self.arc(), 0.);
        self.pos = self.pos + Vec3::Y * (0.001 - gap);
        self.vel = self.body.surface_velocity(self.pos) - Vec3::Y * speed;
    }

    /// Start the assembled vehicle prograde in a 180 km circular test
    /// orbit. The normal first row fires, including cuts and solid charges.
    /// No subsequent position, attitude or orbital corrections are imposed.
    pub fn orbit_test(&mut self) {
        self.orbit_test_at(Body::Earth);
    }

    pub fn orbit_test_at(&mut self, body: Body) {
        if self.status != Status::Pad {
            return;
        }
        self.body = body;
        // Point the entry view toward the illuminated hemisphere.
        let sun = Body::Sun.relative_position(body, self.time);
        let angle = if body == Body::Earth {
            0.
        } else {
            sun.x.atan2(sun.y)
        };
        self.orbit_at(angle);
    }

    fn orbit_at(&mut self, angle: f64) {
        self.set_sas(true);
        self.set_autopilot(false);
        self.set_throttle(0.);
        let radius = self.body.radius() + self.body.test_altitude();
        let (s, c) = angle.sin_cos();
        let radial = Vec3::new(s, c, 0.);
        let tangent = Vec3::new(c, -s, 0.);
        let center = self.body.center(self.time);
        self.pos = center.r + radial * radius;
        self.vel = center.v + tangent * (self.body.mu() / radius).sqrt();
        self.auto_orbit = self.arc().automatic_orbit(self.auto_orbit, &self.terrain);
        self.attitude.basis.nose = tangent;
        self.attitude.basis.right = radial * -1.;
        self.attitude.momentum = Vec3::ZERO;
        self.ground.release();
        self.ignite();
        self.set_rcs(self.has_rcs());
    }

    /// Session-local assembly revision. A failed redundant seam still
    /// changes load paths and can sever feeds without releasing a body.
    pub fn topology_revision(&self) -> u64 {
        self.topology
    }

    fn ignite(&mut self) {
        self.refresh_pressure();
        self.topology += 1;
        // Raised stands let go at ignition. Do not reseat the engine
        // bells or tyres on the deck when releasing a supported vehicle.
        if self.launch_stands.enabled() {
            self.ground.release();
            self.launch_stands = Default::default();
            self.runway_hold = false;
        } else if self.ground.on_pad() && !self.terrain.has_launch_deck() {
            self.ground.release();
        }
        self.activate_fairing(self.stages.len() - 1);
        self.arm_chutes(self.stages.len() - 1);
        self.arm_charges(self.stages.len() - 1);
        // The first row can release hardware on ignition.
        let mut origin = None;
        if self.layout.pad.is_some() {
            let center = self.geometry(self.airframe.properties(&self.stages)).1;
            let cuts = self.structure.stage_release(self.stages.len());
            self.release_debris(&cuts, self.airframe.properties(&self.stages));
            origin = Some((self.pos - self.attitude.basis.world(center), cuts));
        }
        self.refit_gear();
        self.status = Status::Flying;
        if let Some((origin, cuts)) = origin {
            let after = self.airframe.properties(&self.stages);
            let start = self.pos;
            self.pos = origin + self.attitude.basis.world(after.center);
            if self.ground.on_pad() {
                self.retain_support(after);
            } else {
                // Sea and orbit tests start free. Preserve the velocity
                // field as the retained center shifts on first ignition.
                let spin = self
                    .attitude
                    .basis
                    .world(self.attitude.omega(after.inertia));
                self.vel = self.vel + spin.cross(self.pos - start);
            }
            self.eject(&cuts);
        } else if self.ground.on_pad() {
            self.seat_on_pad();
        }
        self.arm_beams();
        self.refresh_pressure();
    }
    pub fn set_autopilot(&mut self, on: bool) {
        self.hold = Hold::Inertial;
        self.autopilot = on && matches!(self.body, Body::Earth | Body::Moon) && self.has_control();
        if self.autopilot {
            self.wake();
        }
    }
    pub fn set_throttle(&mut self, t: f64) {
        if !t.is_finite() || !self.has_control() {
            return;
        }
        if t > 0. && self.stages.last().unwrap().available_thrust() > 0. {
            self.wake();
        }
        self.autopilot = false;
        self.throttle = t.clamp(0., 1.);
    }
    /// Signed pitch, yaw, and roll control inputs. Zero releases the controls.
    /// With SAS disengaged, releasing a key does not remove angular momentum.
    pub fn steer(&mut self, pitch: f64, yaw: f64, roll: f64) {
        if !self.has_control() || ![pitch, yaw, roll].into_iter().all(f64::is_finite) {
            return;
        }
        let axes = Vec3::new(
            pitch.clamp(-1., 1.),
            roll.clamp(-1., 1.),
            -yaw.clamp(-1., 1.),
        );
        if axes != Vec3::ZERO {
            self.wake();
        }
        if self.hold == Hold::Stability {
            // While steering, suspend the lock. Releasing the last key
            // captures a new inertial attitude, including the pilot's roll.
            if axes != Vec3::ZERO {
                self.attitude.stability = None;
            } else if self.attitude.axes != Vec3::ZERO {
                self.attitude.stability = Some(self.attitude.basis);
            }
        } else if axes != Vec3::ZERO {
            self.set_hold(Hold::Inertial);
        }
        self.attitude.axes = axes;
    }
    fn steering_before_cut(&self) -> crate::scratch::Scratch<crate::airframe::Steering> {
        let row = self.stages.len() - 1;
        let hull = &self.ground.hulls[row];
        self.airframe.steering(
            row,
            |slot| hull.id(slot),
            self.ground.loss.len(),
            self.attitude
                .gimbals
                .iter()
                .map(|&(slot, axis)| (slot, hull.pose(slot).inverse_direction(axis))),
        )
    }
    fn separate(&mut self) -> bool {
        if self.status != Status::Flying || self.stages.len() < 2 {
            return false;
        }
        if self.blocks_payload_cut(self.stages.len() - 2) {
            return false;
        }
        let seated = self.grounded();
        let before = self.airframe.properties(&self.stages);
        self.activate_fairing(self.stages.len() - 2);
        self.arm_chutes(self.stages.len() - 2);
        self.arm_charges(self.stages.len() - 2);
        let cuts = self.structure.stage_release(self.stages.len() - 1);
        let retained = self.release_debris(&cuts, before);
        let steering = self.steering_before_cut();
        let released = self.stages.pop().unwrap();
        self.topology += 1;
        self.ground.cut(&self.structure, self.stages.len());
        self.after_cut(before, seated, retained, &steering);
        self.eject(&cuts);
        self.arm_beams();
        self.check_control();
        if released.cut_throttle {
            self.throttle = 0.;
        }
        true
    }
    fn after_cut(
        &mut self,
        before: crate::airframe::Properties,
        seated: bool,
        carry: Momentum,
        steering: &[crate::airframe::Steering],
    ) {
        self.attitude.water = None;
        self.attitude.forget_targets();
        let row = self.stages.len() - 1;
        self.refresh_steering_limits();
        self.airframe.restore_steering(
            row,
            |slot| self.ground.hulls[row].id(slot),
            steering,
            &mut self.attitude.gimbals,
        );
        for (slot, axis) in &mut self.attitude.gimbals {
            *axis = self.ground.hulls[row].pose(*slot).direction(*axis);
        }
        self.reaction.release();
        self.rover = [0; 2];
        if !self.has_rcs() {
            self.set_rcs(false);
        }
        // Recover the pre-cut mass distribution of the retained members
        // before their internal elastic strain unloads.
        self.update_geometry();
        self.refit_gear();
        if self.crew.outside.is_none()
            && self.crew.strain > 0.
            && !self
                .group(self.stages.len() - 1)
                .instances
                .iter()
                .any(|p| p.part.spec().crew > 0)
        {
            self.crew = Crew::default();
        }
        let after = self.airframe.properties(&self.stages);
        // A retained point on a rotating stack has the same position and
        // velocity on both sides of a cut. Its new mass center does not.
        let shift = after.center - before.center;
        if seated {
            self.pos = self.pos + self.attitude.basis.world(shift);
            self.retain_support(after);
        } else if shift != Vec3::ZERO {
            self.pos = self.pos + self.attitude.basis.world(shift);
            self.vel = self.vel
                + self
                    .attitude
                    .basis
                    .world(self.attitude.omega(before.inertia).cross(shift));
            self.coast = None;
        }
        if !seated {
            self.attitude.retain_rate(before.inertia, after.inertia);
            self.vel = self.vel + self.attitude.basis.world(carry.linear) * after.mass.recip();
            self.attitude.momentum = self.attitude.momentum
                + self
                    .attitude
                    .basis
                    .world(carry.angular - shift.cross(carry.linear));
            if carry.linear != Vec3::ZERO {
                self.coast = None;
            }
        }
        self.stress = self.structure.retained(&self.stages);
        self.refresh_pressure();
    }

    pub fn stage(&mut self) -> bool {
        if self.docked() || !self.has_control() {
            return false;
        }
        if self.status == Status::Landed && self.stages.len() > 1 {
            self.wake();
        }
        let dropped = self.separate();
        if dropped {
            self.autopilot = false;
        }
        dropped
    }
    pub fn in_atmosphere(&self) -> bool {
        self.arc().in_air()
    }

    pub(crate) fn atmosphere_limits_warp(&self) -> bool {
        self.status != Status::Pad && self.ground.stationary().is_none() && self.in_atmosphere()
    }

    pub fn under_thrust(&self) -> bool {
        matches!(self.status, Status::Flying | Status::Crashed) && self.thrust() > 0.
    }

    pub fn physics_warp_limit(&self) -> (f64, &'static str) {
        self.physics_limit(false)
    }

    pub(crate) fn physics_limit(&self, formation: bool) -> (f64, &'static str) {
        if !self.emitters.is_empty() {
            return (1., "Heat beam");
        }
        if let Some(reason) = self.release_reason() {
            return (1., reason);
        }
        if self.driving() {
            return (1., "Robotics");
        }
        if self.gear.moving() || (self.gear.stalled() && !self.grounded()) {
            return (1., "Landing gear");
        }
        // A solo launch clock waits for ignition. Moving wrecks and
        // debris still use the ordinary ground and vehicle contact solver.
        if self.waiting_on_pad() && !formation {
            return (1., "Vehicle inactive");
        }
        (16., "")
    }

    // Terrain can rock two wrecks back into one another long after the first
    // hit. Their support solve needs substeps even on a distant pilot's coast.
    // Inspect only the most recent pair, without scanning a debris field.
    fn settling_fragments(&self) -> bool {
        let Some(hit) = self.last_collision else {
            return false;
        };
        let first = self.companions.len() + 1;
        let [Some(a), Some(b)] = hit
            .bodies
            .map(|id| id.checked_sub(first).and_then(|i| self.debris.get(i)))
        else {
            return false;
        };
        if a.body != b.body
            || a.parked() && b.parked()
            || (a.pos - b.pos).len() > a.radius() + b.radius()
        {
            return false;
        }
        [a, b].iter().any(|d| {
            let arc = Arc::new(d.body, d.time, d.pos, d.vel, None);
            arc.contact_patch(d.radius(), self.terrain.for_contact(d.high_energy(arc)))
                .is_some()
        })
    }

    pub fn time_warp_limit(&self) -> (f64, &'static str) {
        let limit = self.vehicle_warp_limit();
        if limit.0 > 10. && self.settling_fragments() {
            (10., "Debris contact")
        } else {
            limit
        }
    }

    // Never skip a contact. Once the pilot has seen the first strike,
    // subsequent small knocks of that same distant pair can leave the
    // selected rate armed for the following tick.
    pub(crate) fn remote_settling(&self, previous: Option<[usize; 2]>) -> bool {
        let hits = self.collision_starts();
        !hits.is_empty()
            && hits.iter().all(|hit| {
                Some(hit.bodies) == previous
                    && hit.closing_speed < 1.
                    && self.ships().all(|s| (s.pos - hit.position).len() > 10_000.)
            })
            && self.settling_fragments()
    }

    fn vehicle_warp_limit(&self) -> (f64, &'static str) {
        if self.docking.armed || self.docked() && self.angular_velocity().len() > 0.01 {
            return (1., "Docking");
        }
        if !self.emitters.is_empty() {
            return (1., "Heat beam");
        }
        if let Some(reason) = self.release_reason() {
            return (1., reason);
        }
        if self.compression.is_some() {
            return (1., "Vehicle contact");
        }
        if self.driving() {
            return (1., "Robotics");
        }
        if self.gear.moving() || (self.gear.stalled() && !self.grounded()) {
            return (1., "Landing gear");
        }
        if self.rover != [0; 2] {
            return (1., "Rover drive");
        }
        if self.reaction.busy() {
            return (1., "Reaction controls");
        }
        if self.atmosphere_limits_warp() {
            return (1., "Inside atmosphere");
        }
        if self.under_thrust() {
            return (1., "Under thrust");
        }
        if self.status == Status::Pad || self.ground.stationary().is_some() {
            return (TIME_WARP_RATES[TIME_WARP_RATES.len() - 1], "");
        }
        if self.status != Status::Flying {
            return (1., "Vehicle inactive");
        }
        if self.attitude.axes != Vec3::ZERO {
            return (1., "Manual steering");
        }
        if self.autopilot && self.near_burn() {
            return (1., "Piloting near a burn");
        }
        // At the air edge the directional test above already decided
        // whether the lower band applies. Avoid changing rate on ulps
        // of radial noise in a circular vacuum orbit.
        let altitude = self.center_altitude().max(self.body.atmosphere());
        let bands = self.body.time_warp_altitudes();
        if altitude >= bands[1] && self.arc().ground_bound(APPROACH, &self.terrain) < APPROACH {
            return (1., "Terrain proximity");
        }
        let index = bands[1..].partition_point(|&floor| altitude >= floor);
        let rate = TIME_WARP_RATES[index];
        if self.docked() && rate > 100. {
            return (100., "Docked flight");
        }
        // Active pointing can require an attitude solve on each control tick.
        if rate > 1000.
            && (self.hold != Hold::Inertial || self.sas() && self.attitude.momentum != Vec3::ZERO)
        {
            return (1000., "Active flight control");
        }
        let reason = if index + 1 < TIME_WARP_RATES.len() {
            "Altitude limit"
        } else {
            ""
        };
        (rate, reason)
    }
    pub fn guidance(&self) -> &'static str {
        match self.status {
            Status::Pad => "On the pad",
            Status::Landed if self.attitude.buoyant_rest(self.mass()) => "Afloat",
            Status::Landed if self.immersion().is_some() => "Aground",
            Status::Landed => "Touchdown",
            Status::Crashed => "Vehicle lost",
            Status::Flying if self.immersion().is_some() && !self.autopilot => {
                if self.surface_velocity().len() < 0.1 {
                    "Afloat"
                } else {
                    "Water contact"
                }
            }
            Status::Flying if !self.autopilot => "Manual flight",
            Status::Flying if self.stages.last().unwrap().fuel <= 0. => "Fuel exhausted",
            _ => self.guided_label(),
        }
    }
    fn delivered_thrust(&self, requested: f64) -> f64 {
        let ion = self.stages.last().unwrap().ion_thrust * self.throttle;
        if ion > 0. {
            (requested - ion * (1. - self.electricity().ion_scale())).max(0.)
        } else {
            requested
        }
    }
    fn main_thrust(&self) -> f64 {
        if self.layout.routing.turbines && self.throttle > 0. {
            // A disk's force and a shared inlet's delivered flow can both
            // be nonlinear in throttle, even at fixed airspeed.
            return self.delivered_thrust(
                self.layout
                    .routing
                    .live(
                        self.stages.len() - 1,
                        crate::craft::routing::Valves::direct(self.throttle),
                        1.,
                        self.time,
                        0.,
                    )
                    .thrust,
            );
        }
        let s = self.stages.last().unwrap();
        self.delivered_thrust(s.solid_thrust + (s.thrust - s.solid_thrust) * self.throttle)
    }
    // At ignition the instantaneous thrust can still be exactly zero.
    // Keep the solver awake until it has a chance to integrate the drive.
    fn air_starting(&self) -> bool {
        self.layout.routing.turbines
            && self.throttle > 0.
            && self.stages.last().unwrap().available_thrust() > 0.
    }
    fn thrust(&self) -> f64 {
        if self.pack_force != Vec3::ZERO {
            return self.pack_force.len();
        }
        if self.layout.routing.turbines
            && (self.reaction.delivered().is_some() || self.metered_shared_air())
        {
            return self.delivered_thrust(
                self.layout
                    .routing
                    .live(self.stages.len() - 1, self.valves(), 1., self.time, 0.)
                    .thrust,
            );
        }
        self.reaction
            .delivered()
            .map_or_else(|| self.main_thrust(), |f| self.delivered_thrust(f))
    }
    /// The pad can support an ignited vehicle until the engines lift its
    /// weight. An inert stack stays fixed in the rotating surface frame.
    pub fn grounded(&self) -> bool {
        match self.status {
            Status::Pad => self.ground.on_pad(),
            Status::Landed => true,
            Status::Flying => {
                self.ground.on_pad()
                    && self.body == Body::Earth
                    && self.vel == Body::Earth.surface_velocity(self.pos)
            }
            Status::Crashed => self.ground.stationary().is_some(),
        }
    }
    fn rest_on_pad(
        &mut self,
        target: f64,
        pulse: &Pulse,
        command: Vec3,
        resample: bool,
    ) -> Result<bool, f64> {
        let until = if pulse.flow > 0. {
            target.min(self.time + CONTROL_DT.min(pulse.duration))
        } else {
            target
        };
        let e = self.circuit(Some(&pulse.outputs));
        let until = until.min(self.time + e.limit(until - self.time));
        // A lit engine can hold a rocket against the stand. Resolve
        // a heat limit against the same fuel and power as the motor.
        // Commit the old row before depletion can prune it, then
        // isolate failed parts only after debiting the accepted burn.
        let (until, burned) = if self.thermal.active() {
            let row = self.stages.len() - 1;
            let trial = self.thermal.predict(
                row,
                self.stages[row].loads.iter().copied(),
                crate::thermal::Exposure::Uniform {
                    density: air_density(self.body, self.center_altitude()),
                    watts: &[],
                },
                self.time..until,
            );
            if resample && self.time < trial.end && trial.end < until {
                return Err(trial.end);
            }
            (trial.end, self.thermal.commit(trial))
        } else {
            (until, Slots::new())
        };
        let props = self.airframe.properties(&self.stages);
        self.attitude
            .commit_steering(&mut self.airframe, props, command, until - self.time);
        self.spend(e, 0., until - self.time);
        self.crew.advance(EARTH_G / G0, until - self.time);
        let air_cutoff = !pulse.drives.is_empty() && until >= self.time + pulse.duration;
        self.consume(pulse, until - self.time);
        self.time = until;
        self.seat_on_pad();
        if !burned.is_empty() {
            self.apply_failures(&burned);
            self.record_failures(&burned);
        }
        Ok(air_cutoff || !burned.is_empty())
    }
    /// One entry for each body pair that began an impact in the latest
    /// advance. Read this on the simulation writer before the next step.
    /// A finite-duration contact starts with zero impulse and loss.
    /// Subsequent compression updates last_collision without a new start.
    /// Cloning a flight retains the cursor, never an undelivered batch.
    pub fn collision_starts(&self) -> &[Collision] {
        &self.contacts.starts
    }

    /// Whether a coupled vehicle contact is still accumulating impulse.
    pub fn compression_active(&self) -> bool {
        self.compression.is_some()
    }

    /// Retained debris can still be falling after its parent is removed.
    pub(crate) fn waiting_on_pad(&self) -> bool {
        self.status == Status::Pad && self.companions.is_empty() && self.debris.is_empty()
    }

    /// Follow the same rotating clamp as an idle member of a larger fleet.
    pub(crate) fn advance_clamped(&mut self, dt: f64) {
        debug_assert!(self.waiting_on_pad());
        self.advance_vehicle(self.time + dt, None);
    }

    /// Until ignition the stack is restrained to the launch deck. Gear
    /// can move the supports without advancing the mission clock.
    pub fn step(&mut self, dt: f64) {
        if !self.waiting_on_pad() {
            self.step_to(self.time + dt);
        } else if self.gear.moving() && dt.is_finite() && dt > 0. {
            self.gear_groups.advance(&mut self.gear, dt);
            self.seat_on_pad();
        }
    }
    /// Stop at an exact absolute mission time, including fractional maneuver
    /// epochs. Touchdown or loss of the vehicle can stop the step early.
    pub fn step_to(&mut self, target: f64) {
        self.advance_to(target, None);
    }
    /// Advance a slice only while its time-warp rate is permitted.
    pub fn time_warp_to(&mut self, target: f64, rate: f64) {
        if let Some(band) = TIME_WARP_RATES.iter().position(|&entry| entry == rate)
            && !self.below_warp_band(band)
        {
            self.advance_to(target, Some(band));
        } else {
            self.contacts.starts.clear();
        }
    }
    fn advance_to(&mut self, target: f64, warp_band: Option<usize>) {
        if let Some(pool) = debris::workers(&self.debris) {
            pool.install(|| self.advance_interval(target, warp_band));
        } else {
            self.advance_interval(target, warp_band);
        }
    }
    fn advance_interval(&mut self, target: f64, warp_band: Option<usize>) {
        self.encounters = EncounterStats::default();
        self.contacts.starts.clear();
        if !target.is_finite() || target <= self.time || self.waiting_on_pad() {
            return;
        }
        self.sync_docks();
        // Resolve a new rupture where it happened, before the pieces
        // move apart. Only an already burning store accrues elapsed time.
        while self.time < target {
            let start = self.time;
            let (active, deadline) = self.release_window();
            if deadline <= start {
                self.combust(0.);
                continue;
            }
            let impacts = self.collision_count;
            let status = self.status;
            let end = if active > 0 && target - start > CONTROL_DT + 1e-9 {
                start + CONTROL_DT
            } else {
                target
            };
            let end = end.min(deadline);
            let firing = self.ships().any(|s| !s.emitters.is_empty());
            let end = if firing { self.begin_light(end) } else { end };
            let long = warp_band.is_some() || end - start > CONTROL_DT + 1e-9;
            let pieces = self.debris.len();
            let alone = pieces == 0 && self.companions.is_empty();
            let leaking = self.begin_leaks();
            if alone {
                self.advance_vehicle(end, warp_band);
            }
            if self.time < end
                && (!alone
                    || self.earthworks.is_empty()
                        && !firing
                        && !self.debris.is_empty()
                        && self.rupture_count() == active)
            {
                let mut work = std::mem::take(&mut self.contacts);
                work.advance(self, end, warp_band, active, firing);
                self.contacts = work;
            }
            let elapsed = self.time - start;
            // A cut can expose a new target or divide a lit member.
            // End this dose at the cut and cast again on the new hulls.
            let recast = firing && pieces != self.debris.len();
            if firing {
                self.end_light();
            }
            let rock_event = self.resolve_rock_events();
            let excavated = self.resolve_earthworks();
            let current = self.rupture_count();
            let opened = current > active;
            if leaking {
                self.leak(elapsed);
            }
            if current > 0 || self.time >= deadline {
                self.combust(if active > 0 { elapsed } else { 0. });
            }
            let impact = rock_event || self.collision_count != impacts;
            let resolved = excavated || rock_event || opened || recast || long && impact;
            // A tank can burst at the very start of a tick, before
            // any clock advances. The burst has consumed its source
            // and the loss is final. Let the wreck spend that tick.
            // Warp and longer requests still stop at the exact hit.
            let lost_at_start = !long && elapsed == 0. && opened && self.status == Status::Crashed;
            if self.encounters.limited
                || (status != self.status && !lost_at_start)
                || warp_band.is_some_and(|band| impact || opened || self.below_warp_band(band))
                || (self.time < end && !resolved)
                || (elapsed == 0. && !opened && !recast)
            {
                break;
            }
        }
        self.collect_feedback();
        self.retire_destroyed();
    }

    /// Reference motion without contacts between vehicles.
    #[cfg(test)]
    fn unopposed(&mut self, target: f64, warp_band: Option<usize>) -> Option<f64> {
        self.advance_vehicle(target, warp_band);
        self.advance_pieces(warp_band)
    }
    // Losing the pilot disables new commands. The same physical graph
    // keeps moving, burning and breaking, even with no other craft nearby.
    fn lose_control(&mut self) {
        self.set_rcs(false);
        self.status = Status::Crashed;
        self.autopilot = false;
        self.hold = Hold::Inertial;
        self.attitude.axes = Vec3::ZERO;
        self.attitude.aim = None;
        self.attitude.sas = false;
    }

    fn advance_vehicle(&mut self, target: f64, warp_band: Option<usize>) {
        self.advance_loaded(VehicleStep::Free(target), warp_band);
    }

    fn advance_loaded(&mut self, step: VehicleStep<'_>, warp_band: Option<usize>) {
        self.advance_forces(step, warp_band, false);
    }

    // An already parked body and an inert stack handed to the deck
    // partway through a step must advance the same remaining interval.
    fn advance_parked(&mut self, target: f64) -> bool {
        if self.ground.stationary().is_some() {
            while self.time < target {
                let e = self.electricity();
                let dt = e.limit(target - self.time);
                let end = target.min(
                    self.time
                        + if self.driving() {
                            dt.min(CONTROL_DT)
                        } else {
                            dt
                        },
                );
                let props = self.airframe.properties(&self.stages);
                self.attitude
                    .park_steering(&mut self.airframe, props, end - self.time);
                self.spend(e, 0., end - self.time);
                self.advance_drives(end - self.time);
                self.crew.advance(self.load_g, end - self.time);
                self.follow_support(end);
                // The ram needs the anchor while it lifts its load. Once
                // a foot is free, leave the parked path so that the next
                // interval can resolve the stroke and its contact loads.
                if self.gear.moving() {
                    self.wake_gear();
                    break;
                }
            }
            if self.time >= target || self.ground.stationary().is_some() {
                return true;
            }
        }
        false
    }

    fn advance_forces(&mut self, step: VehicleStep<'_>, warp_band: Option<usize>, paired: bool) {
        let rebound = matches!(step, VehicleStep::Rebound(_));
        let (mut target, contact, mut sweep_end) = match step {
            VehicleStep::Free(t) => (t, None, None),
            VehicleStep::Sweep(end) | VehicleStep::Rebound(end) => (*end, None, Some(end)),
            VehicleStep::Contact(t, load) => (t, Some(load), None),
        };
        let long = target - self.time > CONTROL_DT + 1e-9;
        // A restrained stack can wait on the rotating apron while another
        // pilot flies. The solo pad clock is still parked in Flight::step.
        if self.status == Status::Pad {
            self.gear_groups.advance(&mut self.gear, target - self.time);
            self.time = target;
            self.seat_on_pad();
            return;
        }
        self.ground.hulls[self.stages.len() - 1].begin_motion();
        let bodies = self.debris.len();
        let burning = self.open_releases();
        if self.ground.on_pad() && contact.is_none() {
            self.try_park_on_deck();
        }
        if self.advance_parked(target) {
            return;
        }
        self.refresh_pressure();
        // Reuse the chosen valves and guidance when a limit is known
        // before propagation. At most one shorter load sample per step.
        let mut resample = None;
        while self.time < target && matches!(self.status, Status::Flying | Status::Crashed) {
            let lost = self.status == Status::Crashed;
            let retry: Option<(f64, Vec3)> = resample.take();
            if retry.is_none() {
                let initial = self.electricity();
                if !initial.control && !lost {
                    self.neutralize();
                }
                self.attitude.wheel_limit = initial.wheels * initial.wheel_scale();
                self.attitude.aim = None;
                if self.hold != Hold::Stability || self.attitude.axes != Vec3::ZERO {
                    self.attitude.stability = None;
                }
                if lost {
                    self.attitude.axes = Vec3::ZERO;
                } else if self.autopilot {
                    self.guide();
                    if bodies != self.debris.len() {
                        break;
                    }
                } else if self.hold == Hold::Stability {
                    self.attitude.hold_attitude();
                } else {
                    self.attitude.aim = self.hold_direction(self.hold);
                }
            }
            let row = self.stages.len() - 1;
            let assisted = !lost && self.sas();
            let span = retry.map_or(target, |(end, _)| end);
            let motor_dt = (span - self.time).min(CONTROL_DT);
            let (mut pulse, jet_braking) = if let Some((_, braking)) = retry {
                (
                    self.layout
                        .routing
                        .live(row, self.valves(), 1., self.time, motor_dt),
                    braking,
                )
            } else {
                self.motor_pulse(row, assisted, motor_dt)
            };
            let e = self.circuit(Some(&pulse.outputs));
            // The power cap changes both acceleration and the xenon
            // exhaustion instant. Keep the same reaction jet allocation.
            if e.ion_scale() < 1. {
                pulse = self.layout.routing.live(
                    row,
                    self.valves(),
                    e.ion_scale(),
                    self.time,
                    motor_dt,
                );
            }
            if retry.is_some() {
                self.resample_reaction(row, &pulse);
            }
            let resample_allowed = retry.is_none() && pulse.ramping;
            // The mixed pulse includes the actual jet demands. Clip
            // both clocks here, without running the mixer twice. A
            // sub-ULP remainder is debited by consume at this epoch.
            if let Some(end) = &mut sweep_end {
                let change = self.time + pulse.duration;
                if change > self.time && change < target {
                    target = change;
                    **end = change;
                }
            }
            self.attitude.wheel_limit = e.wheels * e.wheel_scale();
            let force = pulse.thrust;
            if warp_band.is_some() && force > 0. {
                break;
            }
            let mass = self.mass();
            self.airframe
                .set_mixed_outputs(row, &pulse.outputs, self.reaction.mask());
            let props = self.airframe.properties(&self.stages);
            if self.ground.on_pad() && self.grounded() {
                self.attitude.match_surface_spin(self.body, props.inertia);
            }
            let gimbals = self.airframe.gimbals(props, |i| {
                if self.reaction.mask().contains(i) {
                    0.
                } else {
                    pulse.outputs[i]
                }
            });
            let mut control = self.attitude.controls(
                props.inertia,
                gimbals,
                jet_braking,
                assisted,
                (target.min(span) - self.time)
                    .min(pulse.duration)
                    .min(e.limit(CONTROL_DT)),
            );
            self.recovery
                .sync(&self.ground.hulls[row], &mut self.airframe, row);
            let mut arc = self.arc();
            if arc.in_air() {
                // A changing motor already retries at the cast limit. Sample
                // the same hinge travel at steady drive and after cutoff.
                // The limit checks for torque, not its magnitude.
                if !pulse.ramping
                    && retry.is_none()
                    && self.layout.routing.turbines
                    && self.airframe.has_panels(row)
                    && (!pulse.drives.is_empty()
                        || self.layout.groups[row]
                            .instances
                            .iter()
                            .any(|p| p.part.spec().airbreathing))
                {
                    let end = self.time + control.hinge_interval;
                    let until = self
                        .sweep(props, Some(Vec3::ZERO))
                        .for_motion(arc, mass)
                        .limit(arc, end, false, false);
                    if until < end {
                        control.hinge_interval = until - self.time;
                    }
                }
                self.airframe.prepare_wakes(row, || {
                    self.attitude
                        .basis
                        .local(arc.local.v - arc.body.surface_velocity(arc.local.r))
                });
            }
            let mut air =
                self.attitude
                    .air(&self.airframe, props, self.gear_groups.view(self.gear));
            let old = arc;
            let high_energy = old.high_energy(mass, &self.attitude, props.inertia);
            let rim = if old.body == Body::Moon && high_energy {
                self.ground.hulls[row].rim_start(
                    &old,
                    props,
                    self.attitude.basis,
                    self.gear,
                    self.terrain.for_contact(true),
                )
            } else {
                None
            };
            control.sweep_nozzles =
                paired && sweep_end.is_some() && gimbals.capacity != Vec3::ZERO && !old.in_air();
            let (mut torque, max_force_step, axis) = self.attitude.torque(
                &mut air,
                (
                    &old,
                    &self.ground.hulls[row],
                    self.terrain.for_contact(high_energy),
                ),
                &self.thermal,
                control,
                force,
            );
            // A sweep fits a single smooth force interval. Publish the
            // nozzle boundary to the common trial clock before it casts.
            if control.sweep_nozzles
                && let Some(end) = &mut sweep_end
            {
                target = target.min(self.time + max_force_step);
                **end = target;
            }
            // A firing engine may burn down to liftoff mass on the stand.
            // Unbalanced stacks release into the moving contact solver.
            if self.grounded()
                && !self.gear.moving()
                && force > 0.
                && force * axis.y
                    <= mass * (EARTH_G - Body::Earth.angular_speed().powi(2) * EARTH_RADIUS)
            {
                match self.rest_on_pad(target.min(span), &pulse, air.fins.command, resample_allowed)
                {
                    Err(end) => resample = Some((end, jet_braking)),
                    Ok(true)
                        if (!lost && self.status == Status::Crashed)
                            || self.open_releases() > burning =>
                    {
                        break;
                    }
                    Ok(true)
                        if !pulse.drives.is_empty()
                            && self.time < target
                            && contact.is_none()
                            && self.open_releases() == 0 =>
                    {
                        // Loss of fuel or a heat failure can leave an
                        // inert hull. Apply the same eligibility checks as
                        // a fresh step at this epoch, before any free fall.
                        if self.ground.on_pad() {
                            self.try_park_on_deck();
                            if self.advance_parked(target) {
                                return;
                            }
                        }
                    }
                    Ok(_) => {}
                }
                continue;
            }
            // A shorter sample can change the lift-off decision. Keep
            // the support intact until the trial duration is known.
            if self.ground.on_pad() && !resample_allowed {
                self.ground.release();
            }
            self.attitude
                .apply_wheels(&e, &self.ground.hulls[row], self.thermal.failed());
            // Contact loads may modify the integrator's combined force.
            let direction = self.attitude.basis.world(axis);
            let mut burn = Burn {
                direction,
                force,
                mass,
                flow: pulse.flow,
                air,
                fluid: self.attitude.fluid_force(),
            };
            if self.pack_force != Vec3::ZERO && !lost {
                burn.force = self.pack_force.len();
                burn.direction = self.pack_force * burn.force.recip();
                self.attitude.parts[0].force =
                    self.attitude.parts[0].force + self.attitude.basis.local(self.pack_force);
            }
            if let Some(load) = contact {
                torque = torque + load.apply(&mut self.attitude, &mut burn);
            }
            let until_empty = pulse.duration;
            let transient =
                contact.is_some() || self.ground.transmitting || self.structure.vibrating();
            let sweep = self.sweep(props, Some(torque));
            let warp_floor = warp_band
                .map(|index| old.body.time_warp_altitudes()[index])
                .filter(|&altitude| altitude > 0.);
            let cap = if transient
                || self.driving()
                || self.rover != [0; 2]
                || self.ground.crush.forming()
                || self.gear.requested()
                || torque != Vec3::ZERO
                || force > 0.
                || old.in_air()
                || self.autopilot && self.near_burn()
            {
                CONTROL_DT
            } else if target - self.time > 2.
                && !self.autopilot
                && !assisted
                && !self.thermal.active()
                && self.stress.utilization < 1.
                && !self.reaction.busy()
            {
                sweep.coast_step(old, warp_floor)
            } else {
                2.
            };
            let until = target.min(span).min(
                self.time
                    + self
                        .attitude
                        .limit_water(until_empty.min(e.limit(cap)))
                        .min(max_force_step),
            );
            // Powered motion has no warped coast. The cast's existing
            // near-ground bound depends only on the initial pose, speed,
            // gear and the presence of torque. A shorter sample can
            // tighten other limits but cannot extend this deadline.
            let until = if resample_allowed {
                sweep.for_motion(old, mass).limit(old, until, false, false)
            } else {
                until
            };
            let exposure =
                crate::thermal::Exposure::air(self.attitude.density, &self.attitude.incident);
            let predict = |end| {
                self.thermal.predict(
                    row,
                    self.stages[row].loads.iter().copied(),
                    exposure,
                    old.time..end,
                )
            };
            let trial = predict(until);
            if resample_allowed
                && trial.end > self.time
                && trial.end < self.time + motor_dt.min(until_empty)
            {
                resample = Some((trial.end, jet_braking));
                continue;
            }
            // Keep one force curve for the original trial, any boundary
            // probes and a retry at the accepted structural interval.
            burn.prepare_drag(old.body, old.local, trial.end - old.time);
            let mut boundary = arc
                .advance_to(trial.end, burn, CONTROL_DT, &sweep, warp_floor)
                .expect("valid live flight trajectory");
            if resample_allowed && self.ground.on_pad() {
                self.ground.release();
            }
            let mut elapsed = arc.time - self.time;
            let dynamic = transient && elapsed > 0.;
            if dynamic {
                let mut interval = self.ground.hulls[row].response_interval(
                    elapsed,
                    contact.map(|load| &load.factor),
                    || sweep_end.is_some() && force == 0. && !old.in_air(),
                );
                interval.rebound = rebound;
                let (response, accepted) = self.structure.respond(
                    &self.stages,
                    self.attitude.omega(props.inertia),
                    &self.attitude.parts,
                    &mut self.ground.pending,
                    interval,
                    |g, h| self.crew.advance(g, h),
                );
                self.stress = response;
                if accepted < elapsed {
                    // No propellant, heat, bulk impulse or elapsed time has
                    // committed yet. Advance the original arc only to the
                    // accepted fracture or jam, then requery the remainder.
                    arc = old;
                    boundary = arc
                        .advance_to(
                            self.time + accepted,
                            burn,
                            CONTROL_DT,
                            &self.sweep(props, Some(torque)),
                            warp_floor,
                        )
                        .expect("valid shortened structural interval");
                    elapsed = arc.time - self.time;
                }
            }
            // Shorter contact, boundary or frame events supersede the
            // speculative heat interval. Nothing is charged twice.
            let trial = if trial.end == arc.time {
                trial
            } else {
                predict(arc.time)
            };
            let burned = self.thermal.commit(trial);
            let reaction = self.ground.transmit(&mut self.attitude.parts, elapsed);
            if !dynamic {
                if reaction != Vec3::ZERO
                    || force != 0.
                    || old.in_air()
                    || torque != Vec3::ZERO
                    || self.attitude.momentum != Vec3::ZERO
                {
                    self.stress = self.structure.update(
                        &self.stages,
                        self.attitude.omega(props.inertia),
                        &mut self.attitude.parts,
                        elapsed,
                    );
                } else if self.stress.elastic_energy > 0.
                    || self.stress.cabin_g > 0.
                    || (self.stress.flex > 0. && self.stress.permanent == 0.)
                {
                    self.stress = self.structure.unloaded(&self.stages);
                }
                self.crew.advance(self.stress.cabin_g, elapsed);
            }
            let (applied, flow) = (burn.direction * burn.force, burn.flow);
            let command = air.fins.command;
            self.attitude
                .commit_steering(&mut self.airframe, props, command, elapsed);
            self.recovery.advance(
                &self.ground.hulls[row],
                self.thermal.failed(),
                old,
                &self.terrain,
                elapsed,
            );
            self.spend(e, self.attitude.wheel_fraction, elapsed);
            let had_fuel = self.stages[row].fuel > 0.;
            let used = self.consume(&pulse, elapsed);
            if used > 0. {
                // Integrate F / m(t) over this constant-flow engine pulse.
                let dv = force / pulse.flow * log_mass_ratio(mass, used);
                self.thrust_delta_v = self.thrust_delta_v + direction * dv;
            }
            self.apply_failures(&burned);
            if self.gear.requested() && self.gear_jammed() {
                self.jam_gear();
            }
            // Cut the throttle on actual exhaustion. A pilot may have
            // closed every valve or set the last engine's limit to zero
            // before this interval without changing the throttle demand.
            let stage = self.stages.last().unwrap();
            if had_fuel && stage.fuel <= 0. && (self.stages.len() == 1 || stage.cut_throttle) {
                self.throttle = 0.;
            }
            if elapsed == 0. && boundary.is_none() {
                if flow > 0. {
                    continue;
                }
                return;
            }
            self.load_g =
                (applied + self.attitude.aero_force + self.attitude.basis.world(reaction)).len()
                    / (mass * G0);
            self.attitude.integrate(torque, props.inertia, elapsed);
            if force > 0. {
                let after = self.airframe.properties(&self.stages);
                let shift = self.attitude.recenter(&mut arc.local, props, after);
                // A cutoff can prune an ignition row during consume().
                let hull = &mut self.ground.hulls[self.stages.len() - 1];
                hull.fuel_shift = hull.fuel_shift + shift;
            }
            // A material displacement about the center of mass changes
            // inertia, never the translational state or angular momentum.
            self.update_geometry();
            if self.blacked_out() {
                self.attitude.axes = Vec3::ZERO;
                self.reaction.release();
                self.rover = [0; 2];
            }
            self.peak_g = self.peak_g.max(self.load_g);
            let world = arc.world();
            self.time = arc.time;
            self.pos = world.r;
            self.vel = world.v;
            self.body = arc.body;
            self.coast = arc.coast;
            self.auto_orbit = arc.automatic_orbit(self.auto_orbit, &self.terrain);
            if !burned.is_empty() {
                self.record_failures(&burned);
            }
            // Solve simultaneous arrivals against the intact shape,
            // then release the failed load path without firing a stage.
            if boundary == Some(Boundary::Ground) {
                self.ground.hulls[self.stages.len() - 1].probed(old.time, self.time);
            }
            if boundary == Some(Boundary::Pressure) {
                self.destroy_at_pressure();
                if let Some(end) = sweep_end {
                    *end = self.time;
                }
                return;
            }
            if self.driving() && self.stress.damage < 1. {
                self.advance_drives(elapsed);
            }
            self.contact_step(elapsed, applied, high_energy, rim.as_ref());
            self.refresh_pressure();
            if self.stress.damage >= 1. {
                if let Some(end) = sweep_end {
                    // Preserve the slots and mass centre for a simultaneous
                    // contact. Only the accepted trial may release the parts.
                    *end = self.time;
                    return;
                }
                self.break_attachments();
            }
            if self.status == Status::Landed {
                self.recovery.collapse();
            }
            // A ground impulse ends this approach. Do not integrate the
            // rebound or slide just to discard it in the common sweep.
            // Fuel exhaustion above can remove the previous ignition row.
            if let Some(end) = &mut sweep_end
                && self.ground.hulls[self.stages.len() - 1].onset() == self.time
            {
                **end = self.time;
                break;
            }
            // Preserve the exact first loss epoch for UI, replay and warp.
            // Later ticks continue until the wreck comes to rest.
            if (!lost && self.status == Status::Crashed) || self.ground.stationary().is_some() {
                break;
            }
            if ground_damage::interrupts(&self.earthworks, long)
                || bodies != self.debris.len()
                || (self.time < target
                    && (!burned.is_empty() || self.ground.transmitting)
                    && self.open_releases() > burning)
                || matches!(boundary, Some(Boundary::Radial(Shell::WarpAltitude(_))))
                || warp_band.is_some_and(|band| TIME_WARP_RATES[band] > self.time_warp_limit().0)
            {
                break;
            }
        }
    }
    /// Osculating elements about the current primary. Inclination is measured
    /// from the prograde equator, so a due-east launch has zero inclination.
    pub fn orbit(&self) -> Elements {
        Elements::from_local(self.body, self.orbit_epoch())
    }
    fn orbit_epoch(&self) -> State {
        self.coast
            .map_or_else(|| self.arc().local, |coast| coast.initial)
    }
    /// Center (relative to the primary) and bounding radius of a vacuum
    /// ellipse. The chart checks for SOI truncation separately.
    pub fn orbit_bounds(&self) -> Option<(Vec3, f64)> {
        let state = self.orbit_epoch();
        let mu = self.body.mu();
        let inverse_a = state.inverse_axis(mu);
        if inverse_a <= 0. {
            return None;
        }
        let a = inverse_a.recip();
        let e = state.eccentricity(mu);
        let reach = self
            .sweep(self.airframe.properties(&self.stages), None)
            .radius;
        let floor = self.body.clear_radius(reach);
        (a * (1. - e.len()) > floor).then_some((e * -a, a))
    }
    pub fn coast_epoch(&self) -> Option<f64> {
        self.coast.map(|c| c.epoch)
    }
    pub fn sample(&self) -> Sample {
        Sample {
            pos: self.pos,
            vel: self.vel,
            time: self.time,
            body: self.body,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Elements {
    pub periapsis: f64,
    pub apoapsis: Option<f64>,
    pub inclination: f64,
    pub period: Option<f64>,
}

impl Elements {
    fn from_local(body: Body, state: State) -> Self {
        let mu = body.mu();
        let h = state.r.cross(state.v);
        let e = state.eccentricity(mu).len();
        let inverse_a = state.inverse_axis(mu);
        let peri = h.dot(h) / (mu * (1. + e));
        let bound = inverse_a > 0.;
        Elements {
            periapsis: peri - body.radius(),
            apoapsis: bound.then(|| 2. / inverse_a - peri - body.radius()),
            period: bound.then(|| TAU / (mu * inverse_a.powi(3)).sqrt()),
            inclination: h.x.hypot(h.y).atan2(-h.z).to_degrees(),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn reference() -> Flight {
        Flight::try_new(&Craft::default()).unwrap()
    }
    #[test]
    fn crew_tolerates_a_jolt_but_needs_relief_after_sustained_load() {
        let mut crew = Crew::default();
        crew.advance(40., 0.025);
        assert!(!crew.blackout && (0.29..0.30).contains(&crew.strain));
        crew.advance(1., 3.);
        assert_eq!(crew.strain, 0.);
        for _ in 0..300 {
            crew.advance(10., 1. / 60.);
        }
        assert!(crew.blackout);
        crew.advance(0., 4.);
        assert!(crew.blackout);
        crew.advance(0., 1.);
        assert!(!crew.blackout);
    }

    fn throttleable() -> Flight {
        let mut c = Craft::default();
        c.set_config(9, crate::craft::Config::default()).unwrap();
        Flight::try_new(&c).unwrap()
    }
    #[test]
    fn engine_delta_v_excludes_coasting_gravity_and_stage_separation() {
        let mut f = throttleable();
        f.orbit_test();
        f.set_autopilot(false);
        f.set_throttle(0.);
        f.step(3.);
        assert_eq!(f.thrust_delta_v, Vec3::ZERO);
        let mass = f.mass();
        let nose = f.direction();
        f.set_throttle(0.5);
        f.step(0.5);
        let delivered = f.thrust_delta_v;
        // Combine thrust and mass flow across the three firing engines.
        let exhaust = 1_250_000. * G0 / (650_000. / 320. + 600_000. / 210.);
        let expected = exhaust * (mass / f.mass()).ln();
        assert!(expected > 1.);
        assert!(
            (delivered - nose * expected).len() < 0.01,
            "{delivered:?} vs {expected}"
        );
        f.set_throttle(0.);
        f.step(2.);
        assert_eq!(f.thrust_delta_v, delivered);
        assert!(f.stage());
        assert_eq!(f.thrust_delta_v, delivered);
    }

    #[test]
    fn radial_release_preserves_the_live_core_before_a_stack_cut() {
        use crate::craft::{Part, Placement, Source};
        // Passive rails isolate momentum transfer from spring ejection.
        let (craft, _) = Craft::direct_boosters()
            .placed(Source::New(Part::Radial), Placement::UnderRing(8), true)
            .unwrap();
        let report = craft.check();
        assert_eq!(report.groups.len(), 3);
        assert_eq!(report.groups[2].stage.thrust, 1_250_000.);
        assert_eq!(report.groups[1].stage.thrust, 650_000.);
        assert!(report.groups[1].instances.iter().all(|v| v.column == 0));
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.8);
        f.step(1.);
        let remaining = 16_000. - 0.8 * 650_000. / (320. * G0);
        let core = |f: &Flight| 0.8 * Part::Main.spec().thrust_at_pressure(f.pressure_atm());
        let boosters = 2. * Part::Booster.spec().thrust_at_pressure(f.pressure_atm());
        assert!((f.thrust() - core(&f) - boosters).abs() < 1e-7);
        assert!((f.stages()[1].fuel - remaining).abs() < 1e-8);
        f.attitude.momentum = f.direction() * 5000.;
        let spin = f.angular_velocity();
        let (pos, vel, mass) = (f.pos, f.vel, f.mass());
        assert!(f.stage());
        assert_eq!(f.debris().len(), 2);
        let mut released = 0.;
        for d in f.debris() {
            assert_eq!(d.instances().len(), 2);
            assert!((d.angular_velocity() - spin).len() < 1e-10);
            let tangential = f.attitude.basis.world(spin).cross(d.pos - pos);
            assert!((d.vel - vel - tangential).len() < 1e-9);
            released += d.mass();
        }
        assert!((f.mass() + released - mass).abs() < 1e-8);
        assert_eq!(f.throttle, 0.8);
        assert!((f.mass() - (8890. + remaining)).abs() < 1e-8);
        assert!((f.stages()[1].fuel - remaining).abs() < 1e-8);
        assert!((f.thrust() - core(&f)).abs() < 1e-7);
        f.step(1.);
        assert!(f.stages()[1].fuel < 16_000.);
        assert!(f.stage());
        assert_eq!(f.mass(), 3750.);
        assert_eq!(f.throttle, 0.);
    }
    #[test]
    fn spinning_one_sided_cut_keeps_momentum_and_kinetic_energy() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::Main, 1).unwrap();
        let rail = craft.attach(Part::Radial, 0, 37, 46, 1).unwrap();
        craft.mount(Part::Booster, rail).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.ground.release();
        f.pos.y += 100_000.;
        f.vel = Vec3::new(2300., 36., -400.);
        f.attitude.basis = f.attitude.basis.turn(Vec3::new(-0.2, 0.76, 1.3));
        let props = f.airframe.properties(&f.stages);
        let spin = Vec3::new(-0.37, 1.2, 0.63);
        let l = f.attitude.basis.world(props.inertia.body.apply(spin));
        f.attitude.momentum = l;
        let (r0, v0) = (f.pos, f.vel);
        assert!(f.stage());
        let [d] = f.debris() else { panic!("one cut") };
        assert!((f.angular_velocity() - spin).len() < 1e-10);
        assert!((d.angular_velocity() - spin).len() < 1e-10);
        // Account for both spins plus motion around the old center in a
        // frame translating at v0. The cut adds no separation impulse.
        let p = (f.vel - v0) * f.mass();
        let q = (d.vel - v0) * d.mass();
        let orbital = (f.pos - r0).cross(p) + (d.pos - r0).cross(q);
        let intrinsic = f.angular_momentum() + d.angular_momentum();
        let translation = p.dot(f.vel - v0) + q.dot(d.vel - v0);
        let rotation_lost = (l - intrinsic).dot(f.attitude.basis.world(spin));
        assert!((p + q).len() < 1e-7);
        assert!(
            (intrinsic + orbital - l).len() < 1e-6 + r0.len() * f64::EPSILON * (p.len() + q.len())
        );
        assert!((translation - rotation_lost).abs() < 1e-7);
    }

    #[test]
    fn radial_pairs_across_slot_64_stage_independently() {
        // Slot 63 is a rail, slot 64 is its booster. The second pair must
        // retain physical IDs and fuel when it moves into those slots.
        let mut craft = Craft::decode(&format!("KSP7 0 Aa{}FaHa", "La".repeat(60))).unwrap();
        let first = craft.attach(Part::Radial, 61, 0, 0, 2).unwrap();
        craft.mount(Part::Booster, first).unwrap();
        let later = craft.attach(Part::Radial, 61, 90, 0, 2).unwrap();
        craft.mount(Part::Booster, later).unwrap();
        let craft = craft
            .insert_stage(1)
            .unwrap()
            .assign_stage(first, 1)
            .unwrap();
        let mut f = Flight::try_new(&Craft::decode(&craft.encode()).unwrap()).unwrap();
        f.orbit_test();
        f.set_throttle(0.);
        let charge = f.propellants(68).unwrap()[2];
        f.step(CONTROL_DT);
        let remaining = f.propellants(68).unwrap()[2];
        assert!(0. < remaining && remaining < charge);
        assert!(f.stage());
        assert_eq!(f.debris().len(), 2);
        assert_eq!(f.part_id(64), Some(68));
        assert_eq!(f.propellants(64).unwrap()[2], remaining);
        assert_eq!(f.debris()[0].propellants(1).unwrap()[2], remaining);
        assert!(f.stages.last().unwrap().engine_output(64, 0.) > 0.);
        assert!(f.stage());
        assert_eq!(f.debris().len(), 4);
        assert_eq!(f.display_group().instances.len(), 63);
    }

    #[test]
    fn large_craft_keeps_fuel_heat_and_controls_across_high_slot_cuts() {
        // The final battery, both motors and both tanks are beyond slot 255.
        let design = format!("KSP7 0 Aa{}BaDaEaBaDa", "La".repeat(256));
        let craft = Craft::decode(&design).unwrap();
        assert_eq!(craft.count(), 262);
        let report = craft.check();
        assert!(report.dv.is_finite() && report.dv > 0.);
        let mut f = Flight::try_new(&craft).unwrap();
        assert_eq!(f.part_id(261), Some(261));
        assert_eq!(f.passive_image().instances().len(), 262);
        f.orbit_test();
        let upper = f.propellants(257).unwrap();
        let lower = f.propellants(260).unwrap();
        let stage = f.stages.last().unwrap();
        assert!(stage.engine_output(261, 1.) > 0.);
        assert_eq!(stage.engine_output(258, 1.), 0.);
        let before = f.electricity().capacity;
        let mut heat = vec![0.; 262];
        heat[256] = 9.6e9;
        let burned = f.thermal.advance(&f.stages, 0., &heat, 1.);
        assert_eq!(burned, Slots::one(256));
        f.apply_failures(&burned);
        assert!(!f.overheated(0) && f.overheated(256));
        assert_eq!(
            f.electricity().capacity,
            before - Part::Battery.spec().capacity
        );
        f.set_throttle(1.);
        f.step(CONTROL_DT);
        assert!(f.propellants(260).unwrap()[0] < lower[0]);
        assert_eq!(f.propellants(257), Some(upper));
        let mass = f.mass();
        assert!(f.stage());
        assert_eq!(f.display_group().instances.len(), 259);
        assert_eq!(f.debris()[0].instances().len(), 3);
        assert!((f.mass() + f.debris()[0].mass() - mass).abs() < 1e-6);
        assert!(f.stages[0].engine_output(258, 1.) > 0.);
        assert_eq!(f.part_id(258), Some(258));
        assert!(f.overheated(256));
    }

    #[test]
    fn orbit_test_places_first_row_cuts_in_free_flight() {
        let craft = Craft::decode("KSP7 1 AaEaBaDa;1,0,0,0,0,0,0,0;3,0,0,0,0,0,0,0").unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        let mass = f.mass();
        f.orbit_test();
        assert!(!f.grounded() && f.status == Status::Flying);
        let piece = &f.debris()[0];
        let speed = (EARTH_MU / ORBIT_TEST_RADIUS).sqrt();
        assert_eq!(f.vel, Vec3::X * speed);
        assert_eq!(piece.vel, f.vel);
        assert_eq!(piece.angular_momentum(), Vec3::ZERO);
        assert!(!piece.parked());
        assert!((f.mass() + piece.mass() - mass).abs() < 1e-9);
        assert!((piece.pos - f.pos).len() < 12.);
        assert!((f.center_altitude() - 180_000.).abs() < 0.001);
    }
    #[test]
    fn ignition_with_an_inert_stage_and_a_heavy_upper_stack() {
        use crate::craft::stock::{Engine, Gear, Split, Tank};
        let mut craft = Craft::empty();
        assert!(Flight::try_new(&craft).is_err());
        for p in [Tank, Tank, Tank, Engine, Split, Gear, Gear] {
            craft.insert(p, craft.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.set_autopilot(true);
        f.launch();
        f.step(1.);
        assert!(f.grounded() && f.surface_velocity() == Vec3::ZERO);
        assert_eq!(f.fuel_fraction(), 0.);
        assert_eq!(f.gear(), super::Gear::Stowed);
        assert!(f.stage());
        assert_eq!(f.gear(), super::Gear::Missing);
        let seat = f.altitude();
        f.set_throttle(1.);
        f.step(10.);
        // The fired engine is resting on the discarded gear.
        assert!((f.altitude() - seat).abs() < 0.002 && f.fuel_fraction() < 1.);
        f.step(90.);
        assert!(f.altitude() > 0. && !f.grounded());
    }
    #[test]
    fn bending_moves_the_actual_nozzle_rims_and_the_released_stage_together() {
        let mut c = Craft::empty();
        for p in [
            Part::Tank,
            Part::Engine,
            Part::Split,
            Part::Core,
            Part::Main,
        ] {
            c.insert(p, c.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&c).unwrap();
        f.launch();
        f.pos.y += 100_000.;
        f.ground.release();
        let clearance = f.altitude();
        let mut loads = [crate::airframe::Loads::default(); 5];
        loads[3].torque = Vec3::Z * (-600_000.);
        loads[4].torque = Vec3::Z * 600_000.;
        f.stress = f
            .structure
            .update(&f.stages, Vec3::ZERO, &mut loads, CONTROL_DT);
        f.update_geometry();
        let pose = f.part_poses()[4];
        let axis = pose.direction(Vec3::Y);
        assert!(axis.x.abs() > 1e-4 && f.altitude() < clearance - 1e-4);
        let pulse = f.layout.routing.pulse(1, 1.);
        f.airframe.set_outputs(1, &pulse.outputs);
        assert!((f.airframe.thrust_axis(1) - axis).len() < 1e-12);
        let before = f.airframe.properties(&f.stages);
        let spin = Vec3::new(0.2, -0.3, 0.1);
        let l = before.inertia.body.apply(spin);
        f.attitude.momentum = l;
        let origin = f.pos;
        let base = f.vel;
        let world_point = origin + pose.point(Vec3::new(0., -18., 0.)) - before.center;
        assert!(f.stage());
        let d = &f.debris[0];
        let dv = d.part_poses().last().unwrap().direction(Vec3::Y);
        assert!((dv - axis).len() < 1e-12);
        assert!(
            (world_point - (d.pos + pose.point(Vec3::new(0., -18., 0.)) - d.center_of_mass()))
                .len()
                < 1e-8
        );
        let a = (f.vel - base) * f.mass();
        let b = (d.vel - base) * d.mass();
        let total = (f.pos - origin).cross(a)
            + (d.pos - origin).cross(b)
            + f.angular_momentum()
            + d.angular_momentum();
        assert!((a + b).len() < 1e-7 && (total - l).len() < 1e-5);
    }

    #[test]
    fn t07_entry_history_converges_and_respects_the_drag_budget() {
        fn sample(steps: usize, horizontal: f64, vertical: f64) -> ([f64; 6], f64) {
            let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
            f.launch();
            f.set_throttle(0.);
            f.ground.release();
            f.pos = Vec3::Y * (EARTH_RADIUS + 65_000.);
            f.vel = Body::Earth.surface_velocity(f.pos) + Vec3::new(horizontal, -vertical, 0.);
            let mut track = [0.; 6];
            let mut peak: f64 = 0.;
            let mut peak_watts: f64 = 0.;
            let mut energy = 0.;
            for j in 0..steps * 150 {
                let t = (j + 1) as f64 / steps as f64;
                let previous = f.time;
                let velocity = f.surface_velocity();
                f.step_to(t);
                let watts = f.attitude.absorbed[0];
                if f.ground.hulls[0].pushed_since(previous) {
                    // The last drag sample may follow a ground impulse
                    // and point along the velocity from before the step.
                    // This hot cabin is past the end of entry heating.
                    assert_eq!(watts, 0.);
                } else {
                    let work = -f.attitude.aero_force.dot(velocity);
                    assert!(
                        watts >= 0. && watts <= work.max(0.) * 0.400_000_1 + 1e-5,
                        "{watts} {work}"
                    );
                }
                energy += watts * (f.time - previous);
                peak = peak.max(f.hottest_kelvin());
                peak_watts = peak_watts.max(watts);
                if (j + 1) % (steps * 25) == 0 {
                    track[(j + 1) / (steps * 25) - 1] = f.hottest_kelvin();
                }
            }
            eprintln!(
                "entry {horizontal}/{vertical} at {steps} Hz, peak {peak:.4}K, {:.4}MW, {:.6}MJ, {:.0}m h, {:.0}m/s, {track:?}",
                peak_watts * 1e-6,
                energy * 1e-6,
                f.center_altitude(),
                f.speed()
            );
            let stored = (f.part_heat(0).unwrap().mean_kelvin() - 288.) * 850. * f.mass();
            assert!(stored > 0. && stored < energy && f.hottest_kelvin() < peak);
            (track, peak)
        }
        let (a, slow) = sample(60, 2200., 450.);
        let (b, _) = sample(120, 2200., 450.);
        let (c, fine) = sample(240, 2200., 450.);
        let (_, fast) = sample(60, 2900., 800.);
        let (_, steep) = sample(60, 3600., 1250.);
        assert!(slow > 600. && slow < fast && fast < steep && steep > 1200.);
        assert!((slow - fine).abs() < 0.05);
        let worst = |a: [f64; 6], b: [f64; 6]| {
            a.into_iter()
                .zip(b)
                .map(|(x, y)| (x - y).abs())
                .fold(0., f64::max)
        };
        let ab = worst(a, b);
        let bc = worst(b, c);
        assert!(ab < 1. && bc < ab * 0.65, "{ab}, {bc}");
    }

    #[test]
    fn thermal_cutoff_spends_only_the_hot_motors_remaining_time() {
        let c = Craft::decode("KSP7 0 BaDaEaFaHa").unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.launch();
        f.ground.release();
        f.pos = Vec3::Y * ORBIT_TEST_RADIUS;
        let flow = f.layout.routing.pulse(1, 1.).flow;
        // At 90% of the limit the soak rate is 1/32 per second.
        // Radiative and conductive cooling extend the remaining 6 ms.
        f.thermal.seed(
            4,
            PartHeat::uniform(0.9 * Part::Main.spec().heat_limit, 1. - 0.006 / 32.),
        );
        let mut staged = f.clone();
        let before = f.mass();
        f.step(CONTROL_DT);
        let powered = (before - f.mass()) / flow;
        assert!((0.006..0.00601).contains(&powered), "{powered}");
        assert!(!f.under_thrust() && f.status == Status::Flying);
        assert!(staged.stage());
        let d = &mut staged.debris[0];
        let mass = d.mass();
        assert!(d.engine_output(2) > 0.);
        d.step_to(d.time + CONTROL_DT, &f.terrain);
        assert_eq!(d.engine_output(2), 0.);
        assert!(((mass - d.mass()) / flow - powered).abs() < 1e-10);
        assert_eq!(d.part_heat(2), f.part_heat(4));
    }

    #[test]
    fn stage_loss_removes_consecutive_ignitions_but_keeps_a_planned_pause() {
        let (craft, _) = Craft::direct_boosters().split_ring(8).unwrap();
        let craft = craft
            .insert_stage(2)
            .unwrap()
            .assign_stage(9, 2)
            .unwrap()
            .insert_stage(3)
            .unwrap()
            .assign_stage(7, 3)
            .unwrap()
            .insert_stage(3)
            .unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        let mut heat = [0.; 10];
        heat[8..].fill(20e9);
        let burned = f.thermal.advance(&f.stages, 0., &heat, 1.);
        f.apply_failures(&burned);
        assert!(f.overheated(8) && f.overheated(9));
        assert_eq!(f.stages().len(), 3);
        assert!(f.group(1).actions.is_empty());
        assert!(f.stage());
        assert!(f.debris().is_empty());
        assert!(f.stage());
        assert_eq!(f.debris().len(), 1);
        assert!(!f.stage());
    }

    #[test]
    fn stage_loss_drops_a_separator_torn_off_before_its_turn() {
        let craft = Craft::direct_boosters()
            .insert_stage(1)
            .unwrap()
            .assign_stage(4, 1)
            .unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        let mut loads = [crate::airframe::Loads::default(); 10];
        loads[3].force = Vec3::Y * 3_000_000.;
        loads[4].force = loads[3].force * -1.;
        f.stress = f.structure.update(&f.stages, Vec3::ZERO, &mut loads, 1.);
        assert_eq!(f.stress.damage, 1.);
        f.break_attachments();
        assert_eq!(f.parts_lost, 6);
        assert_eq!(f.stages().len(), 2);
        assert_eq!(f.thrust(), 0.);
        assert!(f.stage());
        assert_eq!(
            f.thrust(),
            Part::Engine.spec().thrust_at_pressure(f.pressure_atm())
        );
        assert_eq!(f.debris().len(), 1);
    }

    #[test]
    fn stage_loss_remaps_a_cut_above_a_starved_final_ignition() {
        let craft = Craft::direct_boosters()
            .insert_stage(1)
            .unwrap()
            .assign_stage(4, 1)
            .unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        let mut heat = [0.; 10];
        heat[1] = 9.6e9;
        let burned = f.thermal.advance(&f.stages, 0., &heat, 1.);
        f.apply_failures(&burned);
        assert_eq!(f.stages().len(), 2);
        assert_eq!(f.group(0).actions, [4]);
        let atm = f.pressure_atm();
        let thrust = Part::Main.spec().thrust_at_pressure(atm)
            + 2. * Part::Booster.spec().thrust_at_pressure(atm);
        assert!((f.thrust() - thrust).abs() < 1e-7);
        assert!(f.stage());
        assert_eq!(f.debris()[0].instances().len(), 6);
        assert_eq!(f.stages().len(), 1);
        assert!(f.overheated(1));
        assert_eq!(f.thrust(), 0.);
        assert!(!f.stage());
    }

    #[test]
    fn isolated_hot_tank_burns_while_the_intact_tank_feeds_the_engine() {
        let craft = Craft::decode("KSP7 0 AaBaBaDa").unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.ground.release();
        f.pos = Vec3::Y * (EARTH_RADIUS + 120_000.);
        let mass = f.mass();
        let fuel = f.propellants(1).unwrap();
        let burned = f.thermal.advance(&f.stages, 0., &[0., 9.6e9, 0., 0.], 1.);
        f.apply_failures(&burned);
        assert!(f.overheated(1) && !f.overheated(2));
        assert_eq!(mass, f.mass());
        f.set_throttle(0.5);
        f.step(0.1);
        assert!(f.under_thrust() && f.status == Status::Flying);
        let remaining = f.propellants(1).unwrap();
        for k in 0..2 {
            assert!((remaining[k] - fuel[k] * (1. - 0.1 / 1.2)).abs() < 1e-8);
        }
        assert!(f.propellants(2).unwrap()[0] < fuel[0]);
        assert!(f.events().iter().any(|e| matches!(e.cue, Cue::Fire { .. })));
        assert!(
            !f.events()
                .iter()
                .any(|e| matches!(e.cue, Cue::Explosion { .. }))
        );
        assert!(f.impact_damage()[0] > 0 && f.impact_damage()[2] > 0);
        let burned = f.thermal.advance(&f.stages, 0., &[1.6e9, 0., 0., 0.], 1.);
        f.apply_failures(&burned);
        assert!(f.overheated(0) && f.status == Status::Crashed);
        let start = f.time;
        f.step(0.2);
        assert!(f.time > start && f.under_thrust());
    }

    #[test]
    fn hot_stage_keeps_its_own_damage_and_cools_separately() {
        let mut c = Craft::decode("KSP7 0 BaDaEaFa").unwrap();
        c.insert(Part::TestFinnedEngine, 4).unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.launch();
        f.ground.release();
        f.pos = Vec3::Y * (EARTH_RADIUS + 120_000.);
        f.vel = Vec3::X * 1800.;
        assert!(f.under_thrust() && f.has_fins());
        let burned = f
            .thermal
            .advance(&f.stages, 0., &[0., 80e6, 0., 160e6, 1.04e9], 1.);
        f.apply_failures(&burned);
        assert!(!f.has_fins() && f.overheated(4));
        assert!(f.fin_condition().unwrap().locked);
        assert!(!f.under_thrust() && f.status == Status::Flying);
        let old: [PartHeat; 5] = std::array::from_fn(|i| f.part_heat(i).unwrap());
        assert_eq!(old[4].damage, 1.);
        assert!(f.stage());
        let d = &mut f.debris[0];
        for (i, &v) in old[2..].iter().enumerate() {
            assert_eq!(d.part_heat(i), Some(v));
        }
        assert!(d.part_heat(3).is_none());
        assert_eq!(d.engine_output(2), 0.);
        d.step_to(d.time + 0.5, &f.terrain);
        // The separator's hot upper face loses its neighbor. Its
        // mean can still rise through the surviving lower attachment.
        let ring = d.part_heat(0).unwrap();
        assert!(
            ring.mean_kelvin() > old[2].mean_kelvin(),
            "{:?} -> {ring:?}",
            old[2]
        );
        assert!(ring.zones()[0] > old[2].zones()[0]);
        assert!(d.part_heat(2).unwrap().kelvin < old[4].kelvin);
        assert_eq!(d.part_heat(2).unwrap().damage, 1.);
        assert_eq!(f.part_heat(1), Some(old[1]));
        assert!(f.part_heat(2).is_none());
        assert_eq!(f.heat_damage(), 0.);
    }

    #[test]
    fn t04_cut_after_a_light_pulse_keeps_both_momenta() {
        use crate::craft::Part;
        // Push on both sides of the cut and at either end of the jet
        // banks. The parent has already received the bulk impulse.
        for banks in [4, 16, 61] {
            let mut craft = Craft::decode("KSP7 0 BaDaEaFaHa").unwrap();
            for j in 0..banks {
                craft
                    .attach(
                        Part::GR1,
                        0,
                        11 * (j % 4) as u16,
                        (j / 4) as i16 * 10 - 75,
                        8,
                    )
                    .unwrap();
            }
            for hz in [60, 120] {
                for slot in [0, 4, 5, craft.count() - 1] {
                    let mut f = Flight::try_new(&craft).unwrap();
                    f.launch();
                    f.ground.release();
                    f.pos = Vec3::Y * (EARTH_RADIUS + 90_000.);
                    f.vel = Vec3::X * 1900.;
                    f.set_throttle(0.);
                    let j = Vec3::new(0.8, 0.48, -0.36) * (0.1 * f.mass());
                    f.ground.pending[slot].force = j;
                    f.ground.pending[slot].torque = Vec3::new(0.21, -0.1, 0.03).cross(j);
                    f.ground.pending[slot].joules = 0.25 * j.len();
                    f.ground.transmitting = true;
                    f.step(1. / hz as f64);
                    assert_eq!(f.stress.damage, 0.);
                    assert!(f.stress.vibration_energy > 0.);
                    let (origin, v, spin) = (f.pos, f.vel, f.angular_momentum());
                    let mass = f.mass();
                    assert!(f.stage());
                    assert_eq!(f.debris.len(), 1);
                    let d = &f.debris[0];
                    let a = (f.vel - v) * f.mass();
                    let b = (d.vel - v) * d.mass();
                    let total = (f.pos - origin).cross(a)
                        + (d.pos - origin).cross(b)
                        + f.angular_momentum()
                        + d.angular_momentum();
                    assert!((f.mass() + d.mass() - mass).abs() < 1e-8);
                    assert!(a.len() > 1., "no transfer at the cut");
                    let linear = (a + b).len();
                    let angular = (total - spin).len();
                    assert!(
                        linear < 1e-7 && angular < 1e-6,
                        "{banks} banks, {slot} at {hz} Hz, residuals {linear:e} N s and {angular:e} N m s"
                    );
                }
            }
        }
    }

    #[test]
    fn a_loaded_cut_converts_local_flex_rates_once_and_preserves_both_momenta() {
        let c = Craft::decode("KSP7 0 BaDaEaFaHa").unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.launch();
        f.ground.release();
        f.pos = Vec3::Y * (EARTH_RADIUS + 90_000.);
        f.vel = Vec3::X * 1900.;
        f.set_throttle(0.);
        f.ground.pending[4].force = Vec3::X * 1500.;
        f.ground.pending[4].joules = 500.;
        f.ground.transmitting = true;
        f.step(0.003);
        let props = f.airframe.properties(&f.stages);
        let old = (f.pos, f.vel, f.angular_momentum());
        let spin = f.attitude.basis.world(f.angular_velocity());
        let motion = f.structure.carried(
            1,
            &f.stages[1].loads,
            props.center,
            &Slots::from(0b11100),
            None,
        );
        let expected = f.attitude.basis.world(motion.linear);
        assert!(expected.len() > 0.1);
        assert!(f.stress.vibration_energy > 0.);
        let budget = f.pending_work();
        assert!(budget > 0. && budget < 500.);
        assert!((budget + f.stress.pulse_work + f.stress.pulse_loss - 500.).abs() < 1e-8);
        assert!(f.stage());
        let d = &f.debris[0];
        assert_eq!(f.pending_work(), 0.);
        assert_eq!(d.pending_work(), budget);
        let a = (f.vel - old.1) * f.mass();
        let b = (d.vel - old.1) * d.mass();
        let total = (f.pos - old.0).cross(a)
            + (d.pos - old.0).cross(b)
            + f.angular_momentum()
            + d.angular_momentum();
        assert!((a + b).len() < 1e-7 && (total - old.2).len() < 1e-5);
        let material = spin.cross(d.pos - old.0) * d.mass();
        assert!(
            (b - material - expected).len() < 1e-6,
            "{b:?} vs {expected:?} plus {material:?}"
        );
        assert!(f.cut_energy > 0.);
        let released = d.stress().unwrap();
        assert!(released.vibration_energy > 0. && released.elastic_energy > 0.);
    }

    #[test]
    fn overloaded_engine_jams_before_fracture_and_survives_the_next_stage() {
        let mut craft = Craft::empty();
        for part in [
            Part::Tank,
            Part::Engine,
            Part::Split,
            Part::Core,
            Part::Main,
        ] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        let mut loads = [crate::airframe::Loads::default(); 5];
        loads[0].force = Vec3::Y * 1_175_000.;
        loads[1].force = loads[0].force * -1.;
        f.stress = f.structure.update(&f.stages, Vec3::ZERO, &mut loads, 1.);
        let peak = f.stress.clone();
        assert!(
            peak.permanent > 0.005 && peak.damage < 1. && peak.plastic_energy > 0.,
            "{peak:?}"
        );
        f.apply_failures(&Slots::new());
        assert!(f.jammed(1) && !f.jammed(4));
        let latch = |f: &Flight| {
            f.attachment_loads()
                .find(|j| j.slots[1] == 1)
                .unwrap()
                .actuator
        };
        assert_eq!(latch(&f), Actuator::Jammed);
        let fuel = f.propellants(0);
        f.ground.release();
        f.pos = Vec3::Y * ORBIT_TEST_RADIUS;
        f.vel = Vec3::X * 2200.;
        // The unloaded reference has no centrifugal stress.
        f.attitude.momentum = Vec3::ZERO;
        f.update_geometry();
        assert!(f.stage());
        assert!(f.stress.elastic_energy > 0.);
        f.debris[0].pos.z += 100.;
        f.step(CONTROL_DT);
        assert!(f.jammed(1) && !f.jammed(2));
        assert!(f.display_group().instances[1].gimbal_degrees() > 0.);
        assert!(f.gimbal_reading(1).is_none());
        assert_eq!(latch(&f), Actuator::Jammed);
        assert_eq!(f.stress.permanent, peak.permanent);
        assert_eq!(f.stress.elastic_energy, 0.);
        assert!(f.stress.flex > 0. && f.stress.flex < peak.flex);
        assert_eq!(f.stages[0].available_thrust(), 0.);
        assert_eq!(f.propellants(0), fuel);
        assert_eq!(f.impact_damage(), [0, 0]);
    }

    #[test]
    fn manual_cut_restart_and_stage() {
        let mut f = throttleable();
        f.steer(0.04, 0.025, 0.015);
        f.launch();
        f.step(5.);
        assert!(f.direction().dot(f.right()).abs() < 1e-12);
        assert!(f.pos.z > 0. && f.pos.x > 0. && f.altitude() > 0.);
        let mass = f.mass();
        f.set_throttle(0.);
        f.step(1.);
        assert_eq!(f.mass(), mass);
        f.set_throttle(0.7);
        f.step(1.);
        assert!(f.mass() < mass);
        assert!(f.stage());
        assert_eq!(f.throttle, 0.7);
        assert!(f.stage());
        assert_eq!(f.throttle, 0.);
        assert_eq!(f.mass(), 3750.);
        assert!(!f.stage());
    }
    #[test]
    fn automatic_speed_matches_real_solar_system_switches() {
        let mut arc = reference().arc();
        let terrain = Terrain::default();
        for (body, down, up) in [
            (Body::Earth, 98_000.129, 102_000.134),
            (Body::Mars, 38_000., 40_000.),
            (Body::Moon, 16_505.3, 17_374.),
            (Body::Phobos, 950., 1000.),
        ] {
            let (low, high) = body.navball_altitudes();
            assert!(
                (low - down).abs() < 0.001 && (high - up).abs() < 0.001,
                "{body:?}"
            );
            arc.body = body;
            // Use the short axis of Phobos so these radial thresholds
            // are above the surface.
            arc.local.r = Vec3::Z * (body.radius() + high);
            assert!(!arc.automatic_orbit(false, &terrain));
            arc.local.r.z += 0.01;
            assert!(arc.automatic_orbit(false, &terrain));
            arc.local.r = Vec3::Z * (body.radius() + low);
            assert!(arc.automatic_orbit(true, &terrain));
            arc.local.r.z -= 0.01;
            assert!(!arc.automatic_orbit(true, &terrain));
        }
    }

    #[test]
    fn automatic_speed_respects_manual_references_and_target_loss() {
        let mut f = throttleable();
        f.orbit_test();
        assert!((f.center_altitude() - 180_000.).abs() < 0.01);
        assert_eq!(f.reference, Reference::Auto);
        assert_eq!(f.reference_velocity(), f.vel);
        f.reference = Reference::Surface;
        assert_eq!(f.reference_velocity(), f.surface_velocity());
        f.pos = Vec3::Y * (EARTH_RADIUS + 97_000.);
        f.reference = Reference::Orbit;
        assert_eq!(f.reference_velocity(), f.vel);
        f.reference = Reference::Target;
        f.tracked_ship = Some(Sample {
            vel: f.vel - Vec3::Z,
            ..f.sample()
        });
        assert_eq!(f.reference_velocity(), Vec3::Z);
        f.tracked_ship = None;
        assert_eq!(f.reference_velocity(), f.surface_velocity());
    }

    #[test]
    fn sas_axes_follow_the_primary_and_selected_velocity_reference() {
        let mut f = reference();
        f.body = Body::Moon;
        f.time = 320.;
        let r = Vec3::Y * (MOON_RADIUS + 100_000.);
        f.pos = moon_pos(f.time) + r;
        f.vel = moon_vel(f.time) + Vec3::new(3., 4., 0.);
        f.reference = Reference::Orbit;
        for (positive, negative, expected) in [
            (Hold::Prograde, Hold::Retrograde, Vec3::new(0.6, 0.8, 0.)),
            (Hold::Normal, Hold::AntiNormal, Vec3::Z * -1.),
            (Hold::RadialOut, Hold::RadialIn, Vec3::new(-0.8, 0.6, 0.)),
        ] {
            assert!((f.hold_direction(positive).unwrap() - expected).len() < 1e-12);
            assert!((f.hold_direction(negative).unwrap() + expected).len() < 1e-12);
        }
        assert_eq!(f.hold_direction(Hold::Upright), Some(Vec3::Y));
        // The rotating surface moves east faster than this vehicle does.
        f.reference = Reference::Surface;
        assert!(f.hold_direction(Hold::Normal).unwrap().z > 0.999);
        let rest = moon_vel(f.time) + f.body.surface_velocity(r);
        f.vel = rest;
        assert_eq!(f.hold_direction(Hold::Prograde), None);
        f.vel = rest + Vec3::Y * 120.;
        assert!(f.hold_direction(Hold::Prograde).unwrap().y > 0.999);
        assert_eq!(f.hold_direction(Hold::Normal), None);
        assert_eq!(f.hold_direction(Hold::RadialOut), None);
    }

    #[test]
    fn sas_stability_recovers_nose_and_roll_then_recaptures_after_steering() {
        let mut f = throttleable();
        f.orbit_test();
        f.set_sas(false);
        f.set_hold(Hold::Stability);
        let original = f.attitude.basis;
        // Disturb all three axes with no angular velocity. Damping alone
        // would leave the craft at this displaced orientation.
        f.attitude.basis = original.turn(Vec3::new(0.5, -0.4, 0.2));
        // The full stack needs time to slew on the capsule wheel alone.
        f.step(130.);
        assert!((f.direction() - original.nose).len() < 1e-8);
        assert!((f.right() - original.right).len() < 1e-8);
        f.steer(0.6, 0., 0.4);
        f.step(35.);
        let released = f.attitude.basis;
        assert!((released.nose - original.nose).len() > 0.1);
        assert!((released.right - original.right).len() > 0.1);
        f.steer(0., 0., 0.);
        f.step(160.);
        assert_eq!(f.hold(), Hold::Stability);
        assert!((f.direction() - released.nose).len() < 1e-8);
        assert!((f.right() - released.right).len() < 1e-8);
        assert_eq!(f.coast_epoch(), Some(0.));
        f.set_sas(false);
        assert!(!f.sas());
        assert_eq!(f.hold(), Hold::Inertial);
    }

    #[test]
    fn sas_rotates_to_orbital_targets_until_manual_steering() {
        let mut f = throttleable();
        f.orbit_test();
        for mode in [
            Hold::Normal,
            Hold::RadialIn,
            Hold::AntiNormal,
            Hold::RadialOut,
        ] {
            f.set_hold(mode);
            f.step(130.);
            assert!(
                f.direction().dot(f.hold_direction(mode).unwrap()) > 0.999,
                "{mode:?}"
            );
        }
        f.steer(1., 0., 0.);
        assert_eq!(f.hold(), Hold::Inertial);
        assert_eq!(f.coast_epoch(), Some(0.));
    }

    #[test]
    fn torque_free_spin_and_damped_recovery() {
        // The spring rails intentionally impart an impulse. Exercise the
        // free-spin continuity check with a passive stack separator.
        let mut craft = Craft::direct_boosters();
        craft
            .set_config(8, crate::craft::Config::default())
            .unwrap();
        // Fit a Gyro for this high-rate separation and rapid recovery.
        craft.insert(Part::Wheel, 1).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        let radius = EARTH_RADIUS + 610_000.;
        f.pos = Vec3::Y * radius;
        f.vel = Vec3::X * (EARTH_MU / radius).sqrt();
        f.steer(1., 0., 0.);
        assert_eq!(f.direction(), Vec3::Y);
        assert_eq!(f.time_warp_limit().0, 1.);
        f.step(4.);
        let l = f.angular_momentum();
        assert!(l.x > 0. && l.x <= f.electricity().wheels.x * 4. + 1e-7);
        f.steer(0., 0., 0.);
        assert!(f.angular_velocity().len() > 0.1);
        assert_eq!(f.time_warp_limit().0, 100_000.);
        let direction = f.direction();
        f.time_warp_to(f.time + 1000. / 60., 1000.);
        assert_eq!(f.angular_momentum(), l);
        assert!(f.direction().dot(direction) < 0.99);
        let rate = f.angular_velocity();
        let cut = f.time;
        let tip = f.pos + f.model_tip_offset();
        let spin = f.attitude.basis.world(rate);
        let velocity = f.vel + spin.cross(f.model_tip_offset());
        assert!(f.stage());
        assert!((f.pos + f.model_tip_offset() - tip).len() < 1e-8);
        assert!((f.vel + spin.cross(f.model_tip_offset()) - velocity).len() < 1e-9);
        assert!((f.angular_velocity() - rate).len() < 1e-10);
        // Isolate the free-spin invariant from a recontact while SAS
        // brakes the upper stage and the lower keeps turning.
        f.debris[0].pos.z += 120.;
        f.set_sas(true);
        f.step(3.);
        assert!(f.angular_velocity().len() < 1e-8);
        f.set_hold(Hold::Prograde);
        assert_eq!(f.time_warp_limit().0, 1000.);
        f.time_warp_to(f.time + 1000. / 60., 1000.);
        assert!(f.direction().dot(f.vel.normalized()) > 0.999);
        assert_eq!(f.coast.unwrap().epoch, cut);
        f.set_throttle(1.);
        assert_eq!(f.time_warp_limit(), (1., "Under thrust"));
    }

    #[test]
    fn time_warp_matches_stock_altitude_bands() {
        let mut f = throttleable();
        f.launch();
        f.set_throttle(0.);
        for (body, bands) in [
            (
                Body::Earth,
                &[
                    (ATMOSPHERE, 1., 50.),
                    (200_000., 50., 100.),
                    (240_000., 100., 1000.),
                    (480_000., 1000., 10_000.),
                    (600_000., 10_000., 100_000.),
                    (1_200_000., 100_000., 1_000_000.),
                ][..],
            ),
            (
                Body::Moon,
                &[
                    (5000., 1., 10.),
                    (10_000., 10., 50.),
                    (25_000., 50., 100.),
                    (50_000., 100., 1000.),
                    (100_000., 1000., 10_000.),
                    (200_000., 10_000., 100_000.),
                    (400_000., 100_000., 1_000_000.),
                ][..],
            ),
        ] {
            f.body = body;
            let center = body.center(f.time);
            // Check each newly available rate while climbing. At rest
            // exactly on the air edge gravity immediately pulls us in.
            f.vel = center.v + Vec3::Z;
            for &(altitude, below, at) in bands {
                f.pos = center.r + Vec3::Z * (body.radius() + altitude - 1.);
                assert_eq!(f.time_warp_limit().0, below);
                f.pos = center.r + Vec3::Z * (body.radius() + altitude);
                assert_eq!(f.time_warp_limit().0, at);
            }
            if body == Body::Earth {
                f.pos = center.r + Vec3::Z * (body.radius() + ATMOSPHERE);
                f.vel = center.v;
                assert_eq!(f.time_warp_limit().0, 1.);
            }
        }
    }

    #[test]
    fn t01_quiet_warp_matches_short_steps_for_a_spinning_pair() {
        let mut c = Craft::empty();
        for part in [Part::Tank, Part::Split, Part::Tank] {
            c.insert(part, c.stack_len()).unwrap();
        }
        let circular = (EARTH_MU / (EARTH_RADIUS + 665_000.)).sqrt();
        for speed in [circular, 0.93 * circular] {
            let mut f = Flight::try_new(&c).unwrap();
            f.launch();
            f.set_throttle(0.);
            f.pos = Vec3::Y * (EARTH_RADIUS + 665_000.);
            f.vel = Vec3::X * speed;
            assert!(f.stage());
            f.pos.z = 2000.;
            let mut short = f.clone();
            let momenta = |v: &Flight| (v.angular_momentum(), v.debris[0].angular_momentum());
            let initial = momenta(&f);
            f.time_warp_to(1000., 100_000.);
            for i in 1..=1000 {
                short.time_warp_to(f64::from(i), 100_000.);
                if short.time < f64::from(i) {
                    break;
                }
            }
            assert_eq!(f.time == 1000., speed == circular);
            if speed != circular {
                assert!((f.center_altitude() - 600_000.).abs() < 0.0001);
            }
            let axis = f.body.rotation().carry(Vec3::Y, f.time);
            let a = &f.debris[0];
            let b = &short.debris[0];
            let position = (f.pos - short.pos).len().max((a.pos - b.pos).len());
            let velocity = (f.vel - short.vel).len().max((a.vel - b.vel).len());
            let error = (f.direction() - axis)
                .len()
                .max((a.basis()[1] - axis).len());
            eprintln!(
                "v={speed} t={:.9} dt={:.2e} dr={position:.2e} dv={velocity:.2e} axis={error:.2e}",
                f.time,
                f.time - short.time
            );
            assert_eq!(momenta(&f), initial);
            assert_eq!(f.time, a.time);
            assert!((f.time - short.time).abs() < 1e-8);
            assert!(!f.encounters.limited && f.coast_epoch() == Some(0.));
            assert!(position < 1e-5 && velocity < 1e-7 && error < 1e-10);
            assert!((a.basis()[1] - b.basis()[1]).len() < 1e-10);
            assert!((f.direction() - short.direction()).len() < 1e-10);
        }
    }

    #[test]
    fn rising_terrain_stops_warp_above_the_radial_band() {
        let mut f = throttleable();
        f.launch();
        f.set_throttle(0.);
        f.body = Body::Vesta;
        let center = f.body.center(f.time);
        let height = f.terrain.height(f.body, Vec3::Y, f.time);
        assert!(height > 25_000.);
        f.pos = center.r + Vec3::Y * (f.body.radius() + height + 1050.);
        f.vel = center.v - Vec3::Y * 400.;
        assert!(f.time_warp_limit().0 >= 100.);
        f.time_warp_to(10., 100.);
        assert!((0. ..1.).contains(&f.time), "{}", f.time);
        assert!((700. ..1000.).contains(&f.arc().ground_bound(APPROACH, f.terrain())));
        assert_eq!(f.time_warp_limit(), (1., "Terrain proximity"));
        f.step(0.25); // through the 50 m navball hysteresis band
        assert!(!f.orbital_reference());
    }

    #[test]
    fn time_warp_stops_at_descending_altitude_threshold() {
        for (body, altitude, rate, next) in [
            (Body::Earth, 1_200_000., 1_000_000., 100_000.),
            (Body::Earth, 600_000., 100_000., 10_000.),
            (Body::Moon, 5000., 10., 1.),
        ] {
            let mut f = throttleable();
            f.launch();
            f.set_throttle(0.);
            f.body = body;
            let center = body.center(f.time);
            f.pos = center.r + Vec3::Z * (body.radius() + altitude + 20.);
            f.vel = center.v - Vec3::Z * 400.;
            let target = rate / 60.;
            f.time_warp_to(target, rate);
            assert!((f.time - 0.05).abs() < 1e-4);
            assert!((f.center_altitude() - altitude).abs() < 1e-4);
            assert_eq!(f.time_warp_limit().0, next);
            let stop = f.time;
            f.time_warp_to(target, rate);
            assert_eq!(f.time, stop);
        }
    }

    #[test]
    fn million_warp_at_the_inbound_floor_slows_and_recovers_after_periapsis() {
        use crate::pilot::{Command, Run, WarpMode};
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaBaDa").unwrap()).unwrap();
        f.orbit_test();
        let radius = EARTH_RADIUS + 1_200_000.;
        f.pos = Vec3::Y * radius;
        f.vel = Vec3::Z * (EARTH_MU / radius).sqrt() - Vec3::Y * 10.;
        let mut run = Run::new(f);
        run.command(Command::Select(WarpMode::Time, 8));
        assert_eq!(run.warp_rate(), 1_000_000.);
        assert!(!run.tick());
        assert!(run.sim.time > 0. && run.sim.time < 1e-6);
        assert_eq!(run.warp_limit(WarpMode::Time), (100_000., "Altitude limit"));
        assert_eq!(run.warp_selection(), (WarpMode::Time, 8));
        for _ in 0..3 {
            assert!(!run.tick());
            if run.warp_rate() == 1_000_000. {
                break;
            }
        }
        assert_eq!(run.warp_rate(), 1_000_000.);
        assert_eq!(run.sim.coast_epoch(), Some(0.));
    }

    #[test]
    fn time_warp_detects_a_brief_pass_inside_an_altitude_threshold() {
        for (altitude, rate, next) in [(ATMOSPHERE, 50., 1.), (200_000., 100., 50.)] {
            let mut f = throttleable();
            f.launch();
            f.set_throttle(0.);
            let radius = EARTH_RADIUS + altitude - 0.05;
            let periapsis = Coast {
                epoch: 0.,
                mu: EARTH_MU,
                initial: State {
                    r: Vec3::Y * radius,
                    v: Vec3::X * (EARTH_MU * 1.8 / radius).sqrt(),
                },
            };
            // Reflect around periapsis to start on the inbound half of the orbit.
            let target = rate / 60.;
            let periapsis_time = target * 0.5;
            let outbound = periapsis.at(periapsis_time).unwrap();
            f.pos = Vec3::new(-outbound.r.x, outbound.r.y, 0.);
            f.vel = Vec3::new(outbound.v.x, -outbound.v.y, 0.);
            let coast = Coast {
                initial: State { r: f.pos, v: f.vel },
                ..periapsis
            };
            f.coast = Some(coast);
            assert!(coast.at(target).unwrap().r.len() - EARTH_RADIUS > altitude);
            assert_eq!(f.time_warp_limit().0, rate);
            f.time_warp_to(target, rate);
            assert!(f.time > 0. && f.time < periapsis_time);
            assert_eq!(f.time_warp_limit().0, next);
            assert_eq!(f.coast_epoch(), Some(coast.epoch));
        }
    }

    #[test]
    fn circular_coast_is_epoch_based() {
        let mut f = throttleable();
        let r = ORBIT_TEST_RADIUS;
        let axis = Vec3::new(0.8, 0., 0.6);
        f.launch();
        f.set_throttle(0.);
        f.pos = Vec3::Y * r;
        f.vel = axis * (EARTH_MU / r).sqrt();
        let period = TAU * (r.powi(3) / EARTH_MU).sqrt();
        let mut preview = Vec::new();
        let pins = f.preview_into(&mut preview);
        assert!(pins.apo.is_none() && pins.peri.is_none());
        assert!((preview.last().unwrap().pos - f.pos).len() < 1e-6);
        assert!((f.orbit().inclination - 36.86989765).abs() < 1e-6);
        f.step(period / 4.);
        assert!((f.pos - axis * r).len() < 1e-6);
        f.step(period * 0.75);
        assert!((f.pos - Vec3::Y * r).len() < 1e-6);
        assert_eq!(f.coast.unwrap().epoch, 0.);
    }
    #[test]
    fn apsides_stay_fixed_across_forecast_refreshes() {
        let mut f = throttleable();
        f.launch();
        f.set_throttle(0.);
        let a: f64 = ORBIT_TEST_RADIUS;
        let e = 0.0004;
        let period = TAU * (a.powi(3) / EARTH_MU).sqrt();
        let peri = Vec3::Y * (a * (1. - e));
        let apo = Vec3::Y * (-a * (1. + e));
        f.pos = peri;
        f.vel = Vec3::new(0.8, 0., 0.6) * (EARTH_MU * (1. + e) / peri.len()).sqrt();
        let mut path = Vec::new();
        for step in [74., 117., 613.] {
            f.step(step);
            let pins = f.preview_into(&mut path);
            for (pin, position, time) in [(pins.apo, apo, period * 0.5), (pins.peri, peri, period)]
            {
                let pin = pin.unwrap();
                assert!((pin.pos - position).len() < 1e-5 && (pin.time - time).abs() < 1e-6);
                assert!(path.iter().any(|p| p.time == pin.time && p.pos == pin.pos));
            }
            let (center, radius) = f.orbit_bounds().unwrap();
            assert!((center - (peri + apo) * 0.5).len() < 1e-6 && (radius - a).abs() < 1e-6);
        }
    }
    #[test]
    fn t07_rotating_support_preserves_spin_at_the_pole_and_on_the_pad() {
        let planet = SurfaceRotation(1e-4);
        for (r, speed) in [
            (Vec3::Y * 1e6, 100.),
            (Vec3::Y * 1_000_100., 100.01),
            (Vec3::Z * 1e6, 0.),
        ] {
            assert!((planet.velocity(r) - Vec3::X * speed).len() < 1e-12);
            assert_eq!(planet.spin(), Vec3::new(0., 0., -1e-4));
            // The finite difference also catches an inverted time convention.
            let v = (planet.carry(r, 0.05) - planet.carry(r, -0.05)) * 10.;
            assert!((v - planet.velocity(r)).len() < 1e-8);
        }
        let mut craft = Craft::empty();
        for part in [Part::Capsule, Part::Adapter, Part::Core, Part::Main] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.set_throttle(0.01);
        f.launch();
        let mass = f.mass();
        for dt in [0., 0.1, 1.] {
            f.step(dt);
            let spin = f.attitude.basis.world(f.angular_velocity());
            assert!((spin - f.body.rotation().spin()).len() < 1e-12);
            assert_eq!(f.surface_velocity(), Vec3::ZERO);
            assert!(f.grounded() && f.altitude() < 1e-6);
        }
        assert!(f.mass() < mass);
        f.set_throttle(1.);
        f.step(0.5);
        assert!(!f.grounded() && f.altitude() > 0.01);
    }

    #[test]
    fn guided_landing() {
        let mut f = Flight::try_new(&Craft::lunar()).unwrap();
        f.set_autopilot(true);
        f.launch();
        let mut coast = false;
        let mut entry = None;
        let mut preview = Vec::new();
        while f.status == Status::Flying && f.time < 600_000. {
            let coast_limit = f.time_warp_limit().0;
            if coast_limit > 1. {
                f.time_warp_to(f.time + coast_limit / 60., coast_limit);
            } else {
                f.step(f.physics_warp_limit().0 / 60.);
            }
            // The inclined S-II skirt takes pressure along both halves.
            // Concentrating its load on the sealed collar burns it out
            // shortly before the first separation.
            assert!(
                f.heat_damage() < 1.,
                "active hardware burned out at {}",
                f.time
            );
            coast |= f.coast.is_some();
            if entry.is_none() && f.time > 2000. {
                let pins = f.preview_into(&mut preview);
                assert!(pins.apo.is_none() && pins.peri.is_none());
                entry = Some(
                    *preview
                        .iter()
                        .find(|p| p.body == Body::Moon)
                        .expect("predicted lunar entry"),
                );
            }
            if f.body == Body::Moon && !preview.is_empty() {
                let event = entry.unwrap();
                assert!((f.time - event.time).abs() <= 16. / 60.);
                assert!(((event.pos - moon_pos(event.time)).len() - MOON_SOI).abs() < 0.001);
                preview.clear();
            }
        }
        assert!(coast);
        assert_eq!(f.body, Body::Moon);
        assert_eq!(f.status, Status::Landed);
        assert!(f.altitude() < 1e-4);
        assert!(f.touchdown_speed < 2. && f.surface_velocity().len() < 1e-9);
        assert!(f.tilt() < 12. && f.gear() == Gear::Deployed);
        assert_eq!(f.stages.len(), 1);
        assert!(f.fuel_fraction() > 0.);

        // Park for a quarter lunar rotation, then try a weak burn before
        // departure. The support follows both orbital and surface motion.
        let local = f.pos - moon_pos(f.time);
        let mass = f.mass();
        assert_eq!(f.time_warp_limit().0, 1_000_000.);
        f.step(TAU / (4. * f.body.angular_speed()));
        let expected = Vec3::new(local.y, -local.x, local.z);
        assert!((f.pos - moon_pos(f.time) - expected).len() < 1e-6);
        assert!(f.surface_velocity().len() < 1e-9 && f.altitude() < 0.0001);
        assert_eq!(f.mass(), mass);
        let rest = (f.pos, f.vel, f.angular_momentum());
        f.set_throttle(0.01);
        assert_eq!(rest, (f.pos, f.vel, f.angular_momentum()));
        assert_eq!(f.time_warp_limit().0, 1.);
        f.step(0.25);
        assert!(f.altitude() < 0.001 && f.mass() < mass);
        f.set_throttle(1.);
        f.step(1.);
        assert!(f.status == Status::Flying && f.altitude() > 1. && f.vertical_speed() > 1.);
    }
}
