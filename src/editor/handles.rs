//! The same camera-space primitives drive drawing, picking and dragging.
//! A single scale bound keeps the whole tool usable at extreme zoom. Each
//! vertex still has its own depth, including the sides of shafts and rings.
use super::*;
use astral_explorers::flight::Vec3;
use handle::{Ball, Perspective};
use std::f64::consts::TAU;

const STEPS: usize = 96;
const EDGE: Color = 0x06111bff;

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

#[derive(Clone, Copy)]
struct Section {
    center: Vec3,
    side: Vec3,
}
impl Section {
    // Both silhouette edges lie perpendicular to the eye and the tangent.
    fn new(center: Vec3, tangent: Vec3, radius: f64) -> Self {
        Self {
            center,
            side: center.cross(tangent).normalized() * radius,
        }
    }
}

#[derive(Clone, Copy)]
enum Shape {
    Grip(Ball),
    Band(Section, Section),
}
#[derive(Clone, Copy)]
struct Piece {
    axis: Option<usize>,
    shape: Shape,
}
impl Piece {
    fn center(self) -> Vec3 {
        match self.shape {
            Shape::Grip(ball) => ball.view,
            Shape::Band(a, b) => (a.center + b.center) * 0.5,
        }
    }
    // Signed pixel distance to the projected silhouette. First pick a
    // visible surface, then allow a little extra reach for the thin bands.
    fn gap(self, camera: &Camera, (x, y): Point) -> f32 {
        match self.shape {
            Shape::Grip(ball) => (ball.p.0 - x).hypot(ball.p.1 - y) - ball.r,
            Shape::Band(a, b) => {
                let (u, v) = camera.screen(a.center);
                let (s, t) = camera.screen(b.center);
                let (dx, dy) = (s - u, t - v);
                let k =
                    (((x - u) * dx + (y - v) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
                let half = |p: Section| (p.side.len() * camera.view_scale(p.center.z)) as f32;
                (x - u - k * dx).hypot(y - v - k * dy) - ((1. - k) * half(a) + k * half(b))
            }
        }
    }
    fn draw(
        self,
        g: &mut Canvas,
        camera: &Camera,
        origin: Vec3,
        length: f64,
        active: Option<usize>,
    ) {
        let hot = self.axis.is_some() && self.axis == active;
        let mut color = self.axis.map_or(WHITE, |i| COLORS[i]);
        if hot {
            color = mix(color, WHITE, 0.48);
        }
        // Give the rear half of each ring less weight at crossings.
        let back = ((self.center().z - origin.z) / length).clamp(0., 1.) as f32;
        color = mix(color, EDGE, 0.43 * back);
        match self.shape {
            Shape::Grip(ball) => {
                if hot {
                    g.ring(ball.p.0, ball.p.1, ball.r + 1., 1.5, WHITE);
                }
                ball.draw(camera, g, color);
                if let Some(axis) = self.axis {
                    letter(g, ball, axis);
                }
            }
            Shape::Band(a, b) => {
                let edges = |q: f64| {
                    [
                        camera.screen(a.center + a.side * q),
                        camera.screen(b.center + b.side * q),
                    ]
                };
                let mut prev = edges(-1.);
                let mut last = EDGE;
                for (q, c) in [
                    (-0.69, mix(EDGE, color, 0.58)),
                    (-0.22, mix(color, WHITE, 0.32)),
                    (0.40, color),
                    (1., EDGE),
                ] {
                    let next = edges(q);
                    g.quad([prev[0], prev[1], next[1], next[0]], [last, last, c, c]);
                    prev = next;
                    last = c;
                }
            }
        }
    }
}

// Draw the axis marking in the same batch as its sphere. The text pass
// runs last and would show a hidden grip's letter through a nearer one.
fn letter(g: &mut Canvas, ball: Ball, axis: usize) {
    let (x, y) = ball.p;
    let r = ball.r * 0.36;
    let mut stroke = |a: f32, b: f32, c: f32, d: f32| {
        g.line(
            (x + a * r, y + b * r),
            (x + c * r, y + d * r),
            r * 0.46,
            EDGE,
        )
    };
    match axis {
        0 => {
            stroke(-0.8, -1., 0.8, 1.);
            stroke(-0.8, 1., 0.8, -1.);
        }
        1 => {
            stroke(-0.84, -1., 0., 0.1);
            stroke(0.84, -1., 0., 0.1);
            stroke(0., 0., 0., 1.);
        }
        _ => {
            stroke(-0.85, -0.9, 0.85, -0.9);
            stroke(0.7, -0.9, -0.7, 0.9);
            stroke(-0.85, 0.9, 0.85, 0.9);
        }
    }
}

pub(super) struct Handles {
    origin: Vec3,
    unit: f64,
    // Unit direction of translation, or the two radial axes of a ring.
    axes: [[Vec3; 2]; 3],
    pieces: Vec<Piece>,
}

impl Handles {
    pub(super) fn new(camera: &Camera, frame: HandleFrame, held: Option<Drag>) -> Option<Self> {
        let tool = frame.tool;
        let origin = camera.view_point(vector(frame.origin));
        if origin.z <= 0.2 {
            return None;
        }
        let scale = camera.view_scale(origin.z);
        let unit = held
            .map_or((scale / 28.).clamp(0.82, 1.45) / scale, |d| d.unit)
            .min((origin.z - 0.1) / 112.);
        let view = |v| camera.view_vector(vector(v)).normalized();
        let basis = frame.basis.map(view);
        let axes = if tool == Tool::Translate {
            basis.map(|v| [v, Vec3::ZERO])
        } else {
            std::array::from_fn(|axis| [basis[(axis + 1) % 3], basis[(axis + 2) % 3]])
        };
        let mut h = Self {
            origin,
            unit,
            axes,
            pieces: Vec::with_capacity(if tool == Tool::Translate {
                19
            } else {
                STEPS * 3 + 4
            }),
        };
        h.grip(camera, None, origin, 7.);
        for axis in 0..3 {
            if tool == Tool::Translate {
                h.arrow(camera, axis);
            } else {
                h.ring(
                    camera,
                    axis,
                    held.filter(|d| d.axis == axis).map(|d| d.phase),
                );
            }
        }
        // The grips stay readable above the rods like maneuver nodes. In
        // each layer the nearest piece is drawn last and picked first.
        h.pieces.sort_unstable_by(|a, b| {
            matches!(a.shape, Shape::Grip(_))
                .cmp(&matches!(b.shape, Shape::Grip(_)))
                .then_with(|| b.center().z.total_cmp(&a.center().z))
        });
        Some(h)
    }
    fn grip(&mut self, camera: &Camera, axis: Option<usize>, p: Vec3, r: f64) {
        let ball = Ball::new(camera, p, r * self.unit);
        self.pieces.push(Piece {
            axis,
            shape: Shape::Grip(ball),
        });
    }
    fn arrow(&mut self, camera: &Camera, axis: usize) {
        let d = self.axes[axis][0];
        for sign in [-1., 1.] {
            let point = |distance: f64| self.origin + d * (self.unit * sign * distance);
            let section = |distance, r: f64| Section::new(point(distance), d, self.unit * r);
            let end = point(99.);
            let (x, y) = camera.screen(self.origin);
            let (a, b) = camera.screen(end);
            let mut band = |start, stop| {
                self.pieces.push(Piece {
                    axis: Some(axis),
                    shape: Shape::Band(start, stop),
                })
            };
            if (a - x).hypot(b - y) > 55. {
                band(section(0., 3.2), section(65., 3.2));
                band(section(65., 8.), section(89., 0.));
            } else {
                band(section(0., 3.2), section(94., 3.2));
            }
            self.grip(camera, Some(axis), end, 11.5);
        }
    }

    fn ring(&mut self, camera: &Camera, axis: usize, held: Option<f64>) {
        let [u, v] = self.axes[axis];
        let radius = self.unit * [81., 90., 99.][axis];
        let section = |t: f64| {
            let (s, c) = t.sin_cos();
            Section::new(
                self.origin + (u * c + v * s) * radius,
                v * c - u * s,
                3.25 * self.unit,
            )
        };
        let mut last = section(0.);
        for j in 1..=STEPS {
            let next = section(TAU * j as f64 / STEPS as f64);
            self.pieces.push(Piece {
                axis: Some(axis),
                shape: Shape::Band(last, next),
            });
            last = next;
        }
        // Keep letters apart in projection. While dragging, carry the
        // grabbed point with the part even when it crosses another grip.
        let phase = held.unwrap_or_else(|| {
            let start = [0.62, 0.86, -0.72][axis];
            (0..12)
                .map(|i| start + TAU * f64::from(i) / 12.)
                .find(|&t| {
                    let p = section(t).center;
                    let cursor = camera.screen(p);
                    let pad = (15. * self.unit * camera.view_scale(p.z)) as f32;
                    self.pieces.iter().all(|piece| match piece.shape {
                        Shape::Grip(ball) => !ball.contains(cursor, pad),
                        _ => true,
                    })
                })
                .unwrap_or(start)
        });
        self.grip(camera, Some(axis), section(phase).center, 11.5);
    }

    fn pick(&self, camera: &Camera, mouse: Point) -> Option<Piece> {
        let mut closest = 6.;
        let mut hit = None;
        for &piece in self.pieces.iter().rev() {
            let gap = piece.gap(camera, mouse);
            if gap <= 0. {
                return Some(piece);
            }
            if gap < closest {
                closest = gap;
                hit = Some(piece);
            }
        }
        hit
    }
    pub(super) fn show(
        &self,
        camera: &Camera,
        g: &mut Canvas,
        active: bool,
        held: Option<Drag>,
    ) -> Option<Drag> {
        let mouse = (g.mx, g.my);
        let hit = active.then(|| self.pick(camera, mouse)).flatten();
        let hot = held.map(|d| d.axis).or_else(|| hit.and_then(|p| p.axis));
        self.draw_pieces(camera, g, hot);
        self.start_hit(camera, g, mouse, hit)
    }
    fn draw_pieces(&self, camera: &Camera, g: &mut Canvas, hot: Option<usize>) {
        for &piece in &self.pieces {
            piece.draw(g, camera, self.origin, self.unit * 99., hot);
        }
    }
    fn start_hit(
        &self,
        camera: &Camera,
        g: &Canvas,
        mouse: Point,
        hit: Option<Piece>,
    ) -> Option<Drag> {
        if !g.i.pressed {
            return None;
        }
        let piece = hit?;
        let axis = piece.axis?;
        Some(self.begin(camera, mouse, axis, piece.center()))
    }
}

impl Editor {
    /// Reserve the same visible handles for touch drags as for a mouse press.
    pub(in crate::editor) fn touch_on_handle(&self, bay: Rect, point: Point) -> bool {
        if self.places_parts() {
            return false;
        }
        let Some(v) = self
            .selected
            .and_then(|i| self.focus_part(&self.craft, &self.report, i))
        else {
            return false;
        };
        let camera = self.view.camera(bay, &self.orbit);
        Handles::new(&camera, self.handle_frame(v), None)
            .and_then(|handles| handles.pick(&camera, point))
            .is_some_and(|piece| piece.axis.is_some())
    }
}

/// One neutral construction gizmo. The sorted piece geometry and the
/// emitted vertices are immutable for an exact camera/member/tool key.
/// Pointer picking stays live and chooses one of the four shading states;
/// held drags always run the original path and retain no moving geometry.
#[derive(Default)]
pub(in crate::editor) struct Cache {
    source: Option<([u64; 18], Instance, HandleFrame)>,
    handles: Option<Handles>,
    canvas: Option<[u32; 5]>,
    spans: [Vec<crate::platform::Vertex>; 4],
    ready: [bool; 4],
    #[cfg(test)]
    builds: usize,
    #[cfg(test)]
    span_builds: usize,
    #[cfg(test)]
    pub(in crate::editor) force_fresh: bool,
}

impl Cache {
    pub(super) fn show(
        &mut self,
        camera: &Camera,
        g: &mut Canvas,
        part: Instance,
        frame: HandleFrame,
        active: bool,
        held: Option<Drag>,
    ) -> Option<Drag> {
        let fresh =
            |g: &mut Canvas| Handles::new(camera, frame, held)?.show(camera, g, active, held);
        #[cfg(test)]
        if self.force_fresh {
            return fresh(g);
        }
        // Held motion stays on the original construction path. The cache
        // is scoped to neutral stock civilian assembly gizmos.
        let spec = part.part.spec();
        if held.is_some()
            || !spec.model.is_empty()
            || spec.ejection_energy != 0.
            || spec.beam_energy != 0.
            || spec.burst_energy != 0.
        {
            return fresh(g);
        }
        let projection = camera.projection_bits();
        let same = self.source.as_ref().is_some_and(|(old, v, mode)| {
            *old == projection && *mode == frame && v.same_assembly_geometry(part)
        });
        if !same {
            self.source = Some((projection, part, frame));
            self.handles = Handles::new(camera, frame, None);
            self.ready.fill(false);
            #[cfg(test)]
            {
                self.builds += 1;
            }
        }
        let h = self.handles.as_ref()?;
        let mouse = (g.mx, g.my);
        // Preserve the original nearest-silhouette test and draw order,
        // including its early return, every single frame.
        let hit = active.then(|| h.pick(camera, mouse)).flatten();
        let hot = hit.and_then(|p| p.axis);
        let slot = hot.map_or(0, |axis| axis + 1);
        let [x, y, c, s] = g.tr.bits();
        let canvas = [x, y, c, s, g.scale.to_bits()];
        if self.canvas != Some(canvas) {
            self.canvas = Some(canvas);
            self.ready.fill(false);
        }
        if self.ready[slot] {
            g.f.vertices.extend_from_slice(&self.spans[slot]);
        } else {
            let begin = g.f.vertices.len();
            h.draw_pieces(camera, g, hot);
            // Do not copy/allocate a retained span during continuous
            // camera motion. Warm only a repeated exact member key.
            if same {
                let span = &mut self.spans[slot];
                span.clear();
                let visible = &g.f.vertices[begin..];
                span.reserve_exact(visible.len());
                span.extend_from_slice(visible);
                self.ready[slot] = true;
                #[cfg(test)]
                {
                    self.span_builds += 1;
                }
            }
        }
        h.start_hit(camera, g, mouse, hit)
    }
}

#[derive(Clone, Copy)]
pub(in crate::editor) struct Drag {
    pub(super) axis: usize,
    unit: f64,
    pub(super) phase: f64,
    start: Point,
    motion: Motion,
}
#[derive(Clone, Copy)]
enum Motion {
    Slide {
        slope: Point,
        depth: f64,
        initial: f64,
    },
    Turn {
        center: Vec3,
        normal: Vec3,
        ray: Vec3,
        focal: f64,
        radial: Vec3,
    },
    Linear(Point),
}

impl Handles {
    fn begin(&self, camera: &Camera, start: Point, axis: usize, grab: Vec3) -> Drag {
        let center = self.origin;
        let [u, v] = self.axes[axis];
        let scale = camera.view_scale(center.z);
        let (x, y) = camera.screen(center);
        let tangent = |d: Vec3| {
            (
                (scale * (d.x - center.x * d.z / center.z)) as f32,
                (-scale * (d.y - center.y * d.z / center.z)) as f32,
            )
        };
        let motion = if v == Vec3::ZERO {
            let (a, b) = tangent(u);
            let len2 = a * a + b * b;
            if len2 < (0.16 * scale as f32).powi(2) {
                // End-on, upward motion pulls the near grip toward the eye.
                Motion::Linear((0., (100. / scale * u.z.signum()) as f32))
            } else {
                let slope = (a / len2, b / len2);
                let initial = f64::from((start.0 - x) * slope.0 + (start.1 - y) * slope.1);
                Motion::Slide {
                    slope,
                    depth: u.z / center.z,
                    initial,
                }
            }
        } else {
            let normal = u.cross(v).normalized();
            let ray = camera.view_vector(camera.ray(start.0, start.1).1);
            if normal.dot(ray).abs() > 0.14 {
                let radial = ray * (center.dot(normal) / ray.dot(normal)) - center;
                Motion::Turn {
                    center,
                    normal,
                    ray,
                    focal: camera.view_scale(1.),
                    radial,
                }
            } else {
                // Nearly edge-on rings have an ill-conditioned plane hit.
                // Pull along the visible tangent at the grabbed depth.
                let d = normal.cross(grab - center);
                let (a, b) = tangent(d);
                let radius = (scale * d.len()) as f32;
                let speed = 1_f32.to_degrees() / radius;
                let length = a.hypot(b);
                if length < radius * 0.08 {
                    Motion::Linear((0., -speed))
                } else {
                    Motion::Linear((a * speed / length, b * speed / length))
                }
            }
        };
        let r = grab - center;
        Drag {
            axis,
            start,
            motion,
            unit: self.unit,
            phase: r.dot(v).atan2(r.dot(u)),
        }
    }
}

impl Drag {
    pub(super) fn units(self, cursor: Point) -> f32 {
        let dx = cursor.0 - self.start.0;
        let dy = cursor.1 - self.start.1;
        match self.motion {
            Motion::Linear((a, b)) => dx * a + dy * b,
            Motion::Slide {
                slope: (a, b),
                depth,
                initial,
            } => {
                // Invert the perspective divide along the selected axis.
                let metres = |p: f64| p / (1. - p * depth).max(0.01);
                ((metres(initial + f64::from(a * dx + b * dy)) - metres(initial)) * 100.) as f32
            }
            Motion::Turn {
                center,
                normal,
                ray,
                focal,
                radial,
            } => {
                let d = ray + Vec3::new(dx.into(), -f64::from(dy), 0.) * focal.recip();
                // Scale the plane intersection by a positive factor, keeping
                // the angle finite even at the vanishing line of the plane.
                let offset = center.dot(normal);
                let to = (d * offset - center * d.dot(normal)) * offset.signum();
                normal
                    .dot(radial.cross(to))
                    .atan2(radial.dot(to))
                    .to_degrees() as f32
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(part: Instance, tool: Tool) -> HandleFrame {
        HandleFrame {
            tool,
            origin: part.center(),
            basis: Axes::Relative.basis(part, false),
        }
    }

    fn camera(report: &Report, yaw: f64, elevation: f64, zoom: f32) -> Camera {
        let mut orbit = spatial::Orbit::bay();
        orbit.yaw = yaw;
        orbit.elevation = elevation;
        orbit.zoom = zoom;
        BayView::assembly(report.size).camera(rect(0., TOP, 1340., 850. - TOP - FOOT), &orbit)
    }

    fn grips(tool: &Handles) -> impl Iterator<Item = (usize, Ball)> + '_ {
        tool.pieces.iter().filter_map(|p| match (p.axis, p.shape) {
            (Some(i), Shape::Grip(ball)) => Some((i, ball)),
            _ => None,
        })
    }

    fn civilian_member(report: &Report) -> Instance {
        report
            .instances()
            .iter()
            .copied()
            .find(|v| {
                let spec = v.part.spec();
                v.index > 0
                    && spec.model.is_empty()
                    && spec.ejection_energy == 0.
                    && spec.beam_energy == 0.
                    && spec.burst_energy == 0.
            })
            .expect("stock civilian member")
    }

    #[test]
    fn exact_neutral_cache_preserves_gizmo_shading_pick_and_drag() {
        use crate::platform::{Frame, test_input};
        fn bits(v: &crate::platform::Vertex) -> [u32; 3] {
            [v.x.to_bits(), v.y.to_bits(), v.color]
        }
        let report = Craft::default().check();
        let mut part = civilian_member(&report);
        let mut cache = Cache::default();
        let mut a = Frame::default();
        let mut b = Frame::default();
        let mut input = test_input();
        input.pressed = true;
        input.down = true;
        for tool in [Tool::Translate, Tool::Rotate] {
            for (yaw, elevation, zoom, scale) in [
                (0.95, 0.44, 1., 1.2),
                (0., 0., 2., 1.),
                (0.95, -0.1, 1., 1.2),
            ] {
                part.pose.rotation[0] += 1;
                let cam = camera(&report, yaw, elevation, zoom);
                let original = Handles::new(&cam, frame(part, tool), None).unwrap();
                let mut pointers = vec![((0., 0.), false), (cam.screen(original.origin), true)];
                pointers.extend(grips(&original).map(|(_, ball)| (ball.p, true)));
                let before = cache.builds;
                let before_spans = cache.span_builds;
                for _ in 0..3 {
                    for &(mouse, active) in &pointers {
                        a.vertices.clear();
                        b.vertices.clear();
                        let mut fresh = Canvas::new(&mut a, &input);
                        let mut retained = Canvas::new(&mut b, &input);
                        for g in [&mut fresh, &mut retained] {
                            (g.mx, g.my) = mouse;
                            g.scale = scale;
                            g.tr = if scale == 1. {
                                Transform::new(-0., 3., 0.15, 1.)
                            } else {
                                Transform::ID
                            };
                        }
                        let expected = original.show(&cam, &mut fresh, active, None);
                        let actual =
                            cache.show(&cam, &mut retained, part, frame(part, tool), active, None);
                        assert!(
                            fresh.f.vertices.iter().map(bits).eq(retained
                                .f
                                .vertices
                                .iter()
                                .map(bits))
                        );
                        assert_eq!(expected.map(|d| d.axis), actual.map(|d| d.axis));
                        if let (Some(x), Some(y)) = (expected, actual) {
                            for p in [
                                mouse,
                                (mouse.0 + 17.25, mouse.1 - 8.7),
                                (mouse.0 - 3.5, mouse.1 + 25.),
                            ] {
                                assert_eq!(x.units(p).to_bits(), y.units(p).to_bits());
                            }
                            // An actual held state stays on the original
                            // draw/pick path, even after neutral warming.
                            fresh.f.vertices.clear();
                            retained.f.vertices.clear();
                            let held = Handles::new(&cam, frame(part, tool), Some(x)).unwrap();
                            let old = held.show(&cam, &mut fresh, active, Some(x));
                            let new = cache.show(
                                &cam,
                                &mut retained,
                                part,
                                frame(part, tool),
                                active,
                                Some(x),
                            );
                            assert!(
                                fresh.f.vertices.iter().map(bits).eq(retained
                                    .f
                                    .vertices
                                    .iter()
                                    .map(bits))
                            );
                            assert_eq!(old.map(|d| d.axis), new.map(|d| d.axis));
                        }
                    }
                }
                assert_eq!(cache.builds, before + 1);
                assert!((2..=4).contains(&(cache.span_builds - before_spans)));
                assert!(cache.ready.iter().filter(|&&v| v).count() > 1);
            }
        }
    }

    #[test]
    #[ignore = "release actual construction gizmo callback diagnostic"]
    fn civilian_gizmo_frames() {
        use crate::{
            Game,
            platform::{Frame, test_input},
            thread_clock::thread_ns,
            ui_scale::UiScale,
        };
        use std::{
            hash::{Hash, Hasher},
            hint::black_box,
            time::Instant,
        };
        let force_fresh = std::env::var_os("ASTRAL_EDITOR_GIZMO_FRESH").is_some();
        let profile = std::env::var_os("ASTRAL_EDITOR_GIZMO_PROFILE").is_some();
        let only = std::env::var("ASTRAL_EDITOR_GIZMO_CASE").ok();
        let samples = if profile { 3000 } else { 360 };
        for name in [
            "stock-control",
            "vab-rotate-idle",
            "vab-rotate-hover",
            "hangar-rotate-hover",
            "vab-translate-hover",
            "vab-rotate-orbit",
        ] {
            if only.as_deref().is_some_and(|v| v != name) {
                continue;
            }
            let mut game = Game {
                ui_scale: UiScale::MAX,
                ..Game::default()
            };
            if name.starts_with("hangar") {
                game.open_bench(true);
            }
            game.editor.handle_cache.force_fresh = force_fresh;
            let v = civilian_member(&game.editor.report);
            let original = game.editor.craft.encode();
            let mut frame = Frame::default();
            let mut input = test_input();
            let tool = if name.contains("translate") {
                Tool::Translate
            } else {
                Tool::Rotate
            };
            if name != "stock-control" {
                // Set up the selected stock member, then activate the real
                // editor tool through its normal keyboard path.
                game.editor.selected = Some(v.index);
                input.hits[if tool == Tool::Translate { b'T' } else { b'G' } as usize] = 1;
                frame.thumbnails.begin();
                game.render(&input, &mut frame);
                frame.thumbnails.finish();
                input.hits.fill(0);
                assert!(game.editor.tools.tool == tool);
            }
            let (scale, bay) = {
                let g = Canvas::new(&mut frame, &input);
                (g.scale, rect(0., TOP, g.w, g.h - TOP - FOOT))
            };
            let cam = game.editor.view.camera(bay, &game.editor.orbit);
            let handles = Handles::new(&cam, game.editor.handle_frame(v), None).unwrap();
            let work = rect(LEFT, bay.y, bay.w - LEFT - RIGHT, bay.h);
            let positions: Vec<_> = grips(&handles)
                .map(|(_, ball)| ball.p)
                .filter(|p| {
                    work.has(p.0, p.1)
                        && !Tools::bounds().has(p.0, p.1)
                        && handles.pick(&cam, *p).and_then(|hit| hit.axis).is_some()
                })
                .collect();
            if name.contains("hover") {
                assert!(!positions.is_empty());
            }
            let initial_projection = cam.projection_bits();
            let mut digest = std::hash::DefaultHasher::new();
            let mut vertices = 0;
            let mut mouse = 0;
            for i in 0..24 + samples {
                if name.contains("hover") {
                    let p = positions[(i / 8) % positions.len()];
                    (input.mx, input.my) = (p.0 * scale, p.1 * scale);
                } else if name.contains("orbit") {
                    input.right_down = true;
                    input.right_pressed = i == 0;
                    (input.mx, input.my) = (
                        input.width * 0.5 + (i as f32 * 0.2).sin() * 55.,
                        input.height * 0.5 + (i as f32 * 0.17).cos() * 23.,
                    );
                } else {
                    (input.mx, input.my) = (0., 0.);
                }
                let wall = Instant::now();
                let start = thread_ns();
                frame.vertices.clear();
                frame.thumbnails.begin();
                game.render(&input, &mut frame);
                frame.thumbnails.finish();
                black_box(&frame);
                let cpu = thread_ns() - start;
                let elapsed = wall.elapsed().as_nanos();
                if i >= 24 && !profile {
                    frame.scene.map(f32::to_bits).hash(&mut digest);
                    for v in &frame.vertices {
                        [v.x.to_bits(), v.y.to_bits(), v.color].hash(&mut digest);
                    }
                    for t in &frame.texts[..frame.active_labels] {
                        [
                            t.x.to_bits(),
                            t.y.to_bits(),
                            t.size.to_bits(),
                            t.color,
                            t.font,
                        ]
                        .hash(&mut digest);
                        t.text.hash(&mut digest);
                    }
                    for t in &frame.thumbnails.draws {
                        [
                            t.x.to_bits(),
                            t.y.to_bits(),
                            t.size.to_bits(),
                            t.before,
                            t.page,
                        ]
                        .hash(&mut digest);
                    }
                    frame.model.revision.hash(&mut digest);
                    frame.thumbnails.revision.hash(&mut digest);
                    vertices += frame.vertices.len();
                    mouse += usize::from(input.mx != 0.);
                    println!("gizmo,{name},{},{cpu},{elapsed}", i - 24);
                }
            }
            assert_eq!(game.editor.craft.encode(), original);
            assert!(game.editor.handle.is_none());
            if !force_fresh && name.contains("hover") {
                assert!(game.editor.handle_cache.ready[1..].iter().any(|&v| v));
            }
            if name.contains("orbit") {
                assert!(
                    game.editor
                        .view
                        .camera(bay, &game.editor.orbit)
                        .projection_bits()
                        != initial_projection
                );
            }
            println!(
                "gizmo-end,{name},{samples},{vertices},{mouse},{:016x}",
                digest.finish()
            );
        }
    }

    #[test]
    #[ignore = "native offscreen warmed construction gizmo capture"]
    fn civilian_gizmo_native_capture() {
        use crate::{Game, platform::Frame, ui_scale::UiScale};
        let path = std::env::var("ASTRAL_EDITOR_GIZMO_CAPTURE").expect("PNG path");
        let fresh = std::env::var_os("ASTRAL_EDITOR_GIZMO_FRESH").is_some();
        let mut game = Game {
            ui_scale: UiScale::MAX,
            ..Game::default()
        };
        if std::env::var_os("ASTRAL_EDITOR_GIZMO_HANGAR").is_some() {
            game.open_bench(true);
        }
        let v = civilian_member(&game.editor.report);
        game.editor.selected = Some(v.index);
        game.editor.handle_cache.force_fresh = fresh;
        game.editor.tools.tool = Tool::Rotate;
        if std::env::var_os("ASTRAL_EDITOR_GIZMO_ABSOLUTE").is_some() {
            game.editor.tools.axes = Axes::Absolute;
        }
        let mut warm = Frame::default();
        let mut warmed = false;
        assert!(crate::platform::screenshot(
            &path,
            1440,
            900,
            |input, frame| {
                let mut input = input.clone();
                input.dt = 1. / 60.;
                input.hits[b'G' as usize] = 1;
                let scale = (input.width / 1340.)
                    .min(input.height / 850.)
                    .clamp(0.25, 1.7)
                    * UiScale::MAX.factor();
                let bay = rect(
                    0.,
                    TOP,
                    input.width / scale,
                    input.height / scale - TOP - FOOT,
                );
                let camera = game.editor.view.camera(bay, &game.editor.orbit);
                let handles = Handles::new(&camera, game.editor.handle_frame(v), None).unwrap();
                let work = rect(LEFT, bay.y, bay.w - LEFT - RIGHT, bay.h);
                let p = grips(&handles)
                    .map(|(_, ball)| ball.p)
                    .find(|p| {
                        work.has(p.0, p.1)
                            && !Tools::bounds().has(p.0, p.1)
                            && handles
                                .pick(&camera, *p)
                                .and_then(|piece| piece.axis)
                                .is_some()
                    })
                    .expect("visible rotation grip");
                (input.mx, input.my) = (p.0 * scale, p.1 * scale);
                if !warmed {
                    for _ in 0..2 {
                        warm.vertices.clear();
                        warm.thumbnails.begin();
                        game.render(&input, &mut warm);
                        warm.thumbnails.finish();
                        input.hits.fill(0);
                    }
                    warmed = true;
                }
                game.render(&input, frame);
            }
        ));
        assert!(warmed);
        if !fresh {
            assert!(game.editor.handle_cache.ready[1..].iter().any(|&v| v));
        }
    }

    #[test]
    fn near_and_far_grips_project_and_drag_in_metres_on_both_copies() {
        let report = Craft::default().check();
        for zoom in [0.4, 1., 3.] {
            let cam = camera(&report, 0.95, 0.44, zoom);
            for &part in report.instances().iter().filter(|v| v.index == 8) {
                let tool = Handles::new(&cam, frame(part, Tool::Translate), None).unwrap();
                let mut count = [0; 3];
                let mut far = [0.; 3];
                for (axis, ball) in grips(&tool) {
                    assert_eq!(tool.pick(&cam, ball.p).unwrap().axis, Some(axis));
                    if count[axis] == 0 {
                        far[axis] = ball.r;
                    } else {
                        assert!(ball.r > far[axis]);
                    }
                    count[axis] += 1;
                    let direction = cam.view_vector(vector(part.mount_direction(UNIT[axis])));
                    let drag = tool.begin(&cam, ball.p, axis, ball.view);
                    for metres in [-1.25, 2.4] {
                        let end = cam.screen(ball.view + direction * metres);
                        assert!((drag.units(end) - 100. * metres as f32).abs() < 0.005);
                    }
                }
                assert_eq!(count, [2; 3]);
            }
        }
    }

    #[test]
    fn rings_follow_part_axes_and_recover_signed_angles() {
        let report = Craft::default().check();
        // Keep the sight line out of all three tilted ring planes. The
        // edge-on fallback has separate linear-motion coverage below.
        let cam = camera(&report, 0.5, 0.44, 1.);
        let mut part = report.instances()[6];
        part.pose.rotation = [24, -15, 8];
        let tool = Handles::new(&cam, frame(part, Tool::Rotate), None).unwrap();
        for (axis, ball) in grips(&tool) {
            assert_eq!(tool.pick(&cam, ball.p).unwrap().axis, Some(axis));
            let drag = tool.begin(&cam, ball.p, axis, ball.view);
            assert!(matches!(drag.motion, Motion::Turn { .. }), "edge on {axis}");
            for angle in [-52_i16, 30, 125] {
                let mut rotated = frame(part, Tool::Rotate);
                let normal = vector(rotated.basis[axis]).normalized();
                rotated.basis = rotated.basis.map(|v| {
                    let r = vector(v).rotated(normal, f64::from(angle).to_radians());
                    [r.x as f32, r.y as f32, r.z as f32]
                });
                let preview = Handles::new(&cam, rotated, Some(drag)).unwrap();
                let (_, moved) = grips(&preview).find(|(i, _)| *i == axis).unwrap();
                assert!((drag.units(moved.p) - f32::from(angle)).abs() < 0.002);
            }
        }
    }

    #[test]
    fn end_on_grips_win_over_the_hub_and_edge_on_rings_remain_draggable() {
        let report = Craft::default().check();
        let cam = camera(&report, 0., 0., 1.);
        let mut part = report.instances()[1];
        // Seat the pivot precisely on the optical axis.
        part.depth = (report.size.axial - part.height()) * 0.5;
        let tool = Handles::new(&cam, frame(part, Tool::Translate), None).unwrap();
        let cursor = cam.screen(tool.origin);
        let hit = tool.pick(&cam, cursor).unwrap();
        assert_eq!(hit.axis, Some(2));
        assert!(hit.center().z < tool.origin.z);
        let drag = tool.begin(&cam, cursor, 2, hit.center());
        assert!(drag.units((cursor.0, cursor.1 - 32.)) > 0.);
        let rings = Handles::new(&cam, frame(part, Tool::Rotate), None).unwrap();
        for (axis, ball) in grips(&rings).filter(|(i, _)| *i != 2) {
            let drag = rings.begin(&cam, ball.p, axis, ball.view);
            let amount = drag.units((ball.p.0 + 25., ball.p.1 + 25.));
            assert!(amount.is_finite() && amount.abs() > 1.);
        }
    }
}
