//! Part icons shared by the catalogue, staging list and drag cursor.
use crate::draw::*;
use astral_explorers::craft::{Part, Profile, Spec};
const SHELL: Color = 0xe2e5e3ff;
const PAINT: Color = 0xf4a429ff;
const DARK: Color = 0x465464ff;
const STEEL: Color = 0xa3b0beff;
const JOINT: Color = 0x182333ff;
const STOPS: [(f32, f32); 10] = [
    (0., 0.51),
    (0.035, 0.76),
    (0.13, 0.94),
    (0.24, 1.05),
    (0.36, 1.12),
    (0.43, 1.01),
    (0.63, 0.95),
    (0.82, 0.80),
    (0.96, 0.52),
    (1., 0.65),
];

fn shade(c: Color, k: f32) -> Color {
    if k > 1. {
        mix(c, 0xffffffff, (k - 1.) * 2.5)
    } else {
        mix(0x0c172aff, c, k)
    }
}
fn shell(g: &mut Canvas, x: f32, y: f32, a: f32, b: f32, h: f32, color: Color) {
    let pos = |k: f32, w: f32| x + (k - 0.5) * w;
    for slice in STOPS.windows(2) {
        let [(l, t), (r, u)] = [slice[0], slice[1]];
        let c = shade(color, t);
        let d = shade(color, u);
        g.quad(
            [
                (pos(l, a), y),
                (pos(r, a), y),
                (pos(r, b), y + h),
                (pos(l, b), y + h),
            ],
            [c, d, d, c],
        );
    }
}
fn band(g: &mut Canvas, x: f32, y: f32, w: f32, h: f32, c: Color) {
    shell(g, x, y, w, w, h, c)
}
fn clamp(g: &mut Canvas, y: f32, w: f32) {
    clamp_scaled(g, y, w, 1.);
}
fn clamp_scaled(g: &mut Canvas, y: f32, w: f32, sy: f32) {
    band(g, 0., y, w + 0.05, 0.11 * sy, JOINT);
    band(g, 0., y + 0.015 * sy, w + 0.09, 0.049 * sy, STEEL);
    for j in -4..=4 {
        g.circle(w * j as f32 / 9.5, y + 0.061 * sy, 0.019 * sy, INK);
    }
}
fn pipe(g: &mut Canvas, x: f32, y: f32, h: f32, w: f32) {
    let stripe = 0.05_f32.min(h * 0.2);
    g.fill(
        rect(x - w * 0.45, y + stripe * 0.6, w * 1.4, h - stripe * 0.6),
        0x131c284d,
    );
    band(g, x, y, w, h, STEEL);
    for j in 0..=3 {
        g.fill(
            rect(
                x - w * 0.65,
                y + (h - stripe) * j as f32 / 3.,
                w * 1.3,
                stripe,
            ),
            DARK,
        );
    }
}
fn logo(g: &mut Canvas, x: f32, y: f32, h: f32, c: Color) {
    g.triangle(
        (x, y - h * 0.6),
        (x - 0.37 * h, y + h * 0.42),
        (x, y + h * 0.14),
        c,
    );
    g.triangle(
        (x, y - h * 0.6),
        (x + 0.37 * h, y + h * 0.42),
        (x + 0.14 * h, y + 0.3 * h),
        c,
    );
}
fn bell(g: &mut Canvas, x: f32, y: f32, w: f32, h: f32) {
    shell(g, x, y, w * 0.45, w * 0.36, h * 0.23, DARK);
    shell(g, x, y + h * 0.22, w * 0.36, w * 0.63, h * 0.33, JOINT);
    shell(g, x, y + h * 0.55, w * 0.63, w, h * 0.45, DARK);
    for i in 0..4 {
        band(
            g,
            x,
            y + h * (0.52 + i as f32 * 0.119),
            w * (0.64 + i as f32 * 0.099),
            0.035,
            STEEL,
        );
    }
    band(g, x, y + h - 0.08, w + 0.04, 0.09, JOINT);
    g.ellipse(x, y + h, w * 0.5, 0.06, 0x080e1aff);
}
fn leg_pair(g: &mut Canvas, y: f32) {
    for sign in [-1., 1.] {
        let a = (sign * 1.24, y + 0.25);
        let knee = (sign * 1.5, y - 1.24);
        let toe = (sign * 1.57, y - 2.82);
        let jack = (sign * 1.16, y - 1.4);
        for (p, q, w, c) in [
            (jack, knee, 0.115, STEEL),
            (a, toe, 0.18, DARK),
            (a, knee, 0.12, PAINT),
        ] {
            g.line(p, q, w + 0.07, JOINT);
            g.line(p, q, w, c);
        }
        g.circle(a.0, a.1, 0.16, JOINT);
        g.circle(a.0, a.1, 0.085, STEEL);
        g.line((toe.0 - 0.27, toe.1), (toe.0 + 0.27, toe.1), 0.14, JOINT);
    }
}
fn booster(g: &mut Canvas, y: f32) {
    let k = Spec::BOOSTER_SCALE / Spec::BOOSTER_HEIGHT_SCALE;
    shell(g, 0., y, 0.11 * k, 0.55 * k, 0.44, JOINT);
    shell(g, 0., y + 0.44, 0.55 * k, 1.42 * k, 1.06, SHELL);
    band(g, 0., y + 1.47, 1.43 * k, 4.16, SHELL);
    for (dy, h, c) in [
        (1.47, 0.1, DARK),
        (1.6, 0.42, PAINT),
        (2.04, 0.045, JOINT),
        (4.24, 0.044, STEEL),
        (5.05, 0.41, JOINT),
        (5.55, 0.18, DARK),
    ] {
        band(g, 0., y + dy, 1.45 * k, h, c);
    }
    logo(g, 0., y + 3.1, 0.69, JOINT);
    shell(g, 0., y + 5.68, 1.43 * k, 1.12 * k, 0.36, STEEL);
    bell(g, 0., y + 6., 1.02 * k, 0.86);
}
fn robot_housing(g: &mut Canvas, spec: &Spec, w: f32, h: f32) {
    if spec.code == Part::Slew.spec().code {
        band(g, 0., 0., w, 0.22 * h, STEEL);
        band(g, 0., 0.22 * h, 0.86 * w, 0.27 * h, DARK);
        band(g, 0., 0.49 * h, 0.86 * w, 0.15 * h, PAINT);
        band(g, 0., 0.64 * h, w, 0.36 * h, DARK);
        for i in -3..=3 {
            g.fill(
                rect(
                    i as f32 * w * 0.12 - 0.025 * w,
                    0.08 * h,
                    0.05 * w,
                    0.10 * h,
                ),
                JOINT,
            );
        }
        g.fill(rect(-0.14 * w, 0.32 * h, 0.28 * w, 0.45 * h), JOINT);
        g.fill(rect(-0.035 * w, 0.35 * h, 0.07 * w, 0.36 * h), PAINT);
    } else if spec.code == Part::Elbow.spec().code {
        shell(g, -0.08 * w, 0., 0.75 * w, 0.84 * w, 0.29 * h, STEEL);
        band(g, -0.08 * w, 0.29 * h, 0.84 * w, 0.51 * h, DARK);
        band(g, 0., 0.80 * h, w, 0.20 * h, DARK);
        g.circle(0.32 * w, 0.28 * h, 0.18 * h, JOINT);
        g.circle(0.32 * w, 0.28 * h, 0.13 * h, STEEL);
        g.circle(0.32 * w, 0.28 * h, 0.055 * h, PAINT);
        g.fill(rect(-0.32 * w, 0.46 * h, 0.43 * w, 0.08 * h), PAINT);
    } else {
        band(g, 0., 0., 0.72 * w, 0.065 * h, STEEL);
        band(g, 0., 0.065 * h, 0.48 * w, 0.34 * h, STEEL);
        band(g, 0., 0.405 * h, 0.72 * w, 0.07 * h, PAINT);
        band(g, 0., 0.475 * h, 0.78 * w, 0.39 * h, DARK);
        band(g, 0., 0.865 * h, w, 0.135 * h, STEEL);
        for t in [-0.24, 0., 0.24] {
            g.fill(rect((t - 0.025) * w, 0.51 * h, 0.05 * w, 0.28 * h), STEEL);
        }
    }
}

