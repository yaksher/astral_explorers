//! A nearly coaxial, isolated pair can exchange compression over real
//! time. The contact disk and both frame responses are recomputed from
//! the last accepted state. Other impacts keep the general patch solver.
use super::*;
use crate::craft::structure::{LARGE_FRAME_STEP, Mobility, Pad, Port, PressureFactor};

/// The frame sees the same mean force as the trajectory and attitude.
/// These forces consume neither fuel nor a second residual pulse.
pub(in crate::flight) struct ContactLoad {
    pub(in crate::flight) factor: PressureFactor,
    slot: usize,
    local_arm: Vec3,
    arm: Vec3,
    force: Vec3,
    couple: Vec3,
}

impl ContactLoad {
    pub(in crate::flight) fn apply(&self, attitude: &mut Attitude, burn: &mut Burn<'_>) -> Vec3 {
        let force = attitude.basis.local(self.force);
        let part = &mut attitude.parts[self.slot];
        part.force = part.force + force;
        part.torque = part.torque + self.local_arm.cross(force) + attitude.basis.local(self.couple);
        let total = burn.direction * burn.force + self.force;
        burn.force = total.len();
        if burn.force > 0. {
            burn.direction = total * burn.force.recip();
        }
        self.arm.cross(self.force) + self.couple
    }
}

// Two axial pads share one relative spring. Set the strength by reduced
// mass so similar approaches have comparable duration and indentation.
const OMEGA: f64 = 80.;
const DAMPING_RATE: f64 = 8. * OMEGA;
const RISE: f64 = 0.0005;
const CRUISE: f64 = CONTROL_DT / 20.;
const SLIP_DISTANCE: f64 = 5e-6;
// During a pulse the pressure integral can represent partial coverage.
// Allow up to two millimetres of height change from a tilting cap.
// First contact still has to produce a flat four-point patch.
const MAX_RIM_RISE: f64 = 0.002;
// After capture, compare both face axes and their bisector with the
// previous disk normal. Reapplying the tighter entry test to each axis
// can drop a loaded, tilting disk well below the rim rise limit.
const TRACK_ALIGNMENT: f64 = 0.99999;
const CLEARANCE: f64 = 0.025;
pub(super) const ENTRY_SPIN: f64 = 0.02;
pub(super) const STEP: f64 = CONTROL_DT / 64.;
// The fastest local damping time is 0.25 ms. Large stacks can carry
// axial waves for much longer than a nominal collision duration.
const MAX_LOCAL_RATE: f64 = 4000.;

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(in crate::flight) struct Compression {
    pub(super) bodies: [usize; 2],
    pub(super) features: [ContactFeature; 2],
    normal: Vec3,
    count: usize,
    primary: Body,
    topology: [Option<u64>; 2],
    stiffness: f64,
    damper: f64,
    step_limit: f64,
    offset_rate: Vec3,
    cruise_step: f64,
    // Energy still compressed between the two skins. On a handoff
    // that removes this spring it must leave with the contact.
    pub(super) stored: f64,
}

// Treat the disk as parallel elastic fibres. With uniform pressure
// density per metre of compression, depth at a point is (x+z*q)₊,
// q in [-1,1] along the tilt toward the closing rim. Its first two
// moments determine both the line of action and the stored energy.
// Use a single force at that line in the structural solves.
impl encounter::Disk {
    // Return the shared arm, signed RMS compression (negative inside),
    // and its derivative w.r.t. translation along the common normal.
    fn pressure_center(&self) -> (Vec3, f64, f64) {
        let x = -self.gap;
        let z = self.radius * self.slope.len();
        if z <= 1e-12 || x <= -z {
            return (self.arm, self.gap - z, 1.);
        }
        let (mean, moment) = if x >= z {
            // Full disk. The mean of q² is 1/4.
            (x, 0.25 * z)
        } else {
            // Integrate 1, q, q² against 2 sqrt(1-q²) / π over the
            // compressed circular segment [-x/z, 1].
            let t = x / z;
            let s = (1. - t * t).sqrt();
            let arc = (-t).acos();
            let inv = std::f64::consts::FRAC_1_PI;
            let a = inv * (arc + t * s);
            let b = (2. / 3.) * inv * s * s * s;
            let c = 0.25 * inv * (arc - t * (1. - 2. * t * t) * s);
            (x * a + z * b, x * b + z * c)
        };
        let square = x * mean + z * moment;
        if square <= 1e-24 || mean <= 1e-12 {
            return (self.arm, 0., 1.);
        }
        let depth = square.sqrt();
        let offset = self.radius * self.radius * (moment / mean).clamp(0., 1.) / z;
        (self.arm - self.slope * offset, -depth, mean / depth)
    }
}

struct Face {
    bodies: [usize; 2],
    gap: f64,
    scale: f64,
    offset: Vec3,
    normal: Vec3,
    arms: [Vec3; 2],
    ports: [Port; 2],
    drift: f64,
    lateral: Vec3,
    slip: Vec3,
    spin: f64,
    twist: f64,
    lever: f64,
    wheel: [Vec3; 2],
}

impl Compression {
    fn same_pair(&self, world: &Flight) -> bool {
        world.body_count() == self.count
            && self
                .bodies
                .map(|id| world.ship(id).map(Flight::topology_revision))
                == self.topology
    }

