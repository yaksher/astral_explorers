//! Coordinates are logical points, positive Y down. Color is straight RGBA.
#[path = "bearing.rs"]
pub mod bearing;
#[path = "direction.rs"]
pub mod direction;
#[path = "handle.rs"]
pub mod handle;
#[path = "load_path.rs"]
pub mod load_path;
#[path = "mach_guide.rs"]
pub mod mach_guide;
use crate::platform::{self, Frame, Input, Text, Vertex};
use std::fmt::{Display, Write};
pub type Color = u32;
pub const INK: Color = 0x10161cff;
pub const WHITE: Color = 0xeff4f8ff;
pub const MUTED: Color = 0xa3b2c3ff;
pub const DIM: Color = 0x8293a6ff;
pub const GOLD: Color = 0xffc34eff;
pub const RED: Color = 0xff816bff;
pub const BLUE: Color = 0x74cbffff;
pub const NORMAL: u32 = 0;
pub const BOLD: u32 = 1;
pub const MONO: u32 = 2;

/// Compact labels shared by the cockpit, map and station clocks.
pub(crate) struct WarpLabel(pub f64);

impl Display for WarpLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (number, suffix) = if self.0 >= 1_000_000. {
            (self.0 / 1_000_000., "M")
        } else if self.0 >= 1000. {
            (self.0 / 1000., "k")
        } else {
            (self.0, "")
        };
        write!(f, "{number:.0}{suffix}")
    }
}

/// At 1M×, elapsed hours gain a fifth digit after 36 real seconds.
/// Both clocks show at least two hour digits followed by :mm:ss.
pub(crate) fn clock_size(secs: u64, width: f32, normal: f32) -> f32 {
    let chars = (secs / 3600).max(10).ilog10() + 7;
    normal.min(width / (chars as f32 * platform::measure("0", 1., MONO)))
}

pub const fn alpha(c: Color, a: u8) -> Color {
    (c & !255) | a as Color
}
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let ch = |n: u32| {
        let x = ((a >> n) & 255) as f32;
        let y = ((b >> n) & 255) as f32;
        ((x + (y - x) * t) as u32) << n
    };
    ch(24) | ch(16) | ch(8) | ch(0)
}
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn cx(self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn cy(self) -> f32 {
        self.y + self.h * 0.5
    }
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn inset(self, d: f32) -> Self {
        rect(self.x + d, self.y + d, self.w - 2. * d, self.h - 2. * d)
    }
    pub fn has(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}
#[derive(Clone, Copy)]
pub struct Transform {
    pub x: f32,
    pub y: f32,
    c: f32,
    s: f32,
}
impl Transform {
    pub const ID: Self = Self {
        x: 0.,
        y: 0.,
        c: 1.,
        s: 0.,
    };
    pub fn new(x: f32, y: f32, rotation: f32, scale: f32) -> Self {
        let (s, c) = rotation.sin_cos();
        Self {
            x,
            y,
            c: c * scale,
            s: s * scale,
        }
    }
    pub(crate) fn bits(self) -> [u32; 4] {
        [self.x, self.y, self.c, self.s].map(f32::to_bits)
    }
    pub fn point(self, x: f32, y: f32) -> (f32, f32) {
        (
            self.x + self.c * x - self.s * y,
            self.y + self.s * x + self.c * y,
        )
    }
}
// Editor panels redraw many identical circles and rings on every callback.
// Keep only exact emitted geometry, keyed by every input bit. Direct mapping
// bounds memory and work even during pointer motion or resizing; collisions
// replace a slot, never reuse a different shape.
const SHAPE_SLOTS: usize = 256;
type ShapeKey = [u32; 11];
#[derive(Default)]
struct ShapeEntry {
    key: Option<ShapeKey>,
    vertices: Vec<Vertex>,
}
thread_local! {
    static EDITOR_SHAPES: std::cell::RefCell<Box<[ShapeEntry]>> =
        std::cell::RefCell::new((0..SHAPE_SLOTS).map(|_| ShapeEntry::default()).collect());
}
fn shape_slot(key: ShapeKey) -> usize {
    let hash = key.into_iter().fold(0xcbf29ce484222325_u64, |h, word| {
        (h ^ u64::from(word)).wrapping_mul(0x100000001b3)
    });
    ((hash ^ (hash >> 32)) as usize) & (SHAPE_SLOTS - 1)
}
pub struct Canvas<'a> {
    pub f: &'a mut Frame,
    pub i: &'a Input,
    pub w: f32,
    pub h: f32,
    pub mx: f32,
    pub my: f32,
    pub tr: Transform,
    pub scale: f32,
    pub ui_scale: crate::ui_scale::UiScale,
    pub(crate) pointer: crate::controls::PointerSource,
    pub text_count: usize,
    retain_editor_shapes: bool,
}
impl<'a> Canvas<'a> {
    #[cfg(test)]
    pub fn new(f: &'a mut Frame, i: &'a Input) -> Self {
        Self::scaled(f, i, crate::ui_scale::UiScale::MAX)
    }

