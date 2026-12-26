//! All three eyes share a point of attention. The crown eye can acquire
//! a new target before the lower pair converge and the head follows.
use super::body::skull;
use super::motion::{FEELER, HEAD};
use super::{Joint, Mesh, Pose, Vec3, Vertex};
use std::f64::consts::{PI, TAU};

const P: fn(f64, f64, f64) -> Vec3 = Vec3::new;
const INK: Vec3 = Vec3::new(0.032, 0.009, 0.059);
const PLUM: Vec3 = Vec3::new(0.106, 0.025, 0.166);
const VIOLET: Vec3 = Vec3::new(0.385, 0.117, 0.555);
const PINK: Vec3 = Vec3::new(0.963, 0.276, 0.447);
const PEARL: Vec3 = Vec3::new(1., 0.919, 0.819);
const WHITE: Vec3 = Vec3::new(1., 1., 1.);

fn mix(a: Vec3, b: Vec3, f: f64) -> Vec3 {
    a + (b - a) * f.clamp(0., 1.)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Look {
    Rest,
    Notice,
    Curious,
    Focused,
    Glance,
    Mischief,
    Wink,
    Blink,
}
use Look::*;

pub(super) const SHAPES: [(&str, Look); 7] = [
    ("Notice", Notice),
    ("Curious", Curious),
    ("Focused", Focused),
    ("Glance", Glance),
    ("Mischief", Mischief),
    ("Wink", Wink),
    ("Blink", Blink),
];

struct Eye {
    gaze: [f64; 2],
    pupil: f64,
    // Heights of the upper and lower lids, outer corner tilt, brow height.
    lids: [f64; 4],
}

impl Look {
    fn eye(self, side: f64) -> Eye {
        let crown = side == 0.;
        let [x, y, pupil] = match self {
            Notice if crown => [0.24, 0.17, 0.78],
            Curious => [0.18, 0.145, 0.80],
            Focused => [-0.038, -0.16, 0.595],
            Glance if !crown => [-0.21, 0.015, 0.675],
            Glance => [-0.038, -0.16, 0.595],
            Mischief | Wink => [-0.185, 0.035, 0.72],
            _ => [0., 0., 0.73],
        };
        let lids = match self {
            Blink => [-0.092, -0.071, 0., -0.12],
            Wink if side > 0. => [0.151, 0.168, -0.16, 0.02],
            Curious | Notice if crown => [0.976, -0.93, 0., 0.14],
            Curious => [0.936, -0.895, 0.048, 0.17 + 0.105 * side],
            Focused | Glance if crown => [0.465, -0.75, 0., -0.125],
            Focused | Glance => [0.403, -0.747, 0.085, -0.075 + 0.045 * side],
            Mischief | Wink if crown => [0.75, -0.648, 0.06, 0.044],
            Mischief | Wink if side < 0. => [0.801, -0.54, -0.084, 0.208],
            Mischief | Wink => [0.466, -0.441, 0.155, -0.091],
            _ => [0.806, -0.81, 0.037, 0.],
        };
        Eye {
            gaze: [
                x - side * if self == Focused { 0.121 } else { 0.065 },
                y - if crown { 0.027 } else { 0. },
            ],
            pupil,
            lids,
        }
    }

    // Smile width, corner lift, opening and asymmetry, all in metres.
    fn smile(self) -> [f64; 4] {
        match self {
            Curious => [0.055, 0.008, 0.038, 0.004],
            Notice => [0.081, 0.018, 0.015, 0.],
            Focused | Glance => [0.067, 0.003, 0.009, -0.007],
            Mischief => [0.092, 0.024, 0.027, 0.016],
            Wink => [0.093, 0.025, 0.041, 0.017],
            _ => [0.094, 0.029, 0.012, 0.002],
        }
    }
}

// A front-facing patch, parameterized left to right and bottom to top.
// Keep every row and column in every shape, even through a closed blink.
struct Face {
    mesh: Mesh,
    head: Joint,
}
impl Face {
    fn patch(&mut self, nx: usize, ny: usize, sample: impl Fn(f64, f64) -> (Vec3, Vec3)) {
        let start = self.mesh.vertices.len();
        for j in 0..=ny {
            for i in 0..=nx {
                let (v, color) = sample(i as f64 / nx as f64, j as f64 / ny as f64);
                let depth = 0.257
                    * (1. - (v.x / 0.316).powi(2) - (v.y / 0.273).powi(2))
                        .max(0.)
                        .sqrt();
                let pos = self.head.at(skull(v + Vec3::Z * depth));
                self.mesh.vertices.push(Vertex::skin(pos, color, HEAD));
            }
        }
        let index = |i, j| start + j * (nx + 1) + i;
        let vertices = &mut self.mesh.vertices;
        for j in 0..=ny {
            for i in 0..=nx {
                let k = index(i, j);
                let dx = vertices[index((i + 1).min(nx), j)].pos
                    - vertices[index(i.saturating_sub(1), j)].pos;
                let dy = vertices[index(i, (j + 1).min(ny))].pos
                    - vertices[index(i, j.saturating_sub(1))].pos;
                vertices[k].normal = dx.cross(dy).normalized();
                if j < ny && i < nx {
                    let a = k as u32;
                    let b = index(i, j + 1) as u32;
                    self.mesh.indices.extend([a, a + 1, b, b, a + 1, b + 1]);
                }
            }
        }
    }

    fn spot(&mut self, center: Vec3, width: f64, height: f64, color: Vec3) {
        self.patch(16, 5, |s, t| {
            let x = (2. * s - 1.) * 0.999;
            let y = (2. * t - 1.) * (1. - x * x).sqrt();
            (
                center + P(width * x, height * y, 0.001 * (1. - x * x - y * y)),
                color,
            )
        });
    }

    fn eye(&mut self, side: f64, eye: Eye) {
        let crown = side == 0.;
        let (cx, cy, w, h) = if crown {
            (0., 0.104, 0.073, 0.071)
        } else {
            (side * 0.141, -0.013, 0.086, 0.085)
        };
        let at =
            |x: f64, y: f64, z: f64| P(cx + w * x, cy + h * y, z + 0.026 * (1. - x * x - y * y));
        // Ivory sclera. Darker toward the upper lid.
        self.patch(40, 18, |s, t| {
            let x = 0.999 * (s * 2. - 1.);
            let y = (t * 2. - 1.) * (1. - x * x).sqrt();
            (
                at(x, y, 0.003),
                mix(PEARL, P(0.53, 0.323, 0.497), 0.21 + 0.46 * y),
            )
        });
        let [gx, gy] = eye.gaze;
        // Golden irises with a dark limbal ring, a deep plum pupil and
        // paired catchlights. All layers follow the same convex cornea.
        let radius = 0.712;
        let pupil = eye.pupil;
        let iris = |x: f64, y: f64, z: f64| at(gx + radius * x, gy + radius * y, z);
        self.patch(64, 14, |s, t| {
            let a = TAU * s;
            let (sn, cs) = a.sin_cos();
            let band = (t * 14.).round() as u8;
            let r = match band {
                0 => 0.002,
                1 => pupil * 0.55,
                2 => pupil * 0.96,
                3 => pupil,
                4 => pupil + 0.019,
                5 => pupil + 0.042,
                k => pupil + 0.042 + (k - 5) as f64 / 9. * (0.958 - pupil),
            };
            let gold = mix(P(1., 0.65, 0.097), P(0.445, 0.105, 0.019), 0.41 - 0.62 * sn);
            let fleck = 0.94 + 0.086 * (a * 23.).cos() + 0.05 * (a * 15.).sin();
            let color = if band <= 3 {
                mix(
                    P(0.012, 0.006, 0.032),
                    P(0.176, 0.056, 0.156),
                    (sn * f64::from(band) / 3. - 0.30) * 1.07,
                )
            } else if band >= 13 {
                INK
            } else {
                gold * fleck.min(1.)
            };
            (iris(r * cs, -r * sn, 0.005 + 0.001 * (1. - r * r)), color)
        });
        for (x, y, r, c) in [
            (-0.31, 0.36, 0.195, WHITE),
            (0.37, -0.26, 0.085, PEARL),
            (-0.064, 0.54, 0.064, WHITE),
        ] {
            self.patch(16, 6, |u, v| {
                let dx = (u * 2. - 1.) * 0.999;
                let dy = (v * 2. - 1.) * (1. - dx * dx).sqrt();
                (iris(x + r * dx, y + r * dy, 0.0073), c)
            });
        }
        let [top, bottom, tilt, raise] = eye.lids;
        let sign = if crown { 1. } else { side };
        for upper in [false, true] {
            let edge = if upper { top } else { bottom };
            let dir = if upper { 1. } else { -1. };
            self.patch(44, 10, |s, t| {
                let x = ((s - 0.5) * PI).sin();
                let arc = (1. - x * x).sqrt();
                let e = edge * arc + tilt * sign * x * arc;
                let q = if upper { t } else { 1. - t };
                let y = e + (dir * 1.1 * arc - e) * q;
                let relief = (if upper { 0.016 } else { 0.014 }) * (1. - q)
                    + 0.007 * q
                    + 0.004 * (PI * q).sin();
                let color = mix(
                    if upper {
                        VIOLET
                    } else {
                        P(0.645, 0.229, 0.632)
                    },
                    P(0.556, 0.22, 0.78),
                    q,
                );
                (
                    at(
                        x * (1. + 0.11 * q),
                        y,
                        relief * (0.35 + 0.65 * (arc * 4.).min(1.)),
                    ),
                    color,
                )
            });
            self.patch(44, 4, |s, t| {
                let x = ((s - 0.5) * PI).sin() * 0.999_999;
                let arc = (1. - x * x).sqrt();
                let thickness = if upper { 0.083 } else { 0.046 };
                let y = (edge + tilt * sign * x + thickness * (2. * t - 1.)) * arc;
                let z = if upper { 0.0178 } else { 0.0151 };
                (
                    at(
                        x,
                        y,
                        (z + 0.0014 * (PI * t).sin()) * (0.35 + 0.65 * (arc * 4.).min(1.)),
                    ),
                    if upper { INK } else { PLUM },
                )
            });
        }
        // The brow on the lifted side opens out toward the temple.
        self.patch(32, 6, |s, t| {
            let x = 2. * s - 1.;
            let shape = (1.003 - x * x).sqrt();
            let inner = sign * x;
            let y = 1.125
                + raise
                + 0.16 * (1. - x * x)
                + if crown { 0. } else { inner * (tilt - 0.052) };
            let thick = if crown { 0.066 } else { 0.089 - 0.027 * inner };
            (
                P(
                    cx + side * 0.022 + w * 0.77 * x,
                    cy + h * (y + (2. * t - 1.) * thick * shape),
                    0.003 + 0.005 * shape * (PI * t).sin(),
                ),
                PLUM,
            )
        });
    }

    fn mouth(&mut self, look: Look) {
        let [w, lift, open, smirk] = look.smile();
        let curve = |x: f64| -0.149 + lift * x * x + x * smirk;
        self.patch(48, 12, |s, t| {
            let x = (s * 2. - 1.) * 0.999;
            let arc = (1. - x * x).sqrt();
            let y = curve(x);
            let tongue = 1. - (x / 0.72).powi(2) - ((t - 0.16) / 0.23).powi(2);
            let color = mix(INK, PINK, tongue * 0.63);
            (P(x * w, y + (t - 0.66) * open * arc, 0.0045), color)
        });
        self.patch(32, 3, |s, t| {
            let x = 0.76 * (s * 2. - 1.);
            let y = curve(x);
            let arc = (1. - x * x).sqrt();
            let thickness = (open - 0.016).max(0.0002) * (1. - x * x) * 0.32;
            (
                P(x * w, y + 0.31 * open * arc - (1. - t) * thickness, 0.0055),
                PEARL,
            )
        });
        for side in [-1., 1.] {
            self.spot(P(side * w, curve(side), 0.0037), 0.006, 0.006, PLUM);
            self.spot(P(side * 0.022, -0.076, 0.003), 0.006, 0.008, PLUM);
            let y = -0.123 + side * smirk * 0.27;
            self.spot(P(side * 0.181, y, 0.002), 0.047, 0.017, PINK);
            for (x, dy, r) in [
                (0.157, 0.001, 0.004),
                (0.181, 0.006, 0.006),
                (0.202, -0.003, 0.004),
            ] {
                self.spot(P(side * x, y + dy, 0.004), r, r, PEARL);
            }
        }
    }
}

pub(super) fn build(head: Joint, look: Look) -> Mesh {
    let mut face = Face {
        mesh: Mesh::default(),
        head,
    };
    for side in [-1., 0., 1.] {
        face.eye(side, look.eye(side));
    }
    face.mouth(look);
    face.mesh
}

// Pauses are intentional. A small lead lets the player see which eye
// noticed something before the rest of the face catches up.
const SEQUENCE: &[(f64, Look)] = &[
    (0., Rest),
    (0.65, Rest),
    (0.8, Notice),
    (1.02, Notice),
    (1.31, Curious),
    (2.49, Curious),
    (2.61, Blink),
    (2.66, Blink),
    (2.91, Focused),
    (4.27, Focused),
    (4.39, Glance),
    (4.68, Glance),
    (5.04, Mischief),
    (6.12, Mischief),
    (6.25, Wink),
    (6.54, Wink),
    (6.73, Mischief),
    (7.31, Mischief),
    (7.87, Rest),
    (8., Rest),
];

pub(super) fn performance(seconds: f64) -> Vec<f32> {
    let i = SEQUENCE
        .partition_point(|&(t, _)| t < seconds)
        .clamp(1, SEQUENCE.len() - 1);
    let (a, from) = SEQUENCE[i - 1];
    let (b, to) = SEQUENCE[i];
    let u = ((seconds - a) / (b - a)).clamp(0., 1.);
    let f = (u * u * (3. - 2. * u)) as f32;
    SHAPES
        .iter()
        .map(|&(_, look)| {
            (if look == from { 1. - f } else { 0. }) + if look == to { f } else { 0. }
        })
        .collect()
}

pub(super) const PORTRAITS: [(&str, f64); 4] = [
    ("Curious", 1.7),
    ("Focused", 3.5),
    ("Mischief", 5.5),
    ("Wink", 6.4),
];

pub(super) fn direct(pose: &mut Pose, seconds: f64) {
    let weights = performance((seconds - 0.10).max(0.));
    let strength = |look| {
        SHAPES
            .iter()
            .position(|&(_, shape)| shape == look)
            .map_or(0., |i| weights[i] as f64)
    };
    let interest = strength(Curious);
    let focus = strength(Focused) + strength(Glance);
    let smile = strength(Mischief) + strength(Wink);
    let roll = 0.145 * interest - 0.11 * smile;
    let pitch = 0.093 * focus - 0.043 * interest;
    let turn = |j: Joint| j.turn(Vec3::X, pitch).turn(Vec3::Z, roll);
    let head = turn(pose.joints[HEAD]);
    pose.joints[HEAD] = head;
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let stem = turn(pose.joints[FEELER + i]);
        let flick = -side * (0.105 * focus - 0.155 * interest) + 0.16 * smile;
        pose.joints[FEELER + i] = Joint {
            origin: head.at(P(side * 0.142, 0.198, -0.009)),
            ..stem.turn(head.z, flick)
        };
    }
}

