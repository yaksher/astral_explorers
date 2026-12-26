//! A detached observer shared by the space center and flight.
use crate::{chart::FreeMap, draw::*, platform, spatial};
use astral_explorers::{
    flight::{Body, Flight, Vec3},
    terrain::Terrain,
};

/// Metres from the body center in inertial axes. Lens dimensions are
/// Canvas points, including the original camera's off-center principal point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose {
    pub body: Body,
    pub eye: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
    pub center: (f32, f32),
    pub focal: f64,
}

const MIN_SPEED: f64 = 0.01;
const MAX_SPEED: f64 = 1e12;

impl Pose {
    // Change only the origin, preserving the eye and orientation at this
    // instant. Never take a round trip through solar coordinates near land.
    fn rebase(&mut self, time: f64) {
        let mut body = Body::Sun;
        while let Some(&child) = body.children().iter().find(|&&child| {
            (self.eye - child.relative_position(self.body, time)).len() < child.soi()
        }) {
            body = child;
        }
        if body != self.body {
            self.eye = self.eye - body.relative_position(self.body, time);
            self.body = body;
        }
    }

    fn rotate(&mut self, axis: Vec3, angle: f64) {
        if angle != 0. {
            self.forward = self.forward.rotated(axis, angle).normalized();
            self.right = self.right.rotated(axis, angle).normalized();
            self.up = self.right.cross(self.forward).normalized();
            self.right = self.forward.cross(self.up);
        }
    }

    fn ray(&self, x: f32, y: f32) -> Vec3 {
        (self.forward
            + self.right * (f64::from(x - self.center.0) / self.focal)
            + self.up * (f64::from(self.center.1 - y) / self.focal))
            .normalized()
    }

    // The ray under the new pointer must point along the old ray. Turning
    // around their cross product also works off-axis and after a roll.
    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        let start = self.ray(from.0, from.1);
        let end = self.ray(to.0, to.1);
        let axis = end.cross(start);
        let sine = axis.len();
        if sine > 1e-12 {
            self.rotate(axis * (1. / sine), sine.atan2(start.dot(end)));
        }
    }

    fn advance_epoch(&mut self, from: f64, to: f64) {
        // Wrecks and buildings rotate with the surface. Away from the
        // ground use nonrotating axes and follow only the body's orbit.
        if from != to && self.eye.len() < self.body.radius() + self.body.terrain_bounds().1 + 5000.
        {
            let angle = -self.body.angular_speed() * (to - from);
            self.eye = self.eye.rotated(Vec3::Z, angle);
            self.rotate(Vec3::Z, angle);
        }
    }

    fn translate(&mut self, delta: Vec3, time: f64, world: Option<&Flight>) {
        let old = self.eye;
        self.eye = old + delta;
        self.rebase(time);
        let r = self.body.radius();
        let distance = self.eye.len();
        if distance > r + self.body.terrain_bounds().1 + 1. {
            return;
        }
        let up = if distance > 0. {
            self.eye.normalized()
        } else {
            old.normalized()
        };
        let height = if self.body.is_solid() {
            world.map_or_else(
                || Terrain::default().height(self.body, up, time),
                |f| f.terrain().height(self.body, up, time),
            )
        } else {
            0.
        };
        let floor = r + height + 0.55;
        if distance < floor {
            self.eye = up * floor;
        }
    }
}

#[derive(Clone, Copy)]
struct View {
    pose: Pose,
    size: (f32, f32),
    time: f64,
    speed: f64,
    map: bool,
}

impl View {
    fn new(g: &Canvas, pose: Pose, span: f64, time: f64, map: bool) -> Self {
        // Cross a quarter of the visible height at the pivot each second.
        // Both optical zoom and dollying therefore affect the starting speed.
        Self {
            pose,
            size: (g.w, g.h),
            time,
            speed: (span * 0.25).clamp(MIN_SPEED, MAX_SPEED),
            map,
        }
    }

    fn update(&mut self, g: &Canvas, time: f64) {
        if self.size != (g.w, g.h) {
            self.pose.center.0 *= g.w / self.size.0;
            self.pose.center.1 *= g.h / self.size.1;
            self.pose.focal *= f64::from(g.h / self.size.1);
            self.size = (g.w, g.h);
        }
        self.pose.advance_epoch(self.time, time);
        self.time = time;
    }

