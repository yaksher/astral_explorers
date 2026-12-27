//! YEx field suit. Garments share the body's bone weights. Only the
//! uncovered head and antennae need their skin underneath the hardware.
use super::body::{ANTENNA, fade, limb_profile, mix, sample};
use super::motion::{CHEST, FEELER, HEAD, LIMBS, PAIRS, PELVIS, Pair};
use super::{Joint, Mesh, Pose, Vec3, Vertex};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const P: fn(f64, f64, f64) -> Vec3 = Vec3::new;
const WHITE: Vec3 = Vec3::new(0.88, 0.925, 0.95);
const ICE: Vec3 = Vec3::new(0.51, 0.65, 0.76);
const METAL: Vec3 = Vec3::new(0.19, 0.29, 0.405);
const NAVY: Vec3 = Vec3::new(0.014, 0.049, 0.12);
const RUBBER: Vec3 = Vec3::new(0.008, 0.017, 0.038);
const BLUE: Vec3 = Vec3::new(0.018, 0.218, 0.416);
const JADE: Vec3 = Vec3::new(0.034, 0.768, 0.740);
const ORANGE: Vec3 = Vec3::new(1., 0.17, 0.024);
const AMBER: Vec3 = Vec3::new(1., 0.54, 0.07);

#[derive(Default)]
pub(super) struct Outfit {
    pub shell: Mesh,
    pub glass: Mesh,
    pub radomes: Mesh,
    pub flag: Mesh,
    pub uv: Vec<[f32; 2]>,
}

// A mounting point on one bone. Local +Z is the face of an instrument.
#[derive(Clone, Copy)]
struct Mount(usize, Joint);

impl Mount {
    fn at(self, offset: Vec3) -> Self {
        Self(
            self.0,
            Joint {
                origin: self.1.at(offset),
                ..self.1
            },
        )
    }
    fn yaw(self, angle: f64) -> Self {
        Self(self.0, self.1.turn(self.1.y, angle))
    }
    fn pitch(self, angle: f64) -> Self {
        Self(self.0, self.1.turn(self.1.x, angle))
    }
    fn vertex(self, p: Vec3, color: Vec3) -> Vertex {
        Vertex::skin(self.1.at(p), color, self.0)
    }
    // A chamfered plate. All dimensions are full widths in metres.
    fn panel(self, mesh: &mut Mesh, center: Vec3, size: Vec3, color: Vec3) {
        let half = size * 0.5;
        let bevel = (half.x.min(half.y).min(half.z) * 0.84).min(0.020);
        let inset = (half.x.min(half.y) * 0.35).clamp(bevel, 0.034);
        mesh.surface(8, 20, |t, a| {
            let row = (t * 8.).round() as i32;
            if row == 0 || row == 8 {
                return self.vertex(center + Vec3::Z * (half.z * (t * 2. - 1.)), color);
            }
            let z = (row - 4) as f64 / 3.;
            let angle = z * FRAC_PI_2;
            let corner = (a * 20. / TAU).round() as i32;
            let az = (corner / 5) as f64 * FRAC_PI_2;
            let r = inset - bevel * (1. - angle.cos());
            let (s, c) = (az + (corner % 5) as f64 * FRAC_PI_2 / 4.).sin_cos();
            let (dx, dy) = (az + PI / 4.).sin_cos();
            let p = P(
                dx.signum() * (half.x - inset) + s * r,
                -dy.signum() * (half.y - inset) - c * r,
                z.signum() * (half.z - bevel) + angle.sin() * bevel,
            );
            self.vertex(center + p, color)
        });
    }

