//! The same camera-space primitives drive drawing, picking and dragging.
//! A single scale bound keeps the whole tool usable at extreme zoom. Each
//! vertex still has its own depth, including the sides of shafts and rings.
use super::*;
use astral_explorers::flight::Vec3;
use handle::{Ball, Perspective};
use std::f64::consts::TAU;

const UNIT: [[f32; 3]; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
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
    pub(super) fn new(
        camera: &Camera,
        part: Instance,
        tool: Tool,
        held: Option<Drag>,
    ) -> Option<Self> {
        let origin = camera.view_point(vector(part.center()));
        if origin.z <= 0.2 {
            return None;
        }
        let scale = camera.view_scale(origin.z);
        let unit = held
            .map_or((scale / 28.).clamp(0.82, 1.45) / scale, |d| d.unit)
            .min((origin.z - 0.1) / 112.);
        let view = |v| camera.view_vector(vector(v)).normalized();
        let axes = if tool == Tool::Translate {
            UNIT.map(|v| [view(part.mount_direction(v)), Vec3::ZERO])
        } else {
            // Pose applies X, Y, Z in order. Each hinge is carried by the
            // later rotations but is independent of the earlier ones.
            let mut hinge = part;
            std::array::from_fn(|axis| {
                let transform = hinge.transform();
                hinge.pose.rotation[axis] = 0;
                [1, 2].map(|step| view(transform.direction(UNIT[(axis + step) % 3])))
            })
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
        for &piece in &self.pieces {
            piece.draw(g, camera, self.origin, self.unit * 99., hot);
        }
        if !g.i.pressed {
            return None;
        }
        let piece = hit?;
        let axis = piece.axis?;
        Some(self.begin(camera, mouse, axis, piece.center()))
    }
}

#[derive(Clone, Copy)]
pub(in crate::editor) struct Drag {
    pub(super) axis: usize,
    unit: f64,
    phase: f64,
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

    #[test]
    fn near_and_far_grips_project_and_drag_in_metres_on_both_copies() {
        let report = Craft::default().check();
        for zoom in [0.4, 1., 3.] {
            let cam = camera(&report, 0.95, 0.44, zoom);
            for &part in report.instances().iter().filter(|v| v.index == 8) {
                let tool = Handles::new(&cam, part, Tool::Translate, None).unwrap();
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
    fn rings_follow_euler_hinges_and_recover_signed_angles() {
        let report = Craft::default().check();
        let cam = camera(&report, 0.95, 0.44, 1.);
        let mut part = report.instances()[6];
        part.pose.rotation = [24, -15, 8];
        let tool = Handles::new(&cam, part, Tool::Rotate, None).unwrap();
        for (axis, ball) in grips(&tool) {
            assert_eq!(tool.pick(&cam, ball.p).unwrap().axis, Some(axis));
            let drag = tool.begin(&cam, ball.p, axis, ball.view);
            for angle in [-52, 30, 125] {
                let mut turned = part;
                turned.pose.rotation[axis] += angle;
                let preview = Handles::new(&cam, turned, Tool::Rotate, Some(drag)).unwrap();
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
        let tool = Handles::new(&cam, part, Tool::Translate, None).unwrap();
        let cursor = cam.screen(tool.origin);
        let hit = tool.pick(&cam, cursor).unwrap();
        assert_eq!(hit.axis, Some(2));
        assert!(hit.center().z < tool.origin.z);
        let drag = tool.begin(&cam, cursor, 2, hit.center());
        assert!(drag.units((cursor.0, cursor.1 - 32.)) > 0.);
        let rings = Handles::new(&cam, part, Tool::Rotate, None).unwrap();
        for (axis, ball) in grips(&rings).filter(|(i, _)| *i != 2) {
            let drag = rings.begin(&cam, ball.p, axis, ball.view);
            let amount = drag.units((ball.p.0 + 25., ball.p.1 + 25.));
            assert!(amount.is_finite() && amount.abs() > 1.);
        }
    }
}
