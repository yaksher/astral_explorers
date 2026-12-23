//! A nearly coaxial, isolated pair can exchange compression over real
//! time. The contact disk and both frame responses are recomputed from
//! the last accepted state. Other impacts keep the general patch solver.
use super::*;
use crate::craft::structure::{Mobility, Pad, Port};

/// The frame sees the same mean force as the trajectory and attitude.
/// These forces consume neither fuel nor a second residual pulse.
pub(in crate::flight) struct ContactLoad {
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
pub(super) const STEP: f64 = CONTROL_DT / 64.;
// The fastest local damping time is 0.25 ms. Large stacks can carry
// axial waves for much longer than a nominal collision duration.
const MAX_LOCAL_RATE: f64 = 4000.;

#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct Compression {
    pub(super) features: [u32; 2],
    normal: Vec3,
    topology: u64,
    companion: Option<u64>,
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
        world.body_count() == 2
            && world.topology == self.topology
            && world.ship(1).map(Flight::topology_revision) == self.companion
    }

    fn face(&self, world: &Flight, h: f64) -> Option<Face> {
        if !self.same_pair(world) {
            return None;
        }
        let views = [world.collider(0), world.collider(1)];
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
        let arms = [arm, arm - (b.pos - a.pos)];
        if disk.radius < 0.05 || disk.gap < -0.015 || n.dot(self.normal) < 0.99999 {
            return None;
        }
        let ports = std::array::from_fn(|i| {
            let view = &views[i];
            let slot = [x, y][i];
            Port {
                slot,
                arm: view.props.center + view.basis.local(arms[i]) - view.hull.member(slot).1,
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
            if body.rest || body.gear.moving() || body.spin.len() > 0.02 {
                return None;
            }
            let axis = if i == 0 { n } else { n * -1. };
            for (index, solid) in body.hull.solids().iter().enumerate() {
                if index == (self.features[i] >> 8) as usize
                    || (solid.leg() && body.gear == Gear::Missing)
                {
                    continue;
                }
                let piece = placed(
                    body.hull.member_piece(solid, body.gear),
                    body.hull.pose(solid.slot),
                    body.props.center,
                    body.basis,
                );
                if (arms[i] - piece.support(axis)).dot(axis) < 0.025 {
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
                world.ship(i).map_or(Vec3::ZERO, |ship| {
                    ship.attitude
                        .free_wheel(views[i].props.inertia, ship.sas(), ship.electricity())
                })
            }),
        })
    }

    fn eligible(&self, world: &Flight) -> bool {
        self.same_pair(world)
            && world.ships().all(|ship| {
                ship.status == Status::Flying
                    && ship.body == world.body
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
            && world
                .debris
                .first()
                .is_none_or(|d| d.body == world.body && d.collider().thrust == 0.)
    }
}

impl Workspace {
    pub(super) fn start_compression(&mut self, world: &mut Flight) -> bool {
        if world.body_count() != 2 || self.contacts.len() != 4 {
            return false;
        }
        let c = &self.contacts[0];
        let closing = -c.before.dot(c.hit.normal);
        if self.interrupted.is_some()
            || c.ids != [0, 1]
            || !(CLOSING..=HARDWARE.cushion).contains(&closing)
            || self
                .contacts
                .iter()
                .any(|p| p.ids != c.ids || p.features != c.features)
        {
            return false;
        }
        let [a, b] = c.ids.map(|id| world.collider(id));
        let reduced = (a.props.mass.recip() + b.props.mass.recip()).recip();
        let mut pulse = Compression {
            features: c.features,
            normal: c.hit.normal,
            topology: world.topology,
            companion: world.ship(1).map(Flight::topology_revision),
            stiffness: reduced * OMEGA * OMEGA,
            damper: reduced * DAMPING_RATE,
            step_limit: CONTROL_DT / 20.,
            offset_rate: Vec3::ZERO,
            cruise_step: CONTROL_DT / 20.,
            stored: 0.,
        };
        if !pulse.eligible(world)
            || world
                .ships()
                .any(|s| s.attitude.axes != Vec3::ZERO || s.stress.damage >= 1.)
        {
            return false;
        }
        let Some(face) = pulse.face(world, 0.) else {
            return false;
        };
        // A displaced contact patch can set both vehicles spinning.
        // Only gate the initial approach by slip. During compression
        // the disk's overlap, tilt and clearance bound the motion.
        if face.gap.abs() > 1e-6 || face.drift >= -CLOSING || face.slip_speed() > 0.02 {
            return false;
        }
        // The whole-vehicle damping scale can reverse the light
        // surface twice before its first elastic wave reaches a tank.
        // Bound the initial rate by the two local point masses, using
        // each member's actual rotation arm and current fill.
        let mut inverse = 0.;
        for (i, port) in face.ports.into_iter().enumerate() {
            inverse += if let Some(ship) = world.ship(i) {
                let row = ship.physical_row();
                ship.structure
                    .surface_inverse_mass(row, ship.stages[row].loads[port.slot], port)
            } else if let Some(m) = world.piece(i).surface_inverse_mass(port) {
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
        } else {
            CONTROL_DT / 20.
        };
        // Limit lateral travel to 5 µm when offset moments nearly cancel.
        // Turning about the common normal does not move the disk center.
        pulse.cruise_step = (0.000005 / face.slip.len()).min(cap);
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
        if pulse.plan(world, &face, STEP).is_none() {
            return false;
        }
        // A first-touch stop must invalidate both orbital previews even
        // though the velocity change belongs to the following interval.
        world.displace(Vec3::ZERO);
        if let Some(ship) = world.ship_mut(1) {
            ship.displace(Vec3::ZERO);
        } else {
            world.piece_mut(1).displace(Vec3::ZERO);
        }
        world.last_collision = Some(event);
        self.starts.push(event);
        world.collision_count += 1;
        world.compression = Some(pulse);
        world.manifold.clear();
        self.index.invalidate();
        self.loaded.clear();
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
    ) -> Option<Mobility<N>> {
        if let Some(ship) = world.ship(side) {
            let row = ship.physical_row();
            ship.structure.surface_response(
                row,
                &ship.stages[row].loads,
                ports,
                h,
                self.wheel[side],
            )
        } else {
            world.piece(side).surface_response(ports, h)
        }
    }
}

impl Compression {
    fn plan(&self, world: &Flight, face: &Face, h: f64) -> Option<Plan> {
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
            let left = face.response(world, 0, [a], h)?;
            let right = face.response(world, 1, [b], h)?;
            let [pressure] = left.couple(right, [pad])?;
            (pressure, Vec3::ZERO, Vec3::ZERO)
        } else {
            // Slide and twist share a single Coulomb limit. The combined
            // unit direction gives |F|² + (torque/lever)² <= (grip N)².
            // Project both velocities and scatter the same two loads.
            let axis = face.slip * speed.recip();
            let moment = face.lever * (face.twist * face.lever / speed);
            let ta = Port {
                axis: world.attitude.basis.local(axis * -1.),
                couple: a.axis * moment,
                ..a
            };
            let tb = Port {
                axis: world.collider(1).basis.local(axis),
                couple: b.axis * moment,
                ..b
            };
            let left = face.response(world, 0, [a, ta], h)?;
            let right = face.response(world, 1, [b, tb], h)?;
            let bulk = face.lateral.dot(axis) + face.spin * moment;
            let (pressure, shear) = left.friction(right, pad, h * bulk, HARDWARE.grip)?;
            (pressure, axis * shear, face.normal * (moment * shear))
        };
        let force = face.normal * pressure.force + slide;
        Some(Plan {
            loads: std::array::from_fn(|i| ContactLoad {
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

impl Workspace {
    /// Accept one finite interval or discard the trial in full. The
    /// command clock and any pending release always get the next turn.
    pub(super) fn compress(&mut self, world: &mut Flight, pulse: Compression, target: f64) -> bool {
        if !pulse.eligible(world) {
            return false;
        }
        // Resolve the force rise on the surface masses first. After
        // two and twelve local damping times the bonded members dominate.
        // The final interval still fits one 960 Hz material step. Every
        // trial below checks the actual deformed gap before committing.
        let age = world.time - world.last_collision.expect("coupled impact").time;
        let step = if age < 2. / MAX_LOCAL_RATE {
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
            let Some(face) = pulse.face(world, h) else {
                return false;
            };
            let Some(plan) = pulse.plan(world, &face, h) else {
                return false;
            };
            let mut trial = self.snapshot(world);
            trial.advance_loaded(VehicleStep::Contact(end, &plan.loads[0]), None);
            if trial.time != end || !pulse.same_pair(&trial) {
                self.trial = Some(trial);
                return false;
            }
            // Both pilots integrate their own controls, charge and structural
            // history. A cut or early stop on either side rolls back both.
            let complete = if let Some(ship) = trial.ship_mut(1) {
                ship.advance_loaded(VehicleStep::Contact(end, &plan.loads[1]), None);
                ship.time == end
                    && ship.body == world.body
                    && ship.status == Status::Flying
                    && ship.debris.is_empty()
            } else {
                trial.debris[0].step_loaded(end, &trial.terrain, Some(&plan.loads[1]));
                trial.debris[0].time == end && trial.debris[0].body == world.body
            };
            let accepted = complete && trial.body == world.body && trial.status == world.status;
            let Some(after) = pulse.face(&trial, 0.).filter(|_| accepted) else {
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
            let other_stress = |w: &Flight| {
                // A loose single part has no vibration or joint losses.
                w.ship(1)
                    .map_or_else(|| w.piece(1).stress().unwrap_or_default(), |s| s.stress)
            };
            let other = other_stress(&trial);
            let hit = trial.last_collision.as_mut().unwrap();
            hit.impulse = hit.impulse + plan.loads[1].force * h;
            let internal = |old: Stress, new: Stress| {
                new.damping_loss + (new.plastic_energy - old.plastic_energy).max(0.)
            };
            hit.dissipated += plan.loss
                + internal(world.stress, trial.stress)
                + internal(other_stress(world), other);
            if after.gap < 0. || (after.gap < 1e-6 && after.drift < 0.) {
                trial.compression = Some(Compression {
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
                .max(world.stress.utilization)
                .max(other.utilization);
            world.commit_piece_cuts();
            return true;
        }
        false
    }
}