    fn face(&self, world: &Flight, h: f64, min_dot: f64) -> Option<Face> {
        if !self.same_pair(world) {
            return None;
        }
        let views = self.bodies.map(|id| world.collider(id));
        let [a, b] = &views;
        let (left, x) = a.contact_piece(self.features[0])?;
        let (right, y) = b.contact_piece(self.features[1])?;
        let disk = encounter::cap_disk(
            left,
            right,
            Touch {
                time: 0.,
                normal: self.normal,
                arm_a: Vec3::ZERO,
                arm_b: Vec3::ZERO,
                penetration: 0.,
            },
            MAX_RIM_RISE,
            min_dot,
        )?;
        let n = disk.normal;
        let (center, gap, scale) = disk.pressure_center();
        // Use the last accepted migration rate to apply the mean
        // pressure near mid-step. Never extrapolate beyond the rim.
        let offset = center - disk.arm;
        let shift = self.offset_rate * (0.5 * h);
        let midpoint = offset + (shift - n * shift.dot(n));
        let arm = if midpoint.dot(midpoint) < disk.radius * disk.radius {
            disk.arm + midpoint
        } else {
            center
        };
        // Apply both forces on the same line at mid-step. A sliding
        // pair changes its centre separation by half a step of relative
        // motion by then. Contact acceleration is parallel to the force
        // and contributes no extra moment about the pair.
        let travel = (b.vel - a.vel) * (0.25 * h);
        let arms = [arm + travel, arm - (b.pos - a.pos) - travel];
        if disk.radius < 0.05 || disk.gap < -0.015 || n.dot(self.normal) < TRACK_ALIGNMENT {
            return None;
        }
        let ports = std::array::from_fn(|i| {
            let view = &views[i];
            let slot = [x, y][i];
            Port {
                slot,
                arm: view.props.center + view.basis.local(arms[i]) - view.hull.load_center(slot),
                axis: view.basis.local(if i == 0 { n * -1. } else { n }),
                couple: Vec3::ZERO,
            }
        });
        let relative = b.vel - a.vel + b.spin.cross(arms[1]) - a.spin.cross(arms[0]);
        let drift = relative.dot(n);
        let lateral = relative - n * drift;
        // Every other shape must be safely behind this common plane at
        // both ends of the substep. The moving frame may include a jet
        // ring or unpowered engines. Never silently omit a second support.
        for (i, body) in views.iter().enumerate() {
            if body.rest || body.gear.moving() {
                return None;
            }
            // Friction can turn the vehicle faster after capture. Limit
            // tilt over a full cruise interval to the cap tolerance and
            // leave half the clearance for motion of other fittings.
            let cruise = self.cruise_step.max(CRUISE);
            if (cruise > CRUISE || body.spin.len() > ENTRY_SPIN)
                && (body.spin.cross(n).len() * cruise * disk.radius > encounter::PATCH_GAP
                    || body.spin.len()
                        * cruise
                        * (arms[i].len() + body.hull.radius(body.props.center))
                        > CLEARANCE * 0.5)
            {
                return None;
            }
            let axis = if i == 0 { n } else { n * -1. };
            // Project a bounding sphere onto the contact normal in body
            // coordinates. Only fittings near the clearance plane need
            // their full orientation and exact support in world axes.
            let local = body.basis.local(axis);
            let plane = arms[i].dot(axis) + body.props.center.dot(local);
            for (index, solid) in body.hull.solids().iter().enumerate() {
                if index == self.features[i].index() || (solid.leg() && body.gear == Gear::Missing)
                {
                    continue;
                }
                let shape = body.hull.member_piece(solid, body.gear);
                let pose = body.hull.pose(solid.slot);
                let (center, radius) = shape.bounds();
                let piece = || placed(shape, pose, body.props.center, body.basis);
                if plane - pose.point(center).dot(local) > radius + CLEARANCE + 1e-9 {
                    debug_assert!((arms[i] - piece().support(axis)).dot(axis) >= CLEARANCE);
                    continue;
                }
                if (arms[i] - piece().support(axis)).dot(axis) < CLEARANCE {
                    return None;
                }
            }
        }
        let moving = relative + b.internal(y, arms[1]) - a.internal(x, arms[0]);
        let slip = moving - n * moving.dot(n);
        let spin = (b.spin - a.spin).dot(n);
        let twist = spin
            + ports[0].axis.dot(a.field.angular_rate(x))
            + ports[1].axis.dot(b.field.angular_rate(y));
        // A uniformly loaded circle has mean radius 2R/3. Only credit
        // the uniform part of the pressure across a tilted disk. A
        // partially engaged rim still has the moving point of friction.
        let tilt = disk.radius * disk.slope.len();
        let uniform = if tilt <= 1e-12 {
            1.
        } else if -disk.gap > tilt {
            1. + tilt / disk.gap
        } else {
            0.
        };
        let lever = (2. / 3.) * disk.radius * uniform;
        Some(Face {
            bodies: self.bodies,
            gap,
            scale,
            offset,
            normal: n,
            arms,
            ports,
            drift,
            lateral,
            slip,
            spin,
            twist,
            lever,
            wheel: std::array::from_fn(|i| {
                world.ship(self.bodies[i]).map_or(Vec3::ZERO, |ship| {
                    ship.attitude
                        .free_wheel(views[i].props.inertia, ship.sas(), ship.electricity())
                })
            }),
        })
    }

    fn eligible(&self, world: &Flight) -> bool {
        self.same_pair(world)
            && self.bodies.iter().all(|&id| {
                let Some(ship) = world.ship(id) else {
                    let d = world.piece(id);
                    return d.body == self.primary && d.collider().thrust == 0.;
                };
                ship.status == Status::Flying
                    && ship.body == self.primary
                    && ship.main_thrust() == 0.
                    && ship.pack_force == Vec3::ZERO
                    && !ship.autopilot
                    // Automatic trim remains part of the vehicle step. A
                    // requested translation or jet manoeuvre ends the pulse.
                    && !ship.reaction.busy()
                    && !(ship.rcs() && ship.attitude.axes != Vec3::ZERO)
                    && ship.hold == Hold::Inertial
                    && !ship.ground.transmitting
                    && ship.arc().local.r.len() > ship.body.clear_radius(1000.) + 1000.
            })
    }
}

