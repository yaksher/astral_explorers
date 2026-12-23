//! A perspective orbit camera. Fit in *world* coordinates so dragging never
//! changes the pivot or magnification. Keep all large distances in f64.
use super::*;
use crate::view_bytes::{Input, Output};
use std::f64::consts::{PI, TAU};
#[path = "map_curve.rs"]
mod curve;
pub(super) use curve::CurvePoint;

// A 20 Tm eye distance shows roughly 18 Tm in the chart's vertical span.
// Clamp the *distance*, so zooming from a tiny ascent arc gets the same reach
// as zooming from the whole Vale system.
const MAX_DISTANCE: f64 = 20e12;

fn system_extent() -> f64 {
    Body::Solis
        .children()
        .iter()
        .map(|b| b.orbit_radius() + b.radius())
        .fold(0., f64::max)
}

#[derive(Clone, Copy)]
struct Framing {
    center: Vec3,
    radius: f64,
}

impl Framing {
    fn measure(
        focus: Focus,
        frame: Reference,
        flight: &Flight,
        path: &[Vec3],
        closed: bool,
    ) -> Self {
        let ship = frame.position(flight.sample());
        let primary = frame.center(flight.body);
        if focus == Focus::Node
            && let Some(node) = frame.node
        {
            return Self {
                center: frame.center(node.body),
                radius: 1.7 * node.local_radius().max(500.),
            };
        }
        if focus == Focus::System {
            return Self {
                center: frame.center(Body::Solis),
                radius: system_extent(),
            };
        }
        if focus == Focus::Craft {
            return Self {
                center: ship,
                radius: 1.65 * flight.body.radius(),
            };
        }
        if let Focus::Body(body) = focus {
            return Self {
                center: frame.center(body),
                radius: body.radius() * 1.25,
            };
        }
        if path.is_empty() {
            return Self {
                center: primary,
                radius: flight.body.radius().max((ship - primary).len()),
            };
        }
        if closed && let Some((center, radius)) = flight.orbit_bounds() {
            return Self {
                center: primary + center,
                radius,
            };
        }

        // Short ballistic paths must be usable even if they span a few km.
        // A transfer also includes the future SOI, independent of today's moon.
        let (mut lo, mut hi) = (ship, ship);
        let mut include = |v: Vec3, r: f64| {
            lo = Vec3::new(lo.x.min(v.x - r), lo.y.min(v.y - r), lo.z.min(v.z - r));
            hi = Vec3::new(hi.x.max(v.x + r), hi.y.max(v.y + r), hi.z.max(v.z + r));
        };
        if let Some((entry, soi)) = frame.entry {
            include(primary, flight.body.radius());
            include(entry, soi);
        } else if flight.body.atmosphere() == 0. {
            let radius = flight.body.radius();
            let t = (flight.altitude() / (3. * radius)).clamp(0., 1.).powi(2);
            include(ship.normalized() * (radius * (1. - t)), radius * t);
        }
        for &position in path {
            include(position, 0.);
        }
        let center = (lo + hi) * 0.5;
        let mut radius = (ship - center).len().max(500.);
        for &position in path {
            radius = radius.max((position - center).len());
        }
        if let Some((entry, soi)) = frame.entry {
            radius = radius
                .max((entry - center).len() + soi)
                .max((primary - center).len() + flight.body.radius());
        } else if flight.body.atmosphere() == 0. {
            radius = radius.max((hi - lo).len() * 0.455);
        }
        Self { center, radius }
    }
}

