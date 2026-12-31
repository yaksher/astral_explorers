//! A single retained index buffer for the test course. The four tires
//! reuse one mesh and the two halves of each shock move with their mounts.
use super::*;
use crate::drive::slalom;
use astral_explorers::flight::{
    Vec3,
    mechanism::RunningGear,
    road::{BALL, COURSE, Finish},
};

#[derive(Clone, Copy)]
pub struct Span {
    pub first: u32,
    pub count: u32,
}
#[derive(Clone, Copy)]
pub struct Parts {
    pub fixed: usize,
    pub partner: Span,
    pub wheel: Span,
    pub slide: Span,
    pub ball: Span,
    pub signs: Option<Signs>,
}

#[derive(Clone, Copy)]
pub struct Signs {
    pub gate: [Span; 2],
    pub stop: [Span; 2],
}

const RUBBER: u32 = 0x17202aff;
const LUG: u32 = 0x263442ff;
const AMBER: u32 = 0xffae22ff;
const CERAMIC: u32 = 0xf2eee0ff;

fn v(p: Vec3) -> V {
    [p.x as f32, p.y as f32, p.z as f32]
}

pub fn build(mesh: &mut Mesh, slalom: bool) -> Parts {
    mesh.imports.prepare(std::iter::empty());
    mesh.vertices.clear();
    mesh.indices.clear();
    let mut b = Builder {
        out: mesh,
        origin: [0.; 3],
        sides: 12,
        part: 0,
    };
    b.frame(AMBER);
    b.part = 0x4000_0001;
    b.ground();
    let fixed = b.out.indices.len();
    b.part = 0;
    let mut span = |draw: fn(&mut Builder<'_>)| {
        let first = b.out.indices.len() as u32;
        b.origin = [0.; 3];
        draw(&mut b);
        Span {
            first,
            count: b.out.indices.len() as u32 - first,
        }
    };
    Parts {
        fixed,
        partner: span(|b| b.frame(0x1597e8ff)),
        wheel: span(|b| b.wheel()),
        slide: span(|b| b.slide()),
        ball: span(|b| b.weight()),
        signs: slalom.then(|| Signs {
            gate: [span(|b| b.gate(false)), span(|b| b.gate(true))],
            stop: [span(|b| b.stop_box(false)), span(|b| b.stop_box(true))],
        }),
    }
}