fn part(g: &mut Canvas, spec: &Spec, w: f32, h: f32) {
    let y = 0.;
    match spec.profile {
        Profile::Module { .. } if spec.wing_area > 0. => {
            // Look down on the planform. The root is on the left, and
            // a contrasting bearing marks an all-moving panel.
            let taper = (h - spec.wing_tip_chord()) * 0.5;
            let edge = |t: f32| ((t - 0.5) * w, t * taper);
            let strip = |a, b| {
                let (x, u) = edge(a);
                let (z, v) = edge(b);
                [(x, u), (z, v), (z, h - v), (x, h - u)]
            };
            g.quad(strip(0., 1.), [SHELL, STEEL, DARK, STEEL]);
            g.quad(strip(0., 0.09), [DARK, STEEL, DARK, JOINT]);
            g.quad(strip(0.82, 0.93), [PAINT; 4]);
            g.quad(strip(0.93, 1.), [DARK; 4]);
            if spec.control_surface {
                let y = h * 0.25;
                g.line((-0.5 * w, y), (0.32 * w, y), 0.085 * h, JOINT);
                g.circle(-0.4 * w, y, 0.13 * h, DARK);
                g.circle(-0.4 * w, y, 0.08 * h, PAINT);
            }
        }
        Profile::Module { .. } => {
            if [Part::Slew, Part::Elbow, Part::Ram]
                .iter()
                .any(|p| p.spec().code == spec.code)
            {
                robot_housing(g, spec, w, h);
            } else if spec.code == Part::Turret.spec().code {
                shell(g, 0., 0., 0.31 * w, 0.27 * w, 0.45 * h, STEEL);
                band(g, 0., 0., 0.38 * w, 0.055 * h, PAINT);
                g.circle(0., 0.5 * h, 0.5 * w, JOINT);
                g.circle(0., 0.5 * h, 0.4 * w, SHELL);
                g.circle(0., 0.5 * h, 0.22 * w, DARK);
                g.circle(0., 0.5 * h, 0.12 * w, PAINT);
            } else if spec.code == Part::Cannon.spec().code {
                shell(g, 0., 0., 0.54 * w, 0.5 * w, 0.46 * h, STEEL);
                band(g, 0., 0., 0.6 * w, 0.11 * h, JOINT);
                g.fill(rect(-0.5 * w, 0.42 * h, w, 0.58 * h), DARK);
                for i in 0..6 {
                    band(
                        g,
                        0.,
                        (0.49 + 0.078 * i as f32) * h,
                        0.73 * w,
                        0.04 * h,
                        if i == 0 { PAINT } else { STEEL },
                    );
                }
            } else if spec.code == Part::Nova.spec().code {
                g.fill(rect(-0.48 * w, 0., 0.96 * w, h), JOINT);
                for t in [0.1, 0.78] {
                    g.fill(rect(-0.5 * w, t * h, w, 0.12 * h), 0xd73924ff);
                }
                for t in [0.36, 0.47, 0.58] {
                    g.fill(rect(-0.22 * w, t * h, 0.44 * w, 0.06 * h), PAINT);
                }
            } else if spec.burst_energy > 0. {
                g.fill(rect(-0.5 * w, y, w, h), DARK);
                for t in [0.2, 0.8] {
                    g.fill(
                        rect(-0.445 * w, y + (t - 0.09) * h, 0.89 * w, 0.18 * h),
                        0xff812eff,
                    );
                }
                g.fill(rect(-0.09 * w, y + 0.385 * h, 0.18 * w, 0.23 * h), SHELL);
            } else if spec.beam_energy > 0. {
                g.fill(rect(-0.5 * w, y, w, h), DARK);
                g.fill(rect(-0.44 * w, y + 0.14 * h, 0.88 * w, 0.72 * h), JOINT);
                g.ellipse(0., y + 0.5 * h, w * 0.33, w * 0.33, 0x22ade1ff);
                g.ellipse(0., y + 0.5 * h, w * 0.21, w * 0.21, 0xdafbffff);
            } else if spec.chute_area > 0. {
                shell(g, 0., y, w * 0.42, w, h * 0.62, SHELL);
                band(g, 0., y + h * 0.28, w * 0.88, h * 0.19, 0xeb5536ff);
                band(g, 0., y + h * 0.62, w, h * 0.38, DARK);
                band(g, 0., y + h * 0.75, w, h * 0.10, PAINT);
            } else if spec.solar > 0. {
                g.fill(rect(-w * 0.5, y, w, h), STEEL);
                for i in 0..4 {
                    for j in 0..8 {
                        g.fill(
                            rect(
                                w * (i as f32 / 4. - 0.49),
                                y + h * (j as f32 / 8. + 0.006),
                                w * 0.228,
                                h * 0.112,
                            ),
                            0x284ba4ff,
                        );
                    }
                }
            } else {
                let accent = if spec.probe {
                    PAINT
                } else if spec.torque > 0. {
                    0xc66f38ff
                } else if spec.capacity > 0. {
                    0x73bc99ff
                } else if spec.generator > 0. {
                    DARK
                } else {
                    SHELL
                };
                band(g, 0., y, w, h, STEEL);
                band(g, 0., y + h * 0.18, w, h * 0.64, accent);
                for i in -2..=2 {
                    g.fill(
                        rect(
                            w * (i as f32 * 0.19 - 0.035),
                            y + h * 0.35,
                            w * 0.07,
                            h * 0.30,
                        ),
                        JOINT,
                    );
                }
            }
        }
        Profile::Nose { .. } => {
            for edge in spec.wall_profile.windows(2) {
                let [[d, a], [end, b]] = [edge[0], edge[1]];
                shell(
                    g,
                    0.,
                    d,
                    2. * a,
                    2. * b,
                    end - d,
                    if a == b { STEEL } else { SHELL },
                );
            }
        }
        Profile::Pod => {
            band(g, 0., y, 0.62, 0.13, DARK);
            band(g, 0., y + 0.13, 0.78, 0.18, STEEL);
            shell(g, 0., y + 0.3, 0.79, 0.94, 0.24, JOINT);
            shell(g, 0., y + 0.54, 0.94, 2.6, 2.22, SHELL);
            shell(g, 0., y + 0.56, 0.96, 1.11, 0.23, PAINT);
            shell(g, 0., y + 1.43, 1.62, 2.02, 0.53, JOINT);
            for s in [-1., 1.] {
                let x = 0.36 * s;
                g.quad(
                    [
                        (x - 0.23, y + 1.5),
                        (x + 0.23, y + 1.5),
                        (x + 0.29, y + 1.84),
                        (x - 0.29, y + 1.84),
                    ],
                    [0x81c6e2ff, 0x34536aff, 0x122638ff, 0x224059ff],
                );
                g.line((x - 0.17, y + 1.53), (x + 0.2, y + 1.53), 0.038, 0xb7effaff);
                g.line(
                    (s * 0.89, y + 2.05),
                    (s * 1.07, y + 2.65),
                    0.035,
                    0x5563709f,
                );
            }
            logo(g, 0., y + 2.36, 0.46, JOINT);
            band(g, 0., y + 2.75, 2.65, 0.44, DARK);
            band(g, 0., y + 2.8, 2.66, 0.1, PAINT);
            clamp(g, y + h - 0.11, w);
        }
        Profile::Tank { banded } => {
            // Scale the two paint patterns independently of the tank's aspect ratio.
            let (sx, sy) = if banded {
                (w / 3.4, h / 5.8)
            } else {
                (w / 2.65, h / 3.45)
            };
            band(g, 0., y, w, h, SHELL);
            for a in [0.25 * sy, h * 0.39, h * 0.66, h - 0.32 * sy] {
                band(g, 0., y + a, w, 0.027_f32.min(h * 0.06).min(h - a), STEEL);
            }
            if banded {
                band(g, 0., y + 0.35 * sy, w, 0.81 * sy, PAINT);
                band(g, 0., y + 1.14 * sy, w, 0.095 * sy, JOINT);
                band(g, 0., y + h - 1.16 * sy, w, 0.82 * sy, DARK);
                for j in -3..=3 {
                    let x = (j as f32 * 0.46 - 0.11) * sx;
                    g.fill(
                        rect(x, y + h - 1.16 * sy, 0.22 * sx, 0.8 * sy),
                        if j % 2 == 0 { SHELL } else { JOINT },
                    );
                }
                let mark = sx.min(sy);
                logo(g, 0., y + 2.89 * sy, 1.48 * mark, JOINT);
                let line = y + 2.89 * sy + 0.77 * mark;
                g.line(
                    (-0.45 * mark, line),
                    (0.45 * mark, line),
                    0.09 * mark,
                    PAINT,
                );
                pipe(g, 1.28 * sx, y + 0.19 * sy, h - 0.38 * sy, 0.16 * sx);
                pipe(g, -1.4 * sx, y + 0.23 * sy, h - 0.46 * sy, 0.08 * sx);
            } else {
                band(g, 0., y + 0.3 * sy, w, 0.18 * sy, JOINT);
                band(g, 0., y + 0.48 * sy, w, 0.12 * sy, PAINT);
                for s in [-1., 1.] {
                    pipe(g, s * 0.94 * sx, y + 0.16 * sy, h - 0.32 * sy, 0.095 * sx);
                    for j in 0..5 {
                        let d = (1.14 + 0.088 * j as f32) * sy;
                        g.fill(
                            rect((s * 0.48 - 0.17) * sx, y + d, 0.34 * sx, 0.04 * sy),
                            DARK,
                        );
                    }
                }
                g.fill(rect(-0.56 * sx, y + 2.32 * sy, 1.12 * sx, 0.18 * sy), PAINT);
                for j in 0..5 {
                    let x = (-0.49 + 0.18 * j as f32) * sx;
                    g.fill(rect(x, y + 2.62 * sy, 0.05 * sx, 0.11 * sy), JOINT);
                }
            }
            let cap = (h / 0.8).min(1.);
            clamp_scaled(g, y, w, cap);
            clamp_scaled(g, y + h - 0.11 * cap, w, cap);
        }
        Profile::Legs => {
            band(g, 0., y, w, h, JOINT);
            band(g, 0., y + 0.13, w + 0.12, 0.31, PAINT);
            leg_pair(g, y);
        }
        Profile::Separator => {
            band(g, 0., y, w, h, STEEL);
            let sy = h / 0.40;
            band(g, 0., y + 0.065 * sy, w, h - 0.13 * sy, PAINT);
            for i in -5..=5 {
                let x = i as f32 * 0.23 * (w / 2.65);
                g.line(
                    (x + 0.06, y + 0.07 * sy),
                    (x - 0.06, y + h - 0.07 * sy),
                    0.11 * sy.min(1.),
                    JOINT,
                );
            }
            g.ellipse(0., y, w * 0.5, 0.15 * sy, SHELL);
            g.ellipse(0., y, w * 0.45, 0.10 * sy, DARK);
        }
        Profile::Adapter { top_width: top } => {
            let collar = Spec::ADAPTER_COLLAR;
            shell(g, 0., y + collar, top, w, h - 2. * collar, SHELL);
            for i in -3..=3 {
                let t = i as f32 * 0.145;
                g.line((top * t, y + collar), (w * t, y + h - collar), 0.06, STEEL);
            }
            band(g, 0., y, top, collar, DARK);
            clamp(g, y + h - 0.11, w);
        }
        Profile::Rail if spec.ejection_energy > 0. => {
            g.fill(rect(-0.5 * w, y, w, h), JOINT);
            g.fill(
                rect(-0.38 * w, y + h * 0.07, w * 0.76, h * 0.86),
                0xe74b35ff,
            );
            for t in [0.18, 0.82] {
                g.fill(rect(-0.5 * w, y + h * (t - 0.045), w, h * 0.09), SHELL);
            }
        }
        Profile::Rail => {
            g.fill(rect(-w * 0.5, y, w, h), DARK);
            g.fill(rect(-0.21, y + 0.40, 0.42, 0.80), JOINT);
            for i in 0..3 {
                let d = y + 0.51 + i as f32 * 0.20;
                g.line((-0.21, d), (0.21, d + 0.15), 0.11, PAINT);
            }
            for d in [0.24, h - 0.24] {
                g.fill(rect(-w * 0.5, y + d - 0.16, w, 0.32), PAINT);
                g.gradient(rect(-0.22, y + d - 0.19, 0.44, 0.38), SHELL, STEEL);
                g.fill(rect(-0.165, y + d - 0.045, 0.33, 0.09), JOINT);
            }
        }
        Profile::Engine { cluster } => {
            let n = if cluster { 3 } else { 1 };
            shell(g, 0., y, w, w * 0.83, 0.56, DARK);
            band(g, 0., y + 0.12, w, 0.14, PAINT);
            for j in 0..n {
                let x = (j as f32 - (n - 1) as f32 / 2.) * 1.03;
                bell(g, x, y + 0.52, if n == 1 { 1.56 } else { 0.96 }, h - 0.52);
            }
        }
        Profile::Booster => booster(g, y),
        Profile::Jet => {
            band(g, 0., y, w, 0.2, DARK);
            band(g, 0., y + 0.04, w, 0.09, PAINT);
            bell(g, 0., y + 0.2, 0.328, h - 0.2);
        }
    }
}
pub fn icon(g: &mut Canvas, p: Part, x: f32, y: f32, size: f32) {
    let spec = p.spec();
    if crate::part_preview::engine_preview(p)
        && g.f.thumbnails.push_preview(
            p,
            (x - size * 0.5) * g.scale,
            (y - size * 0.5) * g.scale,
            size * g.scale,
            g.f.vertices.len(),
            None,
        )
    {
        return;
    }
    if (!spec.model.is_empty() || crate::visual_art::model(p).is_some())
        && g.f.thumbnails.push(
            p,
            (x - size * 0.5) * g.scale,
            (y - size * 0.5) * g.scale,
            size * g.scale,
            g.f.vertices.len(),
        )
    {
        return;
    }
    // Fixed glyphs are authored in template units. Give them the new
    // silhouette and fit their fittings as well as the main shell.
    let (w, h) = (spec.width, spec.height);
    let (w, h) = match spec.profile {
        Profile::Module { .. } if p == Part::Slew => (w, 0.70),
        Profile::Module { .. } if p == Part::Elbow => (w, 0.85),
        Profile::Pod => (2.65, 3.25),
        Profile::Legs => (2.5, 0.70),
        Profile::Booster => (
            1.45 * Spec::BOOSTER_SCALE / Spec::BOOSTER_HEIGHT_SCALE,
            6.86,
        ),
        Profile::Engine { cluster: true } => (3.4, 2.05),
        Profile::Engine { cluster: false } => (2.65, h * 2.65 / w),
        Profile::Jet => (w.max(0.52), h.max(0.52)),
        Profile::Rail => (w.max(0.44), h.max(1.2)),
        Profile::Tank { banded } => {
            let width = if banded { 3.4 } else { 2.65 };
            (width, h / w.max(0.001) * width)
        }
        Profile::Separator => (2.5, (h / w.max(0.001) * 2.5).clamp(0.18, 1.2)),
        Profile::Module { .. } if spec.wing_area > 0. => (spec.mount_depth, h),
        Profile::Module { .. } => (w.max(h * 0.2), h.max(w * 0.2)),
        _ => (w, h),
    };
    let (top, bottom, width) = match spec.profile {
        Profile::Legs => (-2.89, h, 3.82),
        Profile::Adapter { top_width } => (0., h, w.max(top_width)),
        _ => (0., h, w),
    };
    let min_size = match spec.profile {
        Profile::Jet => 0.72,
        Profile::Rail | Profile::Tank { banded: false } => 1.8,
        Profile::Module { .. } if spec.wing_area > 0. || !spec.model.is_empty() => 0.4,
        _ => 2.92,
    };
    let scale = size / width.max(bottom - top).max(min_size);
    if size > 40. {
        g.ellipse(
            x + 1.,
            y + (bottom - top) * 0.5 * scale + 1.,
            width * scale * 0.43,
            2.4,
            0x070c1477,
        );
    }
    g.tr = Transform::new(x, y - (bottom + top) * scale * 0.5, 0., scale);
    part(g, spec, w, h);
    g.tr = Transform::ID;
}

