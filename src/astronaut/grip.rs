//! Project a point above the contact plane back onto the surface. Its
//! stand-off lets the pilot roll around a convex edge without losing grip.
use super::*;
use surface::{Contact, Kind};

const PALM: f64 = 0.34;
const CATCH_SPEED: f64 = 4.5;

#[derive(Clone, Copy)]
struct Anchor {
    point: Vec3,
    normal: Vec3,
    forward: Vec3,
}

fn tangent(normal: Vec3, preferred: Vec3, fallback: Vec3) -> Vec3 {
    let flat = |v: Vec3| v - normal * normal.dot(v);
    let dir = flat(preferred);
    if dir.len() > 1e-5 {
        dir
    } else {
        flat(fallback)
    }
    .normalized()
}

impl Anchor {
    fn rail(hatch: Hatch) -> Self {
        Self {
            point: hatch.sill,
            normal: hatch.up,
            forward: hatch.out * -1.,
        }
    }

    fn at(hit: Contact, up: Vec3, facing: Vec3) -> Self {
        Self {
            point: hit.point,
            normal: hit.normal,
            forward: tangent(hit.normal, up, facing),
        }
    }

    fn advance(self, f: &Flight, kind: Kind, step: Vec3) -> Self {
        let probe = self.point + self.normal * PALM + step;
        let Some(hit) = surface::nearest(f, probe, kind, PALM + 0.12) else {
            return self;
        };
        let axis = self.normal.cross(hit.normal);
        let dot = self.normal.dot(hit.normal);
        // Do not snap through thin panels or jump between distant islands.
        if dot < -0.1 || (hit.point - self.point).len() > 1.6 * PALM {
            return self;
        }
        let forward = if axis.len() > 1e-8 {
            self.forward
                .rotated(axis.normalized(), axis.len().atan2(dot))
        } else {
            self.forward
        };
        Self::at(hit, forward, self.normal)
    }
}

impl Eva {
    pub(in crate::flight) fn rides_hull(&self) -> bool {
        self.motion == Motion::Gripping && matches!(self.support, None | Some(Kind::Hull))
    }

    pub fn on_rail(&self) -> bool {
        self.motion == Motion::Gripping && self.support.is_none()
    }

    fn latch(&mut self, kind: Option<Kind>) {
        self.motion = Motion::Gripping;
        self.support = kind;
        self.thrust = Vec3::ZERO;
        self.moving = false;
        self.braking = false;
    }
}

impl Flight {
    fn grip_target(&self) -> Option<(Option<Kind>, Anchor)> {
        let eva = self.eva()?;
        if !self.eva_controllable()
            || eva.motion == Motion::Gripping
            || self.personal_chute().is_some_and(|p| p.opening > 0.)
        {
            return None;
        }
        let free = eva.motion == Motion::Jetpack;
        // A running jump or a low-gravity boost can reach a high rail
        // without a ladder. Hold the rail before trying to board.
        if let Some(hatch) = self.hatch()
            && self.status != Status::Crashed
            && (free || eva.motion == Motion::Falling)
            && (eva.feet - hatch.sill).len() <= REACH
            && (eva.velocity - hatch.velocity).len() <= CATCH_SPEED
        {
            return Some((None, Anchor::rail(hatch)));
        }
        let suit = self.suit()?;
        let up = suit.direction();
        if free {
            let spin = self.attitude.basis.world(self.angular_velocity());
            if (suit.vel - self.vel - spin.cross(suit.pos - self.pos)).len() > CATCH_SPEED {
                return None;
            }
        }
        // Catch from either end of a tumbling suit, without requiring a
        // particular camera heading or a mouse hit on a thin feature.
        let mut best = None;
        let mut range = REACH + 0.20;
        for kind in [Kind::Hull, Kind::Site, Kind::Terrain] {
            if free && kind != Kind::Hull {
                continue;
            }
            for offset in [0., 0.43, -0.43] {
                let probe = suit.pos + up * offset;
                let Some(hit) = surface::nearest(self, probe, kind, range) else {
                    continue;
                };
                // Ordinary ground is already walkable. Do not steal the
                // catch from a nearby wall by grabbing the floor.
                if !free && hit.normal.dot(up) > 0.78 && (hit.point - eva.feet).dot(up) < 0.18 {
                    continue;
                }
                // Prefer the torso probe on flat walls. Keep the feet
                // clear of the floor on the first upward reach.
                range = (hit.distance - 1e-5).max(0.);
                best = Some((Some(kind), Anchor::at(hit, up, eva.facing)));
            }
        }
        best
    }

