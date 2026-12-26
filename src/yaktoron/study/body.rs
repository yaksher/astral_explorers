//! Continuous profiles and two-bone skin weights. The mesh is built once
//! in the relaxed pose. No frame-specific geometry is baked into a clip.
use super::motion::{CHEST, DIGITS, FEELER, HEAD, LIMBS, PAIRS, PELVIS, Pair};
use super::{Joint, Mesh, Pose, Vec3, Vertex};
use crate::vehicle::yaktoron::{self as pilot, SKIN, VISOR_LIGHT};
use std::f64::consts::{PI, TAU};

const P: fn(f64, f64, f64) -> Vec3 = Vec3::new;

// Linear colour. The pale underside continues from chin to abdomen.
const MULBERRY: Vec3 = Vec3::new(0.089, 0.034, 0.235);
const IRIS: Vec3 = Vec3::new(0.275, 0.103, 0.514);
const LILAC: Vec3 = Vec3::new(0.585, 0.241, 0.794);
const DEW: Vec3 = Vec3::new(0.965, 0.681, 0.861);
const APRICOT: Vec3 = Vec3::new(1., 0.48, 0.302);
const BERRY: Vec3 = Vec3::new(0.675, 0.171, 0.351);

fn fade(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn mix(a: Vec3, b: Vec3, f: f64) -> Vec3 {
    a + (b - a) * f
}

impl Vertex {
    fn skin(pos: Vec3, color: Vec3, joint: usize) -> Self {
        Self {
            pos,
            normal: Vec3::ZERO,
            color: [color.x as f32, color.y as f32, color.z as f32],
            joints: [joint as u16, 0, 0, 0],
            weights: [1., 0., 0., 0.],
        }
    }

    fn blend(mut self, next: usize, weight: f64) -> Self {
        // Clear unused slots so readers can skip zero-weight influences.
        let w = weight as f32;
        if w == 1. {
            self.joints[0] = next as u16;
        } else if w > 0. {
            self.joints[1] = next as u16;
            self.weights = [1. - w, w, 0., 0.];
        }
        self
    }
}

// Smooth the authored sections with Catmull-Rom splines.
fn sample(rows: &[[f64; 4]], t: f64) -> [f64; 4] {
    let last = rows.len() - 1;
    let p = t * last as f64;
    let k = (p as usize).min(last - 1);
    let f = p - k as f64;
    std::array::from_fn(|i| {
        let [a, b, c, d] = [k.saturating_sub(1), k, k + 1, (k + 2).min(last)].map(|r| rows[r][i]);
        b + 0.5 * f * ((c - a) + f * ((2. * a - 5. * b + 4. * c - d) + f * (3. * (b - c) + d - a)))
    })
}

// A broad cheek shelf, shallow temples and a low crown. Apply the same
// surface map to the original pilot markings as to the underlying skull.
fn skull(p: Vec3) -> Vec3 {
    let cheek = (1. - ((p.y + 0.077) / 0.155).powi(2)).max(0.).powi(2);
    P(
        p.x * (0.932 + 0.13 * cheek),
        p.y * 0.933,
        p.z * (0.944 + 0.069 * cheek + 0.092 * fade(0., -0.18, p.z)) - p.y * 0.085,
    )
}

impl Mesh {
    // Regular rings share their seam and end in a single pole vertex.
    fn surface(&mut self, rows: usize, sides: usize, point: impl Fn(f64, f64) -> Vertex) {
        let base = self.vertices.len();
        let start = self.indices.len();
        for i in 0..=rows {
            let count = if i == 0 || i == rows { 1 } else { sides };
            for j in 0..count {
                self.vertices
                    .push(point(i as f64 / rows as f64, TAU * j as f64 / sides as f64));
            }
        }
        let index = |i: usize, j: usize| {
            (base
                + match i {
                    0 => 0,
                    _ if i == rows => 1 + (rows - 1) * sides,
                    _ => 1 + (i - 1) * sides + j % sides,
                }) as u32
        };
        for i in 0..rows {
            for j in 0..sides {
                let (a, b, c, d) = (
                    index(i, j),
                    index(i, j + 1),
                    index(i + 1, j + 1),
                    index(i + 1, j),
                );
                if a != b {
                    self.indices.extend([a, b, c]);
                }
                if c != d {
                    self.indices.extend([a, c, d]);
                }
            }
        }
        for tri in self.indices[start..].chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| self.vertices[tri[i] as usize].pos);
            let n = (b - a).cross(c - a);
            for &id in tri {
                self.vertices[id as usize].normal = self.vertices[id as usize].normal + n;
            }
        }
        for v in &mut self.vertices[base..] {
            v.normal = v.normal.normalized();
        }
    }

    fn trunk(&mut self, rest: &Pose) {
        let pelvis = rest.joints[PELVIS];
        let chest = rest.joints[CHEST];
        // Height from hip sockets, lateral and sagittal radii, fore/aft
        // offset. Two broad shoulder shelves flank a flexible waist.
        let profile = [
            [-0.089, 0., 0., -0.018],
            [-0.072, 0.084, 0.087, -0.021],
            [-0.03, 0.145, 0.125, -0.015],
            [0.04, 0.166, 0.139, -0.006],
            [0.106, 0.174, 0.14, 0.006],
            [0.156, 0.179, 0.143, 0.006],
            [0.217, 0.151, 0.123, 0.012],
            [0.251, 0.148, 0.122, 0.01],
            [0.321, 0.18, 0.144, 0.006],
            [0.357, 0.178, 0.139, 0.002],
            [0.394, 0.151, 0.121, 0.],
            [0.436, 0.114, 0.096, -0.016],
            [0.491, 0.107, 0.094, -0.021],
            [0.535, 0., 0., -0.022],
        ];
        self.surface(78, 80, |t, a| {
            let [y, w, d, b] = sample(&profile, t);
            let (s, c) = a.sin_cos();
            let center = fade(0.14, 0.31, y);
            let groove = 0.012 * fade(-0.82, -1., c) * fade(0., 0.12, y);
            let local = P(w * s, y, b + d * c + groove);
            let pos = mix(pelvis.at(local), chest.at(local - Vec3::Y * 0.203), center);
            let front = 0.60 - 0.16 * fade(0.28, 0.43, y) + 0.064 * (18. * y).sin();
            let bib = fade(front - 0.03, front + 0.039, c) * fade(-0.049, 0.049, y);
            let scallop = fade(0.71, 0.87, (48. * y - 2.1 * c).cos()) * fade(0.15, 0.32, y);
            let tint = mix(MULBERRY, LILAC, fade(-0.95, 0.89, c));
            let ridge = (c + 0.74 + 0.11 * (y * 29.).cos()).abs();
            let skin = mix(tint, MULBERRY, 0.51 * scallop);
            let skin = mix(
                skin,
                LILAC,
                0.75 * fade(0.125, 0.034, ridge) * fade(-0.02, 0.12, y),
            );
            let belly = mix(LILAC, DEW, 0.52 + 0.47 * fade(-0.04, 0.202, y));
            Vertex::skin(pos, mix(skin, belly, bib), PELVIS).blend(CHEST, center)
        });
    }

    fn head(&mut self, rest: &Pose) {
        let head = rest.joints[HEAD];
        // Keep the game's anterior cheek surface for its three eyes, nose,
        // freckles and mouth. Continue the cranium around the bare nape.
        self.surface(90, 144, |t, a| {
            let (v, r) = ((t - 0.5) * PI).sin_cos();
            let (s, c) = a.sin_cos();
            let back = fade(0.23, -0.8, c);
            let face = skull(P(0.316 * s * r, 0.273 * v, 0.257 * c * r));
            let y = face.y;
            let line = y - 0.149 * c * r + 0.04 * (a * 4.).cos() * r;
            let cap = fade(0.122, 0.15, line);
            let chin = fade(-0.171, -0.249, y) * fade(-0.28, 0.73, c);
            let mut tint = mix(LILAC, IRIS, 0.68 * back);
            tint = mix(tint, MULBERRY, cap * 0.79);
            tint = mix(tint, IRIS, fade(0.189, 0.26, line) * 0.84);
            tint = mix(
                tint,
                DEW,
                0.24 * fade(0.026, 0.003, (line - 0.106).abs()) * back,
            );
            tint = mix(tint, DEW, chin * 0.68);
            Vertex::skin(head.at(face), tint, HEAD)
        });
        // Low pearlescent scales follow the sweep of the crown.
        for side in [-1., 1.] {
            for (angle, y, w) in [
                (1.19, 0.038, 0.009),
                (1.32, 0.056, 0.016),
                (1.48, 0.068, 0.023),
                (1.59, 0.029, 0.007),
                (1.65, 0.049, 0.01),
                (1.86, 0.066, 0.014),
                (2.03, 0.044, 0.008),
                (2.22, 0.024, 0.011),
                (2.32, 0.012, 0.006),
            ] {
                self.surface(8, 16, |t, az| {
                    let (b, r) = ((t - 0.5) * PI).sin_cos();
                    let u = side * angle + w * az.sin() * r / 0.316;
                    let v = (y - w * 0.66 * az.cos() * r) / 0.273;
                    let rr = (1. - v * v).sqrt();
                    let pos = P(0.316 * u.sin() * rr, 0.273 * v, 0.257 * u.cos() * rr);
                    let relief = 0.00035 + b * 0.0027;
                    let tint = mix(APRICOT, DEW, fade(0.017, 0.009, w) * 0.81 + 0.17);
                    Vertex::skin(head.at(skull(pos + pos.normalized() * relief)), tint, HEAD)
                });
            }
        }
        self.features(head);
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let stem = rest.joints[FEELER + i];
            let antenna = [
                [-0.028, 0., 0., 0.],
                [0.013, 0.034, 0.032, 0.],
                [0.043, 0.026, 0.025, 0.002],
                [0.107, 0.016, 0.016, 0.016],
                [0.161, 0.014, 0.014, 0.036],
                [0.190, 0.019, 0.018, 0.044],
                [0.213, 0.035, 0.033, 0.048],
                [0.234, 0.037, 0.035, 0.05],
                [0.254, 0.028, 0.028, 0.049],
                [0.266, 0., 0., 0.047],
            ];
            self.surface(42, 24, |t, a| {
                let [h, w, d, b] = sample(&antenna, t);
                let p = stem.at(P(side * b + w * a.sin(), h, 0.029 * t * t + d * a.cos()));
                let c = mix(IRIS, MULBERRY, fade(0.03, 0.14, h));
                let c = mix(c, BERRY, fade(0.156, 0.201, h));
                let c = mix(c, APRICOT, fade(0.194, 0.226, h));
                Vertex::skin(p, mix(c, DEW, fade(0.242, 0.268, h) * 0.86), FEELER + i)
            });
        }
    }

    fn features(&mut self, head: Joint) {
        let mut mesh = pilot::Mesh::default();
        let rig = pilot::build(&mut mesh, 0.);
        let vector = |[x, y, z]: [f32; 3]| P(x.into(), y.into(), z.into());
        let mut mapping = vec![None; mesh.vertices.len()];
        let face = P(0., 0.012, -0.117);
        for (range, offset) in [
            (rig.helmet, face),
            (rig.eyes, face),
            (rig.pupils, face),
            (rig.smile, face + P(0., -0.151, 0.345)),
        ] {
            for tri in mesh.indices[range.start as usize..range.end as usize].chunks_exact(3) {
                let v = &mesh.vertices[tri[0] as usize];
                if v.part != VISOR_LIGHT || v.color == SKIN {
                    continue;
                }
                let [a, b, c] = [0, 1, 2].map(|i| vector(mesh.vertices[tri[i] as usize].pos));
                let normal = (b - a).cross(c - a);
                if normal.len() < 1e-12 {
                    continue;
                }
                let mut ids = [0, 1, 2].map(|i| {
                    let k = tri[i] as usize;
                    *mapping[k].get_or_insert_with(|| {
                        let index = self.vertices.len() as u32;
                        let source = &mesh.vertices[k];
                        let [r, g, b, _] = source
                            .color
                            .to_be_bytes()
                            .map(|n| (n as f64 / 255.).powf(2.2));
                        let mut mark = vector(source.pos) + offset;
                        // The in-game relief was exaggerated for the helmet.
                        // Seat the borrowed features closer to bare skin.
                        let z = 0.257
                            * (1. - (mark.x / 0.316).powi(2) - (mark.y / 0.273).powi(2))
                                .max(0.)
                                .sqrt();
                        let depth = mark.z - z;
                        mark.z = z + 0.0012 + depth * if offset.y < 0. { 0.68 } else { 0.30 };
                        let mut v = Vertex::skin(head.at(skull(mark)), P(r, g, b), HEAD);
                        v.normal = head.at(vector(source.normal)) - head.origin;
                        self.vertices.push(v);
                        index
                    })
                });
                if normal.dot(vector(v.normal)) < 0. {
                    ids.swap(1, 2);
                }
                self.indices.extend(ids);
            }
        }
    }

    fn limb(&mut self, rest: &Pose, base: usize, pair: Pair) {
        let [arm, fore] = pair.lengths();
        let a = rest.joints[base];
        let b = rest.joints[base + 1];
        // The lower forearm carries the flexor mass for sustained grips.
        // Keep the upper arm and wrist slender for fine manipulation.
        let profile = match pair {
            Pair::Reach => [
                [-0.29, 0., 0., 0.],
                [-0.22, 0.044, 0.046, 0.],
                [-0.06, 0.062, 0.065, 0.],
                [0.18, 0.063, 0.064, 0.],
                [0.48, 0.051, 0.053, -0.008],
                [0.77, 0.039, 0.041, -0.003],
                [1., 0.04, 0.043, 0.],
                [1.23, 0.052, 0.054, -0.003],
                [1.47, 0.047, 0.048, -0.007],
                [1.85, 0.031, 0.032, -0.003],
                [2., 0.033, 0.034, 0.],
                [2.11, 0., 0., 0.],
            ],
            Pair::Brace => [
                [-0.33, 0., 0., 0.],
                [-0.24, 0.067, 0.069, 0.],
                [-0.03, 0.085, 0.084, 0.],
                [0.23, 0.081, 0.077, 0.001],
                [0.49, 0.074, 0.075, -0.006],
                [0.78, 0.058, 0.061, 0.],
                [1., 0.061, 0.066, 0.],
                [1.23, 0.08, 0.083, 0.],
                [1.48, 0.079, 0.082, -0.009],
                [1.83, 0.056, 0.057, -0.003],
                [2., 0.048, 0.051, 0.],
                [2.15, 0., 0., 0.],
            ],
            Pair::Hind => [
                [-0.48, 0., 0., 0.],
                [-0.34, 0.07, 0.076, 0.],
                [-0.02, 0.092, 0.102, 0.],
                [0.35, 0.094, 0.094, 0.01],
                [0.61, 0.084, 0.078, 0.003],
                [0.89, 0.063, 0.06, 0.],
                [1., 0.062, 0.063, 0.],
                [1.25, 0.061, 0.063, -0.008],
                [1.45, 0.055, 0.061, -0.012],
                [1.77, 0.041, 0.048, -0.009],
                [2., 0.041, 0.042, 0.],
                [2.22, 0., 0., 0.],
            ],
        };
        self.surface(66, 52, |t, angle| {
            let [u, w, r, offset] = sample(&profile, t);
            let v = if u < 1. {
                u * arm
            } else {
                arm + (u - 1.) * fore
            };
            let (s, c) = angle.sin_cos();
            let p = P(s * w, v, offset + c * r);
            let f = fade(0.57, 1.43, u);
            let pos = mix(a.at(p), b.at(p - Vec3::Y * arm), f);
            let tint = mix(LILAC, IRIS, fade(-0.94, 0.61, c));
            let mantle = fade(0.35, 0.63, c + 0.28 * (u * 11.).cos());
            let mut color = mix(tint, MULBERRY, 0.62 * mantle);
            let arc = (u - 1.36 - 0.11 * s * s - 0.12 * c).abs();
            color = mix(color, MULBERRY, fade(0.133, 0.061, arc) * 0.43);
            color = mix(color, LILAC, fade(0.049, 0.015, arc) * 0.96);
            color = mix(color, MULBERRY, fade(1.46, 1.99, u) * 0.91);
            for (h, az, r) in [
                (0.12, 0.38, 0.082),
                (0.29, -0.27, 0.058),
                (0.04, -0.61, 0.041),
                (0.37, 0.52, 0.035),
            ] {
                let d = (h - u).hypot((az - s) * 0.34);
                color = mix(
                    color,
                    DEW,
                    fade(r + 0.032, r - 0.017, d) * fade(0.2, 0.5, c),
                );
            }
            Vertex::skin(pos, color, base).blend(base + 1, f)
        });
    }

    fn grip(&mut self, rest: &Pose, index: usize, pair: Pair, side: f64) {
        let basis = rest.joints[index];
        let scale = pair.scale();
        let sole = pair.height();
        let foot = pair == Pair::Hind;
        let local = |p: Vec3| basis.at(p * scale - Vec3::Y * sole);
        let palm = [
            [-0.074, 0., 0., 0.049],
            [-0.061, 0.047, 0.036, 0.049],
            [-0.028, 0.067, 0.058, 0.059],
            [0.015, 0.079, 0.054, 0.056],
            [0.06, 0.086, 0.036, 0.041],
            [0.09, 0.07, 0.028, 0.036],
            [0.106, 0., 0., 0.031],
        ];
        // Rings run forward along Z. Their second axis is -Y.
        self.surface(27, 32, |t, a| {
            let [z, w, r, h] = sample(&palm, t);
            let y = (h - a.cos() * r).max(0.);
            let p = P(w * a.sin(), y, z);
            let ink = mix(MULBERRY, IRIS, fade(0., 0.098, z));
            Vertex::skin(local(p), mix(ink, BERRY, fade(0.021, 0.007, y)), index)
        });
        // Three diverging digits and a low opposing thumb on each limb.
        // Each terminal pad broadens after the flexion crease and flattens
        // against the support. The warm sole is visible as the toes peel up.
        for i in -1..=2 {
            let thumb = i == 2;
            let finger = i as f64;
            let (x, z, spread, reach, width) = if thumb {
                (
                    -0.051,
                    0.022,
                    -0.083,
                    if foot { -0.048 } else { 0.033 },
                    0.028,
                )
            } else {
                (
                    0.048 * finger,
                    0.065,
                    0.028 * finger,
                    if foot { 0.119 } else { 0.107 } - 0.021 * finger.abs(),
                    0.026,
                )
            };
            let lateral = P(side * spread, 0., reach).normalized().cross(Vec3::Y) * -1.;
            self.surface(28, 20, |t, a| {
                let [u, w, r, h] = sample(
                    &[
                        [-0.16, 0., 0., 0.034],
                        [0., 1.01, 0.026, 0.041],
                        [0.24, 0.94, 0.024, 0.041],
                        [0.49, 0.77, 0.019, 0.032],
                        [0.6, 0.74, 0.017, 0.025],
                        [0.79, 1.08, 0.022, 0.021],
                        [0.92, 0.97, 0.019, 0.021],
                        [1.02, 0.66, 0.014, 0.022],
                        [1.075, 0., 0., 0.021],
                    ],
                    t,
                );
                let height = (h - r * a.cos()).max(0.);
                let pos = P(side * (x + u * spread), height, z + reach * u)
                    + lateral * (w * width * a.sin());
                let base = mix(IRIS, BERRY, fade(0.36, 0.92, u));
                let pad = fade(0.47, 0.72, u) * fade(0.032, 0.012, height);
                let ridges = 0.83 + 0.17 * (u * 76.).cos();
                let digit = DIGITS + (index - LIMBS) / 3 * 4 + (i + 1) as usize;
                Vertex::skin(local(pos), mix(base, APRICOT * ridges, pad), index)
                    .blend(digit, fade(0.06, 0.49, u))
            });
        }
    }
}

pub(super) fn build(rest: &Pose) -> Mesh {
    let mut mesh = Mesh::default();
    mesh.trunk(rest);
    mesh.head(rest);
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        for (j, pair) in PAIRS.into_iter().enumerate() {
            let base = LIMBS + 9 * i + 3 * j;
            mesh.limb(rest, base, pair);
            mesh.grip(rest, base + 2, pair, side);
        }
    }
    mesh
}