    fn disk(self, mesh: &mut Mesh, center: Vec3, radius: f64, depth: f64, color: Vec3) {
        let sides = if radius < 0.021 { 16 } else { 44 };
        let h = depth * 0.5;
        let lip = (h * 0.68).min(0.14 * radius);
        mesh.surface(7, sides, |t, a| {
            let (r, z) = [
                (0., -h),
                (radius - lip, -h),
                (radius - lip * 0.25, -h + lip * 0.23),
                (radius, -h + lip),
                (radius, h - lip),
                (radius - lip * 0.25, h - lip * 0.23),
                (radius - lip, h),
                (0., h),
            ][(t * 7.).round() as usize];
            self.vertex(center + P(r * a.sin(), -r * a.cos(), z), color)
        });
    }
}

pub(super) fn build(rest: &Pose, live: bool) -> Outfit {
    let surface = || Mesh {
        live,
        ..Default::default()
    };
    let mut suit = Outfit {
        shell: surface(),
        glass: surface(),
        radomes: surface(),
        ..Default::default()
    };
    let mount = |i| Mount(i, rest.joints[i]);
    helmet(&mut suit, mount(HEAD));
    torso(&mut suit.shell, rest);
    instruments(&mut suit, mount(CHEST), mount(PELVIS));
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        antenna(&mut suit, mount(FEELER + i), side);
        for (j, pair) in PAIRS.into_iter().enumerate() {
            let base = LIMBS + 9 * i + 3 * j;
            sleeve(&mut suit.shell, rest, base, pair, side);
            suit.shell.grip(rest, base + 2, pair, side, true);
        }
    }
    suit
}