    pub(crate) fn layout_scale(i: &Input, ui_scale: crate::ui_scale::UiScale) -> f32 {
        (i.width / 1340.).min(i.height / 850.).clamp(0.25, 1.7) * ui_scale.factor()
    }
    pub fn scaled(f: &'a mut Frame, i: &'a Input, ui_scale: crate::ui_scale::UiScale) -> Self {
        let scale = Self::layout_scale(i, ui_scale);
        let (w, h) = (i.width / scale, i.height / scale);
        f.scene.fill(0.);
        f.portrait = None;
        f.portrait_draws.clear();
        f.terrain.begin();
        f.scene[0] = w;
        f.scene[1] = h;
        Self {
            f,
            i,
            w,
            h,
            mx: i.mx / scale,
            my: i.my / scale,
            tr: Transform::ID,
            scale,
            ui_scale,
            pointer: crate::controls::PointerSource::Mouse,
            text_count: 0,
            retain_editor_shapes: false,
        }
    }
    pub fn scene(&mut self, mode: u8, r: Rect, t: f32) {
        self.f.scene[2..8].copy_from_slice(&[mode as f32, r.x, r.y, r.w, r.h, t]);
    }
    pub fn over(&self, r: Rect) -> bool {
        r.has(self.mx, self.my)
    }
    pub fn clicked(&self, r: Rect) -> bool {
        self.i.pressed && self.over(r)
    }
    pub fn hit(&self, k: u8) -> bool {
        self.i.hits[k as usize] != 0
    }
    pub fn held(&self, k: u8) -> bool {
        self.i.keys[k as usize] != 0
    }
    #[inline]
    fn vertex(&self, p: (f32, f32), color: u32) -> Vertex {
        let (x, y) = self.tr.point(p.0, p.1);
        Vertex {
            x: x * self.scale,
            y: y * self.scale,
            color,
        }
    }
    pub fn triangle(&mut self, a: (f32, f32), b: (f32, f32), c: (f32, f32), color: Color) {
        let verts = [
            self.vertex(a, color),
            self.vertex(b, color),
            self.vertex(c, color),
        ];
        self.f.vertices.extend_from_slice(&verts);
    }
    pub fn quad(&mut self, pts: [(f32, f32); 4], colors: [Color; 4]) {
        // The four independent coordinates follow the exact same floating
        // operations as vertex(). Keeping X and Y lanes together allows the
        // compiler to batch the transforms rather than per-point shuffling.
        let x = pts.map(|p| p.0);
        let y = pts.map(|p| p.1);
        let tr = self.tr;
        let xs: [f32; 4] = std::array::from_fn(|i| (tr.x + tr.c * x[i] - tr.s * y[i]) * self.scale);
        let ys: [f32; 4] = std::array::from_fn(|i| (tr.y + tr.s * x[i] + tr.c * y[i]) * self.scale);
        let [a, b, c, d] = std::array::from_fn(|i| Vertex {
            x: xs[i],
            y: ys[i],
            color: colors[i],
        });
        self.f.vertices.extend_from_slice(&[a, b, c, a, c, d]);
    }
    pub fn fill(&mut self, r: Rect, c: Color) {
        self.gradient(r, c, c)
    }
    pub fn gradient(&mut self, r: Rect, c: Color, d: Color) {
        self.quad(
            [
                (r.x, r.y),
                (r.right(), r.y),
                (r.right(), r.bottom()),
                (r.x, r.bottom()),
            ],
            [c, c, d, d],
        );
    }
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), w: f32, c: Color) {
        let x = b.0 - a.0;
        let y = b.1 - a.1;
        let s = 0.5 * w / (x * x + y * y).sqrt().max(1e-6);
        let (dx, dy) = (y * s, -x * s);
        self.quad(
            [
                (a.0 + dx, a.1 + dy),
                (b.0 + dx, b.1 + dy),
                (b.0 - dx, b.1 - dy),
                (a.0 - dx, a.1 - dy),
            ],
            [c; 4],
        );
    }
    pub(crate) fn retain_editor_shapes(&mut self) {
        self.retain_editor_shapes = true;
    }
    fn shape(&mut self, kind: u32, args: [f32; 4], color: Color, fresh: impl FnOnce(&mut Self)) {
        let tr = self.tr;
        let [x, y, a, b] = args.map(f32::to_bits);
        let key = [
            kind,
            x,
            y,
            a,
            b,
            color,
            tr.x.to_bits(),
            tr.y.to_bits(),
            tr.c.to_bits(),
            tr.s.to_bits(),
            self.scale.to_bits(),
        ];
        EDITOR_SHAPES.with(|cache| {
            let mut cache = cache.borrow_mut();
            let slot = &mut cache[shape_slot(key)];
            if slot.key == Some(key) {
                self.f.vertices.extend_from_slice(&slot.vertices);
            } else {
                let begin = self.f.vertices.len();
                fresh(self);
                slot.vertices.clear();
                let vertices = &self.f.vertices[begin..];
                slot.vertices.reserve_exact(vertices.len());
                slot.vertices.extend_from_slice(vertices);
                slot.key = Some(key);
            }
        });
    }
    pub fn ellipse(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        if self.retain_editor_shapes {
            self.shape(0, [x, y, w, h], c, |g| g.fresh_ellipse(x, y, w, h, c));
        } else {
            self.fresh_ellipse(x, y, w, h, c);
        }
    }
    fn fresh_ellipse(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        let mut last = (x + w, y);
        static UNIT: std::sync::LazyLock<[(f32, f32); 24]> = std::sync::LazyLock::new(|| {
            std::array::from_fn(|i| ((i + 1) as f32 * std::f32::consts::TAU / 24.).sin_cos())
        });
        for &(si, co) in UNIT.iter() {
            let p = (x + w * co, y + h * si);
            self.triangle((x, y), last, p, c);
            last = p;
        }
    }
    pub fn circle(&mut self, x: f32, y: f32, r: f32, c: Color) {
        self.ellipse(x, y, r, r, c)
    }
    pub fn arc(&mut self, (x, y): (f32, f32), r: f32, start: f32, end: f32, w: f32, c: Color) {
        let n = (((end - start).abs() * r.sqrt() * 2.).ceil() as usize).clamp(6, 200);
        let mut prev = (x + r * start.cos(), y + r * start.sin());
        for i in 1..=n {
            let angle = start + (end - start) * i as f32 / n as f32;
            let p = (x + r * angle.cos(), y + r * angle.sin());
            self.line(prev, p, w, c);
            prev = p;
        }
    }
    pub fn ring(&mut self, x: f32, y: f32, r: f32, w: f32, c: Color) {
        // The small panel rings are the common repeated UI primitives.
        // Keep large moving instrument rings on the original path.
        if self.retain_editor_shapes && (0.0..=25.0).contains(&r) {
            self.shape(1, [x, y, r, w], c, |g| g.fresh_ring(x, y, r, w, c));
        } else {
            self.fresh_ring(x, y, r, w, c);
        }
    }
    fn fresh_ring(&mut self, x: f32, y: f32, r: f32, w: f32, c: Color) {
        // Full circles use only 195 segment counts. Retain each exact
        // sampled direction lazily; translation, radius and line geometry
        // still follow arc() in the original order.
        use std::{f32::consts::TAU, sync::OnceLock};
        type Ring = Box<[(f32, f32)]>;
        static UNIT: [OnceLock<Ring>; 201] = [const { OnceLock::new() }; 201];
        let n = ((TAU * r.sqrt() * 2.).ceil() as usize).clamp(6, 200);
        let directions = UNIT[n].get_or_init(|| {
            (1..=n)
                .map(|i| {
                    let angle = 0. + (TAU - 0.) * i as f32 / n as f32;
                    (angle.cos(), angle.sin())
                })
                .collect()
        });
        let mut prev = (x + r * 0_f32.cos(), y + r * 0_f32.sin());
        for &(co, si) in directions.iter() {
            let p = (x + r * co, y + r * si);
            self.line(prev, p, w, c);
            prev = p;
        }
    }
    pub fn rounded(&mut self, r: Rect, radius: f32, c: Color) {
        let d = radius.min(r.h * 0.5).min(r.w * 0.5);
        if d <= 0. {
            return;
        }
        self.fill(rect(r.x + d, r.y, r.w - d * 2., r.h), c);
        for sign in [-1., 1.] {
            let x = r.cx() + sign * (r.w * 0.5 - d);
            self.fill(rect(x + d * sign.min(0.), r.y + d, d, r.h - 2. * d), c);
            for sy in [-1., 1.] {
                let y = r.cy() + sy * (r.h * 0.5 - d);
                let mut prev = (x + d * sign, y);
                static UNIT: std::sync::LazyLock<[(f32, f32); 5]> =
                    std::sync::LazyLock::new(|| {
                        std::array::from_fn(|i| {
                            ((i + 1) as f32 * std::f32::consts::FRAC_PI_2 / 5.).sin_cos()
                        })
                    });
                for &(sn, cs) in UNIT.iter() {
                    let p = (x + cs * sign * d, y + sn * sy * d);
                    self.triangle((x, y), prev, p, c);
                    prev = p;
                }
            }
        }
    }
    pub fn label(
        &mut self,
        (x, y): (f32, f32),
        size: f32,
        color: Color,
        font: u32,
        align: f32,
        value: impl Display,
    ) {
        let index = self.text_count;
        if self.f.texts.len() <= index {
            self.f.texts.push(Text {
                x: 0.,
                y: 0.,
                size: 0.,
                color: 0,
                font: 0,
                text: String::with_capacity(32),
            });
        }
        let t = &mut self.f.texts[index];
        t.text.clear();
        write!(&mut t.text, "{value}").unwrap();
        t.size = size * self.scale;
        t.y = y * self.scale;
        t.color = color;
        t.font = font;
        t.x = x * self.scale
            - if align == 0. {
                0.
            } else {
                align * platform::measure(&t.text, t.size, font)
            };
        self.text_count += 1;
    }
    pub fn txt(&mut self, x: f32, y: f32, size: f32, c: Color, font: u32, t: impl Display) {
        self.label((x, y), size, c, font, 0., t)
    }
    pub fn right(&mut self, x: f32, y: f32, size: f32, c: Color, font: u32, t: impl Display) {
        self.label((x, y), size, c, font, 1., t)
    }
    pub fn center(&mut self, x: f32, y: f32, size: f32, c: Color, font: u32, t: impl Display) {
        self.label((x, y), size, c, font, 0.5, t)
    }
}