    fn jump(&mut self, g: &Canvas, destination: Option<Body>) {
        let body = destination.unwrap_or(Body::Sun);
        let (back, right, range, focal) = if destination.is_some() {
            // Look at the day side from slightly above the orbital plane.
            let sun = if body == Body::Sun {
                Vec3::Y
            } else {
                Body::Sun.relative_position(body, self.time).normalized()
            };
            let back = (sun + sun.clockwise() * 0.52 - Vec3::Z * 0.42).normalized();
            // Stay inside small moons' spheres of influence. Adjust the
            // lens so their apparent disk is the same size as a planet's.
            let radii = 3.4_f64.min(0.9 * body.soi() / body.radius());
            let focal = (radii * radii - 1.).sqrt() * 0.27;
            (
                back,
                back.clockwise().normalized(),
                radii * body.radius(),
                focal,
            )
        } else {
            let outer = Body::Sun.children().last().unwrap().orbit_radius();
            (
                Vec3::new(0., 0.35, -1.).normalized(),
                Vec3::X,
                2.35 * outer,
                0.87,
            )
        };
        self.pose = Pose {
            body,
            eye: back * range,
            right,
            up: back.cross(right),
            forward: back * -1.,
            center: (g.w * 0.5, g.h * 0.5),
            focal: f64::from(g.h) * focal,
        };
        self.speed = (range * 0.25).clamp(MIN_SPEED, MAX_SPEED);
    }
}

#[derive(Default)]
pub(crate) struct FreeCam {
    // Retain the actual displayed view, before the pause backdrop reframes it.
    attached: Option<View>,
    live: Option<Box<Observer>>,
}

struct Observer {
    view: View,
    chart: FreeMap,
    drag: Option<(bool, f32, f32)>,
    first_person: bool,
    jump: bool,
    moving: f64,
}

impl FreeCam {
    pub(crate) fn remember(&mut self, g: &Canvas, pose: Pose, span: f64, time: f64, map: bool) {
        self.attached = Some(View::new(g, pose, span, time, map));
    }

    pub(crate) fn enabled(&self) -> bool {
        self.live.is_some()
    }

    pub(crate) fn available(&self) -> bool {
        self.attached.is_some()
    }

    pub(crate) fn set_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.live = None;
        } else if self.live.is_none()
            && let Some(mut view) = self.attached.take()
        {
            view.pose.rebase(view.time);
            self.live = Some(Box::new(Observer {
                view,
                chart: FreeMap::default(),
                drag: None,
                first_person: false,
                jump: false,
                moving: 0.,
            }));
        }
    }

    pub(crate) fn release_pointer(&mut self) {
        if let Some(cam) = &mut self.live {
            cam.first_person = false;
            cam.drag = None;
            cam.moving = 0.;
        }
    }

    pub(crate) fn menu_requested(&mut self, g: &Canvas) -> bool {
        if let Some(cam) = &mut self.live {
            if cam.first_person {
                if g.hit(27) {
                    cam.first_person = false;
                }
                return false;
            }
            if cam.jump && g.hit(27) {
                cam.jump = false;
                return false;
            }
        }
        g.hit(27) || g.clicked(menu(g.w))
    }

    pub(crate) fn draw(
        &mut self,
        g: &mut Canvas,
        world: Option<&Flight>,
        occupied: bool,
        menu_open: bool,
        effects: Option<&mut spatial::Effects>,
    ) {
        let Some(cam) = &mut self.live else { return };
        let time = world.map_or(0., |f| f.time);
        cam.view.update(g, time);
        if menu_open {
            cam.first_person = false;
            cam.drag = None;
            cam.moving = 0.;
            cam.jump = false;
        } else {
            cam.controls(g, world);
        }
        let pose = &cam.view.pose;
        let observer = spatial::free_scene(g, pose, world, occupied, effects.is_some());
        if let (Some(effects), Some(observer), Some(f)) = (effects, observer, world) {
            effects.listen(&observer, f);
            effects.draw(g, &observer, f);
        }
        if !menu_open {
            if cam.view.map {
                cam.chart.draw(g, pose, time, world, occupied);
            }
            if cam.hud(g) {
                self.live = None;
            } else {
                g.f.capture_mouse = cam.first_person;
            }
        }
    }
}

fn menu(w: f32) -> Rect {
    rect(w - 126., 15., 110., 34.)
}

// One finger can look around or hold a movement or speed button. Keep
// this strip outside the drag area so a tap never changes the bearing.
const TOUCH: [(u8, &str); 10] = [
    (b'A', "Left"),
    (b'D', "Right"),
    (b'W', "Forward"),
    (b'S', "Back"),
    (b'X', "Up"),
    (b'Y', "Down"),
    (b'Q', "Roll left"),
    (b'E', "Roll right"),
    (b'-', "Slower"),
    (b'=', "Faster"),
];

