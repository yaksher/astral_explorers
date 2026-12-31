//! The renderer and collider share the exact moving segments of each bay.
use super::*;

#[test]
fn bay_mesh_plate_corners_match_the_moving_shell_in_both_views() {
    use astral_explorers::craft::Craft;
    let mut mesh = Mesh::default();
    for part in [Part::ServiceBay, Part::CargoBay] {
        let mut craft = Craft::empty();
        craft.insert(part, 0).unwrap();
        craft.tilt(0, [27, -19, 33]).unwrap();
        let mut bay = craft.check().instances()[0];
        for open in [false, true] {
            bay.deployed = open;
            for flight in [false, true] {
                if flight {
                    build_flight(&mut mesh, &[bay], &[], &[], None);
                } else {
                    build(&mut mesh, &[bay], false, &[], &[], None);
                }
                for p in bay.bay_plates() {
                    let (s, c) = p.angle.sin_cos();
                    let [w, h, t] = p.size.map(|x| 0.5 * x);
                    let diagonal = [c * w + s * t, h, c * t - s * w];
                    for sign in [-1., 1.] {
                        let corner = bay.point(add(p.center, scale(diagonal, sign)));
                        assert!(
                            mesh.vertices
                                .iter()
                                .any(|v| sub(v.pos, corner).into_iter().all(|d| d.abs() < 2e-6))
                        );
                    }
                }
            }
        }
    }
}

impl Builder<'_> {
    pub(super) fn clamshell(&mut self, v: Instance) {
        let h = v.height();
        let r = v.width() * 0.5;
        for (i, p) in v.bay_plates().enumerate() {
            self.origin = p.center;
            let [w, _, t] = p.size;
            if p.floor {
                self.box_at([0.; 3], p.size, IRON);
                for x in [-0.38, 0., 0.38] {
                    self.box_at(
                        [x * w, 0., t * 0.53],
                        [w * 0.042, h * 0.98, t * 0.18],
                        STEEL,
                    );
                    for k in 0..6 {
                        self.box_at(
                            [x * w, h * (k as f32 - 2.5) * 0.16, t * 0.64],
                            [w * 0.034, w.min(h) * 0.08, t * 0.06],
                            INK,
                        );
                    }
                }
            } else {
                let a = p.angle;
                self.block(a, 0., 0., p.size, if p.door { HULL } else { PANEL });
                self.block(
                    a,
                    0.,
                    -0.49 * t,
                    [0.99 * w, 0.92 * h, t * 0.05],
                    if i % 4 == 0 { IRON } else { STEEL },
                );
                for side in [-1., 1.] {
                    self.block(
                        a,
                        h * side * 0.478,
                        0.,
                        [1.006 * w, 0.044 * h, t * 1.15],
                        IRON,
                    );
                    self.block(
                        a,
                        h * side * 0.427,
                        0.,
                        [w, 0.026 * h, t * 1.02],
                        if i % 3 == 0 { GOLD } else { STEEL },
                    );
                }
                // Pressed reinforcement ribs on the inside of the doors
                // and exposed fasteners along the fixed lower cradle.
                for k in -2..=2 {
                    let y = h * k as f32 * 0.174;
                    self.block(a, y, -0.56 * t, [w, 0.017 * h, 0.13 * t], PANEL);
                    if p.door && i % 3 == 1 {
                        self.block(a, y, -0.63 * t, [w * 0.28, h * 0.043, t * 0.06], INK);
                        self.block(a, y, -0.68 * t, [w * 0.17, h * 0.012, t * 0.05], GOLD);
                    }
                }
                if i == 11 || i == 12 {
                    for y in [-0.24, 0., 0.24] {
                        self.block(a, h * y, 0., [w * 0.54, h * 0.06, t * 1.12], INK);
                        self.block(a, h * y, t * 0.575, [w * 0.25, h * 0.032, t * 0.06], GOLD);
                    }
                }
            }
        }
        self.origin = [0.; 3];
        for side in [-1., 1.] {
            for j in 0..5 {
                let y = -(j as f32 + 0.5) * h * 0.2;
                let x = r * side * 0.974;
                self.tube(
                    [x, y - h * 0.1, 0.],
                    [x, y + h * 0.1, 0.],
                    0.038 * r,
                    if j % 2 == 0 { IRON } else { STEEL },
                );
            }
        }
    }

    pub(super) fn heat_shield(&mut self, r: f32, h: f32) {
        // Insulating band, clamped rim and a dark, dished ceramic face.
        self.lathe(&[
            (0., 0., PANEL),
            (0., r * 0.84, IRON),
            (0.11 * h, r * 0.89, GOLD),
            (0.18 * h, r * 0.90, IRON),
            (0.21 * h, r * 0.96, STEEL),
            (0.26 * h, r * 0.98, INK),
            (0.39 * h, r, 0x6e4935ff),
            (0.54 * h, r * 0.985, 0x402f2aff),
            (0.77 * h, r * 0.78, 0x302b2bff),
            (0.93 * h, r * 0.42, 0x28272bff),
            (h, r * 0.08, 0x201f23ff),
            (h, 0., INK),
        ]);
        for j in 0..24 {
            self.block(
                j as f32 * TAU / 24.,
                0.15 * h,
                r * 0.9,
                [r * 0.054, h * 0.12, r * 0.045],
                if j % 6 == 0 { GOLD } else { STEEL },
            );
        }
    }
}