// Shared hardware controls for assembly, map and flight.
pub fn bevel(g: &mut Canvas, r: Rect, k: f32, top: Color, bottom: Color) {
    let k = k.min(r.h * 0.5).min(r.w * 0.5);
    let (x, y, b, t) = (r.x, r.y, r.right(), r.bottom());
    let c = mix(top, bottom, k / r.h);
    let d = mix(top, bottom, 1. - k / r.h);
    g.quad(
        [(x + k, y), (b - k, y), (b, y + k), (x, y + k)],
        [top, top, c, c],
    );
    g.gradient(rect(x, y + k, r.w, r.h - 2. * k), c, d);
    g.quad(
        [(x, t - k), (b, t - k), (b - k, t), (x + k, t)],
        [d, d, bottom, bottom],
    );
}

// Keep the casing low-contrast. Only interactive surfaces get a raised edge.
const EDGE: Color = 0x111518ff;
pub fn panel(g: &mut Canvas, r: Rect) {
    let k = (r.h * 0.15).min(5.);
    bevel(g, r, k, 0x495055f0, 0x0c1014ef);
    bevel(g, r.inset(1.), k - 0.5, 0x32383dff, 0x21262aff);
}

pub fn well(g: &mut Canvas, r: Rect) {
    bevel(g, r, 2.5, 0x101518ff, 0x1a2124ff);
}