impl Flight {
    // Even a small residual impulse below the transmission threshold
    // continues to decay at each accepted epoch.
    pub(super) fn no_coast_transients(&self) -> bool {
        self.coast.is_some()
            && self.pack_force == Vec3::ZERO
            && self.crew.strain == 0.
            && self.stress.cabin_g == 0.
            && self.stress.flex == 0.
            && self.drives.is_empty()
            && self
                .ground
                .pending
                .iter()
                .all(|p| p.force == Vec3::ZERO && p.torque == Vec3::ZERO)
    }

    /// In addition to quiet_in_vacuum and a clear orbit, require no
    /// timers, stored charge or moving controls. Keep a margin above
    /// terrain and both navigation switches to preserve hysteresis.
    /// Callers still have to check for encounters with other bodies.
    pub(super) fn passive_coast(&self, dt: f64) -> bool {
        self.passive_coast_above(dt, 0.)
    }

    pub(super) fn passive_coast_above(&self, dt: f64, warp_floor: f64) -> bool {
        self.no_coast_transients()
            && self.display_group().instances.iter().all(|p| {
                let s = p.part.spec();
                s.thrust == 0.
                    && s.capacity == 0.
                    && s.drain == 0.
                    && s.solar == 0.
                    && s.generator == 0.
                    && !s.fins
                    && !s.control_surface
            })
            && self.clear_of_switches(dt, warp_floor)
    }

    pub(super) fn clear_of_switches(&self, dt: f64, warp_floor: f64) -> bool {
        self.arc()
            .clear_through(2_000., self.body.navball_altitudes().1.max(warp_floor), dt)
    }
}

impl Workspace {
    pub(super) fn start_compression(&mut self, world: &mut Flight) -> bool {
        if self.contacts.len() != 4 {
            return false;
        }
        let c = &self.contacts[0];
        let closing = -c.before.dot(c.hit.normal);
        if world.manifold.handoff.is_some()
            || (self.reserved.is_some() && c.ids[0] == 0)
            || !(CLOSING..=HARDWARE.cushion).contains(&closing)
            || self
                .contacts
                .iter()
                .any(|p| p.ids != c.ids || p.features != c.features)
        {
            return false;
        }
        let [a, b] = c.ids.map(|id| world.collider(id));
        if a.spin.len() > ENTRY_SPIN || b.spin.len() > ENTRY_SPIN {
            return false;
        }
        // With no ship in the pair, neither side has passed the
        // pilot's free-flight test. Keep atmosphere and terrain on
        // the general contact path.
        if world.ship(c.ids[0]).is_none()
            && [&a, &b].iter().any(|v| {
                (v.pos - v.body.position(world.time)).len() <= v.body.clear_radius(1000.) + 1000.
            })
        {
            return false;
        }
        let reduced = (a.props.mass.recip() + b.props.mass.recip()).recip();
        let mut pulse = Compression {
            features: c.features,
            normal: c.hit.normal,
            bodies: c.ids,
            count: world.body_count(),
            primary: a.body,
            topology: c
                .ids
                .map(|id| world.ship(id).map(Flight::topology_revision)),
            stiffness: reduced * OMEGA * OMEGA,
            damper: reduced * DAMPING_RATE,
            step_limit: CRUISE,
            offset_rate: Vec3::ZERO,
            cruise_step: CRUISE,
            stored: 0.,
        };
        if !pulse.eligible(world)
            || pulse.bodies.iter().any(|&id| {
                world
                    .ship(id)
                    .is_some_and(|s| s.attitude.axes != Vec3::ZERO || s.stress.damage >= 1.)
            })
        {
            return false;
        }
        let Some(face) = pulse.face(world, 0., encounter::CAP_ALIGNMENT) else {
            return false;
        };
        // Keep the allowance for gentle rendezvous. For faster approaches
        // admit slip and twist inside the friction cone. The coupled solve
        // still limits the actual shear impulse and can keep sliding.
        let slip_limit = (HARDWARE.grip * -face.drift).max(0.02);
        if face.gap.abs() > 1e-6 || face.drift >= -CLOSING || face.slip_speed() > slip_limit {
            return false;
        }
        // The whole-vehicle damping scale can reverse the light
        // surface twice before its first elastic wave reaches a tank.
        // Bound the initial rate by the two local point masses, using
        // each member's actual rotation arm and current fill.
        let mut inverse = 0.;
        for (i, port) in face.ports.into_iter().enumerate() {
            let id = pulse.bodies[i];
            inverse += if let Some(ship) = world.ship(id) {
                let row = ship.physical_row();
                ship.structure
                    .surface_inverse_mass(row, ship.stages[row].loads[port.slot], port)
            } else if let Some(m) = world.piece(id).surface_inverse_mass(port) {
                m
            } else {
                return false;
            };
        }
        pulse.damper = pulse.damper.min(MAX_LOCAL_RATE / inverse);
        // If a nominal damping time carries the faces less than the rise
        // distance, the pressure can stay nonlinear for the whole pulse.
        // Resolve the ramp even when there is almost no lateral slip.
        let cap = if closing < RISE * DAMPING_RATE {
            CONTROL_DT / 40.
        } else if face.slip_speed() * LARGE_FRAME_STEP <= SLIP_DISTANCE
            && c.ids
                .iter()
                .all(|&id| world.ship(id).is_some_and(Flight::large_frame))
        {
            LARGE_FRAME_STEP
        } else {
            CRUISE
        };
        // Aim for 5 µm of lateral travel in a slow approach. At higher
        // speeds let the measured compression error refine the step. The
        // contact arms already include the mean lateral motion.
        pulse.cruise_step = (SLIP_DISTANCE / face.slip.len()).clamp(STEP, cap);
        let event = Collision {
            time: world.time,
            bodies: c.ids,
            parts: [a.hull.member(c.slots[0]).0, b.hull.member(c.slots[1]).0],
            position: a.pos + face.arms[0],
            closing_speed: closing,
            impulse: Vec3::ZERO,
            dissipated: 0.,
        };
        // Verify at first touch that both assemblies support the linear
        // tangent and have no conflicting wall or pending load.
        let Some(plan) = pulse.plan(world, &face, STEP, &mut self.factors) else {
            return false;
        };
        match self.neighbours(world, &pulse, &plan, STEP) {
            Neighbours::Clear => (),
            Neighbours::Blocked => return false,
            Neighbours::Check => {
                let mut trial = self.snapshot(world);
                let clear = pulse.advance(
                    &mut trial,
                    world.time + STEP,
                    &plan,
                    self.reserved.is_some(),
                ) && self.clear_pass(world, &trial, &pulse);
                self.trial = Some(trial);
                if !clear {
                    return false;
                }
            }
        }
        // A first-touch stop must invalidate both orbital previews even
        // though the velocity change belongs to the following interval.
        for id in pulse.bodies {
            if let Some(ship) = world.ship_mut(id) {
                ship.displace(Vec3::ZERO);
            } else {
                world.piece_mut(id).displace(Vec3::ZERO);
            }
        }
        world.last_collision = Some(event);
        self.starts.push(event);
        world.collision_count += 1;
        world.compression = Some(pulse);
        world.manifold.clear();
        self.index.invalidate();
        self.loaded.clear();
        self.pressures.clear();
        true
    }
}

