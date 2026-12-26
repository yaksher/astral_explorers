//! Orbit moves the eye around the craft. Pan turns the lens at the eye.
//! Read host points before HUD scaling, even if the drag crosses a panel.
use super::*;
use crate::{
    platform,
    view_bytes::{Input, Output},
};

const MOUSE: f64 = 0.004;
pub(super) const MIN_PITCH: f64 = -1.6;
pub(super) const MAX_PITCH: f64 = 1.55;
const MIN_RANGE: f64 = 0.5;
const MAX_RANGE: f64 = 30e6;
const MIN_FOV: f64 = 20.;
const MAX_FOV: f64 = 160.;

#[derive(Clone, Copy)]
enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy)]
pub(super) struct FlightOrbit {
    pub yaw: f64,
    pub elevation: f64,
    pub zoom: f32,
    pub fov: f64,
    pub pan: [f64; 2],
    drag: Option<(Button, f32, f32)>,
    // Relative range keeps wheel easing independent of the reframe after
    // staging, opening a parachute or approaching a second craft.
    pub displayed: Option<f64>,
}

impl Default for FlightOrbit {
    fn default() -> Self {
        Self {
            yaw: 0.3,
            elevation: 0.2,
            zoom: 1.,
            fov: 60.,
            pan: [0.; 2],
            drag: None,
            displayed: None,
        }
    }
}

impl FlightOrbit {
    pub fn write(&self, out: &mut Output) {
        out.number(self.yaw);
        out.number(self.elevation);
        out.number(f64::from(self.zoom));
        out.number(self.fov);
        for angle in self.pan {
            out.number(angle);
        }
        out.optional(self.displayed, Output::number);
    }

    pub fn read(input: &mut Input<'_>) -> Option<Self> {
        let yaw = input.number(-1e12, 1e12)?;
        let elevation = input.number(MIN_PITCH, MAX_PITCH)?;
        let zoom = input.number(1e-9, 1e6)? as f32;
        let fov = input.number(MIN_FOV, MAX_FOV)?;
        let limit = 0.5 * fov.to_radians();
        let pan = [input.number(-limit, limit)?, input.number(-limit, limit)?];
        let displayed = input.optional(|v| v.number(1e-6, 1e9))?;
        Some(Self {
            yaw,
            elevation,
            zoom,
            fov,
            pan,
            displayed,
            drag: None,
        })
    }

    pub fn release(&mut self) {
        self.drag = None;
    }

    pub fn navigate(&mut self, g: &Canvas, captured: bool) {
        let i = g.i;
        let dt = f64::from(i.dt.clamp(0., 0.1));
        let held = |k: usize| f64::from(i.keys[k] != 0);
        let over = g.over(rect(0., 0., g.w, g.h));
        if over {
            let start = if i.hits[platform::MIDDLE] != 0 {
                Some(Button::Middle)
            } else if i.right_pressed {
                Some(Button::Right)
            } else if i.pressed && !captured {
                Some(Button::Left)
            } else {
                None
            };
            if let Some(button) = start {
                self.drag = Some((button, i.mx, i.my));
            }
            if i.hits[platform::MIDDLE_DOUBLE_CLICK] != 0 {
                self.fov = 60.;
                self.pan = [0.; 2];
            }
        }
        let mut yaw = (held(platform::RIGHT) - held(platform::LEFT)) * dt;
        let mut pitch = (held(platform::UP) - held(platform::DOWN)) * dt;
        if let Some((button, x, y)) = self.drag {
            let down = match button {
                Button::Right => i.right_down,
                Button::Left => i.down && !captured,
                Button::Middle => i.keys[platform::MIDDLE] != 0,
            };
            if down {
                let dx = f64::from(i.mx - x) * MOUSE;
                let dy = f64::from(i.my - y) * MOUSE;
                if matches!(button, Button::Middle) {
                    self.pan[0] -= dx * 0.5;
                    self.pan[1] += dy * 0.5;
                } else {
                    yaw -= dx;
                    pitch += dy;
                }
                self.drag = Some((button, i.mx, i.my));
            } else {
                self.release();
            }
        }
        self.yaw += yaw;
        self.elevation = (self.elevation + pitch).clamp(MIN_PITCH, MAX_PITCH);

        let scroll = if over { f64::from(i.scroll) } else { 0. };
        let key = f64::from(g.held(b'=') || g.held(b'+')) - f64::from(g.held(b'-'));
        if i.keys[platform::ALT] != 0 {
            self.fov = (self.fov + 0.5 * scroll + 5. * key * dt).clamp(MIN_FOV, MAX_FOV);
        } else if scroll != 0. || key != 0. {
            // KSP flight input takes 10% of the requested distance per
            // wheel notch and 2% per key step. Compound fractional steps.
            let step: f64 = if scroll > 0. { 0.9 } else { 1.1 };
            let factor = 1.02_f64.powf(60. * dt * key) / step.powf(scroll.abs().min(200.));
            self.magnify(factor);
        }
        let limit = 0.5 * self.fov.to_radians();
        self.pan = self.pan.map(|a| a.clamp(-limit, limit));
    }

    pub(super) fn magnify(&mut self, factor: f64) {
        self.displayed.get_or_insert(1. / f64::from(self.zoom));
        self.zoom = (f64::from(self.zoom) * factor) as f32;
    }