pub fn screw(g: &mut Canvas, x: f32, y: f32) {
    g.circle(x, y + 0.5, 2.3, 0x596064ff);
    g.circle(x, y, 2.2, 0x191e21ff);
}

pub fn lamp(g: &mut Canvas, x: f32, y: f32, c: Color) {
    g.circle(x, y, 4.4, EDGE);
    g.circle(x, y, 3.3, c);
    g.circle(x - 0.7, y - 0.8, 1.4, mix(c, WHITE, 0.35));
}

/// The whole row is a single target, even if a shortcut arrives with a click.
pub fn toggle(g: &mut Canvas, row: Rect, label: &str, on: bool, shortcut: Option<u8>) -> bool {
    let on = on ^ (g.clicked(row) || shortcut.is_some_and(|k| g.hit(k)));
    well(g, row);
    lamp(
        g,
        row.x + 18.,
        row.cy(),
        if on { 0x58ed9cff } else { 0x54697bff },
    );
    g.txt(row.x + 33., row.cy() - 8., 12., WHITE, BOLD, label);
    key(
        g,
        rect(row.right() - 73., row.cy() - 17., 68., 34.),
        if on { "ON" } else { "OFF" },
        on,
    );
    on
}

pub fn key(g: &mut Canvas, r: Rect, title: impl Display, active: bool) -> bool {
    let hot = g.over(r);
    let (top, bottom, label) = if active {
        (0x38604aff, 0x284233ff, 0xb0ffaeff)
    } else if hot {
        (0x545e66ff, 0x3c464dff, WHITE)
    } else {
        (0x42494fff, 0x30373cff, 0xe0e6eaff)
    };
    let rim = if hot { GOLD } else { EDGE };
    bevel(g, r, 3.5, rim, rim);
    let cap = r.inset(1.);
    bevel(g, cap, 3., top, bottom);
    g.fill(
        rect(cap.x + 3., cap.y, cap.w - 6., 1.),
        if active { 0x86ea80bb } else { 0xffffff1f },
    );
    g.center(r.cx(), r.cy() - 7.5, 12., label, BOLD, title);
    g.clicked(r)
}