struct Plan {
    loads: [ContactLoad; 2],
    normal_force: f64,
    end: f64,
    loss: f64,
}

impl Face {
    fn slip_speed(&self) -> f64 {
        (self.slip.dot(self.slip) + (self.twist * self.lever).powi(2)).sqrt()
    }

    fn response<const N: usize>(
        &self,
        world: &Flight,
        side: usize,
        ports: [Port; N],
        h: f64,
        factor: &mut PressureFactor,
    ) -> Option<Mobility<N>> {
        let id = self.bodies[side];
        if let Some(ship) = world.ship(id) {
            let row = ship.physical_row();
            ship.structure.surface_response(
                row,
                &ship.stages[row].loads,
                ports,
                h,
                self.wheel[side],
                factor,
            )
        } else {
            world.piece(id).surface_response(ports, h, factor)
        }
    }
}

impl Compression {
    fn plan(
        &self,
        world: &Flight,
        face: &Face,
        h: f64,
        factors: &mut [PressureFactor; 2],
    ) -> Option<Plan> {
        // Linearize the depth about this face. A metre at its pressure
        // centre changes the RMS depth by 'scale' metres. Transform
        // stiffness and damping with the square to preserve work.
        let weight = face.scale * face.scale;
        let pad = Pad {
            gap: face.gap / face.scale,
            drift: face.drift * h,
            stiffness: self.stiffness * weight,
            damping_rate: self.damper * weight / h,
            rise: RISE / face.scale,
        };
        let speed = face.slip_speed();
        let [a, b] = face.ports;
        let (pressure, slide, couple) = if speed < 1e-7 {
            let left = face.response(world, 0, [a], h, &mut factors[0])?;
            let right = face.response(world, 1, [b], h, &mut factors[1])?;
            let [pressure] = left.couple(right, [pad])?;
            (pressure, Vec3::ZERO, Vec3::ZERO)
        } else {
            // Slide and twist share a single Coulomb limit. The combined
            // unit direction gives |F|² + (torque/lever)² <= (grip N)².
            // Project both velocities and scatter the same two loads.
            let axis = face.slip * speed.recip();
            let moment = face.lever * (face.twist * face.lever / speed);
            let ta = Port {
                axis: world.collider(self.bodies[0]).basis.local(axis * -1.),
                couple: a.axis * moment,
                ..a
            };
            let tb = Port {
                axis: world.collider(self.bodies[1]).basis.local(axis),
                couple: b.axis * moment,
                ..b
            };
            let left = face.response(world, 0, [a, ta], h, &mut factors[0])?;
            let right = face.response(world, 1, [b, tb], h, &mut factors[1])?;
            let bulk = face.lateral.dot(axis) + face.spin * moment;
            let (pressure, shear) = left.friction(right, pad, h * bulk, HARDWARE.grip)?;
            (pressure, axis * shear, face.normal * (moment * shear))
        };
        let force = face.normal * pressure.force + slide;
        Some(Plan {
            loads: std::array::from_fn(|i| ContactLoad {
                factor: factors[i].clone(),
                slot: face.ports[i].slot,
                local_arm: face.ports[i].arm,
                arm: face.arms[i],
                force: if i == 0 { force * -1. } else { force },
                couple: if i == 0 { couple * -1. } else { couple },
            }),
            normal_force: pressure.force,
            end: pressure.end * face.scale,
            loss: pressure.loss,
        })
    }
}

