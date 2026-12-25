//! Flight instrument faces and rims. Positions and interaction stay in instruments.
use super::{AMBER, LAMP, NIGHT, SILVER, radial};
use crate::draw::*;
use std::{
    f32::consts::{PI, TAU},
    sync::OnceLock,
};

const EDGE: Color = 0x101517ff;
const SHELL: Color = 0x252a2eff;
const HIGHLIGHT: Color = 0x444c50ff;

pub(super) use crate::draw::{key, lamp, panel, screw, well};

/// Adjacent strips share vertices so the curved silhouette stays closed.
fn bezel<const N: usize>(
    g: &mut Canvas,
    center: (f32, f32),
    start: f32,
    sweep: f32,
    stops: [(f32, Color, Color); N],
) {
    let vertex = |angle: f32| {
        let (s, c) = angle.sin_cos();
        let light = 0.5 - 0.4 * s - 0.3 * c;
        stops.map(|(r, shade, shine)| {
            let p = (center.0 + r * c, center.1 + r * s);
            (p, mix(shade, shine, light))
        })
    };
    let steps = (sweep.abs() * stops[N - 1].0.sqrt() * 1.8).ceil() as usize;
    let mut prev = vertex(start);
    for i in 1..=steps {
        let next = vertex(start + sweep * i as f32 / steps as f32);
        for j in 1..N {
            let (a, b, c, d) = (prev[j - 1], prev[j], next[j], next[j - 1]);
            g.quad([a.0, b.0, c.0, d.0], [a.1, b.1, c.1, d.1]);
        }
        prev = next;
    }
}

type Strip = ([(f32, f32); 4], [Color; 4]);
type Rim = OnceLock<Vec<Strip>>;

/// A fixed instrument rim has the same angular subdivisions, light and
/// colors at every screen position. Cache local coordinates only: add
/// the current center and apply Canvas's transform in the original order.
fn fixed_bezel<const N: usize>(
    cache: &Rim,
    g: &mut Canvas,
    center: (f32, f32),
    start: f32,
    sweep: f32,
    stops: [(f32, Color, Color); N],
) {
    let strips = cache.get_or_init(|| {
        let vertex = |angle: f32| {
            let (s, c) = angle.sin_cos();
            let light = 0.5 - 0.4 * s - 0.3 * c;
            stops.map(|(r, shade, shine)| ((r * c, r * s), mix(shade, shine, light)))
        };
        let steps = (sweep.abs() * stops[N - 1].0.sqrt() * 1.8).ceil() as usize;
        let mut strips = Vec::with_capacity(steps * (N - 1));
        let mut prev = vertex(start);
        for i in 1..=steps {
            let next = vertex(start + sweep * i as f32 / steps as f32);
            for j in 1..N {
                let [a, b, c, d] = [prev[j - 1], prev[j], next[j], next[j - 1]];
                strips.push(([a.0, b.0, c.0, d.0], [a.1, b.1, c.1, d.1]));
            }
            prev = next;
        }
        strips
    });
    for &(pts, colors) in strips {
        g.quad(pts.map(|(x, y)| (center.0 + x, center.1 + y)), colors);
    }
}

pub(super) fn ball_rim(g: &mut Canvas, x: f32, y: f32) {
    // Side plates stop at the edge of the 92-point Metal attitude sphere.
    for side in [-1., 1.] {
        let cx = x + side * 125.;
        g.gradient(rect(cx - 33., y - 88., 66., 176.), HIGHLIGHT, SHELL);
    }
    static RIM: Rim = OnceLock::new();
    fixed_bezel(
        &RIM,
        g,
        (x, y),
        0.,
        TAU,
        [
            (88., alpha(EDGE, 0), alpha(EDGE, 0)),
            (91., EDGE, EDGE),
            (92., SHELL, HIGHLIGHT),
            (102., SHELL, HIGHLIGHT),
            (103., 0x394146ff, 0x70797dff),
            (104., EDGE, SHELL),
        ],
    );
    for i in 0..24 {
        let theta = TAU * i as f32 / 24.;
        let major = i % 2 == 0;
        g.line(
            radial(x, y, 94., theta),
            radial(x, y, if major { 100. } else { 97. }, theta),
            if major { 1.6 } else { 1. },
            if major { SILVER } else { alpha(SILVER, 146) },
        );
    }
}

pub(super) fn dial(g: &mut Canvas, x: f32, y: f32) {
    static RIM: Rim = OnceLock::new();
    fixed_bezel(
        &RIM,
        g,
        (x, y),
        0.,
        TAU,
        [
            (0., 0x1b2023ff, 0x1b2023ff),
            (32., EDGE, NIGHT),
            (33., SHELL, HIGHLIGHT),
            (34., 0x394146ff, 0x70797dff),
            (35., EDGE, SHELL),
        ],
    );
}

