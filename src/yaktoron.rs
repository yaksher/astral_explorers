//! Retained costume and gantry geometry. Limbs pivot at the origin and
//! extend one unit along +Y. Animate with draws, never by rewriting vertices.
use super::*;
use astral_explorers::flight::astronaut::{ARM_LENGTH, ARM_WIDTH};
use std::ops::Range;

type Span = Range<u32>;
pub struct Rig {
    pub body: Span,
    pub pack: Span,
    pub helmet: Span,
    pub antenna: Span,
    pub visor: Span,
    pub eyes: Span,
    pub pupils: Span,
    pub smile: Span,
    pub mouth: Span,
    pub gasp: Span,
    pub grit: Span,
    pub closed: Span,
    pub sleeve: Span,
    pub glove: Span,
    pub knuckle: Span,
    pub tower: Span,
    pub boot: Span,
    pub jet: Span,
    pub bridge: Span,
    pub ladder: Span,
    pub rail: Span,
    pub step: Span,
    pub pane: Span,
}

const SNOW: u32 = 0xf6f8f6ff;
const SUN: u32 = 0xff741aff;
const SEAL: u32 = 0x202739ff;
const SKIN: u32 = 0xbb79e8ff;
const LIGHT: u32 = 0x73f9efff;
const PLUM: u32 = 0x421d4cff;
// Helmet lamps supply soft fill for the face, even in orbital shadow.
// Special rigid material shared with native/pipeline.metal.
const VISOR_LIGHT: u32 = 0x4000_0002;
const CHEEKS: V = [0.316, 0.273, 0.257];
const EYES: [(f32, f32); 3] = [(-0.153, -0.02), (0., 0.083), (0.153, -0.02)];

/// Outlet centers and exhaust axes for one maneuver pod in suit coordinates.
pub fn pack_nozzles(side: f32) -> [(V, V); 5] {
    let x = side * 0.292;
    [
        ([side * 0.406, 0.525, -0.397], [side, 0., 0.]),
        ([x, 0.670, -0.397], [0., 1., 0.]),
        ([x, 0.376, -0.397], [0., -1., 0.]),
        ([x, 0.525, -0.531], [0., 0., -1.]),
        ([x, 0.525, -0.265], [0., 0., 1.]),
    ]
}