impl Compression {
    /// No trial publishes just one side of the load. Uninvolved pilots
    /// still get their control, power, fuel and contact boundaries.
    fn advance(&self, trial: &mut Flight, end: f64, plan: &Plan, reserved: bool) -> bool {
        let load = |id| {
            self.bodies
                .iter()
                .position(|&i| i == id)
                .map(|i| &plan.loads[i])
        };
        let ships = trial.companions.len() + 1;
        // advance_apart has already integrated a clear pilot's controls
        // and motion to the end of the tick. Only move its shared clock.
        if reserved {
            debug_assert!(ships == 1 && !self.bodies.contains(&0));
            trial.time = end;
        }
        for id in usize::from(reserved)..ships {
            let ship = trial.ship_mut(id).unwrap();
            let body = ship.body;
            let status = ship.status;
            let mut stop = end;
            let step = match load(id) {
                Some(l) => VehicleStep::Contact(end, l),
                None => VehicleStep::Sweep(&mut stop),
            };
            ship.advance_loaded(step, None);
            if ship.time != end
                || stop != end
                || ship.body != body
                || ship.status != status
                || (id != 0 && !ship.debris.is_empty())
            {
                return false;
            }
        }
        if !self.same_pair(trial) {
            return false;
        }
        for (i, d) in trial.debris.iter_mut().enumerate() {
            let body = d.body;
            d.step_loaded(end, &trial.terrain, load(ships + i));
            if d.time != end || d.body != body {
                return false;
            }
        }
        true
    }
}

// A private trial keeps the pressure pair and any pilot still
// advancing controls. Public slots and epochs survive an early exit.
struct Reservation {
    paths: [PilotPath; 2],
    pilot: Option<PilotPath>,
    pieces: [Option<usize>; 2],
}

impl PilotPath {
    // Triangle inequality relative to the certified tangent. Include
    // accumulated drift, free motion and the full planned change in speed.
    fn covers(&self, world: &Flight, id: usize, h: f64, force: f64) -> bool {
        let body = world.collider(id);
        let track = Track::new(id, &body, world.time, h);
        let delta = body.pos - self.pos - self.vel * (world.time - self.start);
        let drift = (body.vel - self.vel).len() * h;
        let load = h * h * force / body.props.mass;
        delta.len() + drift + track.radius + load + encounter::SUPPORT_BAND <= self.radius
    }
}

// Bounding spheres are deliberately loose on long vehicles. Keep the
// second test on the actual unpublished motion, including the load.
enum Neighbours {
    Clear,
    Check,
    Blocked,
}

impl Workspace {
    /// Test the whole fleet, including two bystanders approaching one
    /// another. An uncertain third contact belongs to the ordinary solver.
    fn neighbours(
        &mut self,
        world: &Flight,
        pulse: &Compression,
        plan: &Plan,
        h: f64,
    ) -> Neighbours {
        if pulse.count == 2 {
            return Neighbours::Clear;
        }
        if !world.supports.is_empty() || world.eva().is_some() {
            return Neighbours::Blocked;
        }
        self.build_tracks(world, h);
        // Track already encloses all orientations and free acceleration.
        // Expand both tangent paths by a full step at the planned change
        // of velocity before asking if a third hull can reach either.
        let force = plan.loads[0].force.len();
        for track in &mut self.tracks {
            if pulse.bodies.contains(&track.id) {
                let pad =
                    h * h * force / world.collider(track.id).props.mass + encounter::SUPPORT_BAND;
                track.expand(pad);
            }
        }
        self.broad_phase(h);
        if self.pairs.iter().all(|&ids| ids == pulse.bodies) {
            return Neighbours::Clear;
        }
        // A reserved pilot has no intermediate poses. Stay on the
        // ordinary solver near ground, moving gear or a powered turn.
        for &ids in &self.pairs {
            if ids == pulse.bodies {
                continue;
            }
            for id in ids {
                if id == 0 && self.reserved.is_some() {
                    return Neighbours::Blocked;
                }
                let v = world.collider(id);
                if v.body != pulse.primary
                    || v.rest
                    || v.thrust > 0.
                    || v.gear.moving()
                    || v.spin.len() * h > 0.12
                    || (v.pos - v.body.position(world.time)).len()
                        <= v.body.clear_radius(1000.) + 1000.
                {
                    return Neighbours::Blocked;
                }
            }
        }
        Neighbours::Check
    }