pub(super) fn quadrant(g: &mut Canvas, x: f32, y: f32, side: f32, amount: f32) {
    let mid = if side < 0. { PI } else { 0. };
    let span = 0.63;
    static LEFT: Rim = OnceLock::new();
    static RIGHT: Rim = OnceLock::new();
    fixed_bezel(
        if side < 0. { &LEFT } else { &RIGHT },
        g,
        (x, y),
        mid - span,
        2. * span,
        [
            (104., SHELL, HIGHLIGHT),
            (120., SHELL, HIGHLIGHT),
            (121., NIGHT, NIGHT),
            (131., NIGHT, NIGHT),
            (132., SHELL, HIGHLIGHT),
            (143., SHELL, HIGHLIGHT),
        ],
    );
    // Keep the centre of the strip on the 126-point throttle drag radius.
    let angle = |t| mid + side * (1. - 2. * t) * span;
    let mut fill = |lo: f32, hi: f32, color| {
        if hi > lo {
            let inner = mix(color, WHITE, 0.2);
            bezel(
                g,
                (x, y),
                angle(lo),
                angle(hi) - angle(lo),
                [(122., inner, inner), (130., color, color)],
            );
        }
    };
    let throttle = side < 0.;
    let limit = astral_explorers::flight::SAFE_G as f32 / 7.;
    if throttle {
        fill(0., amount, AMBER);
    } else {
        fill(0., amount.min(limit), LAMP);
        fill(limit, amount, RED);
    }
    let divisions = if throttle { 10 } else { 14 };
    for i in 0..=divisions {
        let t = i as f32 / divisions as f32;
        let a = angle(t);
        let major = i % 2 == 0;
        let color = if !throttle && t >= limit { RED } else { SILVER };
        g.line(
            radial(x, y, 133., a),
            radial(x, y, if major { 139. } else { 136. }, a),
            1.,
            if major { color } else { alpha(color, 136) },
        );
    }
    let a = angle(amount);
    for (color, width) in [(EDGE, 3.5), (WHITE, 2.)] {
        g.line(radial(x, y, 118., a), radial(x, y, 134., a), width, color);
    }
}

/// A separate track outside the load gauge, draining toward its lower end.
pub(super) fn burn_arc(g: &mut Canvas, fraction: f32, color: Color) {
    let center = (g.w * 0.5, g.h - 119.);
    const HALF: f32 = 0.48;
    static RIM: Rim = OnceLock::new();
    fixed_bezel(
        &RIM,
        g,
        center,
        -HALF,
        2. * HALF,
        [
            (169., EDGE, HIGHLIGHT),
            (171., SHELL, SILVER),
            (172., NIGHT, NIGHT),
            (181., NIGHT, NIGHT),
            (182., SHELL, SILVER),
            (184., EDGE, HIGHLIGHT),
        ],
    );
    let sweep = 2. * HALF * fraction.clamp(0., 1.);
    if sweep > 0. {
        let bright = mix(color, WHITE, 0.25);
        bezel(
            g,
            center,
            HALF - sweep,
            sweep,
            [
                (172., color, color),
                (174., bright, bright),
                (181., color, color),
            ],
        );
    }
    for i in 1..10 {
        let (x, y) = center;
        let a = HALF * (i as f32 / 5. - 1.);
        let len = if i == 5 { 6. } else { 3. };
        g.line(
            radial(x, y, 181. - len, a),
            radial(x, y, 181., a),
            1.,
            alpha(NIGHT, 175),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_rim_matches_original_with_resizing_and_transform() {
        let cache = Rim::new();
        let stops = [
            (88., alpha(EDGE, 0), alpha(EDGE, 0)),
            (91., EDGE, EDGE),
            (102., SHELL, HIGHLIGHT),
            (104., EDGE, SHELL),
        ];
        let mut input = crate::platform::test_input();
        for (width, height, center) in [
            (1440., 900., (670., 731.)),
            (3456., 2234., (711.125, 880.25)),
            (1050., 680., (-11.25, 20.5)),
        ] {
            input.width = width;
            input.height = height;
            let mut original = crate::platform::Frame::default();
            let mut actual = crate::platform::Frame::default();
            let tr = Transform::new(4.25, -1.5, 0.321, 0.95);
            let mut old = Canvas::new(&mut original, &input);
            old.tr = tr;
            bezel(&mut old, center, 0., TAU, stops);
            let mut new = Canvas::new(&mut actual, &input);
            new.tr = tr;
            fixed_bezel(&cache, &mut new, center, 0., TAU, stops);
            let bits = |v: &crate::platform::Vertex| (v.x.to_bits(), v.y.to_bits(), v.color);
            assert_eq!(original.vertices.len(), actual.vertices.len());
            assert!(
                original
                    .vertices
                    .iter()
                    .zip(&actual.vertices)
                    .all(|(a, b)| bits(a) == bits(b))
            );
        }
    }
}