pub(crate) struct MapCamera {
    angle: f64,
    tilt: f64,
    zoom: f64,
    drag: Option<(Point, bool)>,
    fixed: Option<Framing>,
    last: Option<Framing>,
    editing: bool,
    body: Body,
}
impl Default for MapCamera {
    fn default() -> Self {
        Self {
            angle: 0.,
            tilt: 0.36,
            zoom: 1.,
            drag: None,
            fixed: None,
            last: None,
            editing: false,
            body: Body::Vale,
        }
    }
}
impl MapCamera {
    pub(crate) fn set_view(&mut self, angle: f64, tilt: f64, zoom: f64) {
        self.angle = angle.to_radians().rem_euclid(TAU);
        self.tilt = tilt.clamp(0., 180.).to_radians();
        self.zoom = zoom.clamp(0., 48.);
    }
    pub(super) fn release_focus(&mut self) {
        self.fixed = None;
        self.last = None;
        self.zoom = 1.;
        self.drag = None;
    }
    pub(super) fn magnify(&mut self, factor: f64) {
        self.zoom = (self.zoom * factor).clamp(0., 48.);
    }
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub(crate) fn cancel_drag(&mut self) {
        self.drag = None;
        self.editing = false;
    }
    pub(super) fn navigate(&mut self, g: &Canvas, area: Rect, captured: bool) {
        let i = g.i;
        self.editing = captured && i.down;
        if g.over(area) && !captured {
            self.magnify((i.scroll as f64 * 0.108).clamp(-1.5, 1.5).exp());
            if i.pressed || i.right_pressed {
                self.drag = Some(((g.mx, g.my), i.right_pressed));
            }
        }
        if let Some(((x, y), right)) = self.drag {
            if if right { i.right_down } else { i.down } {
                let speed = 3.2 / area.h as f64;
                self.angle = (self.angle + f64::from(g.mx - x) * speed).rem_euclid(TAU);
                self.tilt = (self.tilt + f64::from(g.my - y) * speed).clamp(0., PI);
                self.drag = Some(((g.mx, g.my), right));
            } else {
                self.drag = None;
            }
        }
    }

    pub(super) fn view(
        &mut self,
        area: Rect,
        focus: Focus,
        frame: Reference,
        f: &Flight,
        path: &[Vec3],
        closed: bool,
    ) -> Projection {
        if self.body != f.body {
            self.body = f.body;
            if !matches!(focus, Focus::System | Focus::Body(_)) && self.last.is_some() {
                self.release_focus();
            }
        }
        // Lock a fitted path while the pilot inspects or edits it. A tracked
        // object always supplies a fresh pivot, including during a burn.
        let tracking = matches!(focus, Focus::Craft | Focus::Body(_));
        let framing = if tracking {
            Framing::measure(focus, frame, f, path, closed)
        } else {
            self.fixed
                .or(if self.editing { self.last } else { None })
                .unwrap_or_else(|| Framing::measure(focus, frame, f, path, closed))
        };
        self.last = Some(framing);
        let focal = 1.13 * f64::from(area.h);
        let half = 0.5 * f64::from((area.w - 92.).min(area.h - 70.));
        let distance = framing.radius * (focal / half).hypot(1.);
        self.zoom = self.zoom.max((distance / MAX_DISTANCE).min(1.));
        if !tracking && focus != Focus::Node && (self.drag.is_some() || self.zoom != 1.) {
            self.fixed = Some(framing);
        }
        let (a, b) = self.angle.sin_cos();
        let (s, c) = self.tilt.sin_cos();
        let right = Vec3::new(b, a, 0.);
        let up = Vec3::new(-a * c, b * c, -s);
        let forward = up.cross(right);
        // Zoom out by dollying. Magnify locally with the lens so a large
        // zoom cannot drive the eye through the primary at the pivot.
        let lens = self.zoom.max(1.);
        let target = if focus == Focus::Node
            && let Some(node) = frame.node
        {
            framing.center + (frame.position(node) - framing.center) * (1. - 1. / lens)
        } else if focus == Focus::Path && lens > 1. {
            framing.center + (frame.position(f.sample()) - framing.center) * (1. - 1. / lens)
        } else {
            framing.center
        };
        let depth = distance / self.zoom.min(1.);
        let scale = focal * lens / depth;
        // Do not collapse the ship into a body marker if the trajectory
        // itself remains resolved, even on an interplanetary escape.
        let compact = |center: Vec3, limit: f64| {
            std::iter::once(frame.position(f.sample()))
                .chain(path.iter().copied())
                .all(|p| {
                    let v = p - center;
                    v.dot(v) * scale * scale < limit * limit
                })
        };
        let overview = system_extent() * scale < 20. && compact(frame.center(Body::Solis), 20.);
        let show_paths =
            !overview && (f.body.radius() * scale >= 8. || !compact(frame.center(f.body), 8.));
        Projection {
            origin: frame.origin,
            right,
            up,
            forward,
            eye: target - forward * depth,
            near: depth * 0.0001,
            focal: focal * lens,
            lens,
            center: (area.cx(), area.cy()),
            scale,
            overview,
            show_paths,
        }
    }
}