    pub fn can_grip(&self) -> bool {
        self.grip_target().is_some()
    }

    pub(crate) fn grip(&mut self) {
        let Some(mut eva) = self.crew.outside else {
            return;
        };
        if eva.motion == Motion::Gripping {
            if self.status == Status::Flying && eva.rides_hull() {
                self.release_hull(&mut eva);
            } else {
                eva.support = None;
                self.let_go(&mut eva);
            }
        } else if let Some((kind, anchor)) = self.grip_target() {
            if eva.motion == Motion::Jetpack {
                self.crew.supported = Some(Box::new(self.take_free_suit()));
            }
            eva.latch(kind);
            self.attach(&mut eva, anchor, Vec3::ZERO);
        } else {
            return;
        }
        self.crew.outside = Some(eva);
    }

    fn release_hull(&mut self, eva: &mut Eva) {
        self.insert_ship_slot(1);
        let mut suit = self.crew.supported.take().unwrap();
        suit.crew.strain = self.crew.strain;
        suit.crew.blackout = self.crew.blackout;
        self.companions.push((*suit).into());
        eva.support = None;
        eva.motion = Motion::Jetpack;
    }

    fn on_ground(&mut self, eva: &mut Eva, anchor: Anchor, velocity: Vec3) {
        let center = self.body.center(self.time);
        eva.feet = anchor.point;
        eva.velocity = center.v + self.body.surface_velocity(eva.feet - center.r) + velocity;
        eva.facing = anchor.forward;
        let suit = self.crew.supported.as_mut().unwrap();
        suit.time = self.time;
        eva.place(suit, anchor.normal, self.body.rotation().spin());
    }

    /// A surviving free suit becomes a surface walker. Keep its thermal
    /// state, spent pack and crew strain when leaving the encounter solver.
    pub(super) fn touch_down(&mut self, eva: &mut Eva) {
        let mut suit = self.take_free_suit();
        let up = suit.up();
        let forward = tangent(up, eva.facing, suit.east());
        let center = suit.body.position(self.time);
        let terrain = suit.body.radius() + self.terrain.height(suit.body, up, self.time);
        let above = suit.pos + up * half_height();
        let depth = ((above - center).len() - terrain).max(0.);
        let drop = site_feet(self, above).map_or(depth, |local| {
            suit_descent(local, self.body.rotation().carry(up, -self.time), depth)
        });
        suit.pack_force = Vec3::ZERO;
        suit.airframe.canopy_trim = None;
        suit.ground.release();
        suit.recovery.collapse();
        self.crew.supported = Some(Box::new(suit));
        eva.motion = Motion::Walking;
        eva.thrust = Vec3::ZERO;
        eva.moving = false;
        eva.braking = false;
        self.on_ground(
            eva,
            Anchor {
                point: above - up * drop,
                normal: up,
                forward,
            },
            Vec3::ZERO,
        );
    }