    // Use the same swept shape bounds as first(). Treat any possible
    // third contact as a handoff, before either participant advances.
    // Never overwrite the original contact patch on a rejected trial.
    fn clear_pass(&mut self, start: &Flight, end: &Flight, pulse: &Compression) -> bool {
        let dt = end.time - start.time;
        self.reset_proxies(start);
        for i in 0..self.pairs.len() {
            let ids = self.pairs[i];
            if ids == pulse.bodies {
                continue;
            }
            for id in ids {
                if start.ship(id).map(Flight::topology_revision)
                    != end.ship(id).map(Flight::topology_revision)
                {
                    return false;
                }
                self.proxy(id, start, end, dt);
                let sweep = &self.sweeps[id];
                if sweep.unloads || sweep.projected {
                    return false;
                }
            }
            let [a, b] = ids;
            let left = &self.sweeps[a];
            let right = &self.sweeps[b];
            let d = start.collider(b).pos - start.collider(a).pos;
            let sag = (right.drift - left.drift).len() * dt * 0.25;
            let jump = left.flex_jump + right.flex_jump;
            for x in &self.solids[left.solids.clone()] {
                for y in &self.solids[right.solids.clone()] {
                    let delta = d + (y.center - x.center);
                    let v = y.path.velocity - x.path.velocity;
                    let error = sag + x.sag + y.sag + jump;
                    if x.overlaps(y, delta, v, dt, error) {
                        // Two parallel stacks may be clear on a diagonal
                        // even if all three world axes overlap.
                        let travel = (v.len() + x.rotation_speed + y.rotation_speed) * dt + error;
                        if !x.path.piece.bounds_separate(y.path.piece, delta, travel) {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    // Bound the two active trajectories for up to one control tick.
    // The extra metre only determines when to try this optimization.
    // Every pressure trial must stay inside the reserved paths.
    fn reserve_coasts(
        &mut self,
        world: &Flight,
        pulse: &Compression,
        target: f64,
    ) -> Option<Reservation> {
        let dt = target - world.time;
        let pieces = match world.companions.len() {
            0 => pulse.bodies.map(|id| id.checked_sub(1)),
            n if pulse.bodies[0] == 0 && pulse.bodies[1] <= n => [None; 2],
            _ => return None,
        };
        let observer = pieces[0].is_some() && self.reserved.is_none();
        if pulse.count < 4 + usize::from(pieces[0].is_some())
            || world.status == Status::Pad
            || world.body != pulse.primary
            // Even a short first interval can require copying an entire
            // formation. Keep the old cutoff for loose parts alone.
            || dt <= STEP && world.companions.is_empty()
            || dt > CONTROL_DT + 1e-9
            || world
                .target
                .is_some_and(|i| i != TargetSlot::Debris(0) || pieces != [None, Some(0)])
            || world.rupture_count() > 0
            || !world.supports.is_empty()
            || world.eva().is_some()
            || world.has_docks()
            || world.companions.iter().enumerate().any(|(slot, ship)| {
                slot + 1 != pulse.bodies[1]
                    && (ship.body != pulse.primary || !ship.quiet_in_vacuum())
            })
            || !world.debris.iter().enumerate().all(|(i, d)| {
                pieces.contains(&Some(i)) || d.body == pulse.primary && d.coasts_through(dt)
            })
        {
            return None;
        }
        self.build_tracks(world, dt);
        // A single moving primary cancels in relative position. Until
        // the certified horizon, gravity cannot exceed surface gravity.
        let sag = 0.5 * dt * dt * pulse.primary.mu() / pulse.primary.radius().powi(2);
        for t in &mut self.tracks {
            if t.id != 0
                && !pulse.bodies.contains(&t.id)
                && let Some(ship) = world.companions.get(t.id - 1)
            {
                let radius = ship.coast_radius_through(dt)?;
                t.expand((radius - t.radius).max(0.));
            }
            t.expand(if pulse.bodies.contains(&t.id) || (observer && t.id == 0) {
                1.
            } else {
                sag + encounter::SUPPORT_BAND
            });
        }
        let path = |i: usize| {
            let t = &self.tracks[i];
            debug_assert_eq!(t.id, i);
            PilotPath {
                start: world.time,
                pos: t.pos,
                vel: t.vel,
                radius: t.radius,
            }
        };
        let paths = pulse.bodies.map(path);
        let pilot = observer.then(|| path(0));
        self.broad_phase(dt);
        self.pairs
            .iter()
            .all(|&ids| ids == pulse.bodies)
            .then_some(Reservation {
                paths,
                pilot,
                pieces,
            })
    }

    pub(super) fn compress(&mut self, world: &mut Flight, pulse: Compression, target: f64) -> bool {
        if !pulse.eligible(world) {
            return false;
        }
        if let Some(guard) = self.reserve_coasts(world, &pulse, target) {
            // With multiple companions only a pilot/ship pair can be
            // reserved. Its partner always occupies private slot one.
            let mut ships = Vec::new();
            if world.companions.len() > 1 {
                ships = std::mem::take(&mut world.companions);
                std::mem::swap(&mut self.local_ship, &mut world.companions);
                world
                    .companions
                    .push(ships.swap_remove(pulse.bodies[1] - 1));
            }
            // Remove the quiet tail without cloning it through every trial.
            // Take higher slots first so lower indices remain valid.
            let mut distant = std::mem::take(&mut world.debris);
            std::mem::swap(&mut self.local_piece, &mut world.debris);
            debug_assert!(world.debris.is_empty());
            for &i in guard.pieces.iter().rev().flatten() {
                world.debris.push(distant.swap_remove(i));
            }
            world.debris.reverse();
            let taken = world.debris.len();
            let count = world.body_count();
            std::mem::swap(&mut self.trial, &mut self.spare);
            let start = world.time;
            let mut live: Vec<_> = ships
                .iter_mut()
                .filter(|ship| !ship.passive_coast(target - start))
                .collect();
            let mut current = Compression {
                count,
                bodies: [count - 2, count - 1],
                ..pulse
            };
            loop {
                if !self.interval(world, current, target, Some(&guard)) {
                    // Retry the unaccepted interval with all bodies visible.
                    if world.time > start {
                        world.compression = Some(current);
                    }
                    break;
                }
                // Run ordinary systems and power at precisely the accepted
                // epochs, without including bystanders in rejected trials.
                for ship in &mut live {
                    ship.advance_quiet(world.time, true);
                }
                if world.time == target || world.body_count() != count || world.rupture_count() > 0
                {
                    break;
                }
                let Some(next) = world.compression else {
                    break;
                };
                if !next.eligible(world) {
                    break;
                }
                current = next;
                world.compression = None;
            }
            std::mem::swap(&mut self.trial, &mut self.spare);
            if world.time > start {
                // Rejoin at the accepted epoch even on early release or
                // a rejected interval. Keep the original conic epoch.
                for ship in &mut ships {
                    if ship.time < world.time {
                        ship.advance_quiet(world.time, true);
                    }
                }
                let origin = pulse.primary.center(world.time);
                for d in &mut distant {
                    self.stats.direct +=
                        usize::from(d.finish_coast(world.time, origin, &world.terrain));
                }
            }
            // Undo swap_remove. A just-created fragment must follow all
            // original slots and must not fly the preceding interval.
            for (&i, d) in guard
                .pieces
                .iter()
                .flatten()
                .zip(world.debris.drain(..taken))
            {
                let last = distant.len();
                distant.push(d);
                distant.swap(i, last);
            }
            distant.append(&mut world.debris);
            self.local_piece = std::mem::take(&mut world.debris);
            world.debris = distant;
            if !ships.is_empty() {
                let last = ships.len();
                ships.push(world.companions.pop().unwrap());
                ships.swap(pulse.bodies[1] - 1, last);
                self.local_ship = std::mem::replace(&mut world.companions, ships);
            }
            if let Some(next) = &mut world.compression {
                next.count = pulse.count;
                next.bodies = pulse.bodies;
            }
            if world.time > start {
                return true;
            }
        }
        self.interval(world, pulse, target, None)
    }

    /// Accept one finite interval or discard the trial in full. The
    /// command clock and any pending release always get the next turn.
    fn interval(
        &mut self,
        world: &mut Flight,
        pulse: Compression,
        target: f64,
        guard: Option<&Reservation>,
    ) -> bool {
        // Resolve the pressure rise on the local masses first. On two
        // large, nearly axial frames, resolve the first 1.5 damping
        // times at 9600 Hz, then let measured gap error set the rate.
        // Growth is capped at twofold and every trial checks the actual
        // deformed gap. Keep the finer ramp for slow and sliding impacts.
        let age = world.time - world.last_collision.expect("coupled impact").time;
        let step = if pulse.cruise_step > CRUISE {
            if age < 1.5 / MAX_LOCAL_RATE {
                CONTROL_DT / 160.
            } else {
                pulse.cruise_step
            }
        } else if age < 2. / MAX_LOCAL_RATE {
            CONTROL_DT / 384.
        } else if age < 12. / MAX_LOCAL_RATE {
            CONTROL_DT / 56.
        } else {
            pulse.cruise_step
        };
        let step = step.min(pulse.step_limit);
        // Absorb round-off at a command boundary without adding a
        // vanishing step or exceeding the structural integration limit.
        let slop = (128. * f64::EPSILON * target.abs().max(1.)).min(step * 0.01);
        let mut end = if target - world.time <= step + slop {
            target
        } else {
            world.time + step
        };
        for _ in 0..8 {
            let h = end - world.time;
            if h <= 0. {
                return false;
            }
            let Some(face) = pulse.face(world, h, TRACK_ALIGNMENT) else {
                return false;
            };
            let Some(plan) = pulse.plan(world, &face, h, &mut self.factors) else {
                return false;
            };
            let check = if let Some(guard) = guard {
                if guard
                    .pilot
                    .as_ref()
                    .is_some_and(|p| !p.covers(world, 0, h, 0.))
                {
                    return false;
                }
                for (side, path) in guard.paths.iter().enumerate() {
                    if !path.covers(world, pulse.bodies[side], h, plan.loads[side].force.len()) {
                        return false;
                    }
                }
                false
            } else {
                match self.neighbours(world, &pulse, &plan, h) {
                    Neighbours::Blocked => return false,
                    Neighbours::Clear => false,
                    Neighbours::Check => true,
                }
            };
            let mut trial = self.snapshot(world);
            if !pulse.advance(&mut trial, end, &plan, self.reserved.is_some())
                || check && !self.clear_pass(world, &trial, &pulse)
            {
                self.trial = Some(trial);
                return false;
            }
            let Some(after) = pulse.face(&trial, 0., TRACK_ALIGNMENT) else {
                self.trial = Some(trial);
                return false;
            };
            // The contact area can shrink rapidly as a tilted rim
            // unloads. This linearization has a quadratic local gap
            // error. Reuse its estimate on the next step, including
            // when a controller deadline truncated the current one.
            let error = (after.gap.min(0.) - plan.end.min(0.)).abs();
            let tolerance = 2e-7;
            let ratio = 0.8 * (tolerance / error).sqrt();
            let next = (h * ratio.max(0.15)).min(2. * step);
            if error > tolerance {
                self.trial = Some(trial);
                self.stats.refinements += 1;
                end = world.time + next;
                continue;
            };
            let stresses = |w: &Flight| {
                // A loose single part has no vibration or joint losses.
                pulse.bodies.map(|id| {
                    w.ship(id).map_or_else(
                        || w.piece(id).stress().unwrap_or_default(),
                        |s| s.stress.clone(),
                    )
                })
            };
            let [left, right] = stresses(&trial);
            let [old_left, old_right] = stresses(world);
            let hit = trial.last_collision.as_mut().unwrap();
            hit.impulse = hit.impulse + plan.loads[1].force * h;
            let internal = |old: Stress, new: &Stress| {
                new.damping_loss + (new.plastic_energy - old.plastic_energy).max(0.)
            };
            hit.dissipated += plan.loss + internal(old_left, &left) + internal(old_right, &right);
            if after.gap < 0. || (after.gap < 1e-6 && after.drift < 0.) {
                trial.compression = Some(Compression {
                    // Track the turning disk. Comparing every later pose
                    // with the entry normal can release an engaged rim.
                    normal: after.normal,
                    step_limit: next,
                    offset_rate: (after.offset - face.offset) * h.recip(),
                    stored: 0.5 * pulse.stiffness * after.gap.min(0.).powi(2),
                    ..pulse
                });
            }
            std::mem::swap(world, trial.as_mut());
            self.trial = Some(trial);
            self.stats.coupled_steps += 1;
            self.stats.coupled_peak_force = self.stats.coupled_peak_force.max(plan.normal_force);
            self.stats.coupled_peak_ratio = self
                .stats
                .coupled_peak_ratio
                .max(left.utilization)
                .max(right.utilization);
            world.commit_piece_cuts();
            return true;
        }
        false
    }
}

#[cfg(test)]
#[path = "tilted_caps.rs"]
mod tilted_caps;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t04_tilting_caps_need_a_flat_entry_and_stay_within_the_rim_limit() {
        let touch = Touch {
            time: 0.,
            normal: Vec3::X,
            arm_a: Vec3::X * 0.5,
            arm_b: Vec3::X * -0.5,
            penetration: 0.,
        };
        // Both cap centres are at the origin. On the small disk the
        // first tilt lifts the rim by 0.12 mm, below even PATCH_GAP.
        let cap = |axis: Vec3, radius| encounter::Path {
            piece: encounter::Piece::tapered(Vec3::ZERO, axis, 1., radius, radius),
            center: axis * -0.5,
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
        };
        for (radius, tilt, keep) in [
            (0.06, 0.002, true),
            (1.2, 0.002, false),
            (0.06, 0.005, false),
        ] {
            let a = cap(Vec3::X, radius);
            let b = cap(Vec3::new(-1., tilt, 0.).normalized(), radius);
            assert_eq!(encounter::patch(a, b, touch).count(), 1);
            let disk = encounter::cap_disk(a, b, touch, MAX_RIM_RISE, TRACK_ALIGNMENT);
            assert_eq!(disk.is_some(), keep);
        }
    }

    fn fleet(slot: usize) -> Flight {
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let probe = Craft::decode("KSP7 0 PaWa").unwrap();
        let mut f = Flight::formation(&tank, Site::Orbit).unwrap();
        f.set_sas(false);
        for (i, craft) in [&tank, &tank, &tank, &probe].into_iter().enumerate() {
            let mut other = Flight::formation(craft, Site::Orbit).unwrap();
            other.set_sas(false);
            other.pos = f.pos + Vec3::Z * (500. * i as f64);
            f.companions.push(other.into());
        }
        let other = &mut f.companions[0];
        other.attitude.basis.nose = Vec3::X * -1.;
        other.attitude.basis.right = Vec3::Y;
        let span = f.collider(0).reach(Vec3::X) + f.collider(1).reach(Vec3::X * -1.);
        f.companions[0].pos = f.pos + Vec3::X * (span + 0.001);
        f.companions[0].vel = f.vel - Vec3::X * 0.5;
        f.companions.swap(0, slot);
        f.time_warp_to(0.1, 1.);
        assert_eq!(f.compression.unwrap().bodies, [0, slot + 1]);
        f
    }

    #[test]
    fn t04_quiet_ships_keep_live_system_epochs_and_slots() {
        for slot in [0, 2, 3] {
            let mut f = fleet(slot);
            // The probe loses power halfway through the control tick.
            let probe = if slot == 3 { 0 } else { 3 };
            assert!(!f.companions[probe].passive_coast(CONTROL_DT));
            assert!(f.companions[1].passive_coast(CONTROL_DT));
            // Keep one tank passive. The other carries a small impulse
            // below the transmission threshold, a recovering crew meter
            // or an interrupted conic. Match every substep in those cases.
            let other = if slot == 2 { 0 } else { 2 };
            let tank = &mut f.companions[other];
            assert!(tank.passive_coast(CONTROL_DT));
            match slot {
                0 => tank.ground.pending[0].torque = Vec3::Y * 1e-12,
                2 => tank.crew.strain = 0.1,
                _ => tank.coast = None,
            }
            assert!(tank.quiet_in_vacuum() && !tank.passive_coast(CONTROL_DT));
            let e = f.companions[probe].electricity();
            let drain = e.charge / e.demand - 0.5 * CONTROL_DT;
            f.companions[probe].spend(e, 0., drain);
            assert!(f.companions[probe].has_control());
            let mut reference = f.clone();
            let mut fast = Workspace::default();
            let mut full = Workspace::default();
            let end = f.time + CONTROL_DT;
            let pressure = f.compression.take().unwrap();
            assert!(fast.reserve_coasts(&f, &pressure, end).is_some());
            assert!(fast.compress(&mut f, pressure, end));
            assert_eq!(f.time, end);
            assert!(!f.companions[probe].has_control());
            while reference.time < end {
                let pressure = reference.compression.take().unwrap();
                assert!(full.interval(&mut reference, pressure, end, None));
            }
            assert!(fast.stats.coupled_steps > 1);
            assert_eq!(fast.stats.coupled_steps, full.stats.coupled_steps);
            assert_eq!(f.companions.len(), reference.companions.len());
            for (s, r) in f.ships().zip(reference.ships()) {
                assert_eq!(s.time, end);
                assert!(bincode::serialize(s).unwrap() == bincode::serialize(r).unwrap());
            }
        }
    }

    #[test]
    fn t04_a_remote_pair_can_interrupt_a_rebound() {
        let mut f = fleet(0);
        let start = f.time;
        let mut w = Workspace::default();
        let reserve = |w: &mut Workspace, f: &Flight| {
            w.reserve_coasts(f, f.compression.as_ref().unwrap(), start + CONTROL_DT)
        };
        assert!(reserve(&mut w, &f).is_some());
        f.companions[3].steer(1., 0., 0.);
        assert!(reserve(&mut w, &f).is_none());
        f.companions[3].steer(0., 0., 0.);
        assert!(reserve(&mut w, &f).is_some());

        let span = f.collider(2).reach(Vec3::X) + f.collider(3).reach(Vec3::X * -1.);
        f.companions[2].pos = f.companions[1].pos + Vec3::X * (span + 4.);
        f.companions[2].vel = f.companions[1].vel - Vec3::X * 1000.;
        f.companions[2].displace(Vec3::ZERO);
        assert!(reserve(&mut w, &f).is_none());
        f.step(CONTROL_DT);
        let hit = f
            .collision_starts()
            .iter()
            .find(|h| h.bodies == [2, 3])
            .unwrap();
        assert!((hit.time - start - 0.004).abs() < 1e-6);
        assert!(f.encounters.coupled_steps > 0 && !f.encounters.limited);
        assert!(f.ships().all(|s| s.time == f.time));
    }
}