pub(super) struct Projection {
    pub origin: Origin,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    eye: Vec3,
    focal: f64,
    lens: f64,
    pub(super) near: f64,
    center: Point,
    pub(super) scale: f64,
    overview: bool,
    pub(super) show_paths: bool,
}
impl Projection {
    /// Beyond the outermost orbit, draw and hit-test the system as one object.
    pub(super) fn overview(&self) -> bool {
        self.overview
    }
    /// The orbits are now sub-symbol. Measure ranges in the screen-parallel
    /// plane through the star. These are ruler ticks, independent of orbital tilt.
    pub(super) fn draw_overview(&self, g: &mut Canvas, star: Vec3) -> bool {
        let v = self.view_point(star);
        if v.z < self.near {
            return false;
        }
        let (x, y) = self.screen(v);
        let scale = self.view_scale(v.z);
        let step = scale_length(scale);
        for i in 1..=6 {
            let distance = step * f64::from(i);
            let r = (distance * scale) as f32;
            let strength = (1. - r / (g.h * 0.52)).clamp(0., 1.);
            if strength == 0. {
                break;
            }
            let line = alpha(BLUE, (80. * strength) as u8);
            g.ring(x, y, r, 0.85, line);
            for j in 0..24 {
                let (s, c) = (std::f32::consts::TAU * j as f32 / 24.).sin_cos();
                let p = |r| (x + c * r, y + s * r);
                g.line(p(r - 3.), p(r + 3.), 1., line);
            }
            if strength > 0.24 && (step * scale >= 76. || i % 2 == 0) {
                let (value, unit) = distance_units(step);
                let length = value * f64::from(i);
                g.rounded(rect(x + r - 34., y - 10., 68., 20.), 4., DARK);
                g.center(
                    x + r,
                    y - 7.,
                    12.,
                    MUTED,
                    MONO,
                    format_args!("{length:.0} {unit}"),
                );
            }
        }
        let target = rect(x - 50., y - 16., 100., 58.);
        let color = if g.over(target) { GOLD } else { ORBIT };
        g.circle(x, y, 14., DARK);
        g.ring(x, y, 11., 1.6, color);
        g.circle(x, y, 5., color);
        g.rounded(rect(x - 50., y + 20., 100., 22.), 4., DARK);
        g.center(x, y + 23., 13., color, BOLD, "SOLIS");
        g.clicked(target)
    }
    pub(super) fn view_point(&self, p: Vec3) -> Vec3 {
        self.view_vector(p - self.eye)
    }
    pub(super) fn view_vector(&self, d: Vec3) -> Vec3 {
        Vec3::new(d.dot(self.right), d.dot(self.up), d.dot(self.forward))
    }
    pub(super) fn submit(&self, g: &mut Canvas, frame: Reference, flight: &Flight) {
        let time = flight.time;
        let view = crate::landscape::View {
            axes: [self.right, self.up, self.forward],
            // The chart pivot leaves room for the instruments. Include the
            // longer side of each axis in the symmetric culling frustum.
            size: [
                2. * f64::from(self.center.0.max(g.w - self.center.0)),
                2. * f64::from(self.center.1.max(g.h - self.center.1)),
            ],
            focal: self.focal,
            map: true,
            angle: g.f.terrain_quality.radians() / self.lens,
            time,
        };
        // A one-shot capture has no later frame to finish streaming.
        if g.i.dt > 0. {
            g.f.terrain.stream_map();
        }
        g.f.terrain
            .draw_system(
                flight.terrain(),
                Body::ALL.map(|body| self.eye - frame.center(body)),
                &view,
            )
            .submit_map(&mut g.f.scene);
        let s = &mut g.f.scene;
        // Preserve the map's two reference positions for the T30 comparison
        // between flight and chart frames. Terrain covers the entire system.
        for (i, body) in [(8, Body::Vale), (12, Body::Lune)] {
            let v = self.view_point(frame.center(body));
            s[i..i + 4].copy_from_slice(&[
                v.x as f32,
                v.y as f32,
                v.z as f32,
                body.radius() as f32,
            ]);
        }
        s[16..19].copy_from_slice(&[self.center.0, self.center.1, self.focal as f32]);
        for (i, v) in [(19, self.right), (22, self.up), (25, self.forward)] {
            s[i..i + 3].copy_from_slice(&[v.x as f32, v.y as f32, v.z as f32]);
        }
    }
    pub(super) fn pick_body(&self, cursor: Point, frame: Reference) -> Option<Body> {
        let ray = Vec3::new(
            f64::from(cursor.0 - self.center.0) / self.focal,
            f64::from(self.center.1 - cursor.1) / self.focal,
            1.,
        )
        .normalized();
        let mut nearest = None;
        let mut distance = f64::INFINITY;
        let mut marker = None;
        let mut closest = 10. * 10.;
        for body in Body::ALL {
            let center = self.view_point(frame.center(body));
            let along = center.dot(ray);
            if along < self.near {
                continue;
            }
            // Resolve overlapping marker targets by cursor distance.
            // An actual surface in front of the marker takes precedence.
            let radius = body.radius();
            if center.z >= self.near && self.resolved(body) {
                let error = distance_sq(self.screen(center), cursor);
                if error < closest {
                    closest = error;
                    marker = Some(body);
                }
            }
            let offset = center - ray * along;
            let chord = radius * radius - offset.dot(offset);
            if chord >= 0. {
                let surface = along - chord.sqrt();
                if surface < distance {
                    distance = surface;
                    nearest = Some(body);
                }
            }
        }
        nearest.or(marker)
    }