    pub fn range(&mut self, near: f64, dt: f64) -> f64 {
        let request = near / f64::from(self.zoom);
        let goal = request.clamp(MIN_RANGE, MAX_RANGE);
        if goal != request {
            self.zoom = (near / goal) as f32;
        }
        let Some(displayed) = self.displayed else {
            return goal;
        };
        // Match the 60 Hz flight camera response (one sixth of the
        // remaining distance per frame), including at other frame rates.
        let gap = (displayed * near - goal) * (5.0_f64 / 6.).powf(60. * dt);
        if gap.abs() <= goal * 1e-7 {
            self.displayed = None;
            goal
        } else {
            let distance = (goal + gap).clamp(MIN_RANGE, MAX_RANGE);
            self.displayed = Some(distance / near);
            distance
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        platform::{Frame, test_input},
        ui_scale::UiScale,
    };

    #[test]
    fn drag_uses_host_points_and_arrows_use_real_time() {
        let mut out = Frame::default();
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut input = test_input();
            input.mx = 540.;
            input.my = 300.;
            input.right_pressed = true;
            input.right_down = true;
            let mut orbit = FlightOrbit::default();
            orbit.navigate(&Canvas::scaled(&mut out, &input, scale), false);
            input.right_pressed = false;
            input.mx += 100.;
            input.my -= 60.;
            let mut g = Canvas::scaled(&mut out, &input, scale);
            // Crossing a panel masks the HUD pointer, not the acquired drag.
            (g.mx, g.my) = (-1., -1.);
            orbit.navigate(&g, false);
            assert!((orbit.yaw + 0.1).abs() < 1e-12);
            assert!((orbit.elevation + 0.04).abs() < 1e-12);
        }
        for fps in [30, 120] {
            let mut input = test_input();
            input.dt = 1. / fps as f32;
            input.keys[platform::LEFT] = 1;
            input.keys[platform::DOWN] = 1;
            input.keys[b'=' as usize] = 1;
            let mut orbit = FlightOrbit::default();
            let g = Canvas::new(&mut out, &input);
            for _ in 0..fps {
                orbit.navigate(&g, false);
            }
            assert!((orbit.yaw + 0.7).abs() < 1e-6);
            assert!((orbit.elevation + 0.8).abs() < 1e-6);
            assert!((1.02_f64.powi(60) - f64::from(orbit.zoom)).abs() < 3e-6);
        }
    }

    #[test]
    fn wheel_is_bounded_and_settles_at_the_same_rate_across_frames() {
        let mut out = Frame::default();
        for fps in [30, 60, 120] {
            let mut input = test_input();
            input.dt = 1. / fps as f32;
            input.scroll = 1.;
            let mut orbit = FlightOrbit::default();
            orbit.navigate(&Canvas::new(&mut out, &input), false);
            let mut distance = 30.;
            for _ in 0..fps / 10 {
                distance = orbit.range(30., 1. / f64::from(fps));
            }
            let expected = 27. + 3. * (5.0_f64 / 6.).powi(6);
            assert!((distance - expected).abs() < 1e-5);
            assert!((orbit.range(30., 2.) - 27.).abs() < 1e-5);
            for (scroll, limit) in [(200., MIN_RANGE), (-200., MAX_RANGE)] {
                input.scroll = scroll;
                orbit.navigate(&Canvas::new(&mut out, &input), false);
                assert!((orbit.range(30., 4.) - limit).abs() < 1e-6);
            }
            assert_eq!(orbit.fov, 60.);
        }
    }

    #[test]
    fn pan_and_lens_leave_the_eye_fixed_and_save_mid_zoom_without_the_drag() {
        let mut out = Frame::default();
        let mut camera = FlightCamera::default();
        let mut input = test_input();
        let f = Flight::try_new(&Craft::default()).unwrap();
        let size = f.display_group().size;
        let area = rect(0., 77., 1340., 520.);
        let mut draw = |camera: &mut FlightCamera, input: &platform::Input| {
            let mut g = Canvas::new(&mut out, input);
            camera.update(&g, false, false);
            let mut cam = camera.view(area, size, &f, f64::from(input.dt));
            camera.aim(&mut g, &mut cam, size, area);
            cam
        };
        input.hits[platform::MIDDLE] = 1;
        input.keys[platform::MIDDLE] = 1;
        input.mx = 500.;
        input.my = 200.;
        let start = draw(&mut camera, &input);
        input.hits.fill(0);
        input.mx += 100.;
        input.my += 30.;
        input.keys[platform::ALT] = 1;
        input.scroll = -20.;
        let panned = draw(&mut camera, &input);
        assert_eq!(panned.eye, start.eye);
        assert!((panned.forward - start.forward).len() > 0.1);
        assert!(panned.focal > start.focal);
        input.keys[platform::ALT] = 0;
        input.scroll = 1.;
        draw(&mut camera, &input);
        let mut saved = Output::default();
        camera.save_pose(&mut saved);
        let mut loaded = FlightCamera::load_pose(&mut Input(&saved.0)).unwrap();
        assert!(loaded.orbit.drag.is_none());
        input.scroll = 0.;
        input.keys.fill(0);
        let a = draw(&mut camera, &input);
        let b = draw(&mut loaded, &input);
        assert_eq!((a.eye, a.forward, a.focal), (b.eye, b.forward, b.focal));
        input.hits[platform::MIDDLE_DOUBLE_CLICK] = 1;
        let reset = draw(&mut loaded, &input);
        assert_eq!(reset.focal, start.focal);
        assert!((reset.forward - start.forward).len() < 1e-10);
    }
}