// The rim follows a wide, almost panoramic opening. Both the glass and
// the shell meet this same curve, including under the chin.
fn helmet(suit: &mut Outfit, head: Mount) {
    let edge = |a: f64| 1.045 + 0.142 * a.sin().powi(2) - 0.019 * a.cos();
    let point = |a: f64, t: f64, extra: f64| {
        let (s, c) = a.sin_cos();
        let (r, z) = t.sin_cos();
        P(0.371 * r * s, 0.307 * r * c, 0.344 * z) * (1. + extra)
    };
    suit.glass.rings(44, 112, [true, false], |t, a| {
        head.vertex(
            point(a, edge(a) * t, 0.),
            mix(P(0.55, 0.86, 1.), P(0.024, 0.24, 0.46), t.powi(5)),
        )
    });
    let shell = &mut suit.shell;
    // Stepped elastomer seal, bright locking lip, hard shell.
    let layers = [
        (-0.030, -0.073, RUBBER),
        (-0.029, 0.006, RUBBER),
        (-0.016, 0.013, NAVY),
        (0.014, 0.016, NAVY),
        (0.017, 0.023, METAL),
        (0.031, 0.032, ICE),
        (0.034, 0.039, WHITE),
        (0.087, 0.054, WHITE),
        (0.120, 0.048, WHITE),
        (0.125, 0.042, NAVY),
        (0.137, 0.041, NAVY),
        (0.141, 0.045, ORANGE),
        (0.193, 0.044, ORANGE),
        (0.197, 0.035, WHITE),
        (0.252, 0.027, WHITE),
    ];
    shell.rings(layers.len() - 1, 112, [false, false], |t, a| {
        let (d, e, color) = layers[(t * (layers.len() - 1) as f64).round() as usize];
        head.vertex(point(a, edge(a) + d, e), color)
    });
    // An inward-facing lining closes the space visible around the cheeks.
    shell.rings(36, 112, [true, false], |t, a| {
        let theta = PI + (edge(a) - 0.030 - PI) * t;
        head.vertex(point(a, theta, -0.073), mix(RUBBER, NAVY, t))
    });
    shell.rings(56, 112, [false, true], |t, a| {
        let f = edge(a) + 0.252;
        let theta = f + (PI - f) * t;
        let p = point(a, theta, 0.027);
        head.vertex(p, mix(WHITE, ICE, fade(-0.075, -0.26, p.y)))
    });
    // The nape follows an arc down to the chin. Stripes have their own
    // edges so their silhouette stays clean around the curved surface.
    shell.rings(30, 112, [true, false], |t, a| {
        let theta = t * (0.24 + 0.85 * fade(0.55, -0.65, a.cos()));
        let (r, h) = theta.sin_cos();
        let p = P(0.371 * r * a.sin(), -0.307 * h, 0.344 * r * a.cos());
        head.vertex(p * 1.035, if t >= 0.999 { METAL } else { NAVY })
    });
    for side in [-1., 1.] {
        let start = shell.vertices.len() as u32;
        for i in 0..=48 {
            let (y, z) = (i as f64 / 48. * 1.79 - 0.495).sin_cos();
            for j in 0..=6 {
                let x = side * 0.322 + (3. - j as f64) * 0.014;
                let r = (1. - x * x).sqrt();
                let p = P(x * 0.371, r * y * 0.307, -r * z * 0.344);
                let n = P(x / 0.371, r * y / 0.307, -r * z / 0.344).normalized();
                let mut v = head.vertex(p * 1.032, BLUE);
                v.normal = head.1.at(n) - head.1.origin;
                shell.vertices.push(v);
                if i < 48 && j < 6 {
                    let k = start + i * 7 + j;
                    shell.indices.extend([k, k + 1, k + 7, k + 7, k + 1, k + 8]);
                }
            }
        }
        // A fixed oval boot straddles the moving cuff even when the
        // antenna streams aft during the sprint.
        shell.surface(26, 40, |t, a| {
            let (h, r) = ((t - 0.5) * PI).sin_cos();
            let x = r * a.sin();
            let p = socket(side) + P(0.068 * x, 0.031 * h - side * 0.026 * x, 0.075 * r * a.cos());
            head.vertex(
                p,
                if t < 0.56 {
                    NAVY
                } else if t < 0.66 {
                    ORANGE
                } else {
                    METAL
                },
            )
        });
    }
    // Paired visor pivots with captive bolts and a recessed sensor lens.
    for side in [-1., 1.] {
        let ear = head
            .at(P(side * 0.348, -0.016, -0.026))
            .yaw(side * FRAC_PI_2);
        for (z, r, depth, color) in [
            (0.008, 0.120, 0.049, NAVY),
            (0.031, 0.108, 0.036, ICE),
            (0.047, 0.095, 0.022, WHITE),
            (0.057, 0.074, 0.014, NAVY),
            (0.065, 0.064, 0.015, ORANGE),
            (0.075, 0.043, 0.010, RUBBER),
            (0.081, 0.033, 0.007, BLUE),
            (0.085, 0.021, 0.006, JADE),
        ] {
            ear.disk(shell, P(0., 0., z), r, depth, color);
        }
        for i in 0..6 {
            let a = i as f64 * TAU / 6.;
            ear.disk(
                shell,
                P(0.084 * a.sin(), 0.084 * a.cos(), 0.058),
                0.0055,
                0.005,
                METAL,
            );
        }
        ear.disk(shell, P(-0.008, 0.009, 0.089), 0.006, 0.003, WHITE);
        let latch = head
            .at(P(side * 0.270, -0.149, 0.155))
            .yaw(side * 0.90)
            .pitch(0.43);
        latch.panel(shell, Vec3::ZERO, P(0.054, 0.086, 0.037), NAVY);
        latch.panel(shell, P(0., 0., 0.018), P(0.043, 0.056, 0.019), ORANGE);
        latch.panel(shell, P(0., 0., 0.03), P(0.028, 0.008, 0.005), AMBER);
    }
    let lamp = head.at(P(0., 0.281, 0.143)).pitch(-1.04);
    lamp.panel(shell, Vec3::ZERO, P(0.156, 0.065, 0.043), WHITE);
    lamp.panel(shell, P(0., 0.001, 0.022), P(0.137, 0.046, 0.017), NAVY);
    lamp.panel(
        shell,
        P(0., 0., 0.031),
        P(0.079, 0.023, 0.009),
        P(0.75, 1., 1.),
    );
    for side in [-1., 1.] {
        lamp.disk(shell, P(side * 0.054, 0., 0.032), 0.009, 0.008, AMBER);
    }
    let vent = head.at(P(0., 0.001, -0.346)).yaw(PI);
    vent.panel(shell, Vec3::ZERO, P(0.194, 0.105, 0.037), NAVY);
    for i in -2..=2 {
        vent.panel(
            shell,
            P(0., i as f64 * 0.016, 0.020),
            P(0.163, 0.007, 0.011),
            METAL,
        );
    }
    vent.panel(shell, P(0., -0.068, -0.006), P(0.108, 0.014, 0.021), ORANGE);
}