    /// Hide moons that occupy the same few pixels as their parent.
    pub(super) fn resolved(&self, body: Body) -> bool {
        body.parent()
            .is_none_or(|parent| parent == Body::Solis || body.orbit_radius() * self.scale >= 12.)
    }

    pub(super) fn screen(&self, v: Vec3) -> Point {
        let k = self.focal / v.z;
        (
            self.center.0 + (k * v.x) as f32,
            self.center.1 - (k * v.y) as f32,
        )
    }
    pub(super) fn project(&self, p: Vec3) -> Option<Point> {
        let v = self.view_point(p);
        (v.z >= self.near).then(|| self.screen(v))
    }
    /// Split a chord at each apparent limb before classifying its pieces.
    /// A single long chord can cross a distant moon with both ends in view.
    pub(super) fn orbit_segment(
        &self,
        g: &mut Canvas,
        bodies: &[(Vec3, f64)],
        from: Vec3,
        to: Vec3,
        mut draw: impl FnMut(&mut Canvas, Point, Point, bool),
    ) {
        let delta = to - from;
        let mut cuts = [1.; 2 * Body::ALL.len() + 1]; // two tangencies per body and the end
        let mut n = 0;
        for &(center, radius) in bodies {
            let r2 = radius * radius;
            let plane = center.dot(center) - r2;
            if plane <= 0. || from.dot(center).max(to.dot(center)) <= plane {
                continue;
            }
            // A ray through p = from + t * delta is tangent when
            // |p x center|^2 = radius^2 |p|^2. Solve in camera-space f64.
            let u = from.cross(center);
            let v = delta.cross(center);
            let a = v.dot(v) - r2 * delta.dot(delta);
            let b = u.dot(v) - r2 * from.dot(delta);
            let c = u.dot(u) - r2 * from.dot(from);
            let disc = b * b - a * c;
            if disc <= 0. {
                continue;
            }
            let q = -b - disc.sqrt().copysign(b);
            for t in [q / a, c / q] {
                if t > 0. && t < 1. {
                    cuts[n] = t;
                    n += 1;
                }
            }
        }
        cuts[..n].sort_unstable_by(f64::total_cmp);
        let mut start = from;
        for &t in &cuts[..=n] {
            let end = if t == 1. { to } else { from + delta * t };
            if let Some((a, b)) = self.segment(g, start, end) {
                draw(g, a, b, self.occluded((start + end) * 0.5, bodies));
            }
            start = end;
        }
    }

