//! Simulated shutter over one 60 Hz flight tick. Only the final draw
//! trades opaque blade faces for the depth-tested swept image. Picking,
//! member poses, blade phase and the editor keep the original geometry.
use super::*;
use astral_explorers::render::{Effect, MAX_EFFECTS};

#[derive(Default)]
pub(super) struct Exposures(Vec<Rotor>);

struct Rotor {
    pose: usize,
    draw: Option<usize>,
    pivot: Vec3,
    axis: Vec3,
    blade: Vec3,
    sweep: f32,
    radius: f32,
    blades: u8,
}

impl Exposures {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn offer(&mut self, pose: usize, draw: Option<usize>, part: Instance, hz: Option<f64>) {
        let Some(rate) = hz else { return };
        // Keep the solid model below 120 RPM. For a fast periodic rotor one
        // pitch is sufficient to average all possible azimuths exactly once.
        if self.0.len() == 4 || rate < 2. || !part.part.tractor() {
            return;
        }
        let prop = part.part.spec().prop_installation().unwrap();
        let t = part.transform();
        let (s, c) = vehicle::blade_origin(prop.blades).sin_cos();
        self.0.push(Rotor {
            pose,
            draw,
            pivot: vector(t.point([0., -prop.depth, 0.])),
            axis: vector(t.direction([0., 1., 0.])),
            blade: vector(t.direction([s, 0., c])),
            sweep: (rate * f64::from(prop.blades) / 60.).min(1.) as f32,
            radius: 0.5 * prop.diameter_m as f32,
            blades: prop.blades,
        });
    }
}

pub(super) fn draw(out: &mut Vec<Effect>, model: &mut Model, scene: &crate::platform::Scene) {
    for rotor in &model.rotors.0 {
        if out.len() >= MAX_EFFECTS {
            break;
        }
        let axes = rotor
            .draw
            .map_or(&scene[56..68], |i| &model.draws[i].pose[..]);
        let read = |i| vector([axes[i], axes[i + 1], axes[i + 2]]);
        let [x, y, z] = [read(3), read(6), read(9)];
        let turn = |p: Vec3| x * p.x + y * p.y + z * p.z;
        let pack = |v: Vec3| [v.x as f32, v.y as f32, v.z as f32];
        let pose = model.flex[rotor.pose];
        let p = posed_point(pose, rotor.pivot);
        let dir = |v| pack(turn(posed_point(pose, rotor.pivot + v) - p));
        out.push(Effect {
            center: pack(read(0) + turn(p)),
            normal: dir(rotor.axis),
            direction: dir(rotor.blade),
            scale: rotor.radius,
            seed: u32::from(rotor.blades),
            air: rotor.sweep,
            age: 0.,
            kind: Effect::ROTOR,
        });
        // A rotor has no leg-deployment bit. Its own tag is unused for
        // heat, which is always fetched from the stationary engine slot.
        model.flex[rotor.pose][7] = 1.;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::{
        pilot::Command,
        recording::{Session, Start},
    };

    #[test]
    fn wren_exposure_uses_measured_phase_rate_and_returns_to_solid_after_cutoff() {
        for (nose, blades, radius) in [("0322", 2, 0.95), ("0324", 3, 1.)] {
            let c=Craft::decode(&format!(
                "KSP19 0 1 ~{nose}a~0323a~0301a[1.3:0.34:3.5:F:70:0] 1,180,-87,1,0,0,~02D8a 1,157,96,m2,0,0,~02D8a;2,-1,0,0,0,0,0,0,false,false,8,100,100,0,M,100"
            )).unwrap();
            let mut s = Session::recorded(c, Start::Runway).unwrap();
            let mut model = Model::default();
            let mut scene = [0.; 92];
            scene[56..68].copy_from_slice(&[-1., 2., 3., 1., 0., 0., 0., 1., 0., 0., 0., 1.]);
            let mut seen = [false; 3];
            for tick in 0..240 {
                if tick == 2 {
                    s.command(Command::Throttle(1.));
                }
                if tick == 75 {
                    s.command(Command::Throttle(0.));
                }
                s.tick();
                let f = &s.run().sim;
                let hz = f.propeller_hz(0).unwrap();
                model.flight(&f.display_group().instances, false, f);
                let pose = model.instances.len() + 1;
                let before = model.flex[pose];
                let mut out = vec![];
                draw(&mut out, &mut model, &scene);
                if hz < 2. {
                    assert!(out.is_empty());
                    assert_eq!(model.flex[pose], before);
                    seen[0] |= tick > 75;
                    continue;
                }
                let [e] = out[..] else {
                    panic!("missing rotor at tick {tick}")
                };
                assert_eq!((e.kind, e.seed, e.scale), (Effect::ROTOR, blades, radius));
                assert_eq!(e.air, (hz * f64::from(blades) / 60.).min(1.) as f32);
                assert_eq!(&model.flex[pose][..7], &before[..7]);
                assert_eq!(model.flex[pose][7], 1.);
                let mount = f
                    .part_poses()
                    .first()
                    .copied()
                    .unwrap_or(flight::PartPose::IDENTITY);
                let center = mount.point(Vec3::Y * -0.24) + Vec3::new(-1., 2., 3.);
                assert!((vector(e.center) - center).len() < 1e-5);
                let (s, c) = (f.propeller_angle(0).unwrap()
                    + f64::from(vehicle::blade_origin(blades as u8)))
                .sin_cos();
                assert!((vector(e.direction) - mount.direction(Vec3::new(s, 0., c))).len() < 1e-5);
                assert!((vector(e.normal) - mount.direction(Vec3::Y)).len() < 1e-5);
                seen[1] |= e.air == 1.;
                seen[2] |= tick > 75 && e.air < 1.;
                model.flex[pose] = before;
                out.resize(MAX_EFFECTS, e);
                draw(&mut out, &mut model, &scene);
                assert_eq!(model.flex[pose], before);
            }
            assert_eq!(seen, [true; 3]);
        }
    }
}