fn socket(side: f64) -> Vec3 {
    P(side * 0.173, 0.276, -0.022)
}

fn pivot(side: f64) -> Vec3 {
    let t = 0.30;
    let [h, _, _, b] = sample(&ANTENNA, t);
    P(side * b, h, 0.029 * t * t)
}

// The flexible length inside the helmet is constrained by the ports.
// Keep the motion of the exposed portion, pivoting at the seal.
pub(super) fn seat_antennae(pose: &mut Pose) {
    let head = pose.joints[HEAD];
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let stem = &mut pose.joints[FEELER + i];
        stem.origin = head.at(socket(side)) - (stem.at(pivot(side)) - stem.origin);
    }
}

// The seal and concertina follow each independent antenna. The unplated
// dielectric dome leaves the sensory bulb free of metal or opaque foil.
fn antenna(suit: &mut Outfit, stem: Mount, side: f64) {
    let stalk = |t: f64, a: f64, extra: f64| {
        let [h, w, d, b] = sample(&ANTENNA, t);
        P(
            side * b + (w + extra) * a.sin(),
            h,
            0.029 * t * t + (d + extra) * a.cos(),
        )
    };
    suit.shell.rings(80, 32, [false, false], |t, a| {
        let (outer, color) = match t {
            t if t < 0.30 => (0.004, NAVY),
            t if t < 0.39 => (0.005 + 0.010 * fade(0.30, 0.39, t), NAVY),
            t if t < 0.45 => (0.017, ORANGE),
            t if t < 0.80 => {
                let wave = 0.5 + 0.5 * ((t - 0.45) * TAU * 11.4).cos();
                (0.010 + 0.008 * wave, mix(NAVY, METAL, wave * 0.64))
            }
            t if t < 0.89 => (0.018, WHITE),
            t if t < 0.94 => (0.019, JADE),
            _ => (0.014, NAVY),
        };
        stem.vertex(stalk(0.14 + t * 0.467, a, outer), color)
    });
    suit.radomes.rings(36, 40, [false, true], |t, a| {
        let extra = 0.0105 * (1. - t.powi(9)).sqrt();
        let p = stalk(0.59 + t * 0.41, a, extra) + Vec3::Y * (0.012 * t * t);
        stem.vertex(p, mix(P(0.15, 0.75, 0.94), P(0.71, 0.98, 1.), t))
    });
}