impl Builder<'_> {
    fn oval(&mut self, p: V, axes: V, color: u32) {
        let detail = if axes[0] < 0.12 {
            6
        } else if axes[0] > 0.3 {
            18
        } else {
            10
        };
        let mut prev = (-1., 0.);
        for i in 1..=detail {
            let (s, c) = (i as f32 * PI / detail as f32).sin_cos();
            let next = (-c, if i == detail { 0. } else { s });
            let first = self.out.vertices.len();
            self.strip(
                (prev.0, prev.1, 0., TAU, color),
                (next.0, next.1, 0., TAU, color),
                detail * 2,
            );
            for v in &mut self.out.vertices[first..] {
                v.normal = unit(std::array::from_fn(|j| v.pos[j] / axes[j]));
                v.pos = std::array::from_fn(|j| p[j] + v.pos[j] * axes[j]);
            }
            prev = next;
        }
    }

    // Paint on a shallow dome conforming to the cheeks. The iris, pupil
    // and reflections share the curvature so the eyes read from the side.
    fn spot(&mut self, center: V, radii: [f32; 2], color: u32) {
        let [cx, cy, relief] = center;
        for ring in 0..3 {
            for step in 0..=24 {
                let (s, c) = (TAU * step as f32 / 24.).sin_cos();
                for layer in [ring + 1, ring] {
                    let r = layer as f32 / 3.;
                    let x = cx + radii[0] * r * c;
                    let y = cy + radii[1] * r * s;
                    let [p, q, d] = CHEEKS;
                    let z = d
                        * (1. - (x / p).powi(2) - ((y + 0.012) / q).powi(2))
                            .max(0.)
                            .sqrt();
                    let normal = unit([x / (p * p), (y + 0.012) / (q * q), z / (d * d)]);
                    self.vertex(
                        [x, y, 0.117 + z + relief + 0.003 * (1. - r * r)],
                        normal,
                        color,
                    );
                }
                if step > 0 {
                    self.join(true, ring > 0);
                }
            }
        }
    }

    // Forward-facing elliptical rings for the rubber gasket and the visor.
    fn rim(&mut self, a: V, b: V, top: u32, bottom: u32) {
        for i in 0..=40 {
            let (s, c) = (TAU * i as f32 / 40.).sin_cos();
            for ([w, h, z], color) in [(a, top), (b, bottom)] {
                let n = unit([s * w, c * h, z - 0.02]);
                self.vertex([s * w, c * h, z], n, color);
            }
            if i > 0 {
                self.join(a[0] > 0., b[0] > 0.);
            }
        }
    }

    fn helmet(&mut self) {
        let back = |i: f32| {
            let (s, c) = (i * FRAC_PI_2 / 16.).sin_cos();
            [0.377 * c, 0.337 * c, 0.01 - 0.35 * s]
        };
        for i in 0..16 {
            self.rim(back(i as f32 + 1.), back(i as f32), SNOW, SNOW);
        }
        self.rim([0.377, 0.337, 0.01], [0.357, 0.32, 0.134], SNOW, HULL);
        self.rim([0.357, 0.32, 0.134], [0.35, 0.31, 0.153], SUN, GOLD);
        self.rim([0.35, 0.31, 0.153], [0.323, 0.286, 0.167], SEAL, IRON);
        self.rim([0.323, 0.286, 0.167], [0., 0., 0.11], SEAL, SEAL);
        for s in [-1., 1.] {
            self.oval([s * 0.36, -0.018, 0.006], [0.053, 0.124, 0.124], SEAL);
            self.oval([s * 0.386, -0.018, 0.006], [0.04, 0.106, 0.106], HULL);
            self.oval([s * 0.414, -0.018, 0.006], [0.023, 0.083, 0.083], COPPER);
            self.oval([s * 0.431, -0.018, 0.006], [0.011, 0.056, 0.056], GOLD);
            self.oval([s * 0.155, 0.279, 0.117], [0.046, 0.023, 0.041], SEAL);
        }
        self.part = VISOR_LIGHT;
        self.oval([0., -0.012, 0.117], CHEEKS, SKIN);
        for side in [-1., 1.] {
            self.spot([side * 0.192, -0.115, 0.003], [0.044, 0.019], 0xf399caff);
            for (x, y, r) in [
                (0.177, -0.114, 0.007),
                (0.204, -0.105, 0.01),
                (0.223, -0.119, 0.005),
            ] {
                self.spot([side * x, y, 0.009], [r, r], 0xffcedaff);
            }
            for (x, y, r) in [
                (0.101, 0.176, 0.015),
                (0.147, 0.175, 0.026),
                (0.183, 0.132, 0.01),
                (0.208, 0.113, 0.015),
            ] {
                self.spot([side * x, y, 0.004], [r, r * 0.72], 0x9953c4ff);
            }
            self.spot([side * 0.029, -0.086, 0.004], [0.008, 0.01], 0x683177ff);
        }
    }

    fn hand(&mut self, reinforced: bool) {
        self.oval([0., 0.012, 0.], [0.083, 0.082, 0.064], SNOW);
        self.oval([0., 0.028, -0.047], [0.06, 0.043, 0.022], STEEL);
        self.oval([-0.073, 0.006, 0.033], [0.031, 0.056, 0.032], HULL);
        for i in [-1., 0., 1.] {
            let x = i * 0.051;
            let length = if reinforced {
                0.049
            } else {
                0.067 - i * i * 0.013
            };
            self.oval([x, -0.051, 0.012], [0.026, length, 0.038], HULL);
            if reinforced {
                self.oval([x, -0.073, 0.015], [0.026, 0.03, 0.045], IRON);
                self.oval([x, -0.061, -0.02], [0.021, 0.021, 0.013], GOLD);
            }
        }
    }

    fn suit(&mut self) {
        // Split life-support pack, two gas bottles and corrugated return lines.
        self.block(0., -0.515, -0.211, [0.427, 0.49, 0.189], SEAL);
        self.block(0., -0.516, -0.295, [0.386, 0.446, 0.088], HULL);
        self.block(0., -0.514, -0.344, [0.191, 0.159, 0.023], STEEL);
        self.block(0., -0.517, -0.357, [0.156, 0.073, 0.014], SEAL);
        self.block(0., -0.517, -0.368, [0.122, 0.025, 0.012], LIGHT);
        self.oval([0., 0.503, 0.], [0.233, 0.287, 0.19], SNOW);
        self.oval([0., 0.293, 0.], [0.218, 0.112, 0.168], HULL);
        self.oval([0., 0.339, 0.], [0.238, 0.059, 0.187], 0x613c2dff);
        self.oval([0., 0.699, 0.], [0.255, 0.069, 0.207], SEAL);
        self.oval([0., 0.686, 0.], [0.257, 0.047, 0.209], SUN);
        self.block(0., -0.34, 0.185, [0.086, 0.058, 0.018], STEEL);
        for s in [-1., 1.] {
            let x = s * 0.171;
            self.tube([x, 0.308, -0.31], [x, 0.692, -0.31], 0.047, GOLD);
            self.tube([x, 0.38, -0.31], [x, 0.625, -0.31], 0.051, STEEL);
            self.tube([x, 0.32, -0.31], [x, 0.267, -0.31], 0.054, SEAL);
            self.tube(
                [x, 0.682, 0.094],
                [s * 0.096, 0.54, 0.193],
                0.025,
                0x794e35ff,
            );
            self.tube([x, 0.613, 0.128], [s * 0.096, 0.54, 0.193], 0.009, STEEL);
            self.oval([s * 0.123, 0.338, 0.159], [0.058, 0.053, 0.033], 0xb57847ff);
            self.oval([s * 0.123, 0.35, 0.191], [0.012, 0.012, 0.007], GOLD);
            let hose = |i: f32| {
                let t = i / 12.;
                [
                    s * (0.106 + 0.15 * (t * PI).sin()),
                    0.502 - 0.094 * t,
                    0.199 - 0.438 * t * t,
                ]
            };
            for i in 0..12 {
                self.tube(
                    hose(i as f32),
                    hose((i + 1) as f32),
                    0.022,
                    if i % 2 == 0 { IRON } else { STEEL },
                );
            }
        }
        self.block(0., -0.54, 0.183, [0.254, 0.151, 0.061], IRON);
        self.block(0., -0.54, 0.211, [0.236, 0.133, 0.027], HULL);
        self.block(0., -0.548, 0.226, [0.031, 0.092, 0.013], STEEL);
        for (x, color) in [(-0.066, LIGHT), (0.066, SUN)] {
            self.oval([x, 0.564, 0.229], [0.032, 0.032, 0.015], SEAL);
            self.oval([x, 0.564, 0.236], [0.023, 0.023, 0.013], color);
            self.oval([x, 0.51, 0.226], [0.016, 0.016, 0.006], IRON);
        }
    }

    fn propulsion_pack(&mut self) {
        // Suit mounts, a ceramic center plate and twin pressure bottles.
        self.block(0., -0.489, -0.249, [0.458, 0.508, 0.157], SEAL);
        self.block(0., -0.491, -0.304, [0.485, 0.446, 0.119], IRON);
        self.block(0., -0.512, -0.444, [0.19, 0.377, 0.193], HULL);
        self.block(0., -0.534, -0.543, [0.147, 0.204, 0.024], SEAL);
        for (y, color) in [(0.577, LIGHT), (0.536, PANEL), (0.495, SUN)] {
            self.block(0., -y, -0.556, [0.095, 0.013, 0.008], color);
        }
        self.tube([-0.086, 0.729, -0.436], [0.086, 0.729, -0.436], 0.023, SUN);

        let origin = self.origin;
        for side in [-1., 1.] {
            let tank = side * 0.163;
            self.oval([tank, 0.65, -0.424], [0.076, 0.095, 0.086], HULL);
            self.oval([tank, 0.338, -0.424], [0.076, 0.085, 0.086], PANEL);
            self.tube([tank, 0.338, -0.424], [tank, 0.65, -0.424], 0.076, PANEL);
            for y in [0.365, 0.61] {
                self.tube([tank, y, -0.424], [tank, y + 0.045, -0.424], 0.084, SUN);
            }
            self.tube(
                [tank, 0.727, -0.424],
                [side * 0.064, 0.703, -0.355],
                0.023,
                GOLD,
            );
            self.origin = add(origin, [side * 0.292, 0., 0.]);
            self.block(0., -0.523, -0.397, [0.151, 0.227, 0.19], IRON);
            self.block(0., -0.565, -0.391, [0.139, 0.103, 0.203], HULL);
            self.origin = origin;

            for (exit, axis) in pack_nozzles(side) {
                let x = if axis[0] == 0. {
                    [1., 0., 0.]
                } else {
                    [0., 1., 0.]
                };
                let z = cross(x, axis);
                let orient = |[u, v, w]: V| add(add(scale(x, u), scale(axis, v)), scale(z, w));
                let first = self.out.vertices.len();
                self.lathe(&[
                    (0.064, 0.029, IRON),
                    (0.017, 0.041, COPPER),
                    (0.008, 0.042, STEEL),
                    (0., 0.035, HULL),
                    (0., 0.028, SEAL),
                    (0.021, 0.018, INK),
                    (0.026, 0., INK),
                ]);
                for vertex in &mut self.out.vertices[first..] {
                    vertex.pos = add(exit, orient(vertex.pos));
                    vertex.normal = orient(vertex.normal);
                }
            }
        }
    }

    fn bridge(&mut self) {
        let end = ARM_LENGTH as f32;
        let side = ARM_WIDTH as f32 / 2.;
        self.block(0., 0.085, end / 2., [side * 2., 0.17, end], IRON);
        for i in 0..26 {
            let z = i as f32 * 0.25 + 0.125;
            self.block(
                0.,
                0.009,
                z,
                [1.56, 0.026, 0.232],
                if i % 2 == 0 { 0x617484ff } else { 0x566779ff },
            );
            if i % 5 == 2 {
                for sign in [-1., 1.] {
                    self.tube(
                        [0., 0.012, z - 0.11],
                        [sign * 0.18, 0.012, z + 0.06],
                        0.022,
                        GOLD,
                    );
                }
            }
        }
        for sign in [-1., 1.] {
            let x = side * sign;
            self.tube([x, 0., 0.], [x, 0., end], 0.07, GOLD);
            self.tube([x, 0.66, 0.], [x, 0.66, end], 0.031, GOLD);
            self.tube([x, 0.3, 0.], [x, 0.3, end], 0.02, STEEL);
            self.tube([x, -0.54, 0.], [x, -0.54, end], 0.07, INK);
            for j in 0..=8 {
                let z = j as f32 * end / 8.;
                self.tube([x, -0.53, z], [x, 0.65, z], 0.032, STEEL);
                self.tube([x, 0.65, z], [x, 0.72, z], 0.04, LIGHT);
                if j < 8 {
                    self.tube([x, -0.54, z], [x, 0., z + end / 8.], 0.035, STEEL);
                }
            }
        }
        self.tube([-side, 0.66, end], [side, 0.66, end], 0.035, GOLD);
    }
}

