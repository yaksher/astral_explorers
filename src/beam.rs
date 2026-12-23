//! Short, staged thermal pulses. Predict visibility in the emitter's
//! translating frame. Only the accepted part of a lit interval enters
//! the ordinary heat balance, including when a contact shortens a step.
use super::{Flight, Vec3, intercraft::placed};
use crate::encounter::Piece;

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
    target: Target,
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
        (
            first,
            near,
            first.is_none() || far.is_finite() && far <= next,
        )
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

#[derive(Debug, Clone, Copy)]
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
        group
            .instances
            .iter()
            .any(|v| v.part.spec().beam_energy > 0. && group.actions.contains(&v.index))
    }

    pub(super) fn arm_beams(&mut self) {
        let row = self.stages.len() - 1;
        if !self.fires_beam(row) {
            return;
        }
        for slot in 0..self.group(row).instances.len() {
            let v = self.group(row).instances[slot];
            if v.part.spec().beam_energy > 0. && self.group(row).actions.contains(&v.index) {
                self.emitters.push(Emitter {
                    member: self.hardware_id(slot),
                    until: self.time + DURATION,
                    distance: 0.,
                });
            }
        }
    }

    fn muzzle(&self, id: usize) -> Option<(Ray, f64)> {
        let group = self.display_group();
        let slot = (0..group.instances.len()).find(|&s| self.hardware_id(s) == id)?;
        let body = self.collider(0);
        if body.hull.damage[slot] >= 100
            || self.thermal.failed() & (1 << id) != 0
            || self.jammed(slot)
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

    fn screens(&self, source: Target, ray: Ray, dt: f64, out: &mut Vec<Surface>) {
        let ship = self.ship(source.body).unwrap();
        let offset = ray.offset.len();
        let turn = ray.spin.len();
        out.clear();
        for body in 0..self.body_count() {
            let b = self.collider(body);
            if b.body != ship.body {
                continue;
            }
            let center = b.pos - ship.pos;
            let vel = b.vel - ship.vel;
            let speed = vel.len();
            let radius = b.hull.radius(b.props.center);
            let reach = radius + offset + speed * dt;
            if center.dot(center) > (RANGE + reach).powi(2) {
                continue;
            }
            let spin = b.spin.len();
            let distance = center.len();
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
                    b.hull.member_piece(solid, b.gear),
                    b.hull.pose(slot),
                    b.props.center,
                    b.basis,
                );
                let (r, size) = piece.bounds();
                let arm = r.len() + size;
                // At an intersection range cannot exceed the distance
                // between centers plus both arms and relative travel.
                let range = RANGE.min(distance + arm + offset + speed * dt);
                let rate = speed + turn * (offset + range) + spin * arm;
                let p = center + r - ray.offset;
                let along = p.dot(ray.axis).clamp(0., RANGE);
                let radial = p - ray.axis * along;
                if radial.dot(radial) > (size + rate * dt).powi(2) {
                    continue;
                }
                out.push(Surface {
                    target,
                    piece,
                    center,
                    vel,
                    spin: b.spin,
                    speed: rate,
                });
            }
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
                self.screens(source, ray, end - self.time, &mut surfaces);
                let cast = Cast {
                    ray,
                    surfaces: &surfaces,
                    length: RANGE,
                };
                let (hit, dt) = cast.interval(end - self.time);
                end = end.min((self.time + dt).max(self.time.next_up()));
                self.ship_mut(body).unwrap().emitters[i].distance = cast.visible(0.5 * dt, 0.).1;
                if let Some(target) = hit {
                    if let Some(ship) = self.ship_mut(target.body) {
                        ship.thermal.illuminate(target.member, watts);
                    } else {
                        self.piece_mut(target.body)
                            .thermal
                            .illuminate(target.member, watts);
                    }
                }
            }
        }
        self.contacts.beam_surfaces = surfaces;
        end
    }

    pub(super) fn end_light(&mut self) {
        self.finish_pulse();
        for ship in &mut self.companions {
            ship.finish_pulse();
        }
        for d in &mut self.debris {
            d.thermal.clear_light();
        }
    }

    fn finish_pulse(&mut self) {
        self.thermal.clear_light();
        if self.emitters.is_empty() {
            return;
        }
        let mut emitters = std::mem::take(&mut self.emitters);
        emitters.retain(|e| e.until > self.time && self.muzzle(e.member).is_some());
        self.emitters = emitters;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::{Craft, Part},
        flight::{CONTROL_DT, Debris},
    };

    #[test]
    fn t06_moving_shade_crosses_between_observations() {
        let emitter = Ray {
            offset: Vec3::ZERO,
            axis: Vec3::Z,
            spin: Vec3::ZERO,
        };
        let mut surfaces = [
            Surface {
                target: Target { body: 0, member: 0 },
                piece: Piece::tapered(Vec3::ZERO, Vec3::Y, 1., 1., 1.),
                center: Vec3::Z * 10.,
                vel: Vec3::ZERO,
                spin: Vec3::ZERO,
                speed: 0.,
            },
            Surface {
                target: Target { body: 1, member: 0 },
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
            length: 20.,
        };
        let (hit, t) = cast.interval(1.);
        assert_eq!(hit.unwrap().body, 0);
        assert!((t - 0.1_f64.acos() / std::f64::consts::PI).abs() < 5e-7);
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
        tank.pos = f.pos + r.offset + r.axis * 8. - Vec3::Z * (2.5 * 2.65);
        tank.vel = tank.vel + Vec3::Z * (5. * 2.65 / CONTROL_DT);
        f.debris.push(tank);
        clear.step(CONTROL_DT);
        f.step(CONTROL_DT);
        let rise = |ship: &Flight, id: usize| ship.debris[id].part_heat(0).unwrap().kelvin - 288.;
        let full = rise(&clear, 0);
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
        f.companions.push(target);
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
        d.pos = d.pos + Vec3::Y * 3.;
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
            .deposit(broken.stages.len() - 1, member, 0., 250e6);
        assert_ne!(killed, 0);
        broken.apply_failures(killed);
        let before = broken.companions[0].part_heat(0).unwrap().kelvin;
        broken.step(0.01);
        assert!(
            broken.emitters.is_empty()
                && broken.companions[0].part_heat(0).unwrap().kelvin <= before
        );
        control.step_to(DURATION + 0.05);
        // The first call stops at loss of the other pilot. The wreck
        // keeps its temperature and can absorb the rest of the pulse.
        assert!((0.28..0.30).contains(&control.time));
        assert!(control.companions[0].overheated(0) && !control.companions[0].has_control());
        control.step_to(DURATION + 0.05);
        assert!(control.emitters.is_empty() && control.time == DURATION + 0.05);
        let hot = control.companions[0].hottest_kelvin();
        control.step(0.2);
        assert!(control.companions[0].hottest_kelvin() < hot);
    }
}