// Blending through the waist is essential when the front pair reach
// overhead but the lower arms are still bearing weight.
fn torso(mesh: &mut Mesh, rest: &Pose) {
    let hip = rest.joints[PELVIS];
    let chest = rest.joints[CHEST];
    let rows = [
        [-0.098, 0., 0., -0.01],
        [-0.086, 0.103, 0.095, -0.01],
        [-0.045, 0.155, 0.132, -0.01],
        [0.03, 0.177, 0.149, -0.006],
        [0.131, 0.194, 0.153, 0.001],
        [0.172, 0.186, 0.148, 0.005],
        [0.215, 0.169, 0.136, 0.007],
        [0.245, 0.167, 0.139, 0.006],
        [0.302, 0.193, 0.158, 0.004],
        [0.342, 0.193, 0.156, 0.002],
        [0.382, 0.177, 0.146, 0.0],
        [0.408, 0.146, 0.124, -0.012],
        [0.458, 0.118, 0.106, -0.018],
        [0.514, 0., 0., -0.022],
    ];
    mesh.surface(132, 56, |t, a| {
        let [y, w, d, b] = sample(&rows, t);
        let (s, c) = a.sin_cos();
        let (r, color) = if y < 0.049 {
            (0., NAVY)
        } else if y < 0.082 {
            (0.007, RUBBER)
        } else if y < 0.098 {
            (0.006, ORANGE)
        } else if y < 0.164 {
            (0.001, if c > 0.55 { WHITE } else { ICE })
        } else if y < 0.246 {
            let rib = 0.5 + 0.5 * (y * TAU / 0.022).cos();
            (0.008 * rib, mix(RUBBER, NAVY, rib))
        } else if y < 0.388 {
            (
                0.0,
                if c > 0.54 {
                    WHITE
                } else if c > 0.25 {
                    BLUE
                } else {
                    NAVY
                },
            )
        } else if y < 0.415 {
            (0.01, ORANGE)
        } else {
            (0., RUBBER)
        };
        let p = P((w + r) * s, y, b + (d + r) * c);
        let f = fade(0.14, 0.31, y);
        Vertex::skin(
            mix(hip.at(p), chest.at(p - Vec3::Y * 0.203), f),
            color,
            PELVIS,
        )
        .blend(CHEST, f)
    });
}

// Work gloves and climbing boots keep the same thumb, hallux and three
// independently curling digits as the bare model.
pub(super) fn palm(height: f64, z: f64, a: f64) -> Vec3 {
    if height < 0.021 {
        RUBBER
    } else if a.cos() < -0.32 && z < 0.063 {
        if z < -0.017 { BLUE } else { ICE }
    } else {
        NAVY
    }
}

pub(super) fn finger(u: f64, height: f64, pad: f64, ridges: f64) -> Vec3 {
    let back = if height > 0.046 && u < 0.36 {
        ICE
    } else if u > 0.595 && height > 0.027 {
        METAL
    } else {
        NAVY
    };
    mix(back, ORANGE * ridges, pad)
}

fn sleeve(mesh: &mut Mesh, rest: &Pose, base: usize, pair: Pair, side: f64) {
    let [upper, lower] = pair.lengths();
    let a = rest.joints[base];
    let b = rest.joints[base + 1];
    let profile = limb_profile(pair);
    let scale = pair.scale();
    let band = if pair == Pair::Reach { ORANGE } else { BLUE };
    mesh.surface(158, 36, |t, angle| {
        let (s, c) = angle.sin_cos();
        // Sweep the whole cross-section along the upper arm, including
        // the colour boundary, to keep the chevron continuous.
        let bias = fade(0.10, 0.19, t) * fade(0.465, 0.345, t);
        let [u, w, d, offset] = sample(&profile, t - 0.022 * c * bias);
        let cap = sample(&profile, t)[0];
        let end = fade(0., 0.077, t) * fade(1., 0.944, t);
        let rib = 0.5 + 0.5 * (u * TAU * 9.).cos();
        let (extra, color) = if cap < 0.057 {
            (0.011, NAVY)
        } else if cap < 0.34 {
            (0.017, WHITE)
        } else if cap < 0.47 {
            (0.017, band)
        } else if cap < 0.503 {
            (0.014, WHITE)
        } else if cap < 0.57 {
            (0.013, if pair == Pair::Brace { JADE } else { NAVY })
        } else if u < 0.739 {
            (0.009 + 0.003 * rib, ICE)
        } else if u < 1.218 {
            (0.008 + 0.010 * rib, mix(RUBBER, METAL, 0.37 * rib))
        } else if u < 1.302 {
            (0.011, BLUE)
        } else if u < 1.747 {
            let seam = (c + 0.50).abs();
            let color = if seam < 0.059 {
                METAL
            } else if c < -0.45 {
                ICE
            } else {
                WHITE
            };
            (0.012 + 0.003 * (PI * (u - 1.3) / 0.44).sin(), color)
        } else if u < 1.819 {
            (0.013, NAVY)
        } else if u < 1.91 {
            (0.017, ORANGE)
        } else if u < 1.95 {
            (0.015, WHITE)
        } else {
            (0.011, RUBBER)
        };
        let r = extra * scale * end;
        let y = u.min(1.) * upper + (u - 1.).max(0.) * lower;
        let p = P(s * (w + r), y, offset + c * (d + r));
        let f = fade(0.57, 1.43, u);
        Vertex::skin(mix(a.at(p), b.at(p - Vec3::Y * upper), f), color, base).blend(base + 1, f)
    });
    // Rigid wrist reader on a fine hand. Keep the weight-bearing side
    // of the bracing arms completely smooth.
    if pair == Pair::Reach && side < 0. {
        let reader = Mount(base + 1, b)
            .at(P(0., lower * 0.58, 0.051))
            .pitch(-0.16);
        reader.panel(mesh, Vec3::ZERO, P(0.082, 0.076, 0.027), NAVY);
        reader.panel(mesh, P(0., 0., 0.016), P(0.069, 0.061, 0.010), RUBBER);
        for (i, c) in [JADE, JADE, JADE, AMBER].into_iter().enumerate() {
            reader.panel(
                mesh,
                P(i as f64 * 0.014 - 0.021, 0., 0.022),
                P(0.009, 0.015 + i as f64 * 0.007, 0.004),
                c,
            );
        }
    }
}