fn touch_key(g: &Canvas, index: usize) -> Rect {
    let x = g.w * 0.5 + (index as f32 - TOUCH.len() as f32 * 0.5) * 124.;
    rect(x + 3., g.h - 70., 118., 57.)
}

impl Observer {
    fn controls(&mut self, g: &Canvas, world: Option<&Flight>) {
        // A native host that couldn't capture the pointer reports it on
        // the next frame. Keep drag and the on-screen controls usable.
        if !g.i.mouse_captured || g.pointer.touch() {
            self.first_person = false;
        }
        if g.hit(b'M') {
            self.view.map = !self.view.map;
            self.jump = false;
        }
        if self.view.map {
            if g.hit(b'J') {
                self.first_person = false;
                self.jump = !self.jump;
            }
            if g.hit(b'[') || g.hit(b']') {
                let worlds = Body::ORBIT_ORDER;
                let i = worlds
                    .iter()
                    .position(|&b| b == self.view.pose.body)
                    .unwrap();
                let step = if g.hit(b'[') { worlds.len() - 1 } else { 1 };
                self.view.jump(g, Some(worlds[(i + step) % worlds.len()]));
                self.jump = false;
            }
        }
        if self.jump {
            self.drag = None;
            self.moving = 0.;
            return;
        }

        let i = g.i;
        let dt = f64::from(i.dt.clamp(0., 0.1));
        let held = |key: usize| f64::from(i.keys[key] != 0);
        let mut yaw = (held(platform::LEFT) - held(platform::RIGHT)) * dt;
        let mut pitch = (held(platform::UP) - held(platform::DOWN)) * dt;
        let bottom = if g.pointer.touch() { 75. } else { 55. };
        if self.first_person {
            // Deltas are accumulated motion since the last frame. Slow
            // down with the lens when entering at high magnification.
            let sensitivity = 0.002 * f64::from(g.h) / self.view.pose.focal;
            yaw -= f64::from(i.mouse_dx) * sensitivity;
            pitch -= f64::from(i.mouse_dy) * sensitivity;
        } else if (i.pressed || i.right_pressed) && g.my > 60. && g.my < g.h - bottom {
            self.drag = Some((i.right_pressed, g.mx, g.my));
        }
        if let Some((right, x, y)) = self.drag {
            let down = if right { i.right_down } else { i.down };
            if down || !right && i.released {
                self.view.pose.drag((x, y), (g.mx, g.my));
            }
            self.drag = down.then_some((right, g.mx, g.my));
        }
        let pose = &mut self.view.pose;
        pose.rotate(pose.up, yaw);
        pose.rotate(pose.right, pitch);

        for (k, speed) in [
            (b'1', 1.),
            (b'2', 1e3),
            (b'3', 1e6),
            (b'4', Body::Earth.orbit_radius()),
        ] {
            if g.hit(k) {
                self.view.speed = speed;
            }
        }
        let finger = (g.pointer.touch() && i.down && self.drag.is_none())
            .then(|| {
                TOUCH
                    .iter()
                    .enumerate()
                    .find(|(i, _)| g.over(touch_key(g, *i)))
            })
            .flatten()
            .map(|(_, &(k, _))| k);
        let axis = |pos, neg| {
            f64::from(g.held(pos) || finger == Some(pos))
                - f64::from(g.held(neg) || finger == Some(neg))
        };
        pose.rotate(pose.forward, axis(b'E', b'Q') * dt);
        let faster = axis(b'=', b'-') + f64::from(g.held(b'+') && !g.held(b'='));
        let octaves = f64::from(i.scroll) * 0.4 + faster * dt * 4.;
        self.view.speed = (self.view.speed * octaves.exp2()).clamp(MIN_SPEED, MAX_SPEED);
        let direction = pose.forward * axis(b'W', b'S')
            + pose.right * axis(b'D', b'A')
            + pose.up * axis(b'X', b'Y');
        if direction == Vec3::ZERO {
            self.moving = 0.;
            return;
        }
        // Integrate the exponential ease-in over the frame. Release stops
        // immediately, including after a high-speed interplanetary run.
        let ramp = 0.075;
        let elapsed = dt - ramp * (-self.moving / ramp).exp() * (1. - (-dt / ramp).exp());
        self.moving += dt;
        let delta = direction.normalized() * (elapsed * self.view.speed * modifier(g));
        pose.translate(delta, self.view.time, world);
    }
}

fn modifier(g: &Canvas) -> f64 {
    if g.i.keys[platform::CONTROL] != 0 {
        0.1
    } else if g.i.keys[platform::SHIFT] != 0 {
        10.
    } else {
        1.
    }
}