pub fn build(out: &mut Mesh, inset: f32) -> Rig {
    fn piece(out: &mut Mesh, make: impl FnOnce(&mut Builder<'_>)) -> Span {
        let start = out.indices.len() as u32;
        make(&mut Builder {
            out,
            origin: [0.; 3],
            part: 0,
            sides: 20,
        });
        start..out.indices.len() as u32
    }
    let mut part = |make: fn(&mut Builder<'_>)| piece(out, make);
    Rig {
        body: part(|b| b.suit()),
        pack: part(|b| b.propulsion_pack()),
        helmet: part(|b| b.helmet()),
        antenna: part(|b| {
            b.part = VISOR_LIGHT;
            let p = |t: f32| [0.066 * t * t, 0.123 * t, 0.021 * t];
            for i in 0..5 {
                b.tube(
                    p(i as f32 / 5.),
                    p((i + 1) as f32 / 5.),
                    0.018 - i as f32 * 0.001,
                    SKIN,
                );
            }
            b.oval(p(1.), [0.033, 0.036, 0.032], 0xe691f3ff);
            b.oval([0.057, 0.132, 0.048], [0.01, 0.011, 0.006], SNOW);
        }),
        eyes: part(|b| {
            b.part = VISOR_LIGHT;
            for (x, y) in EYES {
                b.spot([x, y, 0.004], [0.088, 0.087], 0x944eaeff);
                b.spot([x, y, 0.009], [0.08, 0.077], PLUM);
                b.spot([x, y - 0.003, 0.014], [0.071, 0.067], 0xffad39ff);
                b.spot([x, y - 0.011, 0.018], [0.064, 0.055], 0xffdc79ff);
            }
        }),
        pupils: part(|b| {
            b.part = VISOR_LIGHT;
            for (x, y) in EYES {
                b.spot([x, y, 0.029], [0.052, 0.054], 0x24132eff);
                b.spot([x + 0.008, y - 0.033, 0.034], [0.027, 0.013], 0x744473ff);
                b.spot([x - 0.018, y + 0.024, 0.037], [0.016, 0.017], SNOW);
                b.spot([x + 0.027, y - 0.019, 0.037], [0.007, 0.008], 0xffdebaff);
            }
        }),
        closed: part(|b| {
            b.part = VISOR_LIGHT;
            for (x, y) in EYES {
                for i in -5..5 {
                    let point = |j| {
                        let dx = j as f32 * 0.013;
                        let y = y + dx * dx * 4.;
                        let [a, c, d] = CHEEKS;
                        [
                            x + dx,
                            y,
                            0.125
                                + d * (1. - ((x + dx) / a).powi(2) - ((y + 0.012) / c).powi(2))
                                    .sqrt(),
                        ]
                    };
                    b.tube(point(i), point(i + 1), 0.009, PLUM);
                }
            }
        }),
        smile: part(|b| {
            b.part = VISOR_LIGHT;
            let point = |j| {
                let x = j as f32 * 0.019;
                [x, x * x * 2.65, x * x * 0.25]
            };
            for i in -6..6 {
                b.tube(point(i), point(i + 1), 0.008, PLUM);
            }
            for i in [-6, 6] {
                b.oval(point(i), [0.011, 0.012, 0.008], PLUM);
            }
        }),
        mouth: part(|b| {
            b.part = VISOR_LIGHT;
            // Two curved strips keep the smile continuous in close-ups.
            for (extent, top, bottom, z, color) in [
                (0.114, 0.004, 0.089, 0.013, PLUM),
                (0.095, 0.012, 0.033, 0.015, SNOW),
            ] {
                for i in -12..=12 {
                    let u = i as f32 / 12.;
                    let x = extent * u;
                    let h = 1. - u * u;
                    for depth in [top, bottom] {
                        b.vertex([x, 0.035 - depth * h, z - x * x * 0.5], [0., 0., 1.], color);
                    }
                    if i > -12 {
                        b.join(i != -11, i != 12);
                    }
                }
            }
            b.oval([0., -0.032, 0.016], [0.054, 0.015, 0.006], 0xf17aa0ff);
        }),
        gasp: part(|b| {
            b.part = VISOR_LIGHT;
            b.oval([0.; 3], [0.049, 0.058, 0.044], PLUM);
            b.oval([0., -0.031, 0.035], [0.027, 0.014, 0.008], 0xf17aa0ff);
        }),
        grit: part(|b| {
            b.part = VISOR_LIGHT;
            b.oval([0.; 3], [0.088, 0.034, 0.024], PLUM);
            b.oval([0., 0., 0.011], [0.073, 0.024, 0.019], SNOW);
            b.tube([-0.064, 0., 0.031], [0.064, 0., 0.031], 0.003, 0x7e6285ff);
        }),
        visor: part(|b| {
            let profile = |i: f32| {
                let (s, c) = (i * FRAC_PI_2 / 14.).sin_cos();
                [0.325 * c, 0.286 * c, 0.167 + 0.277 * s]
            };
            for i in 0..14 {
                let tint = |k: u32| 0x8dddff00 + (104 / (k + 1));
                b.rim(
                    profile(i as f32),
                    profile((i + 1) as f32),
                    tint(i),
                    tint(i + 1),
                );
            }
        }),
        sleeve: part(|b| {
            b.lathe(&[
                (-1., 0., SEAL),
                (-1., 0.83, SEAL),
                (-0.91, 0.93, SUN),
                (-0.8, 0.96, SNOW),
                (-0.56, 1., PANEL),
                (-0.51, 0.92, HULL),
                (-0.44, 1., PANEL),
                (-0.39, 0.93, SNOW),
                (-0.21, 1.02, SNOW),
                (-0.09, 0.96, STEEL),
                (0., 0.89, STEEL),
                (0., 0., 0),
            ]);
            b.oval([0.; 3], [0.99, 0.32, 0.99], HULL);
        }),
        glove: part(|b| b.hand(false)),
        knuckle: part(|b| b.hand(true)),
        boot: part(|b| {
            b.oval([0., 0.201, 0.], [0.104, 0.153, 0.106], HULL);
            b.oval([0., 0.213, 0.093], [0.068, 0.065, 0.031], STEEL);
            b.band(-0.177, -0.153, 0.106, SUN);
            b.oval([0., 0.106, 0.041], [0.11, 0.084, 0.143], SNOW);
            b.oval([0., 0.043, 0.041], [0.118, 0.043, 0.164], SEAL);
            for s in [-1., 0., 1.] {
                b.oval(
                    [s * 0.062, 0.076, 0.145 - s * s * 0.019],
                    [0.046, 0.051, 0.063],
                    STEEL,
                );
            }
        }),
        jet: part(|b| {
            let ring = |depth, radius, color| (depth, radius, 0., TAU, color);
            let bloom = ring(-0.092, 0.037, 0x83d8ffd0);
            b.strip(ring(0., 0.028, 0xd4fcffff), bloom, 12);
            b.strip(bloom, ring(-0.38, 0., 0x419aff00), 12);
        }),
        bridge: part(|b| b.bridge()),
        tower: part(|b| {
            for s in [-1., 1.] {
                let x = s * 0.78;
                for z in [5.09, 6.36] {
                    b.tube([x, 0., z], [x, -1., z], 0.082, IRON);
                    b.tube([x, 0., z], [x, -0.08, z], 0.103, GOLD);
                    b.tube([x, 0., z], [-x, -1., z], 0.04, STEEL);
                }
                b.tube([x, 0., 5.09], [x, -1., 6.36], 0.05, STEEL);
                b.tube([x, -1., 5.09], [x, 0., 6.36], 0.05, STEEL);
            }
        }),
        step: part(|b| {
            // Unit depth, stretched from the top rung back to the pod.
            b.block(0., 0.034, -0.5, [0.76, 0.068, 1.], STEEL);
            for x in [-0.32, 0.32] {
                b.tube([x, -0.04, 0.], [x, -0.04, -1.], 0.04, IRON);
            }
        }),
        rail: part(|b| {
            for x in [-0.32, 0.32] {
                b.tube([x, 0., -0.26], [x, 1.03, -0.26], 0.022, GOLD);
                b.tube([x, 0., -0.26], [x, 0.12, -0.26], 0.042, STEEL);
                b.oval([x, 1.03, -0.26], [0.035; 3], SEAL);
            }
        }),
        ladder: part(|b| {
            for x in [-0.32, 0.32] {
                b.tube([x, 0., -0.26], [x, -1., -0.26], 0.034, GOLD);
            }
            for j in 0..3 {
                let y = -(j as f32 + 0.5) / 3.;
                b.tube([-0.32, y, -0.26], [0.32, y, -0.26], 0.035, STEEL);
            }
        }),
        pane: piece(out, |b| {
            let inset = inset / Spec::POD_SCALE;
            b.strip(
                (2.16, 1.127 - inset, -0.82, 1.64, INK),
                (2.66, 1.31 - inset, -0.82, 1.64, IRON),
                18,
            );
            b.block(0., 2.44, 1.259 - inset, [0.31, 0.049, 0.063], GOLD);
            for (a, bottom, c, d) in [
                (1.31, 1.39, 0xb6f4ff88, 0x83dfff39),
                (1.39, 2.16, 0x72dbff32, 0x2a92bb47),
            ] {
                let edge = |y, color| (y, 0.796 + (y - 1.31) * 0.39 - inset, -0.82, 1.64, color);
                b.strip(edge(a, c), edge(bottom, d), 24);
            }
        }),
    }
}

// Keep the design study off the live pilot path during art review.
#[cfg(test)]
#[path = "yaktoron/study.rs"]
mod study;