// Front + rear copies share one texture. The mount's local +X always
// points to the viewer's right, including on the back of the pack.
fn patch(suit: &mut Outfit, frame: Mount, width: f64) {
    let height = width * 0.5;
    frame.panel(
        &mut suit.shell,
        P(0., 0., -0.012),
        P(width + 0.029, height + 0.028, 0.021),
        NAVY,
    );
    frame.panel(
        &mut suit.shell,
        P(0., 0., -0.004),
        P(width + 0.014, height + 0.014, 0.007),
        WHITE,
    );
    let base = suit.flag.vertices.len() as u32;
    for (u, v) in [(0., 1.), (1., 1.), (1., 0.), (0., 0.)] {
        let mut vert = frame.vertex(P((u - 0.5) * width, (0.5 - v) * height, 0.), P(1., 1., 1.));
        vert.normal = frame.1.z;
        suit.flag.vertices.push(vert);
        suit.uv.push([u as f32, v as f32]);
    }
    suit.flag
        .indices
        .extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
}

fn instruments(suit: &mut Outfit, chest: Mount, hip: Mount) {
    chest.panel(
        &mut suit.shell,
        P(0., 0.065, 0.141),
        P(0.254, 0.169, 0.063),
        WHITE,
    );
    patch(suit, chest.at(P(0., 0.065, 0.190)), 0.188);
    let pocket = chest.at(P(0., 0.074, -0.209)).yaw(PI);
    patch(suit, pocket.at(P(0., 0.017, 0.091)), 0.174);
    let mesh = &mut suit.shell;
    for side in [-1., 1.] {
        let socket = hip.at(P(side * 0.086, 0.129, 0.128)).yaw(side * 0.43);
        socket.disk(mesh, Vec3::ZERO, 0.037, 0.035, NAVY);
        socket.disk(
            mesh,
            P(0., 0., 0.019),
            0.027,
            0.010,
            if side < 0. { ORANGE } else { JADE },
        );
        socket.disk(mesh, P(0., 0., 0.025), 0.018, 0.007, RUBBER);
        socket.disk(mesh, P(0., 0., 0.029), 0.010, 0.006, METAL);
    }
    hip.panel(mesh, P(0., 0.079, 0.15), P(0.087, 0.050, 0.021), METAL);
    hip.panel(mesh, P(0., 0.079, 0.161), P(0.062, 0.029, 0.014), RUBBER);
    hip.panel(mesh, P(0., 0.079, 0.169), P(0.033, 0.015, 0.006), ORANGE);

    // Two short, independently mounted assemblies leave the spine free.
    // Upper sensor recorder and lower replaceable life-support cartridges.
    pocket.panel(mesh, Vec3::ZERO, P(0.310, 0.256, 0.151), NAVY);
    pocket.panel(mesh, P(0., 0., 0.047), P(0.287, 0.235, 0.052), WHITE);
    pocket.panel(mesh, P(0., -0.077, 0.077), P(0.213, 0.048, 0.014), NAVY);
    for i in -4..=4 {
        pocket.panel(
            mesh,
            P(i as f64 * 0.022, -0.077, 0.085),
            P(0.009, 0.033, 0.005),
            if i < 2 { JADE } else { METAL },
        );
    }
    let pack = hip.at(P(0., 0.097, -0.194)).yaw(PI);
    pack.panel(mesh, Vec3::ZERO, P(0.271, 0.146, 0.124), NAVY);
    pack.panel(mesh, P(0., 0., 0.052), P(0.246, 0.130, 0.047), ICE);
    for i in -2..=2 {
        pack.panel(
            mesh,
            P(0., i as f64 * 0.019, 0.076),
            P(0.184, 0.010, 0.012),
            NAVY,
        );
    }
    for side in [-1., 1.] {
        let tank = pack.at(P(0.113 * side, 0.005, 0.069)).pitch(-FRAC_PI_2);
        tank.disk(mesh, Vec3::ZERO, 0.042, 0.156, WHITE);
        tank.disk(mesh, P(0., 0., -0.013), 0.043, 0.038, ORANGE);
        for z in [-0.077, 0.077] {
            tank.disk(mesh, P(0., 0., z), 0.032, 0.016, METAL);
        }
        let rail = pocket.at(P(0.146 * side, 0., 0.021));
        rail.panel(mesh, Vec3::ZERO, P(0.033, 0.195, 0.088), ORANGE);
        rail.panel(mesh, P(0., 0.021, 0.048), P(0.018, 0.095, 0.012), AMBER);
    }
}