    /// Limit the sight line to the distance between the eye and the arc.
    pub(super) fn occluded(&self, mid: Vec3, bodies: &[(Vec3, f64)]) -> bool {
        let length2 = mid.dot(mid);
        bodies.iter().any(|&(center, r)| {
            let t = mid.dot(center);
            if t <= 0. || t >= length2 || center.dot(center) <= r * r {
                return false;
            }
            let d = center - mid * (t / length2);
            d.dot(d) < r * r
        })
    }
    pub(super) fn radius(&self, p: Vec3, r: f64) -> f32 {
        (self.view_scale(self.view_point(p).z.max(self.near)) * r) as f32
    }
    pub(super) fn view_scale(&self, depth: f64) -> f64 {
        self.focal / depth
    }
    /// Clip in camera space before dividing by depth. Never connect endpoints
    /// across the eye plane or emit an enormous, inverted screen-space line.
    pub(super) fn segment(&self, g: &Canvas, mut a: Vec3, mut b: Vec3) -> Option<(Point, Point)> {
        let n = self.near;
        if a.z < n && b.z < n {
            return None;
        }
        if a.z < n {
            a = a + (b - a) * ((n - a.z) / (b.z - a.z));
            a.z = n;
        }
        if b.z < n {
            b = b + (a - b) * ((n - b.z) / (a.z - b.z));
            b.z = n;
        }
        let mut u = self.screen(a);
        let mut v = self.screen(b);
        let (mut low, mut high) = (0_f32, 1_f32);
        for (x, y, limit) in [(u.0, v.0, g.w), (u.1, v.1, g.h)] {
            if x.min(y) > limit + 6. || x.max(y) < -6. {
                return None;
            }
            if x.min(y) < -6. || x.max(y) > limit + 6. {
                let t = (-6. - x) / (y - x);
                let k = (limit + 6. - x) / (y - x);
                low = low.max(t.min(k));
                high = high.min(t.max(k));
            }
        }
        if low >= high {
            return None;
        }
        let dx = v.0 - u.0;
        let dy = v.1 - u.1;
        v = (u.0 + dx * high, u.1 + dy * high);
        u = (u.0 + dx * low, u.1 + dy * low);
        Some((u, v))
    }
    /// Draw the tangency circle on a sphere, which projects to an ellipse
    /// off the principal axis. The dashed boundary follows the same lens.
    pub(super) fn sphere_outline(&self, g: &mut Canvas, world: Vec3, radius: f64, dashed: bool) {
        let c = self.view_point(world);
        let d = c.len();
        if d <= radius || c.z + radius < self.near {
            return;
        }
        let n = c * (1. / d);
        let s = radius / d;
        let center = c * (1. - s * s);
        let a = n
            .cross(if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X })
            .normalized()
            * (radius * (1. - s * s).sqrt());
        let b = n.cross(a);
        let dashes = dashed.then(|| ((self.focal * s * 0.54) as usize).clamp(24, 160));
        self.circle(
            rect(0., 0., g.w, g.h),
            center,
            [a, b],
            dashes,
            |from, to| {
                if let Some((u, v)) = self.segment(g, from.p, to.p) {
                    g.line(u, v, 0.95, if dashed { alpha(PATCH, 105) } else { PATCH });
                }
            },
        );
    }
}

