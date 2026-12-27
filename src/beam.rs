//! Short, staged thermal pulses. Predict visibility in the emitter's
//! translating frame. Only the accepted part of a lit interval enters
//! the ordinary heat balance, including when a contact shortens a step.
use super::{Body, Flight, Status, Vec3, ground, intercraft::placed};
use crate::encounter::Piece;

#[path = "beam_ground.rs"]
mod beam_ground;
use beam_ground::{Landscape, Shade};

const RANGE: f64 = 500.;
const DURATION: f64 = 1.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    body: usize,
    member: usize,
}

#[derive(Clone, Copy)]
struct Ray {
    offset: Vec3,
    axis: Vec3,
    spin: Vec3,
}

impl Ray {
    fn at(self, t: f64) -> (Vec3, Vec3) {
        let rate = self.spin.len();
        if rate == 0. || t == 0. {
            return (self.offset, self.axis);
        }
        let n = self.spin * rate.recip();
        (
            self.offset.rotated(n, rate * t),
            self.axis.rotated(n, rate * t),
        )
    }
}

pub(super) struct Surface {
    // Clamps and static structures stop light without taking damage.
    target: Option<Target>,
    piece: Piece,
    center: Vec3,
    vel: Vec3,
    spin: Vec3,
    // Maximum relative motion of a material point and the ray per second.
    speed: f64,
}

struct Cast<'a> {
    ray: Ray,
    surfaces: &'a [Surface],
    landscape: Option<Landscape<'a>>,
    length: f64,
}

#[derive(Default)]
struct Window {
    first: Option<Option<Target>>,
    samples: usize,
}