    // Land on the first ledge below, or descend under local gravity. The
    // launch clock can be frozen on the pad while the pilot is still moving.
    fn let_go(&mut self, eva: &mut Eva) {
        let up = self.up();
        let normal = self.suit().unwrap().direction();
        let forward = tangent(up, eva.facing, normal);
        let side = normal - up * normal.dot(up);
        // Unfold away from a wall and clear the helmet under a ceiling.
        let clearance = (-normal.dot(up)).clamp(0., 1.) * (2. * half_height() + 0.05);
        let mut point = eva.feet + side * 0.49 - up * clearance;
        eva.motion = Motion::Falling;
        eva.moving = false;
        if self.status == Status::Pad
            && let Some(hatch) = self.hatch()
            && (eva.feet - hatch.sill).len() < REACH
        {
            point = hatch.sill;
            eva.motion = Motion::AccessArm;
        }
        self.on_ground(
            eva,
            Anchor {
                point,
                normal: up,
                forward,
            },
            Vec3::ZERO,
        );
    }

    pub(crate) fn jump(&mut self) {
        let Some(mut eva) = self.crew.outside else {
            return;
        };
        if !matches!(eva.motion, Motion::Walking | Motion::AccessArm) {
            return;
        }
        let center = self.body.center(self.time);
        let r = eva.feet - center.r;
        let up = r.normalized();
        let speed = eva.velocity - center.v - self.body.surface_velocity(r);
        let run = if eva.moving {
            speed - up * speed.dot(up)
        } else {
            Vec3::ZERO
        };
        // Preserve horizontal momentum. A longer push-off at speed gives a
        // sprint more height too. Local gravity determines the airtime.
        let lift = 2.85 + 0.24 * run.len();
        eva.motion = Motion::Falling;
        eva.moving = true;
        let anchor = Anchor {
            point: eva.feet,
            normal: up,
            forward: tangent(up, eva.facing, self.east()),
        };
        self.on_ground(&mut eva, anchor, run + up * lift);
        self.crew.outside = Some(eva);
    }

    // Integrate relative to the rotating surface. Keep small displacements
    // local even on Lune, where the origin is hundreds of millions of metres away.
    pub(super) fn airborne(&mut self, eva: &mut Eva, hatch: Hatch, start: f64, input: Vec3) {
        let elapsed = self.time - start;
        let dt = if self.status == Status::Pad {
            CONTROL_DT
        } else {
            elapsed
        };
        let old = self.body.center(start);
        let radial = eva.feet - old.r;
        let carry = |v| self.body.rotation().carry(v, elapsed);
        let r = carry(radial);
        let up = r.normalized();
        let center = self.body.center(self.time).r;
        let (right, out) = hatch.surface_axes(up);
        let velocity = carry(eva.velocity - old.v - self.body.surface_velocity(radial));
        // Keep a running leap ballistic until the player fires the pack.
        eva.thrust = if input.y == 0. {
            Vec3::ZERO
        } else {
            (right * input.x + out * input.z + up * input.y).normalized() * 2.
        };
        // A jump or a release from a building stays in the rotating frame
        // (even on the frozen pad). Use the same pack and deployment limits
        // as a bailout, with its force applied to the local trajectory.
        let suit = self.crew.supported.as_mut().unwrap();
        let mut force = eva.thrust;
        if suit.parachute(0).is_some_and(|p| p.armed && !p.spent) {
            let arc = suit.arc();
            suit.recovery.advance(
                &suit.ground.hulls[0],
                suit.thermal.failed(),
                arc,
                &suit.terrain,
                dt,
            );
            if suit.chute_opening(0) > 0. {
                let trim = eva.steer_canopy(suit, input, dt);
                let area = Part::suit().spec().chute_area * suit.chute_opening(0).powi(2);
                let density = air_density(suit.body, suit.center_altitude());
                force = trim.force(velocity, 0.5 * density * velocity.len() * area)
                    * suit.mass().recip();
            }
        }
        let g = force.len() / G0;
        suit.load_g = g;
        self.crew.expose(g, dt);
        let acceleration = force - up * (self.body.mu() / r.dot(r));
        let mut next = velocity + acceleration * dt;
        let displacement = (velocity + next) * (0.5 * dt);
        let mut point = center + (r + displacement);
        let mut landed = None;
        let vertical = displacement.dot(up);
        if vertical <= 0. {
            let above = point - up * vertical;
            if let Some(local) = site_feet(self, above) {
                let drop =
                    suit_descent(local, self.body.rotation().carry(up, -self.time), -vertical);
                if drop < -vertical {
                    point = above - up * drop;
                    landed = Some(Motion::Walking);
                }
            }
            if self.status == Status::Pad {
                let delta = point - hatch.sill;
                let h = delta.dot(up);
                if h <= 0.
                    && h >= vertical - 1e-7
                    && delta.dot(right).abs() <= ARM_WIDTH * 0.5
                    && (0.0..=ARM_LENGTH).contains(&delta.dot(out))
                {
                    point = point - up * h;
                    landed = Some(Motion::AccessArm);
                }
            }
        }
        let dir = (point - center).normalized();
        let floor = self.body.radius() + self.terrain.height(self.body, dir, self.time);
        if (point - center).len() <= floor {
            point = center + dir * floor;
            landed = Some(Motion::Walking);
        }
        if let Some(motion) = landed {
            self.crew.supported.as_mut().unwrap().recovery.collapse();
            eva.motion = motion;
            eva.moving = false;
            eva.thrust = Vec3::ZERO;
            next = Vec3::ZERO;
        }
        let forward = if eva.canopy.heading == Vec3::ZERO {
            tangent(up, carry(eva.facing), right)
        } else {
            eva.canopy.heading
        };
        self.on_ground(
            eva,
            Anchor {
                point,
                normal: up,
                forward,
            },
            next,
        );
    }

