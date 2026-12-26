//! A perspective orbit camera. Fit in *world* coordinates so dragging never
//! changes the pivot or magnification. Keep all large distances in f64.
use super::*;
use crate::free_cam::Pose;
use crate::platform;
use crate::view_bytes::{Input, Output};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
#[path = "map_curve.rs"]
mod curve;
pub(super) use curve::CurvePoint;

// Start six Earth radii back. Keep close craft inspection in metres.
const START_DISTANCE: f64 = 6. * Body::Earth.radius();
const MIN_CRAFT_DISTANCE: f64 = 20e3;
const MIN_DISTANCE: f64 = 60e3;
const MAX_DISTANCE: f64 = 8e12;
const OVERVIEW_DISTANCE: f64 = 320e12;
const PITCH_LIMIT: f64 = 1.6;
const MAX_ZOOM: f64 = START_DISTANCE / MIN_CRAFT_DISTANCE;
const MAX_FIT_ZOOM: f64 = START_DISTANCE / MIN_DISTANCE;
const ZOOM_TIME_CONSTANT: f64 = 0.075; // seconds
const MOUSE_RADIANS: f64 = 0.005;

fn system_extent() -> f64 {
    Body::Sun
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
        if focus == Focus::System {
            return Self {
                center: frame.center(Body::Sun),
                radius: system_extent(),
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

// Subtract the new target once on a focus change. Only the residual
// displacement eases out, so even a warped orbit tracks without lag.
struct Motion {
    focus: Focus,
    origin: Origin,
    pivot: Vec3,
    offset: Vec3,
    elapsed: f64,
    distance: f64,
}

impl Motion {
    fn advance(&mut self, focus: Focus, frame: Reference, pivot: Vec3, distance: f64, dt: f64) {
        if self.focus != focus {
            self.offset = self.pivot + frame.center(self.origin.body) - pivot;
            self.elapsed = 0.;
            self.focus = focus;
        }
        self.origin = frame.origin;
        self.elapsed += dt;
        // Critically damped step with a 100 ms smoothing time.
        let t = 20. * self.elapsed;
        self.pivot = if t < 26. {
            pivot + self.offset * ((1. + t) * (-t).exp())
        } else {
            pivot
        };
        // Use wall time, independent of render cadence, pause and time warp.
        self.distance = distance + (self.distance - distance) * (-dt / ZOOM_TIME_CONSTANT).exp();
        if (self.distance - distance).abs() < distance * 1e-7 {
            self.distance = distance;
        }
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
    motion: Option<Motion>,
}
impl Default for MapCamera {
    fn default() -> Self {
        Self {
            angle: 0.,
            // Prograde north is -Z. Pitch is elevation above the XY plane.
            tilt: FRAC_PI_2 + 0.5,
            zoom: 1.,
            drag: None,
            fixed: None,
            last: None,
            editing: false,
            body: Body::Earth,
            motion: None,
        }
    }
}
impl MapCamera {
    pub(crate) fn set_view(&mut self, angle: f64, tilt: f64, zoom: f64) {
        self.angle = angle.to_radians().rem_euclid(TAU);
        self.tilt = tilt.to_radians().clamp(0., PI);
        self.zoom = zoom.clamp(0., MAX_ZOOM);
        self.motion = None;
    }
    pub(super) fn release_focus(&mut self) {
        self.fixed = None;
        self.last = None;
        self.zoom = 1.;
        self.drag = None;
    }
    /// Target cycling carries the current range between unrelated frames.
    /// A new vessel gets at least half its bound orbit's semi-major axis.
    pub(super) fn track(&mut self, focus: Focus, f: &Flight) {
        let mut distance = self.motion.as_ref().map_or(START_DISTANCE, |m| m.distance);
        if focus == Focus::Craft || focus == Focus::Target {
            let sample = if focus == Focus::Target {
                f.target_sample().unwrap()
            } else {
                f.sample()
            };
            let orbit = sample.orbit();
            if let Some(apo) = orbit.apoapsis {
                distance = distance.max((apo + orbit.periapsis + 2. * sample.body.radius()) * 0.25);
            }
        }
        let (base, minimum) = Self::object_range(focus);
        self.zoom = base / distance.clamp(minimum, MAX_DISTANCE);
    }

    /// Starting and closest ranges for a tracked object, in metres.
    fn object_range(focus: Focus) -> (f64, f64) {
        match focus {
            Focus::Craft | Focus::Target => (START_DISTANCE, MIN_CRAFT_DISTANCE),
            Focus::Node(_) => (START_DISTANCE, MIN_DISTANCE),
            // The node distance floor would put even Phobos beyond its
            // normal framing range. Match angular scales on every body.
            Focus::Body(b) => (4.5 * b.radius(), 2. * b.radius()),
            Focus::Path | Focus::System => unreachable!(),
        }
    }

    pub(super) fn magnify(&mut self, factor: f64) {
        self.zoom = (self.zoom * factor).clamp(0., MAX_ZOOM);
    }
    /// Observation-only touch movement, using the same angular sensitivity
    /// and camera limits as the ordinary chart drag. No map data is edited.
    pub(super) fn touch_camera(&mut self, delta: crate::touch_gesture::Delta) {
        if delta == crate::touch_gesture::Delta::default() {
            return;
        }
        self.angle = (self.angle + f64::from(delta.orbit_x) * MOUSE_RADIANS).rem_euclid(TAU);
        self.tilt = (self.tilt + f64::from(delta.orbit_y) * MOUSE_RADIANS)
            .clamp(FRAC_PI_2 - PITCH_LIMIT, FRAC_PI_2 + PITCH_LIMIT);
        self.touch_pinch(delta.pinch);
    }
    pub(crate) fn touch_pinch(&mut self, pinch: f32) {
        self.cancel_drag();
        if pinch != 0. && pinch.is_finite() {
            self.magnify(f64::from(pinch).clamp(-10., 10.).exp());
        }
    }
    pub(crate) fn editing(&self) -> bool {
        self.editing
    }
    #[cfg(test)]
    pub(crate) fn touch_camera_values(&self) -> (f64, f64, f64) {
        (self.angle, self.tilt, self.zoom)
    }

    pub(super) fn start_right_drag(&mut self, start: Point) {
        self.drag = Some((start, true));
    }

    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub(crate) fn cancel_drag(&mut self) {
        self.drag = None;
        self.editing = false;
    }
    /// Advance an owned drag before projecting this frame. Use AppKit
    /// points, independent of UI scale and of the cursor masks used by HUDs.
    pub(super) fn orbit(&mut self, i: &platform::Input) {
        let held = |k: usize| f64::from(i.keys[k] != 0);
        let dt = f64::from(i.dt);
        let mut yaw = (held(platform::LEFT) - held(platform::RIGHT)) * dt;
        let mut pitch = (held(platform::UP) - held(platform::DOWN)) * dt;
        let zoom = f64::from(i.keys[b'=' as usize] != 0 || i.keys[b'+' as usize] != 0)
            - held(b'-' as usize);
        if zoom != 0. {
            self.magnify(1.048_f64.powf(60. * dt * zoom));
        }
        if let Some(((x, y), right)) = self.drag {
            let held = if right { i.right_down } else { i.down };
            if held && !i.right_pressed && !i.pressed {
                yaw += f64::from(i.mx - x) * MOUSE_RADIANS;
                pitch += f64::from(i.my - y) * MOUSE_RADIANS;
                self.drag = Some(((i.mx, i.my), right));
            } else {
                self.drag = None;
            }
        }
        self.angle = (self.angle + yaw).rem_euclid(TAU);
        self.tilt = (self.tilt + pitch).clamp(FRAC_PI_2 - PITCH_LIMIT, FRAC_PI_2 + PITCH_LIMIT);
    }

    /// Wait for the planner to claim handle and editor gestures before
    /// starting a drag or consuming the wheel.
    pub(super) fn navigate(&mut self, g: &Canvas, area: Rect, captured: bool) {
        let i = g.i;
        self.editing = captured && i.down;
        let viewport = rect(0., 0., g.w, g.h);
        if !captured && g.over(viewport) {
            if i.scroll != 0. {
                // Compound wheel notches so batching trackpad events cannot
                // reverse the zoom or make the camera overshoot its pivot.
                let step: f64 = if i.scroll > 0. { 0.88 } else { 1.12 };
                self.magnify(step.powf(-f64::from(i.scroll).abs().min(120.)));
            }
            if (i.pressed && i.down && g.over(area)) || (i.right_pressed && i.right_down) {
                self.drag = Some(((i.mx, i.my), i.right_pressed));
            }
        }
    }

    #[cfg(test)]
    pub(super) fn view(
        &mut self,
        area: Rect,
        focus: Focus,
        frame: Reference,
        f: &Flight,
        path: &[Vec3],
        closed: bool,
    ) -> Projection {
        self.project(area, focus, frame, f, (path, closed), 0.)
    }

    pub(super) fn project(
        &mut self,
        area: Rect,
        focus: Focus,
        frame: Reference,
        f: &Flight,
        (path, closed): (&[Vec3], bool),
        dt: f32,
    ) -> Projection {
        if self.body != f.body {
            self.body = f.body;
            if focus == Focus::Path && self.last.is_some() {
                self.release_focus();
            }
        }
        // A 60 degree vertical field of view over the full window. The
        // optical axis stays in the clear space between the instruments.
        let focal = f64::from(area.h + MAP_VERTICAL_INSET) * 3_f64.sqrt() * 0.5;
        let (mut target, base) = match focus {
            Focus::Path | Focus::System => {
                // Lock a fitted path while the pilot inspects or edits it.
                let fit = self
                    .fixed
                    .or(if self.editing { self.last } else { None })
                    .unwrap_or_else(|| Framing::measure(focus, frame, f, path, closed));
                self.last = Some(fit);
                if self.drag.is_some() || self.zoom != 1. {
                    self.fixed = Some(fit);
                }
                let half = 0.5 * f64::from((area.w - 92.).min(area.h - 70.));
                let base = fit.radius * (focal / half).hypot(1.);
                self.zoom = self
                    .zoom
                    .clamp((base / OVERVIEW_DISTANCE).min(1.), MAX_FIT_ZOOM);
                (fit.center, base)
            }
            _ => {
                // Object focus always supplies a fresh pivot, even during a burn.
                let (base, minimum) = Self::object_range(focus);
                let center = match focus {
                    Focus::Craft => frame.position(f.sample()),
                    Focus::Target => frame.position(f.target_sample().unwrap()),
                    Focus::Node(_) => frame.position(frame.node.unwrap()),
                    Focus::Body(b) => frame.center(b),
                    _ => unreachable!(),
                };
                self.zoom = self.zoom.clamp(base / MAX_DISTANCE, base / minimum);
                (center, base)
            }
        };
        // A fitted trajectory zooms into the craft while keeping its
        // plotting plane. Every object focus orbits its exact position.
        let lens = if focus == Focus::Path {
            self.zoom.max(1.)
        } else {
            1.
        };
        if lens > 1. {
            target = target + (frame.position(f.sample()) - target) * (1. - 1. / lens);
        }
        let mut map = self.optics(area, frame, focus, target, (focal, base, lens), dt);
        let scale = map.scale;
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
        map.overview = system_extent() * scale < 20. && compact(frame.center(Body::Sun), 20.);
        map.show_paths =
            !map.overview && (f.body.radius() * scale >= 8. || !compact(frame.center(f.body), 8.));
        map
    }

    pub(super) fn refit(&mut self) {
        self.release_focus();
        self.motion = None;
    }

    /// The station has a larger plotting area and no active pilot. Fit to
    /// the chosen world, or follow the selected object at its live position.
    pub(super) fn station(
        &mut self,
        g: &Canvas,
        area: Rect,
        frame: Reference,
        focus: Focus,
        sample: Option<Sample>,
    ) -> Projection {
        let focal = f64::from(g.h) * 3_f64.sqrt() * 0.5;
        let half = f64::from(area.w.min(area.h)) * 0.5;
        let fit = |radius: f64, fraction: f64| radius * (focal / (half * fraction)).hypot(1.);
        let (pivot, base, minimum) = match focus {
            Focus::System => (Vec3::ZERO, fit(system_extent(), 0.86), MIN_DISTANCE),
            Focus::Body(b) => (
                Vec3::ZERO,
                fit(b.radius(), 0.68),
                Self::object_range(focus).1,
            ),
            Focus::Craft => (
                frame.position(sample.unwrap()),
                fit(frame.origin.body.radius(), 0.46),
                MIN_CRAFT_DISTANCE,
            ),
            _ => unreachable!(),
        };
        self.zoom = self.zoom.clamp(base / MAX_DISTANCE, base / minimum);
        self.optics(area, frame, focus, pivot, (focal, base, 1.), g.i.dt)
    }

    fn optics(
        &mut self,
        area: Rect,
        frame: Reference,
        focus: Focus,
        mut target: Vec3,
        (focal, base, lens): (f64, f64, f64),
        dt: f32,
    ) -> Projection {
        let distance = base / self.zoom;
        let (a, b) = self.angle.sin_cos();
        let (s, c) = self.tilt.sin_cos();
        let right = Vec3::new(b, a, 0.);
        let up = Vec3::new(-a * c, b * c, -s);
        let forward = up.cross(right);
        let mut depth = distance;
        if dt > 0. {
            let motion = self.motion.get_or_insert(Motion {
                focus,
                origin: frame.origin,
                pivot: target,
                offset: Vec3::ZERO,
                elapsed: 0.,
                distance,
            });
            motion.advance(focus, frame, target, distance, f64::from(dt));
            target = motion.pivot;
            depth = motion.distance;
        } else {
            self.motion = None;
        }
        // Never dive through a planet when orbiting a low craft. If the
        // eye would be underground, finish the requested zoom optically.
        let mut eye_range = depth * lens;
        let body = frame.origin.body;
        let surface = body.radius() + body.terrain_bounds().1;
        let eye = target - forward * eye_range;
        if eye.dot(eye) < surface * surface {
            let along = target.dot(forward);
            let transverse = target - forward * along;
            eye_range = along
                + (surface * surface - transverse.dot(transverse))
                    .max(0.)
                    .sqrt();
        }
        let lens = eye_range / depth;
        let scale = focal / depth;
        Projection {
            origin: frame.origin,
            terrain_focus: match focus {
                Focus::Body(b) if b.is_solid() => Some(b),
                _ => None,
            },
            right,
            up,
            forward,
            eye: target - forward * eye_range,
            near: depth * 0.0001,
            focal: focal * lens,
            lens,
            center: (area.cx(), area.cy()),
            scale,
            detached: false,
            overview: false,
            show_paths: true,
        }
    }
}

pub(super) struct Projection {
    pub origin: Origin,
    terrain_focus: Option<Body>,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    eye: Vec3,
    focal: f64,
    lens: f64,
    pub(super) near: f64,
    center: Point,
    pub(super) scale: f64,
    detached: bool,
    overview: bool,
    pub(super) show_paths: bool,
}
impl Projection {
    pub(super) fn pose(&self) -> Pose {
        Pose {
            body: self.origin.body,
            eye: self.eye,
            right: self.right,
            up: self.up,
            forward: self.forward,
            center: self.center,
            focal: self.focal,
        }
    }

    /// Overlay the existing scene without fitting a pivot, lifting the eye
    /// over the surface, or replacing the original off-axis lens.
    pub(super) fn detached(pose: &Pose, time: f64) -> Self {
        Self {
            origin: Origin::new(pose.body, time),
            terrain_focus: None,
            right: pose.right,
            up: pose.up,
            forward: pose.forward,
            eye: pose.eye,
            focal: pose.focal,
            lens: 1.,
            near: 0.1,
            center: pose.center,
            scale: pose.focal / pose.eye.len().max(1.),
            detached: true,
            overview: false,
            show_paths: true,
        }
    }

    /// Free flight has no common pivot. Resolve each orbit and its labels
    /// at the range of its own primary, including when looking past a moon.
    pub(super) fn scale_at(&self, body: Body) -> f64 {
        if self.detached {
            let center = body.relative_position(self.origin.body, self.origin.time);
            self.view_scale((center - self.eye).len().max(1.))
        } else {
            self.scale
        }
    }

    pub(super) fn orbit_span(&self, parent: Body, radius: f64) -> f64 {
        let size = radius * self.scale_at(parent);
        // An eye inside the orbit can still see arcs in front of it.
        if self.detached {
            size.min(self.focal)
        } else {
            size
        }
    }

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
        g.center(x, y + 23., 13., color, BOLD, "SUN");
        g.clicked(target)
    }
    pub(super) fn view_point(&self, p: Vec3) -> Vec3 {
        self.view_vector(p - self.eye)
    }
    pub(super) fn view_vector(&self, d: Vec3) -> Vec3 {
        Vec3::new(d.dot(self.right), d.dot(self.up), d.dot(self.forward))
    }
    pub(super) fn submit(&self, g: &mut Canvas, frame: Reference, flight: &Flight) {
        let terrain = flight.display_terrain(g.f.terrain.snapshot());
        self.submit_terrain(g, frame, &terrain);
    }

    pub(super) fn submit_terrain(
        &self,
        g: &mut Canvas,
        frame: Reference,
        terrain: &astral_explorers::terrain::Terrain,
    ) {
        let time = frame.origin.time;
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
            angle: g.f.terrain_quality.radians() / self.lens.min(MAX_FIT_ZOOM),
            time,
        };
        // A one-shot capture has no later frame to finish streaming.
        if g.i.dt > 0. {
            g.f.terrain.stream_map();
        }
        g.f.terrain
            .draw_focused_system(
                terrain,
                Body::ALL.map(|body| self.eye - frame.center(body)),
                &view,
                self.terrain_focus,
            )
            .submit_map(&mut g.f.scene);
        let s = &mut g.f.scene;
        // Preserve the map's two reference positions for the T30 comparison
        // between flight and chart frames. Terrain covers the entire system.
        for (i, body) in [(8, Body::Earth), (12, Body::Moon)] {
            let v = self.view_point(frame.center(body));
            s[i..i + 4].copy_from_slice(&[
                v.x as f32,
                v.y as f32,
                v.z as f32,
                body.radius() as f32,
            ]);
        }
        view.submit_map_lens(s, self.center);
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
        body.parent().is_none_or(|parent| {
            parent == Body::Sun || self.orbit_span(parent, body.orbit_radius()) >= 9.
        })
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
        if self.detached {
            // At a 10 cm near plane a planet-sized chord can project to
            // trillions of points. Clip against the sides before narrowing
            // or the visible end is lost when subtracting the two endpoints.
            let (x, y) = self.center;
            for (axis, edge) in [
                (Vec3::X, x),
                (Vec3::X * -1., g.w - x),
                (Vec3::Y * -1., y),
                (Vec3::Y, g.h - y),
            ] {
                let normal = axis * self.focal + Vec3::Z * f64::from(edge + 6.);
                let (u, v) = (a.dot(normal), b.dot(normal));
                if u < 0. && v < 0. {
                    return None;
                }
                if u < 0. {
                    a = b + (a - b) * (v / (v - u));
                } else if v < 0. {
                    b = a + (b - a) * (u / (u - v));
                }
            }
            return Some((self.screen(a), self.screen(b)));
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
    /// The body's limb projects to an ellipse off the principal axis.
    pub(super) fn body_outline(&self, g: &mut Canvas, world: Vec3, body: Body) {
        let radius = body.radius();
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
        self.circle(rect(0., 0., g.w, g.h), center, [a, b], |from, to| {
            if let Some((u, v)) = self.segment(g, from.p, to.p) {
                g.line(u, v, 0.95, PATCH);
            }
        });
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
        let tilt = input.number(FRAC_PI_2 - PITCH_LIMIT, FRAC_PI_2 + PITCH_LIMIT)?;
        let zoom = input.number(0., MAX_ZOOM)?;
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
        flight::{MOON_G, moon_vel},
    };

    const AREA: Rect = rect(210., 105., 925., 500.);

    #[test]
    fn map_reset_requires_a_click() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let mut chart = Chart::default();
        chart.select_focus(Focus::System);
        chart.camera.set_view(45., 90., 2.);
        let mut out = platform::Frame::default();
        let mut input = platform::test_input();
        input.hits[b'C' as usize] = 1;
        let mut g = Canvas::new(&mut out, &input);
        chart.draw(&mut g, &f, false);
        assert!(chart.focus == Focus::System);
        assert_eq!(chart.camera.angle, 45_f64.to_radians());
        let reset = g.f.texts[..g.text_count]
            .iter()
            .find(|t| t.text == "RESET")
            .unwrap();
        let mut click = platform::test_input();
        click.mx = reset.x + 4.;
        click.my = reset.y + 4.;
        click.pressed = true;
        chart.draw(&mut Canvas::new(&mut out, &click), &f, false);
        assert!(chart.focus == Focus::Craft);
        assert_eq!(chart.camera.angle, MapCamera::default().angle);
    }

    #[test]
    fn map_drag_and_arrows_share_axes_at_any_ui_scale() {
        let mut out = platform::Frame::default();
        for scale in [crate::ui_scale::UiScale::MIN, crate::ui_scale::UiScale::MAX] {
            let mut input = platform::test_input();
            input.mx = 50.; // Open space left of the path-picking area.
            input.my = 340.;
            input.right_pressed = true;
            input.right_down = true;
            let mut camera = MapCamera::default();
            camera.navigate(&Canvas::scaled(&mut out, &input, scale), AREA, false);
            input.right_pressed = false;
            input.mx += 100.;
            input.my -= 60.;
            camera.orbit(&input);
            assert!((camera.angle - 0.5).abs() < 1e-12);
            assert!((camera.tilt - FRAC_PI_2 - 0.2).abs() < 1e-12);
            input.right_down = false;
            input.mx += 100.;
            camera.orbit(&input);
            assert!(!camera.dragging());
            assert!((camera.angle - 0.5).abs() < 1e-12);
        }
        for fps in [30, 120] {
            let mut input = platform::test_input();
            input.dt = 1. / fps as f32;
            input.keys[platform::LEFT] = 1;
            input.keys[platform::DOWN] = 1;
            let mut camera = MapCamera::default();
            for _ in 0..fps {
                camera.orbit(&input);
            }
            assert!((camera.angle - 1.).abs() < 1e-6);
            assert!((camera.tilt - FRAC_PI_2 + 0.5).abs() < 1e-6);
            input.keys.fill(0);
            input.keys[platform::RIGHT] = 1;
            input.keys[platform::UP] = 1;
            for _ in 0..3 * fps {
                camera.orbit(&input);
            }
            assert!((camera.angle - (TAU - 2.)).abs() < 1e-6);
            assert_eq!(camera.tilt, FRAC_PI_2 + 1.6);
            assert_eq!(camera.zoom, 1.);
        }
    }

    #[test]
    fn wheel_dollies_without_changing_field_of_view_or_overshooting() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let frame = Reference::new(&f, Focus::Craft);
        let live = |camera: &mut MapCamera, dt| {
            camera.project(AREA, Focus::Craft, frame, &f, (&[], false), dt)
        };
        let range = |m: &Projection| m.view_point(frame.position(f.sample())).z;
        let mut out = platform::Frame::default();
        let mut input = platform::test_input();
        input.mx = AREA.cx();
        input.my = AREA.cy();
        input.scroll = 1.;
        let g = Canvas::new(&mut out, &input);
        for fps in [30, 120] {
            let mut camera = MapCamera::default();
            let dt = 1. / fps as f32;
            let start = live(&mut camera, dt);
            assert!((start.focal - 850. * 3_f64.sqrt() / 2.).abs() < 1e-9);
            assert!((range(&start) - START_DISTANCE).abs() < 1e-6);
            camera.navigate(&g, AREA, true);
            assert_eq!(camera.zoom, 1.);
            camera.navigate(&g, AREA, false);
            let mut distance = range(&start);
            for _ in 0..fps / 10 {
                let view = live(&mut camera, dt);
                assert_eq!(view.focal, start.focal);
                assert!(range(&view) < distance);
                distance = range(&view);
            }
            // One notch should travel 73.64% of the way in 100 ms and 98.17% in 300 ms.
            let progress = |distance: f64| (1. - distance / range(&start)) / 0.12;
            assert!((progress(distance) - 0.7364).abs() < 0.0001);
            for _ in 0..fps / 5 {
                distance = range(&live(&mut camera, dt));
            }
            assert!((progress(distance) - 0.9817).abs() < 0.0001);
            let settled = live(&mut camera, 0.);
            assert!((range(&settled) - 0.88 * START_DISTANCE).abs() < 1e-6);
            camera.magnify(1e6);
            assert!((range(&live(&mut camera, 0.)) - 20_000.).abs() < 1e-6);
        }
        let focus = Focus::Body(Body::Earth);
        let mut camera = MapCamera::default();
        camera.magnify(1e6);
        let m = camera.view(AREA, focus, frame, &f, &[], false);
        assert!((m.eye.len() - 2. * EARTH_RADIUS).abs() < 1e-6);
        camera.magnify(0.5);
        let m = camera.view(AREA, focus, frame, &f, &[], false);
        assert!((m.eye.len() - 4. * EARTH_RADIUS).abs() < 1e-6);
    }

    #[test]
    fn body_inspection_uses_the_same_angular_range_on_small_moons() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        for body in [Body::Phobos, Body::Deimos, Body::Moon, Body::Earth] {
            let focus = Focus::Body(body);
            let frame = Reference::new(&f, focus);
            let mut camera = MapCamera::default();
            let initial = camera.view(AREA, focus, frame, &f, &[], false);
            assert!((initial.eye.len() / body.radius() - 4.5).abs() < 1e-12);
            assert_eq!(initial.terrain_focus, Some(body));
            camera.magnify(1e6);
            let close = camera.view(AREA, focus, frame, &f, &[], false);
            assert!((close.eye.len() / body.radius() - 2.).abs() < 1e-12);
            assert!(close.eye.len() > body.radius() + body.terrain_bounds().1);
            assert_eq!(close.lens, 1.);
            camera.magnify(0.5);
            let out = camera.view(AREA, focus, frame, &f, &[], false);
            assert!((out.scale / close.scale - 0.5).abs() < 1e-12);
        }
    }

    #[test]
    fn only_craft_focus_allows_close_zoom() {
        use astral_explorers::flight::Approach;
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.rendezvous_test(&Craft::default(), Approach::Closing)
            .unwrap();
        for (focus, limit) in [
            (Focus::Craft, MAX_ZOOM),
            (Focus::Target, MAX_ZOOM),
            (Focus::Node(0), MAX_FIT_ZOOM),
            (Focus::Path, MAX_FIT_ZOOM),
            (Focus::System, MAX_FIT_ZOOM),
        ] {
            let mut frame = Reference::new(&f, focus);
            frame.node = Some(f.sample());
            let mut camera = MapCamera::default();
            let base = camera.view(AREA, focus, frame, &f, &[], false).scale;
            camera.magnify(1e6);
            let close = camera.view(AREA, focus, frame, &f, &[], false);
            assert!((close.scale / base - limit).abs() < 1e-9);
            let mut saved = Output::default();
            camera.save_pose(&mut saved);
            let mut restored = MapCamera::load_pose(&mut Input(&saved.0)).unwrap();
            restored.magnify(0.5);
            let wider = restored.view(AREA, focus, frame, &f, &[], false);
            assert!((wider.scale / close.scale - 0.5).abs() < 1e-9);
        }
    }

    #[test]
    fn focus_transition_uses_one_origin_and_tracks_after_settling() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut camera = MapCamera::default();
        let live = |camera: &mut MapCamera, focus, f: &Flight, dt| {
            camera.project(AREA, focus, Reference::new(f, focus), f, (&[], false), dt)
        };
        live(&mut camera, Focus::Craft, &f, 0.1);
        let focus = Focus::Body(Body::Moon);
        camera.track(focus, &f);
        let m = live(&mut camera, focus, &f, 0.1);
        let pivot = m.eye + m.forward * START_DISTANCE;
        let t = 20. * f64::from(0.1_f32);
        let expected = (f.pos - moon_pos(f.time)) * ((1. + t) * (-t).exp());
        assert!((pivot - expected).len() < 1.);
        for _ in 0..16 {
            live(&mut camera, focus, &f, 0.1);
        }
        let m = live(&mut camera, focus, &f, 0.1);
        assert_eq!(m.project(Vec3::ZERO), Some((AREA.cx(), AREA.cy())));
        camera.track(Focus::Craft, &f);
        for _ in 0..16 {
            live(&mut camera, Focus::Craft, &f, 0.1);
        }
        f.step(90.);
        let m = live(&mut camera, Focus::Craft, &f, 0.1);
        assert_eq!(m.project(f.pos), Some((AREA.cx(), AREA.cy())));
    }

    #[test]
    fn solar_scale_from_local_and_system_framing() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let area = rect(210., 105., 925., 500.);
        for focus in [
            Focus::Craft,
            Focus::Path,
            Focus::Body(Body::Earth),
            Focus::Body(Body::Moon),
            Focus::System,
        ] {
            let frame = Reference::new(&f, focus);
            let arc = [frame.position(f.sample()) + Vec3::X * 20.];
            let mut camera = MapCamera::default();
            camera.set_view(31., 68., 0.);
            let m = camera.view(area, focus, frame, &f, &arc, false);
            let fitted = matches!(focus, Focus::Path | Focus::System);
            assert_eq!(m.overview(), fitted);
            let distance = m.focal / m.scale;
            assert!((distance - if fitted { 320e12 } else { 8e12 }).abs() < 0.01);
            let step = scale_length(m.scale);
            assert!((54.0..=135.).contains(&(step * m.scale)));
            assert_eq!(
                distance_units(step),
                if fitted { (50., "Tm") } else { (1., "Tm") }
            );
            let p = m.project(frame.center(Body::Earth)).unwrap();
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
        let path = [Vec3::X * (MOON_ORBIT * 250.)];
        let m = camera.view(area, Focus::Path, frame, &f, &path, false);
        assert!(m.scale * MOON_ORBIT < 20.);
        assert!(!m.overview());
        assert!(
            distance_sq(
                m.project(path[0]).unwrap(),
                m.project(frame.center(Body::Earth)).unwrap()
            ) > 400.
        );
    }

    #[test]
    fn only_the_far_side_of_the_planet_is_occluded() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let frame = Reference::new(&f, Focus::Body(Body::Earth));
        let mut camera = MapCamera::default();
        let area = rect(210., 105., 925., 500.);
        for (tilt, far, near) in [(0., -1., 1.), (145., 1., -1.)] {
            camera.set_view(0., tilt, 1.);
            let m = camera.view(area, Focus::Body(Body::Earth), frame, &f, &[], false);
            let disks = [
                (m.view_point(frame.center(Body::Earth)), EARTH_RADIUS),
                (m.view_point(frame.center(Body::Moon)), MOON_RADIUS),
            ];
            let hidden = |p| m.occluded(m.view_point(p), &disks);
            assert!(hidden(Vec3::Z * (far * (EARTH_RADIUS + 90_000.))));
            assert!(!hidden(Vec3::Z * (near * (EARTH_RADIUS + 90_000.))));
            assert!(!hidden(Vec3::new(
                1.6 * EARTH_RADIUS,
                0.,
                far * (EARTH_RADIUS + 90_000.)
            )));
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
        f.body = Body::Moon;
        f.pos = moon_pos(0.) + Vec3::Y * (MOON_RADIUS + 100_000.);
        f.vel = moon_vel(0.)
            + Vec3::new(0.8, 0., 0.6)
                * (MOON_G * MOON_RADIUS.powi(2) * 1.13 / (MOON_RADIUS + 100_000.)).sqrt();
        f.step(100.);
        let mut path = Vec::new();
        let pins = f.preview_into(&mut path);
        for focus in [Focus::Path, Focus::Body(Body::Moon)] {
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
                let (x, y) = m.project(frame.center(Body::Moon)).unwrap();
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