impl Cast<'_> {
    // A point on the moving ray travels no farther than speed * dt
    // relative to the solid over either half of this interval. Test an
    // outer envelope for possible blockers and a contracted one for a
    // guaranteed receiver. A fast crossing can start and end in the dark.
    fn visible(&self, t: f64, half: f64) -> (Option<Target>, f64, bool) {
        let (origin, axis) = self.ray.at(t);
        let mut first = None;
        let mut near = self.length;
        let mut far = f64::INFINITY;
        let mut next = f64::INFINITY;
        for s in self.surfaces {
            let piece = s.piece.rotated(s.spin, t);
            let p = origin - s.center - s.vel * t;
            let margin = half * s.speed;
            let Some(start) = piece.ray_entry(p, axis, self.length, margin) else {
                continue;
            };
            if first == Some(s.target) {
                near = near.min(start);
            } else if start < near || first.is_none() {
                if first.is_some() {
                    next = next.min(near);
                }
                first = Some(s.target);
                near = start;
                far = f64::INFINITY;
            } else {
                next = next.min(start);
                continue;
            }
            let bound = if margin == 0. {
                start
            } else {
                piece
                    .ray_entry(p, axis, self.length, -margin)
                    .unwrap_or(f64::INFINITY)
            };
            far = far.min(bound);
        }
        let certain = first.is_none() || far.is_finite() && far <= next;
        let target = first.flatten();
        // During flight only a possible receiver needs a terrain test.
        // At the accepted pose also clip beams aimed into empty space.
        if let Some(field) = &self.landscape
            && (half == 0. || (certain && target.is_some()))
        {
            let end = if half == 0. { near } else { far };
            match field.cast(t, half, self.ray, (origin, axis), near, end) {
                Shade::Blocked(depth) => return (None, depth, true),
                Shade::Uncertain => return (target, near, false),
                Shade::Clear => {}
            }
        }
        (target, near, certain)
    }

    fn change(&self, start: f64, end: f64, window: &mut Window) -> Option<f64> {
        let mid = (start + end) * 0.5;
        window.samples += 1;
        // Resolve silhouettes to a fraction of a microsecond. Bound the
        // work even for lights grazing two nearly coincident faces.
        let half = if end - start <= 0.5e-6 || window.samples >= 128 {
            0.
        } else {
            mid - start
        };
        let (visible, _, certain) = self.visible(mid, half);
        if certain {
            let first = window.first.get_or_insert(visible);
            return (*first != visible).then_some(start);
        }
        self.change(start, mid, window)
            .or_else(|| self.change(mid, end, window))
    }

    fn interval(&self, dt: f64) -> (Option<Target>, f64) {
        let mut w = Window::default();
        let end = self.change(0., dt, &mut w).unwrap_or(dt);
        (w.first.unwrap(), end)
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Emitter {
    member: usize,
    until: f64,
    distance: f64,
}

/// Inertial endpoints of the last accepted ray for display.
#[derive(Debug, Clone, Copy)]
pub struct Beam {
    pub start: Vec3,
    pub end: Vec3,
}

impl Flight {
    pub(super) fn fires_beam(&self, row: usize) -> bool {
        let group = self.group(row);
        group.instances.iter().enumerate().any(|(slot, v)| {
            v.part.spec().beam_energy > 0.
                && group.actions.contains(&v.index)
                && !self.spent_beams.contains(self.ground.hulls[row].id(slot))
        })
    }

    pub(super) fn arm_beams(&mut self) {
        let row = self.stages.len() - 1;
        if !self.fires_beam(row) {
            return;
        }
        for slot in 0..self.group(row).instances.len() {
            let v = self.group(row).instances[slot];
            if v.part.spec().beam_energy > 0. && self.group(row).actions.contains(&v.index) {
                self.fire_beam(self.hardware_id(slot));
            }
        }
    }

    pub(super) fn fire_beam(&mut self, member: usize) {
        if self.spent_beams.insert(member) {
            self.emitters.push(Emitter {
                member,
                until: self.time + DURATION,
                distance: 0.,
            });
        }
    }

    fn muzzle(&self, id: usize) -> Option<(Ray, f64)> {
        let group = self.display_group();
        let slot = (0..group.instances.len()).find(|&s| self.hardware_id(s) == id)?;
        let body = self.collider(0);
        if body.hull.damage[slot] >= 100 || self.thermal.failed().contains(id) || self.jammed(slot)
        {
            return None;
        }
        let emitter = group.instances[slot];
        let spec = emitter.part.spec();
        let [x, y, z] = emitter.direction([0., 0., 1.]);
        let axis = body
            .basis
            .world(
                body.hull
                    .pose(slot)
                    .direction(Vec3::new(x.into(), y.into(), z.into())),
            )
            .normalized();
        let center = body
            .basis
            .world(body.hull.member(slot).1 - body.props.center);
        Some((
            Ray {
                offset: center + axis * (0.5 * f64::from(spec.mount_depth)),
                axis,
                spin: body.spin,
            },
            spec.beam_energy / DURATION,
        ))
    }

    pub fn beams(&self) -> impl Iterator<Item = Beam> + '_ {
        self.emitters.iter().filter_map(|e| {
            let (ray, _) = self.muzzle(e.member)?;
            let start = self.pos + ray.offset;
            (e.distance > 0.).then_some(Beam {
                start,
                end: start + ray.axis * e.distance,
            })
        })
    }

    fn cast<'a>(
        &'a self,
        source: Target,
        ray: Ray,
        dt: f64,
        out: &'a mut Vec<Surface>,
    ) -> Cast<'a> {
        let ship = self.ship(source.body).unwrap();
        let offset = ray.offset.len();
        let turn = ray.spin.len();
        out.clear();
        let mut screen = |target, piece: Piece, center: Vec3, vel: Vec3, spin: Vec3| {
            let (r, size) = piece.bounds();
            let arm = r.len() + size;
            let speed = vel.len();
            // At an intersection range cannot exceed the distance
            // between centers plus both arms and relative travel.
            let range = RANGE.min(center.len() + arm + offset + speed * dt);
            let rate = speed + turn * (offset + range) + spin.len() * arm;
            let p = center + r - ray.offset;
            let along = p.dot(ray.axis).clamp(0., RANGE);
            let radial = p - ray.axis * along;
            if radial.dot(radial) <= (size + rate * dt).powi(2) {
                out.push(Surface {
                    target,
                    piece,
                    center,
                    vel,
                    spin,
                    speed: rate,
                });
            }
        };
        for body in 0..self.body_count() {
            let b = self.collider(body);
            if b.body != ship.body {
                continue;
            }
            let center = b.pos - ship.pos;
            let vel = b.vel - ship.vel;
            let speed = vel.len();
            // A waiting vehicle can still carry hardware that drops on
            // ignition. Its model origin belongs to the full pad assembly.
            let waiting = self.ship(body).filter(|s| s.status == Status::Pad);
            let origin = waiting.map_or(b.props.center, |s| s.geometry(b.props).1);
            let radius = b.hull.radius(origin);
            let reach = radius + offset + speed * dt;
            if center.dot(center) > (RANGE + reach).powi(2) {
                continue;
            }
            for solid in b.hull.solids() {
                let slot = solid.slot;
                let target = Target {
                    body,
                    member: b.hull.id(slot),
                };
                if target == source || (solid.leg() && b.gear == super::Gear::Missing) {
                    continue;
                }
                let piece = placed(
                    b.hull.member_piece(solid, b.gears.at(solid.slot)),
                    b.hull.pose(slot),
                    origin,
                    b.basis,
                );
                screen(
                    waiting.is_none().then_some(target),
                    piece,
                    center,
                    vel,
                    b.spin,
                );
            }
        }
        if ship.body == Body::Earth {
            let deck = ground::site_world(Vec3::ZERO, self.time);
            let center = deck - ship.pos;
            let vel = Body::Earth.surface_velocity(deck) - ship.vel;
            let rotation = Body::Earth.rotation();
            let spin = rotation.spin();
            // In deck axes the emitter's center moves by at most the
            // relative translation plus rotation of its initial arm.
            let reach = RANGE + offset + (vel.len() + spin.len() * center.len()) * dt;
            for block in ground::site_solids(ship.pos, self.time, reach) {
                let piece = block.transform(|p| rotation.carry(p, self.time));
                screen(None, piece, center, vel, spin);
            }
        }
        Cast {
            ray,
            surfaces: out,
            landscape: Landscape::new(ship, &self.terrain, ray, dt),
            length: RANGE,
        }
    }

    pub(super) fn begin_light(&mut self, target: f64) -> f64 {
        let mut end = target.min(self.time + super::CONTROL_DT);
        // Reuse the writer's candidate storage across frames. A receiver
        // holds watts until the global visibility edge is known. Only the
        // accepted step commits that dose, even after a shorter contact trial.
        let mut surfaces = std::mem::take(&mut self.contacts.beam_surfaces);
        for body in 0..=self.companions.len() {
            for i in 0..self.ship(body).unwrap().emitters.len() {
                let ship = self.ship(body).unwrap();
                let e = ship.emitters[i];
                if e.until <= self.time {
                    continue;
                }
                let Some((ray, watts)) = ship.muzzle(e.member) else {
                    continue;
                };
                end = end.min(e.until);
                let source = Target {
                    body,
                    member: e.member,
                };
                let cast = self.cast(source, ray, end - self.time, &mut surfaces);
                let (hit, dt) = cast.interval(end - self.time);
                end = end.min((self.time + dt).max(self.time.next_up()));
                if let Some(target) = hit {
                    let receiver = self.collider(target.body);
                    let slot = (0..receiver.hull.damage.len())
                        .find(|&i| receiver.hull.id(i) == target.member)
                        .expect("the beam hit a present member");
                    let power = receiver.heat_weights(slot, ray.axis).map(|w| w * watts);
                    if let Some(ship) = self.ship_mut(target.body) {
                        ship.thermal.illuminate(target.member, power);
                    } else {
                        self.piece_mut(target.body)
                            .thermal
                            .illuminate(target.member, power);
                    }
                }
            }
        }
        self.contacts.beam_surfaces = surfaces;
        end
    }

    pub(super) fn end_light(&mut self) {
        // The trial may have been shortened by a collision or another
        // light. Clip the displayed line against the accepted poses.
        let mut surfaces = std::mem::take(&mut self.contacts.beam_surfaces);
        for body in 0..=self.companions.len() {
            let ship = self.ship_mut(body).unwrap();
            ship.thermal.clear_light();
            if ship.emitters.is_empty() {
                continue;
            }
            let mut emitters = std::mem::take(&mut ship.emitters);
            emitters.retain_mut(|e| {
                if e.until <= self.time {
                    return false;
                }
                let Some((ray, _)) = self.ship(body).unwrap().muzzle(e.member) else {
                    return false;
                };
                let source = Target {
                    body,
                    member: e.member,
                };
                e.distance = self.cast(source, ray, 0., &mut surfaces).visible(0., 0.).1;
                true
            });
            self.ship_mut(body).unwrap().emitters = emitters;
        }
        self.contacts.beam_surfaces = surfaces;
        for d in &mut self.debris {
            d.thermal.clear_light();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::{Craft, Part},
        flight::{CONTROL_DT, Debris},
    };

    // Free heating rate before losses to radiation, air and neighbouring parts.
    fn probe_heating_rate() -> f64 {
        let emitter = Part::from_code(b'Z'.into()).unwrap();
        let capacity = Part::Probe.spec().dry * 850.;
        emitter.spec().beam_energy / (DURATION * capacity)
    }

    #[test]
    fn t06_moving_shade_crosses_between_observations() {
        let emitter = Ray {
            offset: Vec3::ZERO,
            axis: Vec3::Z,
            spin: Vec3::ZERO,
        };
        let mut surfaces = [
            Surface {
                target: Some(Target { body: 0, member: 0 }),
                piece: Piece::tapered(Vec3::ZERO, Vec3::Y, 1., 1., 1.),
                center: Vec3::Z * 10.,
                vel: Vec3::ZERO,
                spin: Vec3::ZERO,
                speed: 0.,
            },
            Surface {
                target: Some(Target { body: 1, member: 0 }),
                piece: Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.1, 1., 0.1)),
                center: Vec3::Z * 5. - Vec3::X * 0.5,
                vel: Vec3::X,
                spin: Vec3::ZERO,
                speed: 1.,
            },
        ];
        let mut time = 0.;
        let mut heat = [0.; 2];
        for (id, edge) in [(0, 0.4), (1, 0.6), (0, 1.)] {
            let cast = Cast {
                ray: emitter,
                surfaces: &surfaces,
                landscape: None,
                length: 20.,
            };
            let (hit, dt) = cast.interval(1. - time);
            assert_eq!(hit.unwrap().body, id);
            heat[id] += 20. * dt;
            time += dt;
            surfaces[1].center = surfaces[1].center + Vec3::X * dt;
            assert!((time - edge).abs() < 5e-7);
        }
        assert!((heat[0] - 16.).abs() < 2e-5 && (heat[0] + heat[1] - 20.).abs() < 1e-8);

        // Now swing an offset sphere through the beam. The first
        // crossing is where its transverse coordinate reaches the radius.
        let blocker = &mut surfaces[1];
        blocker.piece = Piece::sphere(Vec3::X, 0.1);
        blocker.center = Vec3::Z * 5.;
        blocker.vel = Vec3::ZERO;
        blocker.spin = Vec3::Y * std::f64::consts::PI;
        blocker.speed = 1.1 * blocker.spin.len();
        let cast = Cast {
            ray: emitter,
            surfaces: &surfaces,
            landscape: None,
            length: 20.,
        };
        let (hit, t) = cast.interval(1.);
        assert_eq!(hit.unwrap().body, 0);
        assert!((t - 0.1_f64.acos() / std::f64::consts::PI).abs() < 5e-7);
    }

    #[test]
    fn t06_beam_terrain_opens_after_excavation() {
        // Put two vehicles in separate pits. A third cut connects them.
        let body = Body::Moon;
        let time = 5200.;
        let primary = body.center(time);
        let rotation = body.rotation();
        let mut f = orbit();
        f.body = body;
        f.time = time;
        f.emitters[0].until = time + DURATION;
        let mut terrain = crate::terrain::Terrain::default();
        let up = Vec3::Y * (-1.);
        let radius = body.radius() + terrain.height(body, up, 0.) - 2.;
        let site = |x| up * radius + Vec3::X * x;
        for x in [-24., 24.] {
            terrain.excavate(body, site(x), 20., 5.).unwrap();
        }
        // Align the firing face with the eastward tangent, the stack
        // with the polar axis. Both sites rotate with the terrain.
        let original = f.attitude.basis;
        let side = f.muzzle(f.emitters[0].member).unwrap().0.axis;
        let carry = |v: Vec3| {
            rotation.carry(
                Vec3::new(
                    v.dot(side),
                    v.dot(original.nose.cross(side)),
                    v.dot(original.nose),
                ),
                time,
            )
        };
        f.attitude.basis.nose = carry(original.nose);
        f.attitude.basis.right = carry(original.right);
        f.set_sas(false);
        let ray = f.muzzle(f.emitters[0].member).unwrap().0;
        let place = |s: &mut Flight, local| {
            s.time = time;
            s.pos = primary.r + local;
            s.vel = primary.v + body.surface_velocity(local);
        };
        place(&mut f, rotation.carry(site(-24.), time) - ray.offset);
        let mut probe = Flight::try_new(&Craft::decode("KSP7 0 Pa").unwrap()).unwrap();
        probe.orbit_test_at(body);
        place(&mut probe, rotation.carry(site(24.), time));
        f.companions.push(probe.into());
        f.set_terrain(terrain.clone());
        let mut open = f.clone();
        terrain.excavate(body, site(0.), 32., 6.).unwrap();
        open.set_terrain(terrain);
        for s in [&mut f, &mut open] {
            s.step(CONTROL_DT);
        }
        let beam = f.beams().next().unwrap();
        let p = beam.end - body.position(f.time);
        let clearance = p.len() - body.radius() - f.terrain.height(body, p.normalized(), f.time);
        let clear = open.beams().next().unwrap();
        assert!((10. ..21.).contains(&(beam.end - beam.start).len()) && clearance.abs() < 0.002);
        assert!((47. ..48.).contains(&(clear.end - clear.start).len()));
        assert!(f.companions[0].part_heat(0).unwrap().kelvin <= 288.);
        let rise = open.companions[0].part_heat(0).unwrap().mean_kelvin() - 288.;
        assert!(
            (rise - probe_heating_rate() * CONTROL_DT).abs() < 0.1,
            "{rise}"
        );
    }

    #[test]
    fn t06_beam_terrain_crossing_retimes_the_pulse() {
        // A shared descent brings the front of the receiver behind the
        // launch plain halfway through this interval. The ground must
        // truncate the light even though the two shapes move together.
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Pa").unwrap()).unwrap();
        f.launch();
        let up = (Vec3::Y * Body::Earth.radius() + Vec3::Z * 180.).normalized();
        let speed = 120.;
        let height = 20. - 0.625 + 0.5 * CONTROL_DT * speed;
        f.pos = up * (Body::Earth.radius() + height);
        f.vel = up * (-speed);
        let mut b = f.clone();
        b.pos = f.pos - up * 20.;
        f.attitude.basis.right = Vec3::X;
        f.attitude.basis.nose = up.cross(Vec3::X);
        b.attitude.basis = f.attitude.basis;
        f.companions.push(b.into());
        let ray = Ray {
            offset: Vec3::ZERO,
            axis: up * (-1.),
            spin: Vec3::ZERO,
        };
        let mut surfaces = Vec::new();
        let cast = f.cast(
            Target { body: 0, member: 0 },
            ray,
            CONTROL_DT,
            &mut surfaces,
        );
        let (hit, t) = cast.interval(CONTROL_DT);
        assert!(hit.is_some());
        assert!((t - 0.5 * CONTROL_DT).abs() < 5e-7, "time {t}");
        let (hit, distance, _) = cast.visible(CONTROL_DT, 0.);
        assert_eq!(hit, None);
        assert!((distance - (height - speed * CONTROL_DT)).abs() < 1e-7);
    }

    #[test]
    fn t06_beam_meets_the_rotating_hangar() {
        use crate::flight::ground::site_world;
        // Cast across the middle of the hall at two longitudes, then
        // raise both ends above the roof. The west face is at x = -107.
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Pa").unwrap()).unwrap();
        f.launch();
        let mut receiver = f.clone();
        let rotation = Body::Earth.rotation();
        for time in [0., 5200.] {
            let ray = Ray {
                offset: Vec3::ZERO,
                axis: rotation.carry(Vec3::X, time),
                spin: rotation.spin(),
            };
            for y in [25., 60., 124., 140.] {
                let set = |s: &mut Flight, x| {
                    s.time = time;
                    s.pos = site_world(Vec3::new(x, y, -56.), time);
                    s.vel = Body::Earth.surface_velocity(s.pos);
                    s.attitude.basis.right = ray.axis;
                    s.attitude.basis.nose = rotation.carry(Vec3::Y, time);
                };
                set(&mut f, -130.);
                set(&mut receiver, -40.);
                f.companions.push(receiver.into());
                let mut screens = Vec::new();
                let cast = f.cast(Target { body: 0, member: 0 }, ray, CONTROL_DT, &mut screens);
                let (hit, dt) = cast.interval(CONTROL_DT);
                let distance = cast.visible(0., 0.).1;
                assert_eq!(dt, CONTROL_DT);
                if y < f64::from(crate::facilities::HALL_HEIGHT) {
                    assert_eq!(hit, None);
                    assert!((distance - 23.).abs() < 1e-7);
                } else {
                    assert_eq!(hit, Some(Target { body: 1, member: 0 }));
                    assert!((distance - 89.375).abs() < 1e-7);
                }
                receiver = f.companions.pop().unwrap().into_ship();
            }
        }
    }

    #[test]
    fn t06_beam_heats_a_restrained_burn_after_ignition() {
        let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
        craft
            .attach(Part::from_code(b'Z'.into()).unwrap(), 1, 90, 0, 1)
            .unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        assert!(f.stage());
        let (ray, _) = f.muzzle(f.emitters[0].member).unwrap();
        let receiver = Flight::try_new(&Craft::decode("KSP7 0 PaBaDa").unwrap()).unwrap();
        let v = receiver.collider(0);
        let probe = receiver.pos + v.basis.world(v.hull.member(0).1 - v.props.center);
        f.ground.release();
        f.pos = probe - ray.offset - ray.axis * 18.;
        f.vel = Body::Earth.surface_velocity(f.pos);
        f.companions.push(receiver.into());
        let mut waiting = f.clone();
        waiting.step(CONTROL_DT);
        assert_eq!(waiting.companions[0].status, Status::Pad);
        assert_eq!(waiting.companions[0].part_heat(0).unwrap().kelvin, 288.);
        let at = Body::Earth.rotation().carry(probe, CONTROL_DT);
        let hit = waiting.beams().next().unwrap().end;
        assert!(((hit - at).len() - 0.625).abs() < 0.002);
        let target = &mut f.companions[0];
        target.set_throttle(0.05);
        target.launch();
        let mass = target.mass();
        let mut hot = f.clone();
        f.step(CONTROL_DT);
        let target = &f.companions[0];
        assert!(target.grounded() && target.mass() < mass);
        let heat = target.part_heat(0).unwrap();
        let rise = heat.mean_kelvin() - 288.;
        assert!(heat.kelvin > heat.mean_kelvin() && heat.coldest_kelvin() < heat.mean_kelvin());
        assert!(
            (rise - probe_heating_rate() * CONTROL_DT).abs() < 0.1,
            "{rise}"
        );

        // Starting just below the limit puts the loss of control inside
        // the first interval. The motor can spend only that much fuel.
        hot.companions[0]
            .thermal
            .seed(0, crate::thermal::PartHeat::uniform(1096., 0.));
        hot.step(CONTROL_DT);
        let failed = &hot.companions[0];
        assert!(failed.overheated(0) && failed.status == Status::Crashed);
        assert_eq!(failed.time, hot.time);
        assert!((failed.part_heat(0).unwrap().kelvin - 1100.).abs() < 1e-5);
        assert!(
            (hot.time - 4. / (2. * probe_heating_rate())).abs() < 0.0001,
            "{}",
            hot.time
        );
        let fuel = (mass - target.mass()) * (hot.time / CONTROL_DT);
        assert!(((mass - failed.mass()) - fuel).abs() < 1e-9);
    }

    fn orbit() -> Flight {
        let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
        craft
            .attach(Part::from_code(b'Z'.into()).unwrap(), 1, 90, 0, 1)
            .unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        assert!(f.emitters.is_empty() && f.stage());
        f
    }

    #[test]
    fn t06_beam_follows_a_torn_receiver() {
        use crate::flight::{VehicleStep, debris::release_whole, intercraft::Strike};
        for released in [false, true] {
            let mut f = orbit();
            let member = f.emitters[0].member;
            let (ray, watts) = f.muzzle(member).unwrap();
            let craft = Craft::decode("KSP15 0 BaIa[1.25:0.2:1.7:M]").unwrap();
            let mut target = Flight::try_new(&craft).unwrap();
            target.orbit_test();
            target.set_sas(false);
            target.attitude.momentum = Vec3::Z * 1_000.;
            let p = target.airframe.properties(&target.stages);
            let dry = target.display_group().instances[1].hardware().dry;
            let center = target.collider(0).hull.member(1).1;
            target.pos = f.pos + ray.offset + ray.axis * 16.
                - target.attitude.basis.world(center - p.center);
            target.vel = f.vel;
            let impulse = Vec3::Z * 75_000.;
            let strike = || Strike {
                slot: 1,
                arm: Vec3::ZERO,
                impulse,
                joules: 0.5 * impulse.dot(impulse) / p.mass,
                work: 0.,
            };
            // Find the first tear independently on the unlit, free ship.
            let mut probe = target.clone();
            probe.strike(strike());
            if released {
                let mut loose = release_whole(&target);
                loose.strike(strike());
                f.debris.push(loose);
            } else {
                target.strike(strike());
                f.companions.push(target.into());
            }
            let source = Target { body: 0, member };
            let (hit, end) = f
                .cast(source, ray, CONTROL_DT, &mut vec![])
                .interval(CONTROL_DT);
            assert_eq!(
                hit,
                Some(Target {
                    body: 1,
                    member: f.collider(1).hull.id(1)
                })
            );
            let mut cut = end;
            probe.advance_loaded(VehicleStep::Sweep(&mut cut), None);
            assert!(0. < cut && cut < end);
            let mut split = f.clone();
            split.step_to(cut);
            assert_eq!(split.debris.len(), 1 + usize::from(released));
            split.step_to(end);
            let mut dark = f.clone();
            dark.emitters.clear();
            dark.step_to(end);
            f.step_to(end);
            let heat = |world: &Flight| {
                assert_eq!(world.time, end);
                assert_eq!(world.debris.len(), 1 + usize::from(released));
                let fore = if released {
                    world.debris[0].part_heat(1)
                } else {
                    world.companions[0].part_heat(1)
                };
                [
                    fore.unwrap(),
                    world.debris.last().unwrap().part_heat(0).unwrap(),
                ]
            };
            let lit = heat(&f);
            assert_eq!(lit, heat(&split));
            // Some power still reaches the wreck after separation. The
            // source cannot supply a second full dose to the other half.
            let cold = heat(&dark);
            let aft = f.debris.last().unwrap().mass();
            let dose: f64 = [dry - aft, aft]
                .into_iter()
                .enumerate()
                .map(|(i, mass)| (lit[i].mean_kelvin() - cold[i].mean_kelvin()) * mass * 850.)
                .sum();
            println!(
                "released {released}, tear {cut:.9} s, absorbed {dose:.3} J of {:.3} J",
                watts * end
            );
            assert!(watts * cut < dose && dose <= watts * end);
        }
    }

    #[test]
    fn t06_beam_crossing_in_flight() {
        let mut f = orbit();
        let (r, _) = f.muzzle(f.emitters[0].member).unwrap();
        let mut tank = Debris::unfired(
            &Flight::try_new(&Craft::decode("KSP7 0 Ba").unwrap()).unwrap(),
            f.attitude.basis,
        );
        tank.pos = f.pos + r.offset + r.axis * 16.;
        tank.vel = f.vel;
        f.debris.push(tank.clone());
        let mut clear = f.clone();
        // Approach by one metre. The displayed line should still end
        // on the tank after the step, not halfway through its travel.
        clear.debris[0].vel = clear.debris[0].vel - r.axis * 60.;
        let width = f64::from(Part::Tank.spec().width);
        tank.pos = f.pos + r.offset + r.axis * 8. - Vec3::Z * (2.5 * width);
        tank.vel = tank.vel + Vec3::Z * (5. * width / CONTROL_DT);
        f.debris.push(tank);
        clear.step(CONTROL_DT);
        f.step(CONTROL_DT);
        let rise =
            |ship: &Flight, id: usize| ship.debris[id].part_heat(0).unwrap().mean_kelvin() - 288.;
        let full = rise(&clear, 0);
        let gap = (clear.beams().next().unwrap().end - clear.debris[0].pos).len();
        assert!((gap - width * 0.5).abs() < 0.002);
        let behind = rise(&f, 0);
        let screen = rise(&f, 1);
        assert!(full > 0. && (behind / full - 0.8).abs() < 1e-4);
        assert!(((behind + screen) / full - 1.).abs() < 1e-4);
        assert_eq!(f.time, CONTROL_DT);
    }

    #[test]
    fn t06_beam_consumes_only_the_accepted_time_and_can_disable_a_probe() {
        let mut f = orbit();
        let mut target = Flight::try_new(&Craft::decode("KSP7 0 Pa").unwrap()).unwrap();
        target.orbit_test();
        let (ray, _) = f.muzzle(f.emitters[0].member).unwrap();
        target.pos = f.pos + ray.offset + ray.axis * 10.;
        f.companions.push(target.into());
        assert_eq!(f.time_warp_limit().0, 1.);
        let mut control = f.clone();
        // Another pair collides away from the ray. Discarding the
        // trial that saw it must also discard the extra heating.
        let mut d = Debris::unfired(
            &Flight::try_new(&Craft::decode("KSP7 0 Ba").unwrap()).unwrap(),
            f.attitude.basis,
        );
        d.pos = f.pos + Vec3::Z * 50.;
        d.vel = f.vel;
        f.debris.push(d.clone());
        d.pos = d.pos + Vec3::Y * (f64::from(Part::Tank.spec().width) + 0.35);
        d.vel = d.vel - Vec3::Y * 40.;
        f.debris.push(d);
        f.time_warp_to(CONTROL_DT, 1.);
        assert!(f.time > 0. && f.time < CONTROL_DT && f.last_collision.is_some());
        control.step_to(f.time);
        assert_eq!(
            f.companions[0].part_heat(0),
            control.companions[0].part_heat(0)
        );
        assert!(f.companions[0].part_heat(0).unwrap().kelvin > 300.);
        assert!((f.beams().next().unwrap().end - f.companions[0].pos).len() < 1.);
        let mut broken = control.clone();
        let member = broken.emitters[0].member;
        let killed = broken
            .thermal
            .deposit(broken.stages.len() - 1, member, 0., [250e6 / 8.; 8]);
        assert_ne!(killed, 0);
        broken.apply_failures(&killed);
        let before = broken.companions[0].part_heat(0).unwrap().kelvin;
        broken.step(0.01);
        assert!(
            broken.emitters.is_empty()
                && broken.companions[0].part_heat(0).unwrap().kelvin <= before
        );
        control.step_to(DURATION + 0.05);
        // The first call stops at loss of the other pilot. The wreck
        // keeps its temperature and can absorb the rest of the pulse.
        let ideal = (Part::Probe.spec().heat_limit - 288.) / (2. * probe_heating_rate());
        assert!((control.time - ideal).abs() < 0.001, "{}", control.time);
        assert!(control.companions[0].overheated(0) && !control.companions[0].has_control());
        control.step_to(DURATION + 0.05);
        assert!(control.emitters.is_empty() && control.time == DURATION + 0.05);
        let hot = control.companions[0].hottest_kelvin();
        control.step(0.2);
        assert!(control.companions[0].hottest_kelvin() < hot);
    }
}