#[cfg(test)]
mod primitive_batch_tests {
    use super::*;
    use crate::platform::{Frame, test_input};

    fn bits(v: &Vertex) -> [u32; 3] {
        [v.x.to_bits(), v.y.to_bits(), v.color]
    }

    #[test]
    fn batched_quad_matches_scalar_vertex_bits() {
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        let colors = [WHITE, GOLD, 0x12345678, INK];
        for tr in [
            Transform::ID,
            Transform::new(-17.25, 9.5, 0.37, 2.4),
            Transform::new(0., -0., -0., 0.5),
        ] {
            g.tr = tr;
            for scale in [0.37, 1., 1.7] {
                g.scale = scale;
                for pts in [
                    [(0., -0.), (-0., 0.), (13.125, -8.17), (-3., 19.)],
                    [(0.001, 1234.), (13.7, 5.25), (2.5, 13.7), (-17.9, -140.)],
                    [
                        (f32::MIN_POSITIVE, 0.),
                        (-f32::MIN_POSITIVE, -0.),
                        (f32::MAX / 32., -1.),
                        (0., f32::MIN_POSITIVE),
                    ],
                ] {
                    let [a, b, c, d] = std::array::from_fn(|i| g.vertex(pts[i], colors[i]));
                    let expected = [a, b, c, a, c, d].map(|v| bits(&v));
                    g.f.vertices.clear();
                    g.quad(pts, colors);
                    assert!(g.f.vertices.iter().map(bits).eq(expected));
                }
            }
        }
    }