    pub(super) fn clamber(
        &mut self,
        eva: &mut Eva,
        hatch: Hatch,
        (pos, basis): (Vec3, rotation::Basis),
        start: f64,
        input: Vec3,
    ) {
        let dt = self.time - start;
        let suit = self.suit().unwrap();
        let mut anchor = match eva.support {
            None => Anchor::rail(hatch),
            Some(Kind::Hull) => {
                let rotate = |v| self.attitude.basis.world(basis.local(v));
                Anchor {
                    point: self.pos + rotate(eva.feet - pos),
                    normal: rotate(suit.direction()),
                    forward: rotate(eva.facing),
                }
            }
            Some(_) => {
                let carry = |v| self.body.rotation().carry(v, dt);
                let point =
                    self.body.center(self.time).r + carry(eva.feet - self.body.center(start).r);
                Anchor {
                    point,
                    normal: carry(suit.direction()),
                    forward: carry(eva.facing),
                }
            }
        };
        if eva.rides_hull() && matches!(self.status, Status::Flying | Status::Crashed) {
            self.crew.supported.as_mut().unwrap().step_to(self.time);
            if self.status == Status::Crashed || self.hatch().is_none() {
                self.release_hull(eva);
                return;
            }
        }
        let mut velocity = Vec3::ZERO;
        eva.moving = false;
        if input.x != 0. || input.z != 0. {
            // First movement from the rail reaches the adjacent hull.
            if eva.on_rail()
                && let Some(hit) =
                    surface::nearest(self, hatch.sill, Kind::Hull, hatch.stand_off + REACH)
            {
                anchor = Anchor::at(hit, hatch.up, hatch.out);
                eva.support = Some(Kind::Hull);
            }
            if let Some(kind) = eva.support {
                let right = anchor.forward.cross(anchor.normal);
                let dir = (right * input.x + anchor.forward * input.z).normalized();
                let dt = if self.status == Status::Pad {
                    CONTROL_DT
                } else {
                    dt
                };
                let speed = match eva.pace {
                    Pace::Walk => 0.33,
                    Pace::Trot => 0.85,
                    Pace::Gallop => 1.4,
                };
                let next = anchor.advance(self, kind, dir * (dt * speed));
                let travel = next.point - anchor.point;
                // A support change can pivot about a stationary fingertip.
                // Bound the relative momentum to the deliberate climbing pace.
                if dt > 0. && (travel.len() > 1e-7 || (next.normal - anchor.normal).len() > 1e-7) {
                    let turn = (next.normal - anchor.normal).len() * PALM;
                    let length = (travel.len() + turn).min(dt * speed);
                    velocity = travel.normalized() * (length / dt);
                    eva.moving = true;
                    let sign = if input.z < 0. { -1. } else { 1. };
                    eva.stride = (eva.stride + sign * length * TAU / CLIMB_STRIDE).rem_euclid(TAU);
                }
                anchor = next;
            }
        }
        self.attach(eva, anchor, velocity);
        // Step back onto the apron at the bottom of a wall. Otherwise
        // the hull probe could take a climber under a parked rocket.
        if self.status != Status::Flying
            && eva.support != Some(Kind::Terrain)
            && velocity.dot(self.up()) < -0.05
        {
            let r = eva.feet - self.body.position(self.time);
            let floor = self.terrain.height(self.body, r.normalized(), self.time);
            if r.len() - self.body.radius() - floor < PALM {
                eva.support = None;
                self.let_go(eva);
            }
        }
    }