#[test]
fn antennae_keep_their_pivots_and_tips_clear() {
    for (gait, _, _) in super::CLIPS {
        for frame in 0..=120 {
            let phase = frame as f64 / 120.;
            let mut pose = super::pose(gait, phase);
            if gait == super::Gait::Idle {
                super::face::direct(&mut pose, phase * 8.);
            }
            seat_antennae(&mut pose);
            let head = pose.joints[HEAD];
            for (i, side) in [-1., 1.].into_iter().enumerate() {
                let stem = pose.joints[FEELER + i];
                let root = head.at(socket(side));
                assert!((stem.at(pivot(side)) - root).len() < 1e-8);
                let bulb = stem.at(P(side * 0.05, 0.234, 0.022));
                assert!((bulb - root).len() > 0.14);
                assert!((bulb - head.origin).len() > 0.384, "{gait:?} at {phase}");
            }
        }
    }
}

#[test]
fn facial_motion_stays_inside_the_visor() {
    use super::face::{Look, SHAPES, build};
    let head = super::motion::bind().joints[HEAD];
    // Each in-between is a convex combination of these head-local
    // vertices. Checking every endpoint bounds the full animation.
    for (_, look) in std::iter::once(("Rest", Look::Rest)).chain(SHAPES) {
        for v in build(head, look).vertices {
            let d = v.pos - head.origin;
            let radius = P(
                d.dot(head.x) / 0.371,
                d.dot(head.y) / 0.307,
                d.dot(head.z) / 0.344,
            )
            .len();
            assert!(radius < 0.985, "{look:?} at {:?}, radius {radius}", v.pos);
        }
    }
}