    #[test]
    fn retained_editor_shapes_match_fresh_vertices_after_key_changes_and_eviction() {
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        // Enough distinct shapes to collide; every repeat and every changed
        // transform, scale, dimension and color must emit the original bits.
        for i in 0..(SHAPE_SLOTS * 3) {
            let x = if i == 0 { -0. } else { i as f32 * 0.37 - 19. };
            let y = if i == 1 { -0. } else { i as f32 * 0.21 + 4. };
            let r = (i % 24) as f32 + 0.7;
            let w = (i % 10) as f32 + 0.25;
            let color = (0x12345678_u32).wrapping_add(i as u32 * 17);
            g.tr = match i % 3 {
                0 => Transform::ID,
                1 => Transform::new(4.75, -7.125, 0.31, 0.95),
                _ => Transform::new(-0., 0., -0., 1.),
            };
            g.scale = [0.37, 1., 1.2, 1.7][i % 4];
            g.retain_editor_shapes = false;
            g.f.vertices.clear();
            g.ellipse(x, y, r, w, color);
            g.ring(x, y, r, w, color);
            let expected: Vec<_> = g.f.vertices.iter().map(bits).collect();
            g.retain_editor_shapes();
            for _ in 0..3 {
                g.f.vertices.clear();
                g.ellipse(x, y, r, w, color);
                g.ring(x, y, r, w, color);
                assert!(g.f.vertices.iter().map(bits).eq(expected.iter().copied()));
            }
        }
        // A warmed exact key must not call the fresh generator.
        g.f.vertices.clear();
        g.shape(0, [13., 17., 3., 4.], GOLD, |canvas| {
            canvas.fresh_ellipse(13., 17., 3., 4., GOLD)
        });
        let expected: Vec<_> = g.f.vertices.iter().map(bits).collect();
        g.f.vertices.clear();
        g.shape(0, [13., 17., 3., 4.], GOLD, |_| {
            panic!("exact shape should hit the retained geometry")
        });
        assert!(g.f.vertices.iter().map(bits).eq(expected));
        // Revisit coldest entry, including signed zeros, and large-ring
        // bypass. Check exact order and that the canvas remains usable.
        g.tr = Transform::ID;
        g.scale = 1.2;
        g.retain_editor_shapes = false;
        g.f.vertices.clear();
        g.ellipse(-0., 0., 0., -0., GOLD);
        g.ring(0., -0., 30., 2., WHITE);
        let expected: Vec<_> = g.f.vertices.iter().map(bits).collect();
        g.retain_editor_shapes();
        g.f.vertices.clear();
        g.ellipse(-0., 0., 0., -0., GOLD);
        g.ring(0., -0., 30., 2., WHITE);
        assert!(g.f.vertices.iter().map(bits).eq(expected));
    }

    #[test]
    fn retained_ring_and_rounded_points_match_original_draw_order() {
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        for tr in [Transform::ID, Transform::new(7.4, -3.25, 0.19, 0.81)] {
            g.tr = tr;
            g.scale = 1.17;
            // Exercise each segment count through the radius whose arc
            // formula produces it (including both clamps).
            for n in 1..=204 {
                let r = ((n as f32 - 0.25) / (std::f32::consts::TAU * 2.)).powi(2);
                g.f.vertices.clear();
                g.arc((18.25, -47.5), r, 0., std::f32::consts::TAU, 1.4, GOLD);
                let expected: Vec<_> = g.f.vertices.iter().map(bits).collect();
                g.f.vertices.clear();
                g.ring(18.25, -47.5, r, 1.4, GOLD);
                assert!(g.f.vertices.iter().map(bits).eq(expected));
            }
            let r = rect(-10.5, 24.9, 118.2, 38.);
            let d = 4.5_f32;
            g.f.vertices.clear();
            // Original rounded() corner arithmetic, without retained samples.
            g.fill(rect(r.x + d, r.y, r.w - d * 2., r.h), WHITE);
            for sign in [-1., 1.] {
                let x = r.cx() + sign * (r.w * 0.5 - d);
                g.fill(rect(x + d * sign.min(0.), r.y + d, d, r.h - 2. * d), WHITE);
                for sy in [-1., 1.] {
                    let y = r.cy() + sy * (r.h * 0.5 - d);
                    let mut prev = (x + d * sign, y);
                    for j in 1..=5 {
                        let (sn, cs) = (j as f32 * std::f32::consts::FRAC_PI_2 / 5.).sin_cos();
                        let p = (x + cs * sign * d, y + sn * sy * d);
                        g.triangle((x, y), prev, p, WHITE);
                        prev = p;
                    }
                }
            }
            let expected: Vec<_> = g.f.vertices.iter().map(bits).collect();
            g.f.vertices.clear();
            g.rounded(r, d, WHITE);
            assert!(g.f.vertices.iter().map(bits).eq(expected));
        }
    }
}