#[test]
fn catalogue_and_stage_icons_fit_their_tiles() {
    use crate::platform::{Frame, test_input};
    let mut frame = Frame::default();
    let input = test_input();
    let mut g = Canvas::new(&mut frame, &input);
    for &p in astral_explorers::craft::parts() {
        for (size, bound) in [(24., 13.), (56., 32.)] {
            g.f.vertices.clear();
            g.f.thumbnails.begin();
            icon(&mut g, p, 0., 0., size);
            if let [tile] = &g.f.thumbnails.draws[..] {
                assert!(g.f.vertices.is_empty());
                assert!(tile.x >= -bound && tile.x + tile.size <= bound);
                assert!(tile.y >= -bound && tile.y + tile.size <= bound);
                continue;
            }
            assert!(!g.f.vertices.is_empty());
            assert!(
                g.f.vertices
                    .iter()
                    .all(|v| v.x.abs() <= bound && v.y.abs() <= bound),
                "{} at {size}",
                p.spec().label
            );
        }
    }
}

#[test]
fn short_tank_and_separator_details_stay_within_their_height() {
    use crate::platform::{Frame, test_input};
    let input = test_input();
    let mut frame = Frame::default();
    let mut g = Canvas::new(&mut frame, &input);
    for (part_type, width, height, top_margin) in [
        (Part::Tank, 2.65, 0.25, 0.),
        (Part::from_code(688).unwrap(), 2.65, 0.30, 0.),
        (Part::Core, 3.4, 0.25, 0.),
        (Part::from_code(696).unwrap(), 2.5, 0.0563372, 0.4),
    ] {
        g.f.vertices.clear();
        part(&mut g, part_type.spec(), width, height);
        assert!(!g.f.vertices.is_empty());
        let scale = g.scale;
        assert!(
            g.f.vertices.iter().all(|v| {
                v.x.is_finite()
                    && v.y.is_finite()
                    && v.y >= (-height * top_margin - 0.00001) * scale
                    && v.y <= (height + 0.00001) * scale
            }),
            "{} at {height}: y {}..{}",
            part_type.spec().label,
            g.f.vertices
                .iter()
                .map(|v| v.y / scale)
                .fold(f32::INFINITY, f32::min),
            g.f.vertices
                .iter()
                .map(|v| v.y / scale)
                .fold(f32::NEG_INFINITY, f32::max)
        );
    }
}
