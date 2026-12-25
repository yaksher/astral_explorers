//! Rocket plumes use the same installed exit frames as the rigid mesh.
//! Only committed flight data enters the draw. A skipped or paused frame
//! needs no retained particles, wall clock or estimated engine history.
use super::*;
use crate::vehicle::Flame;
use flight::PartPose;

fn xyz(v: Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

#[derive(Default)]
struct Footprint {
    point: Vec3,
    thrust: f64,
    height: f64,
}

impl Footprint {
    // A tangent plane is sufficient over the short reach of ground wash.
    // Combine a cluster into a single sheet instead of multiplying the
    // brightness and draw count by the number of firing nozzles.
    fn add(&mut self, p: Vec3, axis: Vec3, height: f64, thrust: f64) {
        if axis.y > -0.5 || height < -0.25 {
            return;
        }
        let depth = height.max(0.) / -axis.y;
        let reach = (thrust.sqrt() * 0.065).clamp(1., 240.);
        if depth >= reach {
            return;
        }
        let x = depth / reach;
        let weight = thrust * (1. - x * x * (3. - 2. * x));
        self.point = self.point + (p + axis * depth) * weight;
        self.height += x * weight;
        self.thrust += weight;
    }
}

pub(super) fn draw(out: &mut Vec<Effect>, cam: &Camera, focus: &Flight, width: f32, height: f32) {
    let up = focus.up();
    let east = focus.east();
    let south = east.cross(up);
    let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
    for f in focus.ships() {
        if !f.under_thrust() || out.len() == MAX_EFFECTS {
            continue;
        }
        let offset = f.pos - focus.pos;
        if offset.len() > 100_000. {
            continue;
        }
        let group = f.display_group();
        let mut footprint = Footprint::default();
        let age = f.time.rem_euclid(128.) as f32;
        let ambient = relative_density(f.body, f.time, f.pos).clamp(0., 1.);
        let surface = (f.body.is_solid() && f.center_altitude() < 1000.)
            .then(|| f.center_altitude() - f.terrain().height(f.body, f.up(), f.time));
        let tip = local(offset + f.model_tip_offset());
        let right = local(f.right());
        let nose = local(f.direction());
        let world = |v: Vec3| right * v.x + nose * v.y + right.cross(nose) * v.z;

        for (slot, &part) in group.instances.iter().enumerate() {
            if !part.exposed || !(part.part.motor() || part.part.booster()) || part.floating {
                continue;
            }
            let spec = part.part.spec();
            if spec.airbreathing || spec.ion_kw > 0. {
                continue;
            }
            let force = f.engine_output(slot);
            if force <= 0. {
                continue;
            }
            let power = (force / f.engine_rating(slot).thrust).clamp(0., 1.);
            let family = Flame::of(part);
            let count = if part.part.motor() && spec.model.is_empty() {
                part.bell_centers().len()
            } else {
                1
            };
            let mount = f
                .part_poses()
                .get(slot)
                .copied()
                .unwrap_or(PartPose::IDENTITY);
            let fold = f.part_crush().get(slot).copied().unwrap_or_default();
            let steering = f.gimbal_axes().iter().find(|(id, _)| *id == slot);
            let mut seed = (slot as u32).wrapping_mul(0x853c49e6);

            vehicle::each_bell(slot, part, fold, |bell, exit, radius| {
                if out.len() == MAX_EFFECTS || radius <= 0. {
                    return;
                }
                let pose = steering.map_or(mount, |&(_, axis)| bell.aimed(mount, axis));
                let source = tip + world(pose.point(exit));
                let center = source - cam.eye;
                let axis = world(pose.direction(bell.axis)) * -1.;
                if let Some(ground) = surface {
                    footprint.add(
                        source,
                        axis,
                        ground + source.y - offset.dot(up),
                        force / count as f64,
                    );
                }
                let reach = match family {
                    Flame::Kerosene => 46.,
                    Flame::Solid => 58.,
                    Flame::Clean => 27.,
                    Flame::Storable => 19.,
                    Flame::Turbine => return,
                };
                let length =
                    f64::from(radius) * reach * power.sqrt() * (0.49 + 0.51 * ambient.sqrt());
                let delta = axis * length;
                let bound = 0.69 * length + f64::from(radius);
                if length <= 0.001 || !cam.visible(center + delta * 0.5, bound, width, height) {
                    return;
                }
                seed = seed.wrapping_add(0x9e3779b8);
                out.push(Effect {
                    center: xyz(center),
                    normal: xyz(axis * power.sqrt()),
                    direction: xyz(delta),
                    air: ambient as f32,
                    scale: radius,
                    age,
                    kind: Effect::EXHAUST,
                    seed: seed & !3 | family as u32,
                });
            });
        }

        if footprint.thrust > 100. && out.len() < MAX_EFFECTS {
            let origin = footprint.point * (1. / footprint.thrust) - cam.eye;
            let radius = (footprint.thrust.sqrt() * 0.004).clamp(0.26, 40.);
            if cam.visible(origin, 7.5 * radius, width, height) {
                out.push(Effect {
                    center: xyz(origin),
                    normal: [0., (f.time * 0.45).clamp(0., 1.) as f32, 0.],
                    direction: [0., (footprint.height / footprint.thrust) as f32, 0.],
                    air: ambient as f32,
                    scale: radius as f32,
                    age,
                    kind: Effect::WASH,
                    seed: 0xa113e9f1,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::{Craft, EngineDesign, Propellant};
    fn capture(f: &Flight) -> Vec<Effect> {
        let mut out = Vec::new();
        let cam = Camera {
            eye: Vec3::Z * 280.,
            tip: Vec3::ZERO,
            forward: Vec3::Z * -1.,
            right: Vec3::X,
            up: Vec3::Y,
            center: (720., 450.),
            focal: 860.,
        };
        draw(&mut out, &cam, f, 1440., 900.);
        out
    }

    #[test]
    fn fixed_and_moving_bells_share_one_footprint_and_go_cold_at_cutoff() {
        let mut f = Flight::try_new(&Craft::lunar()).unwrap();
        assert!(capture(&f).is_empty());
        f.set_autopilot(false);
        f.launch();
        f.set_sas(false);
        f.steer(1., 0., 0.);
        f.step(0.1);
        let packets = capture(&f);
        assert_eq!(packets, capture(&f));
        assert_eq!(packets.len(), 6);
        let wash = packets.last().unwrap();
        assert_eq!(wash.kind, Effect::WASH);
        assert!((f64::from(wash.center[1]) + f.center_altitude()).abs() < 0.02);
        let &[(slot, thrust)] = f.gimbal_axes() else {
            panic!("no F-1 steering")
        };
        assert_eq!(f.display_group().instances[slot].part, Part::FiveF1);
        let n = f.direction();
        let r = f.right();
        let axis = r * thrust.x + n * thrust.y + r.cross(n) * thrust.z;
        let local = |v: Vec3| {
            Vec3::new(
                v.dot(f.east()),
                v.dot(f.up()),
                v.dot(f.east().cross(f.up())),
            )
        };
        assert!((axis - n).len() > 0.005);
        for (i, p) in packets[..5].iter().enumerate() {
            assert_eq!(p.kind, Effect::EXHAUST);
            assert_eq!(p.seed & 3, Flame::Kerosene as u32);
            assert!(p.air > 0.97);
            assert!(
                packets[..i]
                    .iter()
                    .all(|earlier| earlier.center != p.center)
            );
            let [x, y, z] = p.direction.map(f64::from);
            let trail = Vec3::new(x, y, z);
            assert!(trail.len() > 50.);
            let expected = local(if i == 4 { n } else { axis });
            assert!(expected.dot(trail.normalized()) < -0.99999, "bell {i}");
        }
        f.set_throttle(0.);
        assert!(capture(&f).is_empty());
    }

    #[test]
    fn orbital_wake_responds_to_the_actual_motor_and_throttle_without_ground_steam() {
        for (code, family) in [
            (430, Flame::Kerosene),
            (433, Flame::Clean),
            (438, Flame::Storable),
        ] {
            let c = Craft::decode(&format!("KSP7 0 ~02F0a~02AAa~{code:04X}a")).unwrap();
            let mut f = Flight::try_new(&c).unwrap();
            f.orbit_test();
            f.set_throttle(1.);
            let full = capture(&f);
            let [p] = &full[..] else {
                panic!("expected one bell for {code}, got {full:?}")
            };
            assert_eq!(p.kind, Effect::EXHAUST);
            assert_eq!(p.seed & 3, family as u32);
            assert_eq!(p.air, 0.);
            f.set_throttle(0.25);
            let reduced = capture(&f);
            assert_eq!(reduced[0].center, p.center);
            for (a, b) in p.direction.into_iter().zip(reduced[0].direction) {
                assert!((b - a * 0.5).abs() < 0.0001);
            }
            let mut v = f.display_group().instances[2];
            if let Some(mut design) = EngineDesign::for_part(v.part) {
                design.propellant = Propellant::Hydrogen;
                v.engine = Some(design);
                assert_eq!(Flame::of(v) as u32, Flame::Clean as u32);
            }
        }
        let c = Craft::decode(include_str!("../examples/ion-probe.craft")).unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        f.set_throttle(1.);
        assert!(f.under_thrust());
        assert!(capture(&f).is_empty());
    }
}
