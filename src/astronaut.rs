//! One pilot assigned to a physical command pod. The hatch, ladder, camera
//! and suit all use the same deformed part pose at the committed flight time.
use super::*;
#[path = "astronaut/canopy.rs"]
mod canopy;
pub use canopy::Canopy;
#[path = "astronaut/grip.rs"]
mod grip;
#[path = "astronaut/probes.rs"]
mod probes;
pub use probes::EvaSupport;
#[path = "astronaut/surface.rs"]
mod surface;
#[path = "astronaut/survey.rs"]
mod survey;
pub use survey::{FieldSurvey, Reading, SITE_SPACING, SiteCheck};

pub const PILOT: &str = "Jedidiah Yakman";
pub const ARM_LENGTH: f64 = 6.5;
pub const ARM_WIDTH: f64 = 1.8;
pub const REACH: f64 = 0.78;
pub const BOARD_SPEED: f64 = 2.5;
const BOOT_CLEARANCE: f32 = 0.49;
const WALK_TURN_RATE: f64 = 1.5 * TAU;
const CLIMB_STRIDE: f64 = 0.39;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expression {
    Calm,
    Focus,
    Joy,
    Strain,
    Alarm,
    Blackout,
}

#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub expression: Expression,
    pub gaze: [f64; 2],
    pub blink: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Motion {
    AccessArm,
    Climbing,
    Walking,
    Jetpack,
    Gripping,
    Falling,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Pace {
    Walk,
    #[default]
    Trot,
    Gallop,
}

impl Pace {
    // Metres per cycle and seconds per cycle, from the six-limb rig.
    fn cycle(self) -> (f64, f64) {
        match self {
            Self::Walk => (0.66, 0.86),
            Self::Trot => (0.96, 0.96 / 1.85),
            Self::Gallop => (1.39, 0.39),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Eva {
    pub motion: Motion,
    pub pace: Pace,
    pub canopy: Canopy,
    support: Option<surface::Kind>,
    /// Boot or surface contact position and velocity in Earth inertial coordinates.
    pub feet: Vec3,
    pub velocity: Vec3,
    pub facing: Vec3,
    pub stride: f64,
    pub moving: bool,
    pub thrust: Vec3,
    braking: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Hatch {
    pub slot: usize,
    /// Outside the sill, at boot height. +Z points out of the hatch.
    pub sill: Vec3,
    /// Distance from the cabin wall to the boots, clear of wider stages below.
    pub stand_off: f64,
    pub velocity: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub out: Vec3,
}

impl Hatch {
    /// Keep the arm level and the ladder vertical on sloping terrain.
    pub fn surface_axes(self, vertical: Vec3) -> (Vec3, Vec3) {
        let side = vertical.cross(self.out);
        let right = if side.len() < 1e-6 {
            vertical.cross(self.right)
        } else {
            side
        }
        .normalized();
        (right, right.cross(vertical))
    }
}

impl Flight {
    pub fn pilot_face(&self) -> Face {
        use Expression::*;
        let vehicle = self.suit().unwrap_or(self);
        let steering = if let Some(eva) = self.eva().filter(|e| e.canopy.heading != Vec3::ZERO) {
            // Look into a turn, then down at the landing spot during the flare.
            Vec3::new(-eva.canopy.flare, 0., eva.canopy.turn)
        } else {
            vehicle.attitude.axes
        };
        let expression = if self.blacked_out() {
            Blackout
        } else if vehicle.status == Status::Crashed
            || vehicle.stress.damage > 0.2
            || vehicle.load_g > 7.
        {
            Alarm
        } else if vehicle.load_g >= 3.5 || self.crew_strain() > 0.08 {
            Strain
        } else if steering != Vec3::ZERO || vehicle.translation() != Vec3::ZERO {
            Focus
        } else if vehicle.status == Status::Landed
            || vehicle.under_thrust()
            || self.eva().is_some_and(|e| e.moving)
        {
            Joy
        } else {
            Calm
        };
        Face {
            expression,
            gaze: [(-steering.z + steering.y * 0.55).clamp(-1., 1.), steering.x],
            blink: expression == Blackout || self.time.rem_euclid(4.7) > 4.56,
        }
    }

    pub fn eva(&self) -> Option<&Eva> {
        self.crew.outside.as_ref()
    }

    pub fn pilot_slot(&self) -> Option<usize> {
        let id = self.crew.pod?;
        if self.ground.loss[id] >= 1. || self.thermal.failed().contains(id) {
            return None;
        }
        (0..self.display_group().instances.len()).find(|&slot| self.hardware_id(slot) == id)
    }

    pub fn hatch(&self) -> Option<Hatch> {
        let slot = self.pilot_slot()?;
        let pod = self.display_group().instances[slot];
        let hatch = pod.boarding_hatch()?;
        let mount = pod.transform();
        let pose = self
            .part_poses()
            .get(slot)
            .copied()
            .unwrap_or(PartPose::IDENTITY);
        let vector = |[x, y, z]: [f32; 3]| Vec3::new(x.into(), y.into(), z.into());
        let world = |v| self.attitude.basis.world(v);
        let axis = |dir| world(pose.direction(vector(mount.direction(dir))));
        let fold = self.part_crush().get(slot).copied().unwrap_or_default();
        let width = self
            .display_group()
            .instances
            .iter()
            .filter(|part| part.column == pod.column)
            .map(|part| part.width())
            .fold(pod.width(), f32::max);
        let stand_off = BOOT_CLEARANCE + (0.5 * width - hatch.sill_radius()).max(0.);
        let threshold = hatch.deformed_threshold(fold);
        let feet = std::array::from_fn(|i| threshold[i] + hatch.out[i] * stand_off);
        let foot = mount.point(feet);
        let offset = self.model_tip_offset() + world(pose.point(vector(foot)));
        Some(Hatch {
            slot,
            sill: self.pos + offset,
            stand_off: stand_off.into(),
            velocity: self.vel + world(self.angular_velocity()).cross(offset),
            right: axis(hatch.right),
            up: axis(hatch.up),
            out: axis(hatch.out),
        })
    }

    pub fn can_board(&self) -> bool {
        let (Some(suit), Some(hatch)) = (self.eva(), self.hatch()) else {
            return false;
        };
        let delta = suit.feet - hatch.sill;
        self.eva_controllable()
            && suit.motion != Motion::Falling
            && self.status != Status::Crashed
            && delta.len() <= REACH
            && delta.dot(hatch.out) > -0.55
            && (suit.velocity - hatch.velocity).len() <= BOARD_SPEED
    }

    pub fn eva_available(&self) -> bool {
        self.crew.outside.is_none()
            && self.companions.is_empty()
            && self.compression.is_none()
            && self.pilot_slot().is_some_and(|i| {
                self.display_group().instances[i].part.spec().dry > Part::suit().spec().dry
            })
            && !self.blacked_out()
            && match self.status {
                Status::Pad | Status::Flying => true,
                Status::Landed => !self.attitude.buoyant_rest(self.mass()),
                Status::Crashed => false,
            }
    }

    /// A free suit is a second piloted Flight in the shared encounter solver.
    /// On a surface or handrail the controller supplies its support constraint.
    pub fn suit(&self) -> Option<&Flight> {
        self.eva()?;
        self.crew.supported.as_deref().or_else(|| self.ship(1))
    }

    /// Continue flying and walking after the empty capsule is destroyed.
    /// Only a real hatch can provide a boarding target or handrail.
    pub fn suit_axes(&self) -> Option<Hatch> {
        if self.status != Status::Crashed
            && let Some(hatch) = self.hatch()
        {
            return Some(hatch);
        }
        let suit = self.suit()?;
        let up = suit.up();
        let right = suit.east();
        Some(Hatch {
            slot: 0,
            sill: suit.pos,
            stand_off: 0.,
            velocity: suit.vel - suit.surface_velocity(),
            right,
            up,
            out: right.cross(up),
        })
    }

    fn walk_up(&self) -> Vec3 {
        if matches!(self.status, Status::Pad | Status::Landed) {
            self.up()
        } else {
            self.suit().unwrap().up()
        }
    }

    pub fn eva_lost(&self) -> bool {
        self.suit()
            .is_some_and(|s| s.status == Status::Crashed || s.overheated(0))
    }

    pub(crate) fn eva_controllable(&self) -> bool {
        !self.blacked_out() && !self.eva_lost()
    }

    pub fn personal_chute(&self) -> Option<Parachute> {
        self.suit()?.parachute(0)
    }

    pub(crate) fn pull_chute(&mut self) {
        if self.eva_controllable()
            && self
                .eva()
                .is_some_and(|e| matches!(e.motion, Motion::Jetpack | Motion::Falling))
            && self.personal_chute().is_some_and(|p| !p.spent && !p.armed)
        {
            if let Some(suit) = self.crew.supported.as_mut() {
                suit.arm_pack(0);
            } else {
                self.companions[0].arm_pack(0);
            }
        }
    }

    /// Catalogue masses include one suited pilot. Apply the same absolute
    /// dry mass to every representation that survives a topology change.
    pub(super) fn pod_mass(&mut self, seated: bool) {
        let old_center = self.airframe.properties(&self.stages).center;
        let id = self.crew.pod.expect("pilot has a berth");
        let pod = self.display_group().instances[self.pilot_slot().unwrap()];
        let kg = Part::suit().spec().dry;
        let dry = pod.part.spec().dry - if seated { 0. } else { kg };
        self.update_dry_mass(id, dry);
        if self.status == Status::Pad {
            let delta = if seated { kg } else { -kg };
            let [x, y, z] = pod.center();
            self.ground.change_pad_mass(
                Vec3::new(x.into(), y.into(), z.into()),
                self.pad_mass,
                delta,
            );
            self.pad_mass += delta;
        } else if self.ground.stationary().is_some() {
            // The next ground reaction should keep the feet fixed even
            // though the centre of mass moved relative to the landing gear.
            let shift = self.airframe.properties(&self.stages).center - old_center;
            self.ground.shift_anchor(shift);
        }
    }

    pub(super) fn update_dry_mass(&mut self, id: usize, dry: f64) {
        self.structure.set_dry_mass(id, dry);
        self.layout.routing.set_dry_mass(id, dry);
        for (row, stage) in self.stages.iter_mut().enumerate() {
            let hull = &self.ground.hulls[row];
            if let Some(slot) =
                (0..self.layout.groups[row].instances.len()).find(|&s| hull.id(s) == id)
            {
                self.airframe.set_dry_mass(row, slot, dry);
                self.layout.routing.update(row, stage);
            }
        }
        self.coast = None;
        self.manifold.clear();
    }

    pub(crate) fn disembark(&mut self, walk_up: bool) {
        if !self.eva_available() {
            return;
        }
        // The clamps support the change in vehicle mass. Place the crew
        // relative to the re-seated hull on both a walk-up start and an
        // ordinary exit at the sill.
        if self.status == Status::Pad {
            self.pod_mass(false);
            self.seat_on_pad();
        }
        let hatch = self.hatch().unwrap();
        let motion = match self.status {
            Status::Pad => Motion::AccessArm,
            Status::Landed => Motion::Gripping,
            _ => Motion::Jetpack,
        };
        let up = if motion != Motion::AccessArm {
            hatch.up
        } else {
            self.up()
        };
        let out = if motion != Motion::AccessArm {
            hatch.out
        } else {
            hatch.surface_axes(up).1
        };
        let feet = if walk_up {
            hatch.sill + out * (ARM_LENGTH - 0.8)
        } else {
            hatch.sill
        };
        let spin = self.attitude.basis.world(self.angular_velocity());
        let mut suit = Flight::try_new(&Craft::suit()).expect("built-in EVA vessel");
        suit.terrain.clone_from(&self.terrain);
        suit.body = self.body;
        suit.time = self.time;
        suit.ground.release();
        suit.status = Status::Flying;
        suit.neutralize();
        suit.crew.strain = self.crew.strain;
        // Push clear of the capsule in air. Include the impulse in the
        // momentum split below, leaving vacuum hatch transfers unchanged.
        let push = if motion == Motion::Jetpack && self.in_atmosphere() {
            out * 1.8
        } else {
            Vec3::ZERO
        };
        let controller = Eva {
            motion,
            pace: Pace::Trot,
            canopy: Canopy::default(),
            support: None,
            feet,
            velocity: hatch.velocity + spin.cross(feet - hatch.sill) + push,
            facing: out
                * if walk_up || motion == Motion::Gripping {
                    -1.
                } else {
                    1.
                },
            stride: 0.,
            moving: false,
            thrust: Vec3::ZERO,
            braking: false,
        };
        controller.place(&mut suit, up, spin);

        if self.status != Status::Pad {
            // Split about the old system COM. Position and velocity differences
            // cancel the common orbital translation before computing orbital L.
            let r = suit.pos - self.pos;
            let dv = suit.vel - self.vel;
            self.pod_mass(false);
            let ratio = suit.mass() / self.mass();
            self.pos = self.pos - r * ratio;
            self.vel = self.vel - dv * ratio;
            self.attitude.momentum = self.attitude.momentum
                - suit.angular_momentum()
                - r.cross(dv) * (suit.mass() * (1. + ratio));
            self.neutralize();
        }
        if motion == Motion::Jetpack {
            self.insert_ship_slot(1);
            self.companions.push(suit.into());
        } else {
            self.crew.supported = Some(Box::new(suit));
        }
        self.crew.outside = Some(controller);
    }

    fn take_free_suit(&mut self) -> Flight {
        self.remove_ship_slot(1);
        self.companions
            .pop()
            .expect("free EVA spacecraft")
            .into_ship()
    }

    pub(crate) fn board(&mut self) {
        if !self.can_board() {
            return;
        }
        let suit = match self.crew.supported.take() {
            Some(suit) => *suit,
            None => self.take_free_suit(),
        };
        if self.status == Status::Pad {
            self.pod_mass(true);
            self.seat_on_pad();
        } else {
            let r = suit.pos - self.pos;
            let dv = suit.vel - self.vel;
            let ship_mass = self.mass();
            self.pod_mass(true);
            let ratio = suit.mass() / self.mass();
            self.pos = self.pos + r * ratio;
            self.vel = self.vel + dv * ratio;
            self.attitude.momentum = self.attitude.momentum
                + suit.angular_momentum()
                + r.cross(dv) * (ship_mass * ratio);
        }
        self.finish_survey();
        self.crew.outside = None;
    }

    pub(crate) fn brake_suit(&mut self) {
        if !self.under_canopy()
            && let Some(suit) = &mut self.crew.outside
        {
            suit.braking = true;
        }
    }

    pub(crate) fn suit_pace(&mut self, pace: Pace) {
        if let Some(eva) = &mut self.crew.outside {
            eva.pace = pace;
        }
    }

    /// Height available for the deployable ladder below the hatch.
    pub fn ladder_length(&self, hatch: Hatch) -> f64 {
        if self.status != Status::Pad {
            return 0.;
        }
        let radial = hatch.sill - self.body.center(self.time).r;
        let length = (radial.len()
            - self.body.radius()
            - self
                .terrain
                .height(self.body, radial.normalized(), self.time))
        .max(0.);
        let Some(feet) = site_feet(self, hatch.sill) else {
            return length;
        };
        let up = self.body.rotation().carry(self.up(), -self.time);
        suit_descent(feet, up, length)
    }

    pub(crate) fn step_suit(&mut self, input: Vec3) {
        let start = self.time;
        let hatch = self.suit_axes().expect("EVA frame");
        let mut eva = self.crew.outside.unwrap();
        let input = if self.eva_controllable() {
            input
        } else {
            eva.braking = false;
            Vec3::ZERO
        };
        if eva.motion == Motion::Jetpack {
            // Compute the relative command at a single epoch, before either
            // spacecraft advances. A held input overrides the braking servo.
            let open = self.under_canopy();
            let suit = &mut self.companions[0];
            if open {
                let mut trim = eva.steer_canopy(suit, input, CONTROL_DT);
                trim.lift_axis = suit.attitude.basis.local(trim.lift_axis);
                suit.airframe.canopy_trim = Some(trim);
            } else {
                suit.airframe.canopy_trim = None;
                eva.canopy = Canopy::default();
                let dv = eva.velocity - hatch.velocity;
                if input != Vec3::ZERO {
                    eva.braking = false;
                }
                eva.thrust = if eva.braking {
                    eva.braking = dv.len() > 2. * CONTROL_DT;
                    dv * (-2. / dv.len().max(2. * CONTROL_DT))
                } else {
                    (hatch.right * input.x + hatch.up * input.y + hatch.out * input.z).normalized()
                        * 2.
                };
            }
            suit.pack_force = eva.thrust * suit.mass();
            self.step(CONTROL_DT);
            let suit = &self.companions[0];
            // The wearer experiences the suit's structural response, including
            // the canopy force and impact pulses, independently of the pod.
            self.crew.strain = suit.crew.strain;
            self.crew.blackout = suit.crew.blackout;
            let up = suit.direction();
            let spin = suit.attitude.basis.world(suit.angular_velocity());
            eva.feet = suit.pos - up * half_height();
            eva.velocity = suit.vel - spin.cross(up * half_height());
            eva.facing = if open {
                eva.canopy.heading
            } else {
                suit.right().cross(up)
            };
            eva.moving = eva.thrust != Vec3::ZERO;
            if suit.status == Status::Landed {
                self.touch_down(&mut eva);
            }
        } else {
            let previous = (self.pos, self.attitude.basis);
            self.step(CONTROL_DT);
            let hatch = self.suit_axes().expect("supported EVA frame");
            if eva.motion == Motion::Gripping {
                self.clamber(&mut eva, hatch, previous, start, input);
            } else if eva.motion == Motion::Falling {
                self.airborne(&mut eva, hatch, start, input);
            } else {
                let spin = self.attitude.basis.world(self.angular_velocity());
                eva.walk(self, hatch, self.time - start, input);
                if self.crew.survey.is_some() && (input.x != 0. || input.z != 0.) {
                    self.survey_step(&eva, start);
                }
                let up = self.walk_up();
                let ship = self.crew.supported.as_mut().unwrap();
                ship.time = self.time;
                eva.place(ship, up, spin);
            }
        }
        if !self.personal_chute().is_some_and(|p| p.opening > 0.) {
            eva.canopy = Canopy::default();
        }
        if !self.eva_controllable() {
            eva.braking = false;
            eva.thrust = Vec3::ZERO;
            eva.moving = false;
            if let Some(suit) = self.companions.first_mut() {
                suit.pack_force = Vec3::ZERO;
            }
        }
        self.crew.outside = Some(eva);
    }
}

pub fn half_height() -> f64 {
    f64::from(Part::suit().spec().height) * 0.5
}

fn site_feet(f: &Flight, position: Vec3) -> Option<Vec3> {
    if f.body != Body::Earth {
        return None;
    }
    let local = ground::site_position(position, f.time);
    (local.len() < crate::terrain::APRON).then_some(local)
}

// Sweep the upright suit down from the sill or a proposed step, in the
// pad frame. An initial overlap means the suit cannot fit at this point.
fn suit_descent(feet: Vec3, up: Vec3, mut distance: f64) -> f64 {
    use crate::encounter::{Path, Piece, Sweep, sweep};
    let r = f64::from(Part::suit().spec().width) * 0.5;
    let suit = Path {
        piece: Piece::tapered(up * half_height(), up, 2. * half_height(), r, r),
        center: feet,
        velocity: up * -1.,
        spin: Vec3::ZERO,
    };
    for &piece in crate::facilities::solids() {
        let fixed = Path {
            piece,
            center: Vec3::ZERO,
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
        };
        match sweep(fixed, suit, distance) {
            Sweep::Clear => {}
            Sweep::Hit(hit) => distance = hit.time,
            Sweep::Unresolved(t) => distance = t,
        }
    }
    distance
}

// Reject walls and large drops. The supported controller can step over
// a lip but cannot fall off a roof.
fn walking_surface(f: &Flight, carried: Vec3, target: Vec3, floor: Vec3) -> Vec3 {
    let Some(feet) = site_feet(f, target) else {
        return floor;
    };
    const STEP: f64 = 0.25;
    let above = feet + Vec3::Y * STEP;
    let depth = (above.y - ground::site_position(floor, f.time).y).max(0.);
    let drop = suit_descent(above, Vec3::Y, depth);
    if drop == 0. || drop > STEP * 2. {
        carried
    } else if drop < depth {
        ground::site_world(above - Vec3::Y * drop, f.time)
    } else {
        floor
    }
}

impl Eva {
    fn place(&self, suit: &mut Flight, up: Vec3, spin: Vec3) {
        let basis = rotation::Basis {
            nose: up,
            right: up.cross(self.facing).normalized(),
        };
        suit.attitude.basis = basis;
        suit.pos = self.feet + up * half_height();
        suit.vel = self.velocity + spin.cross(up * half_height());
        let inertia = suit.airframe.properties(&suit.stages).inertia;
        suit.attitude.momentum = basis.world(inertia.body.apply(basis.local(spin)));
    }
    fn walk(&mut self, f: &Flight, hatch: Hatch, elapsed: f64, input: Vec3) {
        let dt = if f.status == Status::Pad {
            CONTROL_DT
        } else {
            elapsed
        };
        let up = f.walk_up();
        let (right, out) = hatch.surface_axes(up);
        let center = f.body.center(f.time);
        let old = self.feet - f.body.center(f.time - elapsed).r;
        let carried = center.r + f.body.rotation().carry(old, elapsed);
        let delta = carried - hatch.sill;
        let (x, z) = (delta.dot(right), delta.dot(out));
        let (cycle, seconds) = self.pace.cycle();
        let step = (right * input.x + out * input.z).normalized() * (cycle / seconds * dt);
        let near = x.hypot(z) <= REACH;
        if f.status == Status::Pad
            && near
            && (self.motion == Motion::AccessArm && input.y < 0.
                || self.motion == Motion::Walking && input.y > 0.)
        {
            self.motion = Motion::Climbing;
        }
        let ladder = self.motion == Motion::Climbing;
        self.feet = match self.motion {
            Motion::AccessArm => {
                let edge = ARM_WIDTH * 0.5 - 0.32;
                hatch.sill
                    + right * (x + step.dot(right)).clamp(-edge, edge)
                    + out * (z + step.dot(out)).clamp(0., ARM_LENGTH - 0.35)
            }
            Motion::Climbing => {
                let bottom = -f.ladder_length(hatch);
                let height = (delta.dot(up) + input.y * 1.7 * dt).clamp(bottom, 0.);
                if height <= bottom && input.y < 0. {
                    self.motion = Motion::Walking;
                } else if height >= 0. && input.y > 0. && f.status == Status::Pad {
                    self.motion = Motion::AccessArm;
                }
                hatch.sill + up * height
            }
            Motion::Walking => {
                let mut radial = carried + step - center.r;
                // Leave room for the boots around the base of the stack.
                if matches!(f.status, Status::Pad | Status::Landed) && f.pilot_slot().is_some() {
                    let axis = f.up();
                    let horizontal = radial - axis * radial.dot(axis);
                    let pod = f.display_group().instances[hatch.slot];
                    let radius = pod.boarding_hatch().unwrap().sill_radius();
                    let clearance =
                        f64::from(radius + 0.5 * Part::suit().spec().width - BOOT_CLEARANCE)
                            + hatch.stand_off;
                    if horizontal.len() < clearance {
                        radial = radial + horizontal.normalized() * (clearance - horizontal.len());
                    }
                }
                let normal = radial.normalized();
                let floor = center.r
                    + normal * (f.body.radius() + f.terrain.height(f.body, normal, f.time));
                walking_surface(f, carried, center.r + radial, floor)
            }
            Motion::Jetpack | Motion::Gripping | Motion::Falling => unreachable!(),
        };
        let travel = self.feet - carried;
        self.velocity =
            center.v + f.body.surface_velocity(self.feet - center.r) + travel * (1. / dt.max(1e-9));
        self.moving = travel.len() > 1e-6;
        self.facing = if self.motion == Motion::Climbing {
            out * -1.
        } else {
            // Transport the old heading with the ground before measuring yaw.
            let heading = f.body.rotation().carry(self.facing, elapsed);
            let facing = (heading - up * heading.dot(up)).normalized();
            if step == Vec3::ZERO {
                facing
            } else {
                let target = step.normalized();
                let yaw = up.dot(facing.cross(target)).atan2(facing.dot(target));
                let turn = WALK_TURN_RATE * dt;
                if yaw.abs() <= turn {
                    target
                } else {
                    facing.rotated(up, yaw.clamp(-turn, turn))
                }
            }
        };
        let cycles = if ladder {
            travel.dot(up) / CLIMB_STRIDE
        } else {
            travel.len() / cycle
        };
        self.stride = (self.stride + cycles * TAU).rem_euclid(TAU);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn astronaut_access_arm_reverses_at_nine_degrees_per_control_tick() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaBaDa").unwrap()).unwrap();
        f.disembark(true);
        let start = *f.eva().unwrap();
        let out = f.hatch().unwrap().surface_axes(f.up()).1;
        let mut previous = start.facing;
        for _ in 0..20 {
            f.step_suit(Vec3::Z);
            let eva = f.eva().unwrap();
            let turn = previous
                .cross(eva.facing)
                .len()
                .atan2(previous.dot(eva.facing));
            assert!((turn.to_degrees() - 9.).abs() < 1e-9, "{turn}");
            assert!((eva.facing.dot(f.up())).abs() < 1e-12);
            assert!((eva.feet - start.feet).dot(out) > 0.);
            previous = eva.facing;
        }
        assert!((previous - out).len() < 1e-12);
        f.step_suit(Vec3::Z);
        assert!((f.eva().unwrap().facing - previous).len() < 1e-12);
        assert_eq!(f.time, 0.);
    }

    #[test]
    fn astronaut_stops_at_the_vab_door_and_can_walk_away() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaBaDa").unwrap()).unwrap();
        f.disembark(false);
        for _ in 0..220 {
            f.step_suit(Vec3::Y * -1.);
        }
        assert_eq!(f.eva().unwrap().motion, Motion::Walking);
        for _ in 0..2760 {
            f.step_suit(Vec3::X * -1.);
        }
        for _ in 0..1400 {
            f.step_suit(Vec3::Z * -1.);
        }
        let eva = f.eva().unwrap();
        let z = eva.feet.z;
        assert!((-37.11..-37.).contains(&z), "stopped at z = {z}");
        assert!(!eva.moving);
        for _ in 0..30 {
            f.step_suit(Vec3::Z);
        }
        assert!(f.eva().unwrap().feet.z > z + 0.9);
    }

    fn climb_back(f: &mut Flight) {
        f.step_suit(Vec3::Y);
        assert_eq!(f.eva().unwrap().motion, Motion::Walking);
        f.grip();
        assert_eq!(f.eva().unwrap().motion, Motion::Gripping);
        for _ in 0..900 {
            if f.can_board() {
                return;
            }
            f.step_suit(Vec3::Z);
        }
        panic!("failed to reach hatch {:?} {:?}", f.eva(), f.hatch());
    }

    #[test]
    fn astronaut_descends_to_the_rotating_vab_roof_and_walks_to_its_edge() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaBaDa").unwrap()).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.pos = f.pos + Vec3::new(-85., 133.125, -56.);
        f.park_on_hardware();
        f.step(320.);
        f.disembark(false);
        assert_eq!(f.ladder_length(f.hatch().unwrap()), 0.);
        assert!(f.eva().unwrap().on_rail());
        f.grip();
        for _ in 0..220 {
            f.step_suit(Vec3::Y * -1.);
        }
        let feet = |f: &Flight| ground::site_position(f.eva().unwrap().feet, f.time);
        assert_eq!(f.eva().unwrap().motion, Motion::Walking);
        assert!((feet(&f).y - 133.125).abs() < 0.001, "{:?}", feet(&f));
        let ladder_z = feet(&f).z;
        let start = f.time;
        let previous = f.eva().unwrap().facing;
        f.step_suit(Vec3::X);
        let carried = f.body.rotation().carry(previous, f.time - start);
        let turned = f.eva().unwrap().facing;
        assert!((turned.dot(carried) - (WALK_TURN_RATE * (f.time - start)).cos()).abs() < 1e-12);
        let start = f.time;
        f.step_suit(Vec3::ZERO);
        let carried = f.body.rotation().carry(turned, f.time - start);
        assert!((f.eva().unwrap().facing - carried).len() < 1e-12);
        for _ in 0..650 {
            f.step_suit(Vec3::Z);
        }
        let p = feet(&f);
        assert!((-38.0..-37.0).contains(&p.z), "{p:?}");
        assert!((p.y - 133.125).abs() < 0.001);
        assert!(!f.eva().unwrap().moving);
        for _ in 0..650 {
            if feet(&f).z <= ladder_z + 0.03 {
                break;
            }
            f.step_suit(Vec3::Z * -1.);
        }
        climb_back(&mut f);
    }

    // Measure orbital + intrinsic angular momentum about one fixed origin
    // in a frame moving at the initial bulk velocity. This catches an
    // omitted lever arm even when the entire assembly is doing 2 km/s.
    fn totals(f: &Flight, origin: Vec3, boost: Vec3) -> (f64, Vec3, Vec3, Vec3) {
        let mut mass = 0.;
        let (mut first, mut linear, mut angular) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
        for body in std::iter::once(f).chain(f.suit()) {
            let r = body.pos - origin;
            let p = (body.vel - boost) * body.mass();
            mass += body.mass();
            first = first + r * body.mass();
            linear = linear + p;
            angular = angular + body.angular_momentum() + r.cross(p);
            assert!((body.mass() - body.airframe.properties(&body.stages).mass).abs() < 1e-8);
        }
        (mass, first, linear, angular)
    }

    #[test]
    fn astronaut_spinning_hatch_transfers_mass_com_and_both_momenta_once() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaBaDa").unwrap()).unwrap();
        f.orbit_test();
        f.attitude.momentum = Vec3::new(400., -120., 730.);
        let origin = f.pos;
        let boost = f.vel;
        let spin = f.attitude.basis.world(f.angular_velocity());
        let hatch = f.hatch().unwrap();
        let before = totals(&f, origin, boost);
        f.disembark(false);
        f.disembark(false);
        let suit = f.suit().unwrap();
        assert_eq!(suit.mass(), 80.);
        assert!((suit.vel - boost - spin.cross(suit.pos - origin)).len() < 1e-9);
        assert!((f.eva().unwrap().velocity - hatch.velocity).len() < 1e-9);
        let check = |a: (f64, Vec3, Vec3, Vec3), b: (f64, Vec3, Vec3, Vec3)| {
            assert_eq!(a.0, b.0);
            assert!(
                (a.1 - b.1).len() < a.0 * origin.len() * f64::EPSILON,
                "{a:?} {b:?}"
            );
            assert!((a.2 - b.2).len() < 1e-7);
            assert!((a.3 - b.3).len() < 1e-6);
        };
        check(before, totals(&f, origin, boost));
        f.step_suit(Vec3::X);
        f.step_suit(Vec3::X);
        let incoming = totals(&f, origin, boost);
        assert!(f.can_board());
        let mut caught = f.clone();
        caught.grip();
        check(incoming, totals(&caught, origin, boost));
        for _ in 0..40 {
            caught.step_suit(Vec3::ZERO);
            let h = caught.hatch().unwrap();
            let walker = caught.eva().unwrap();
            assert!((walker.feet - h.sill).len() < 1e-7);
            assert!((walker.velocity - h.velocity).len() < 1e-7);
        }
        let after_grip = totals(&caught, origin, boost);
        caught.grip();
        check(after_grip, totals(&caught, origin, boost));
        caught.board();
        check(after_grip, totals(&caught, origin, boost));

        f.board();
        f.board();
        assert!(f.suit().is_none());
        check(incoming, totals(&f, origin, boost));
    }
    #[test]
    fn astronaut_gaze_load_and_recovery() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.attitude.axes = Vec3::new(-0.5, 0., 1.);
        assert_eq!(f.pilot_face().gaze, [-1., -0.5]);
        assert_eq!(f.pilot_face().expression, Expression::Focus);
        f.load_g = 4.;
        assert_eq!(f.pilot_face().expression, Expression::Strain);
        f.load_g = 9.;
        assert_eq!(f.pilot_face().expression, Expression::Alarm);
        f.crew.advance(20., 1.);
        assert!(f.pilot_face().blink && !f.eva_available());
        assert_eq!(f.pilot_face().expression, Expression::Blackout);
        f.crew.advance(0., 60.);
        f.attitude.axes = Vec3::ZERO;
        f.load_g = 0.;
        assert_eq!(f.pilot_face().expression, Expression::Calm);
    }

    #[test]
    fn astronaut_launch_from_arm_and_walk_on_lune() {
        let mut f = Flight::try_new(&Craft::lunar()).unwrap();
        f.set_autopilot(true);
        let mass = f.mass();
        f.disembark(true);
        for _ in 0..190 {
            f.step_suit(Vec3::Z * -1.);
        }
        assert!(f.can_board());
        f.board();
        assert_eq!(f.mass(), mass);
        f.launch();
        while f.status == Status::Flying && f.time < 600_000. {
            let rate = f.time_warp_limit().0;
            if rate > 1. {
                f.time_warp_to(f.time + rate / 60., rate);
            } else {
                f.step(f.physics_warp_limit().0 / 60.);
            }
        }
        assert_eq!(f.body, Body::Moon);
        assert_eq!(f.status, Status::Landed);
        let mass = f.mass();
        assert_eq!(f.ladder_length(f.hatch().unwrap()), 0.);
        f.disembark(false);
        assert!(f.eva().unwrap().on_rail());
        f.grip();
        for _ in 0..700 {
            f.step_suit(Vec3::Y * -1.);
        }
        assert_eq!(f.eva().unwrap().motion, Motion::Walking);

        let mut leap = f.clone();
        leap.jump();
        for _ in 0..30 {
            leap.step_suit(Vec3::ZERO);
        }
        let mut boost = leap.clone();
        for _ in 0..120 {
            boost.step_suit(Vec3::Y);
            leap.step_suit(Vec3::ZERO);
        }
        assert_eq!(boost.eva().unwrap().motion, Motion::Falling);
        assert!((boost.eva().unwrap().thrust.len() - 2.).abs() < 1e-8);
        assert!((boost.eva().unwrap().feet - leap.eva().unwrap().feet).dot(f.up()) > 3.9);
        for _ in 0..90 {
            leap.step_suit(Vec3::ZERO);
        }
        assert_eq!(leap.eva().unwrap().motion, Motion::Walking);
        // Walk clear of the landing platform and survey two lunar sites.
        for _ in 0..120 {
            f.step_suit(Vec3::Z);
        }
        f.step_suit(Vec3::ZERO);
        assert_eq!(f.survey_site().0, SiteCheck::Log);
        f.log_site();
        let first = f.field_survey().copied();
        for _ in 0..60 {
            f.step_suit(Vec3::ZERO);
        }
        f.log_site();
        assert_eq!(first, f.field_survey().copied());
        for _ in 0..520 {
            f.step_suit(Vec3::Z);
        }
        f.step_suit(Vec3::ZERO);
        f.log_site();
        let Some(FieldSurvey::Ready([a, b])) = f.field_survey().copied() else {
            panic!("{:?} {:?}", f.field_survey(), f.survey_site());
        };
        assert_eq!(a.body, Body::Moon);
        assert!((15. ..17.).contains(&a.separation(b)));
        for _ in 0..640 {
            f.step_suit(Vec3::Z * -1.);
        }
        // Stop the trot before boosting straight up past the wide
        // descent platform to catch the real handrail on the way past.
        f.step_suit(Vec3::ZERO);
        f.jump();
        for _ in 0..300 {
            let h = f.hatch().unwrap();
            if (f.eva().unwrap().feet - h.sill).len() <= REACH {
                f.grip();
                break;
            }
            f.step_suit(Vec3::Y);
        }
        assert!(f.eva().unwrap().on_rail(), "{:?} {:?}", f.eva(), f.hatch());
        assert!(f.can_board());
        f.board();
        assert_eq!(f.field_survey(), Some(&FieldSurvey::Filed([a, b])));
        f.step(CONTROL_DT);
        assert_eq!(f.mass(), mass);
        assert!(f.altitude().abs() < 1e-4);
        assert!(f.has_control());
    }
}

#[cfg(test)]
#[path = "astronaut/escape_tests.rs"]
mod escape_tests;