impl MapCamera {
    pub(super) fn save_pose(&self, out: &mut Output) {
        out.number(self.angle);
        out.number(self.tilt);
        out.number(self.zoom);
        out.body(self.body);
        out.optional(self.fixed, |out, pivot| {
            out.vector(pivot.center);
            out.number(pivot.radius);
        });
    }
    pub(super) fn load_pose(input: &mut Input<'_>) -> Option<Self> {
        let angle = input.number(0., TAU)?;
        let tilt = input.number(0., PI)?;
        let zoom = input.number(0., 48.)?;
        let body = input.body()?;
        let fixed = input.optional(|v| {
            Some(Framing {
                center: v.vector(1e23)?,
                radius: v.number(1., 1e23)?,
            })
        })?;
        Some(Self {
            angle,
            tilt,
            zoom,
            body,
            fixed,
            last: fixed,
            ..Self::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::{
        craft::Craft,
        flight::{LUNE_G, lune_vel},
    };

    #[test]
    fn solar_scale_from_local_and_system_framing() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let area = rect(210., 105., 925., 500.);
        for focus in [
            Focus::Craft,
            Focus::Path,
            Focus::Body(Body::Vale),
            Focus::Body(Body::Lune),
            Focus::System,
        ] {
            let frame = Reference::new(&f, focus);
            let arc = [frame.position(f.sample()) + Vec3::X * 20.];
            let mut camera = MapCamera::default();
            camera.set_view(31., 68., 0.);
            let m = camera.view(area, focus, frame, &f, &arc, false);
            assert!(m.overview());
            let height = f64::from(area.h) / m.scale;
            assert!((17e12..18e12).contains(&height));
            let step = scale_length(m.scale);
            assert!((54.0..=135.).contains(&(step * m.scale)));
            assert_eq!(distance_units(step), (2., "Tm"));
            let p = m.project(frame.center(Body::Vale)).unwrap();
            assert!(area.has(p.0, p.1));
            // A gesture at the limit must immediately move away from it.
            camera.magnify(2.);
            let closer = camera.view(area, focus, frame, &f, &arc, false);
            assert!((closer.scale / m.scale - 2.).abs() < 1e-12);
            camera.release_focus();
            assert!(!camera.view(area, focus, frame, &f, &arc, false).overview());
        }
    }

    #[test]
    fn a_resolved_escape_stays_visible_past_lunar_scale() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let area = rect(210., 105., 925., 500.);
        let frame = Reference::new(&f, Focus::Path);
        let mut camera = MapCamera::default();
        let path = [Vec3::X * 3e9];
        let m = camera.view(area, Focus::Path, frame, &f, &path, false);
        assert!(m.scale * LUNE_ORBIT < 20.);
        assert!(!m.overview());
        assert!(
            distance_sq(
                m.project(path[0]).unwrap(),
                m.project(frame.center(Body::Vale)).unwrap()
            ) > 400.
        );
    }

    #[test]
    fn only_the_far_side_of_the_planet_is_occluded() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let frame = Reference::new(&f, Focus::Body(Body::Vale));
        let mut camera = MapCamera::default();
        let area = rect(210., 105., 925., 500.);
        for (tilt, far, near) in [(0., -1., 1.), (145., 1., -1.)] {
            camera.set_view(0., tilt, 1.);
            let m = camera.view(area, Focus::Body(Body::Vale), frame, &f, &[], false);
            let disks = [
                (m.view_point(frame.center(Body::Vale)), VALE_RADIUS),
                (m.view_point(frame.center(Body::Lune)), LUNE_RADIUS),
            ];
            let hidden = |p| m.occluded(m.view_point(p), &disks);
            assert!(hidden(Vec3::Z * (far * 690_000.)));
            assert!(!hidden(Vec3::Z * (near * 690_000.)));
            assert!(!hidden(Vec3::new(1_000_000., 0., far * 690_000.)));
        }
    }

    #[test]
    fn tilted_lunar_apsides_share_one_projected_focus() {
        // This fixture needs a coast even if the demo has solid motors.
        let mut craft = Craft::empty();
        craft
            .insert(astral_explorers::craft::Part::Capsule, 0)
            .unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.body = Body::Lune;
        f.pos = lune_pos(0.) + Vec3::Y * 300_000.;
        f.vel = lune_vel(0.)
            + Vec3::new(0.8, 0., 0.6) * (LUNE_G * LUNE_RADIUS.powi(2) * 1.13 / 300_000.).sqrt();
        f.step(100.);
        let mut path = Vec::new();
        let pins = f.preview_into(&mut path);
        for focus in [Focus::Path, Focus::Body(Body::Lune)] {
            let frame = Reference::new(&f, focus);
            let points: Vec<_> = path.iter().map(|&s| frame.position(s)).collect();
            let mut camera = MapCamera::default();
            for tilt in [0., 32., 73., 121.] {
                camera.set_view(27., tilt, 1.);
                let m = camera.view(
                    rect(210., 105., 925., 500.),
                    focus,
                    frame,
                    &f,
                    &points,
                    true,
                );
                let (x, y) = m.project(frame.center(Body::Lune)).unwrap();
                let ray = |s| {
                    let (u, v) = m.project(frame.position(s)).unwrap();
                    (u - x, v - y)
                };
                let (a, b) = ray(pins.apo.unwrap());
                let (c, d) = ray(pins.peri.unwrap());
                assert!(a * c + b * d < 0.);
                assert!((a * d - b * c).abs() / a.hypot(b) < 0.002);
            }
        }
    }
}