impl Builder<'_> {
    fn gate(&mut self, active: bool) {
        let paint = if active { 0x39ecffff } else { AMBER };
        let half = slalom::OPENING as f32;
        for side in [-1., 1.] {
            let z = side * (half + 0.10);
            self.box_at([0., 0.055, z], [0.42, 0.11, 0.28], RUBBER);
            let h = slalom::POST_HEIGHT as f32;
            self.box_at([0., 0.5 * h, z], [0.19, h, 0.20], paint);
            for y in [0.3, 0.58, 1.19] {
                self.box_at([0., y, z], [0.20, 0.11, 0.21], CERAMIC);
            }
            self.box_at([0., 1.46, z], [0.21, 0.06, 0.22], INK);
            if active {
                self.box_at([0., 1.56, z], [0.22, 0.14, 0.23], paint);
            }
        }
        self.box_at([0., 0.008, 0.], [0.11, 0.008, 2. * half], paint);
        // Two painted chevrons point through the active gate in +X.
        if active {
            for x in [-1.75, -1.] {
                for side in [-1., 1.] {
                    let mut points = [
                        [x, 0.012, 0.],
                        [x - 0.5, 0.012, side * 0.61],
                        [x - 0.75, 0.012, side * 0.61],
                        [x - 0.25, 0.012, 0.],
                    ];
                    if side > 0. {
                        points.reverse();
                    }
                    self.face(points, paint);
                }
            }
        }
    }

    fn stop_box(&mut self, active: bool) {
        let paint = if active { 0x39ecffff } else { AMBER };
        let x = slalom::BOX_X as f32;
        let z = slalom::BOX_Z as f32;
        for side in [-1., 1.] {
            self.box_at([0., 0.008, side * z], [2. * x, 0.008, 0.14], paint);
            self.box_at([side * x, 0.008, 0.], [0.14, 0.008, 2. * z], paint);
            for end in [-1., 1.] {
                self.box_at([end * x, 0.18, side * z], [0.18, 0.36, 0.18], paint);
                self.box_at([end * x, 0.25, side * z], [0.19, 0.08, 0.19], INK);
            }
        }
        for row in 0..2 {
            for col in 0..14 {
                self.box_at(
                    [
                        x - 0.23 - row as f32 * 0.3,
                        0.006,
                        -z + (col as f32 + 0.5) * 0.3,
                    ],
                    [0.30, 0.006, 0.30],
                    if (row + col) % 2 == 0 { INK } else { CERAMIC },
                );
            }
        }
    }

    fn ground(&mut self) {
        for slab in COURSE {
            let start = self.out.vertices.len();
            let size = v(slab.size);
            let [x, y, z] = size;
            let color = match slab.finish {
                Finish::Concrete => 0x515f6aff,
                Finish::Fence => 0x9babb2ff,
                Finish::Slick => 0x478ca3ff,
                Finish::Lip => 0x929ca0ff,
                Finish::Step => 0xc5934eff,
                Finish::Ramp => 0x686e7aff,
            };
            self.box_at([0.; 3], size, color);
            let top = y * 0.5 + 0.001;
            match slab.finish {
                Finish::Concrete => {
                    for side in [-1., 1.] {
                        for lane in [2.55, 4.2, 9.8] {
                            self.box_at(
                                [0., top, side * lane],
                                [x, 0.002, 0.066],
                                if lane > 4. { PANEL } else { AMBER },
                            );
                        }
                    }
                    for lane in [-7., 0., 7.] {
                        for i in -11..27 {
                            let mark = i as f32 * 2. - 15.;
                            self.box_at([mark, top, lane], [0.88, 0.003, 0.065], 0xa8b2b9ff);
                        }
                        for i in -4..4 {
                            self.box_at(
                                [-15., top + 0.001, lane + 0.25 + i as f32 * 0.5],
                                [0.30, 0.004, 0.50],
                                if i % 2 == 0 { HULL } else { INK },
                            );
                        }
                    }
                }
                Finish::Fence => {
                    self.box_at([0., top, 0.], [x, 0.015, z], IRON);
                    let along = x > z;
                    for side in [-1., 1.] {
                        let (pos, shape) = if along {
                            ([0., 0.23, side * 0.151], [x, 0.14, 0.006])
                        } else {
                            ([side * 0.151, 0.23, 0.], [0.006, 0.14, z])
                        };
                        self.box_at(pos, shape, AMBER);
                    }
                    for i in 0..(x.max(z) * 0.25) as i32 {
                        let p = -0.5 * x.max(z) + i as f32 * 4. + 2.;
                        let (pos, shape) = if along {
                            ([p, 0., 0.], [0.13, y, 0.32])
                        } else {
                            ([0., 0., p], [0.32, y, 0.13])
                        };
                        self.box_at(pos, shape, IRON);
                    }
                }
                _ => {
                    for side in [-1., 1.] {
                        self.box_at([0., top, side * (z / 2. - 0.12)], [x, 0.002, 0.08], HULL);
                        for i in -5..6 {
                            self.box_at(
                                [side * (x / 2. - 0.14), top, i as f32 * 0.34],
                                [0.26, 0.002, 0.17],
                                if slab.finish == Finish::Slick {
                                    HULL
                                } else {
                                    INK
                                },
                            );
                        }
                    }
                }
            }
            let (s, c) = (slab.tilt as f32).sin_cos();
            let rotate = |[x, y, z]: V| [c * x - s * y, c * y + s * x, z];
            for vert in &mut self.out.vertices[start..] {
                vert.pos = add(v(slab.center), rotate(vert.pos));
                vert.normal = rotate(vert.normal);
            }
        }
    }

    fn frame(&mut self, paint: u32) {
        // Sandwich deck, sealed avionics tray and brushed end rails.
        self.box_at([0.; 3], v(RunningGear::DECK), INK);
        self.box_at([0., 0.012, 0.], [1.59, 0.128, 0.931], paint);
        self.box_at([0., 0.105, 0.], [1.57, 0.052, 0.94], CERAMIC);
        self.box_at([-0.057, 0.148, 0.], [1.12, 0.041, 0.85], STEEL);
        self.box_at([-0.057, 0.170, 0.], [1.10, 0.008, 0.826], INK);
        // Split photovoltaic tiles and two cable channels.
        for side in [-1., 1.] {
            for i in 0..6 {
                for j in 0..2 {
                    self.box_at(
                        [
                            -0.505 + i as f32 * 0.18,
                            0.177,
                            side * (0.11 + 0.195 * j as f32),
                        ],
                        [0.17, 0.008, 0.184],
                        if (i + j) % 2 == 0 {
                            0x27588aff
                        } else {
                            0x2c4c76ff
                        },
                    );
                }
            }
            self.tube(
                [-0.68, 0.16, 0.437 * side],
                [0.665, 0.16, 0.437 * side],
                0.02,
                IRON,
            );
            for x in [-0.67, 0., 0.66] {
                self.box_at([x, 0.143, 0.436 * side], [0.052, 0.071, 0.061], STEEL);
            }
            // Independent spring towers, guide tubes and lower cradles.
            for x in [-1., 1.] {
                let xx = x * RunningGear::HALF_BASE as f32;
                self.box_at([xx, 0., 0.473 * side], [0.24, 0.2, 0.082], IRON);
                for offset in [-0.063, 0.063] {
                    self.tube(
                        [xx + offset, 0.08, 0.49 * side],
                        [xx + offset, -0.128, 0.49 * side],
                        0.025,
                        STEEL,
                    );
                }
                self.box_at([xx, -0.092, 0.49 * side], [0.21, 0.066, 0.063], INK);
                self.box_at([xx, 0.07, 0.49 * side], [0.205, 0.07, 0.076], paint);
            }
            // End bumpers and contrasting front/rear lamps.
            self.box_at([0.789 * side, -0.083, 0.], [0.062, 0.07, 0.95], IRON);
            for z in [-0.34, 0.34] {
                self.box_at([0.8 * side, 0.04, z], [0.042, 0.09, 0.19], BLACK);
                self.box_at(
                    [0.824 * side, 0.04, z],
                    [0.016, 0.062, 0.14],
                    if side > 0. { 0xcdffffff } else { 0xff4825ff },
                );
            }
            for i in 0..5 {
                self.box_at(
                    [0.802 * side, 0.012, i as f32 * 0.075 - 0.15],
                    [0.022, 0.096, 0.021],
                    IRON,
                );
            }
        }
        // Camera bar and navigation mast.
        self.box_at([0.58, 0.183, 0.], [0.17, 0.115, 0.28], IRON);
        self.tube([0.58, 0.2, 0.], [0.58, 0.55, 0.], 0.055, CERAMIC);
        self.tube([0.58, 0.42, 0.], [0.58, 0.47, 0.], 0.060, paint);
        self.box_at([0.58, 0.56, 0.], [0.18, 0.15, 0.48], CERAMIC);
        self.box_at([0.675, 0.56, 0.], [0.026, 0.124, 0.455], INK);
        self.box_at([0.49, 0.56, 0.], [0.018, 0.082, 0.4], paint);
        for z in [-0.15, 0.15] {
            self.tube([0.66, 0.56, z], [0.71, 0.56, z], 0.054, STEEL);
            self.box_at([0.71, 0.56, z], [0.01, 0.083, 0.083], 0x10283fff);
            self.box_at([0.72, 0.585, z], [0.01, 0.019, 0.036], 0x5bc4deff);
        }
        self.tube([-0.68, 0.13, -0.31], [-0.8, 0.77, -0.31], 0.008, STEEL);
        self.tube([-0.68, 0.13, -0.31], [-0.70, 0.24, -0.31], 0.035, IRON);
        self.box_at([-0.8, 0.77, -0.31], [0.032, 0.053, 0.032], paint);
    }

    fn slide(&mut self) {
        self.box_at([0., 0., 0.052], [0.19, 0.09, 0.136], IRON);
        for x in [-0.063, 0.063] {
            self.tube([x, 0., 0.], [x, 0.27, 0.], 0.016, PANEL);
        }
        self.tube([0., 0., 0.], [0., 0.235, 0.], 0.034, GOLD);
    }

    fn wheel(&mut self) {
        let start = self.out.vertices.len();
        self.sides = 32;
        self.lathe(&[
            (-0.089, 0., IRON),
            (-0.089, 0.043, STEEL),
            (-0.078, 0.055, IRON),
            (-0.072, 0.13, AMBER),
            (-0.079, 0.136, STEEL),
            (-0.077, 0.148, RUBBER),
            (-0.08, 0.20, LUG),
            (-0.066, 0.233, RUBBER),
            (-0.057, 0.240, RUBBER),
            (0.057, 0.240, RUBBER),
            (0.066, 0.233, LUG),
            (0.08, 0.2, RUBBER),
            (0.077, 0.148, STEEL),
            (0.079, 0.136, AMBER),
            (0.072, 0.13, IRON),
            (0.078, 0.055, STEEL),
            (0.089, 0.043, IRON),
            (0.089, 0., IRON),
        ]);
        for i in 0..24 {
            let a = i as f32 * TAU / 24.;
            self.block(a, 0., 0.243, [0.036, 0.138, 0.014], LUG);
            if i % 3 == 0 {
                for side in [-1., 1.] {
                    self.block(
                        a,
                        0.08 * side,
                        0.093,
                        [0.02, 0.015, 0.068],
                        if i == 0 { AMBER } else { STEEL },
                    );
                    self.block(a, 0.089 * side, 0.068, [0.016; 3], INK);
                }
            }
        }
        // The retained wheel is spun about +Z by the simulated axle.
        for vert in &mut self.out.vertices[start..] {
            for p in [&mut vert.pos, &mut vert.normal] {
                *p = [p[0], -p[2], p[1]];
            }
        }
    }

    fn weight(&mut self) {
        self.sides = 32;
        let ring = |i: i32| {
            let (s, c) = (i as f32 * PI / 20.).sin_cos();
            let s = if i == 20 { 0. } else { s };
            (BALL as f32 * c, BALL as f32 * s, 0xff5830ff)
        };
        for i in 0..20 {
            let mut a = ring(i);
            if matches!(i, 5 | 14) {
                a.2 = CERAMIC;
            }
            if i == 9 || i == 10 {
                a.2 = INK;
            }
            self.lathe(&[a, ring(i + 1)]);
        }
    }
}