#[test]
fn expressions_preserve_the_skinned_face() {
    let head = super::motion::bind().joints[HEAD];
    let base = build(head, Rest);
    for (name, shape) in SHAPES {
        let mesh = build(head, shape);
        assert!(mesh.indices == base.indices, "{name} changed topology");
        assert_eq!(mesh.vertices.len(), base.vertices.len());
        for (v, neutral) in mesh.vertices.iter().zip(&base.vertices) {
            assert!(
                v.pos.len().is_finite() && (v.normal.len() - 1.).abs() < 1e-6,
                "{name}"
            );
            // glTF shape keys here animate positions and normals only.
            assert_eq!(v.color, neutral.color, "{name}");
            assert!(v.color.iter().all(|c| (0.0..=1.).contains(c)));
            assert_eq!(v.joints[0] as usize, HEAD);
            assert_eq!(v.weights, [1., 0., 0., 0.]);
        }
    }
}

#[test]
fn crown_leads_interest_and_lower_pair_leads_side_glance() {
    let held = |time| {
        let weights = performance(time);
        SHAPES
            .iter()
            .zip(weights)
            .find(|(_, w)| *w == 1.)
            .map_or(Rest, |((_, look), _)| *look)
    };
    assert_eq!(performance(0.), performance(8.));
    for frame in 0..=240 {
        let weights = performance(frame as f64 / 30.);
        assert!(weights.iter().all(|w| (0.0..=1.).contains(w)));
        assert!(weights.iter().sum::<f32>() <= 1.000_001);
    }
    let notice = held(0.9);
    let curious = held(1.7);
    let focus = held(3.5);
    let glance = held(4.54);
    let grin = held(5.5);
    assert!(notice.eye(0.).gaze[0] > 0.);
    assert_eq!(glance.eye(0.).gaze, focus.eye(0.).gaze);
    for side in [-1., 1.] {
        assert_eq!(notice.eye(side).gaze, Rest.eye(side).gaze);
        assert!(focus.eye(side).gaze[0] * side < 0.);
        assert!(glance.eye(side).gaze[0] < focus.eye(side).gaze[0]);
    }
    let closed = |eye: Eye| eye.lids[0] <= eye.lids[1];
    for side in [-1., 0., 1.] {
        assert!(curious.eye(side).gaze[0] > 0. && curious.eye(side).gaze[1] > 0.);
        assert!(focus.eye(side).gaze[1] < 0. && focus.eye(side).pupil < curious.eye(side).pupil);
        assert!(grin.eye(side).gaze[0] < 0.);
        assert!(closed(held(2.63).eye(side)));
        assert_eq!(closed(held(6.4).eye(side)), side > 0.);
    }
    assert!(grin.eye(-1.).lids[0] > grin.eye(1.).lids[0] && grin.smile()[3] > 0.);
}