impl Observer {
    fn hud(&mut self, g: &mut Canvas) -> bool {
        let speed = self.view.speed * modifier(g);
        let (amount, unit) = crate::chart::distance_units(speed);
        let dp = if amount >= 100. {
            0
        } else if amount >= 10. {
            1
        } else if amount >= 0.01 {
            2
        } else {
            3
        };
        let strip = rect(16., 12., 242., 40.);
        panel(g, strip);
        lamp(g, 32., strip.cy(), GOLD);
        g.txt(44., 24., 13., WHITE, BOLD, "FREE CAM");
        g.right(
            strip.right() - 12.,
            23.,
            14.,
            GOLD,
            MONO,
            format_args!("{amount:.dp$} {unit}/s"),
        );

        let width = g.w;
        if self.first_person {
            let r = rect(width - 300., 12., 284., 40.);
            panel(g, r);
            g.center(
                r.cx(),
                24.,
                13.,
                WHITE,
                BOLD,
                "FIRST PERSON     Esc to release mouse",
            );
            self.hint(g, "WASD move     Q / E roll     X / Y up / down     Scroll or + / - speed     M map     J jump in map");
            return false;
        }
        let button = |i: f32| rect(width - 126. - i * 116., 15., 110., 34.);
        key(g, menu(g.w), "Menu   Esc", false);
        let exit = key(g, button(1.), "EXIT FREE CAM", false);
        if key(g, button(2.), "MAP    M", self.view.map) {
            self.view.map = !self.view.map;
            self.jump = false;
        }
        if self.view.map {
            let jump = button(3.);
            if key(g, jump, "JUMP    J", self.jump) {
                self.jump = !self.jump;
            }
            if key(g, button(4.), "SYSTEM", false) {
                self.view.jump(g, None);
                self.jump = false;
            }
            if self.jump {
                self.destinations(g, jump);
            }
        }
        if g.pointer.touch() {
            for (i, (_, label)) in TOUCH.into_iter().enumerate() {
                let r = touch_key(g, i);
                key(g, r, label, g.i.down && g.over(r) && self.drag.is_none());
            }
            return exit;
        }
        if key(
            g,
            button(if self.view.map { 5. } else { 3. }),
            "FIRST PERSON",
            false,
        ) {
            self.first_person = true;
            self.drag = None;
            self.jump = false;
        }
        let hint = if self.view.map {
            "WASD move     Q / E roll     X / Y up / down     Drag to look     Scroll or + / - speed     [ ] cycle worlds     M hide orbits"
        } else {
            "WASD move     Q / E roll     X / Y up / down     Drag to look     Scroll or + / - speed     Shift fast     Ctrl slow     1–4 presets"
        };
        self.hint(g, hint);
        exit
    }

    fn hint(&self, g: &mut Canvas, hint: &str) {
        let w = platform::measure(hint, 14., NORMAL) + 38.;
        g.rounded(rect((g.w - w) * 0.5, g.h - 49., w, 35.), 5., 0x071019dc);
        g.center(g.w * 0.5, g.h - 40., 14., WHITE, NORMAL, hint);
    }

    fn destinations(&mut self, g: &mut Canvas, jump: Rect) {
        let rows = Body::ORBIT_ORDER.len().div_ceil(2);
        let r = rect(jump.x - 15., 58., 366., 56. + rows as f32 * 37.);
        panel(g, r);
        g.txt(r.x + 16., r.y + 13., 14., WHITE, BOLD, "Jump to a world");
        g.right(
            r.right() - 16.,
            r.y + 14.,
            12.,
            MUTED,
            NORMAL,
            "Esc to close",
        );
        for (index, body) in Body::ORBIT_ORDER.into_iter().enumerate() {
            let moon = body.parent().is_some_and(|p| p != Body::Sun);
            let indent = if moon { 18. } else { 0. };
            let x = r.x + 14. + (index / rows) as f32 * 172. + indent;
            let y = r.y + 41. + (index % rows) as f32 * 37.;
            let row = rect(x, y, 166. - indent, 33.);
            if key(g, row, body.name(), body == self.view.pose.body) {
                self.view.jump(g, Some(body));
                self.jump = false;
            }
            let [r, green, b] = body.color().map(|c| (c * 255.).round() as u8);
            let color = u32::from_be_bytes([r, green, b, 255]);
            g.circle(x + 15., row.cy(), if moon { 4. } else { 7. }, color);
        }
        if g.i.pressed && !g.over(r) && !g.over(jump) {
            self.jump = false;
        }
    }
}

#[cfg(test)]
mod tests;