    /// An inelastic catch removes relative motion while preserving mass
    /// centre, bulk velocity and angular momentum. While climbing, include
    /// the pilot's own tangent momentum in the constraint.
    fn attach(&mut self, eva: &mut Eva, anchor: Anchor, travel: Vec3) {
        use crate::inertia::Tensor;
        if self.status != Status::Flying || !eva.rides_hull() {
            self.on_ground(eva, anchor, travel);
            return;
        }
        let mass = self.mass();
        let suit = self.crew.supported.as_mut().unwrap();
        let q = suit.mass() / (mass + suit.mass());
        let reduced = mass * q;
        let r = suit.pos - self.pos;
        let dv = suit.vel - self.vel;
        let total = self.attitude.momentum + suit.angular_momentum() + r.cross(dv) * reduced;
        let point = anchor.point - self.pos;
        let arm = point + anchor.normal * half_height();
        let held = rotation::Basis {
            nose: anchor.normal,
            right: anchor.normal.cross(anchor.forward).normalized(),
        };
        let world_inertia = |inertia: Tensor, frame: rotation::Basis| {
            Tensor::symmetric(|w| frame.world(inertia.apply(frame.local(w))))
        };
        let body = self.airframe.properties(&self.stages).inertia.body;
        let ship = world_inertia(body, self.attitude.basis);
        let mut inertia = ship;
        inertia.accumulate(
            world_inertia(suit.airframe.properties(&suit.stages).inertia.body, held),
            1.,
        );
        inertia.accumulate(Tensor::shift(arm), reduced);
        let spin = inertia.inverse().apply(total - arm.cross(travel) * reduced);
        self.pos = self.pos + (r - arm) * q;
        self.vel = self.vel + (dv - spin.cross(arm) - travel) * q;
        self.attitude.momentum = ship.apply(spin);
        self.coast = None;
        suit.coast = None;
        suit.pack_force = Vec3::ZERO;
        eva.feet = self.pos + point;
        eva.velocity = self.vel + spin.cross(point) + travel;
        eva.facing = anchor.forward;
        eva.place(suit, anchor.normal, spin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pilot() -> Flight {
        Flight::try_new(&Craft::decode("KSP7 0 AaBaDa").unwrap()).unwrap()
    }

    #[test]
    fn astronaut_climbs_around_canopy_onto_ceiling_drops_and_catches_again() {
        let mut f = pilot();
        f.disembark(false);
        let mut eva = *f.eva().unwrap();
        eva.motion = Motion::Walking;
        // Reach the front of the station canopy at the lip, then back
        // down the face and around the corner to the underside.
        let anchor = Anchor {
            point: ground::site_world(Vec3::new(85., 3.8, -39.), 0.),
            normal: Vec3::Y,
            forward: Vec3::Z * -1.,
        };
        f.on_ground(&mut eva, anchor, Vec3::ZERO);
        f.crew.outside = Some(eva);
        assert!(f.can_grip());
        f.grip();
        assert_eq!(f.eva().unwrap().support, Some(Kind::Site));
        assert!(f.suit().unwrap().direction().dot(Vec3::Z) > 0.999);
        for _ in 0..82 {
            f.step_suit(Vec3::Z * -1.);
            let suit = f.suit().unwrap();
            assert!(suit.direction().dot(f.eva().unwrap().facing).abs() < 1e-8);
        }
        let grip = f.eva().unwrap();
        let p = ground::site_position(grip.feet, 0.);
        assert!((p.y - 4.375).abs() < 1e-6 && p.z < -39.8, "{p:?}");
        assert!(f.suit().unwrap().direction().dot(Vec3::Y) < -0.999);
        let old = grip.feet;
        for _ in 0..20 {
            f.step_suit(Vec3::ZERO);
        }
        assert_eq!(f.eva().unwrap().feet, old);
        f.grip();
        assert_eq!(f.eva().unwrap().motion, Motion::Falling);
        f.step_suit(Vec3::ZERO);
        f.grip();
        assert_eq!(f.eva().unwrap().motion, Motion::Gripping);
        f.grip();
        for _ in 0..80 {
            f.step_suit(Vec3::ZERO);
        }
        assert_eq!(f.eva().unwrap().motion, Motion::Walking);
        assert!((f.eva().unwrap().feet.len() - EARTH_RADIUS).abs() < 1e-5);
    }

    #[test]
    fn astronaut_catches_a_spinning_hull_away_from_the_hatch_at_any_roll() {
        for roll in [0., 1.4, std::f64::consts::PI] {
            let mut f = pilot();
            f.orbit_test();
            f.attitude.momentum = Vec3::new(300., -65., 80.);
            f.disembark(false);
            let hatch = f.hatch().unwrap();
            let normal = hatch.out * -1.;
            let probe = hatch.sill - hatch.out * ((hatch.sill - f.pos).dot(hatch.out) * 2.);
            let hit = surface::nearest(&f, probe, Kind::Hull, 1.2).unwrap();
            assert!(hit.normal.dot(normal) > 0.7);
            let center = hit.point + hit.normal * 0.7;
            let up = hatch.up.rotated(hatch.right, roll);
            let mut eva = *f.eva().unwrap();
            eva.feet = center - up * half_height();
            eva.facing = hatch.right.cross(up);
            eva.velocity = f.vel + normal * -7.;
            eva.place(&mut f.companions[0], up, Vec3::ZERO);
            f.crew.outside = Some(eva);
            assert!(!f.can_grip());
            eva.velocity = f.vel + normal * -0.4;
            eva.place(&mut f.companions[0], up, Vec3::ZERO);
            f.crew.outside = Some(eva);
            assert!(!f.can_board());
            assert!(f.can_grip());
            f.grip();
            assert_eq!(f.eva().unwrap().support, Some(Kind::Hull));
            let held = |f: &Flight| f.attitude.basis.local(f.eva().unwrap().feet - f.pos);
            let before = held(&f);
            for _ in 0..20 {
                f.step_suit(Vec3::ZERO);
            }
            assert!((held(&f) - before).len() < 1e-6);
            for _ in 0..40 {
                f.step_suit(Vec3::X);
            }
            assert!((held(&f) - before).len() > 0.3);
            f.grip();
            assert_eq!(f.eva().unwrap().motion, Motion::Jetpack);
            assert_eq!(f.ships().count(), 2);
            f.step_suit(Vec3::ZERO);
            assert!(f.suit().unwrap().pos.len().is_finite());
        }
    }
}
