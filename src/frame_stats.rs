//! Measure actual render callback cadence separately from the fixed physics
//! clock. Neither time warp nor pausing changes the display clock.
use crate::draw::*;
use astral_explorers::pilot::Timing;
use std::time::Instant;

const WINDOW: usize = Timing::WINDOW;

struct Window {
    samples_ms: [f32; WINDOW],
    next: usize,
    len: usize,
    readout: Option<[f32; 4]>,
}

impl Window {
    fn new() -> Self {
        Self {
            samples_ms: [0.; WINDOW],
            next: 0,
            len: 0,
            readout: None,
        }
    }

    fn push(&mut self, ms: f32) {
        self.samples_ms[self.next] = ms;
        self.next = (self.next + 1) % WINDOW;
        self.len = (self.len + 1).min(WINDOW);
    }

    fn refresh(&mut self) {
        // Sort a copy so the next sample still replaces the oldest one.
        let mut sorted = self.samples_ms;
        let times = &mut sorted[..self.len];
        times.sort_unstable_by(f32::total_cmp);
        let mean = times.iter().sum::<f32>() / self.len as f32;
        let percentile = |p: usize| times[(self.len * p).div_ceil(100) - 1];
        self.readout = Some([mean, percentile(95), percentile(99), percentile(100)]);
    }
}

pub(crate) struct FrameStats {
    last: Option<Instant>,
    since_refresh_ms: f32,
    frames: Window,
    physics: Window,
    stepped: bool,
}

impl FrameStats {
    pub fn new() -> Self {
        Self {
            last: None,
            since_refresh_ms: 0.,
            frames: Window::new(),
            physics: Window::new(),
            stepped: false,
        }
    }

    pub fn record_step(&mut self, ms: f32) {
        self.physics.push(ms);
        self.stepped = true;
    }

    pub fn record_published(&mut self, timing: &Timing, previous_steps: u64) {
        for ms in timing.steps_since(previous_steps) {
            self.record_step(ms);
        }
    }

    pub fn sample(&mut self, now: Instant) {
        let Some(last) = self.last.replace(now) else {
            return;
        };
        let ms = (now - last).as_secs_f32() * 1000.;
        if ms == 0. {
            return;
        }
        self.frames.push(ms);
        self.since_refresh_ms += ms;
        if self.frames.len > 1 && self.since_refresh_ms < 250. {
            return;
        }
        self.since_refresh_ms = 0.;
        self.frames.refresh();
        if self.stepped {
            self.physics.refresh();
            self.stepped = false;
        } else {
            // A paused flight shows dashes and resumes with a fresh window.
            self.physics = Window::new();
        }
    }

    pub fn draw(&self, g: &mut Canvas) {
        self.draw_at(g, 0.);
    }

    pub fn draw_at(&self, g: &mut Canvas, top: f32) {
        // Between the warp clock and altimeter even at the minimum HUD width.
        let x = 269.;
        let mint = 0xa8ffd0ff;
        panel(g, rect(x, top - 10., 223., 101.));
        well(g, rect(x + 8., top + 7., 207., 77.));
        g.center(x + 37., top + 25., 10., GOLD, BOLD, "FPS");
        g.fill(rect(x + 66., top + 14., 1., 63.), 0x86c4ce39);
        if let Some([mean, ..]) = self.frames.readout {
            let fps = 1000. / mean;
            g.center(
                x + 37.,
                top + 38.,
                16.,
                mint,
                MONO,
                format_args!("{fps:.1}"),
            );
        } else {
            g.center(x + 37., top + 38., 16., DIM, MONO, "--");
        }

        g.txt(x + 73., top + 10., 10., MUTED, BOLD, "ms");
        g.right(x + 147., top + 10., 10., GOLD, BOLD, "FRAME");
        g.right(x + 209., top + 10., 10., GOLD, BOLD, "PHYS STEP");
        for (i, label) in ["AVG", "P95", "P99", "MAX"].into_iter().enumerate() {
            let y = top + 23. + i as f32 * 15.;
            g.txt(x + 73., y + 1., 10., MUTED, BOLD, label);
            for (right, digits, values) in [
                (x + 147., 2, self.frames.readout),
                (x + 209., 3, self.physics.readout),
            ] {
                if let Some(values) = values {
                    let ms = values[i];
                    g.right(right, y, 12., mint, MONO, format_args!("{ms:.digits$}"));
                } else {
                    g.right(right, y, 12., DIM, MONO, "--");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Game,
        platform::{Frame, measure, test_input},
    };
    use std::time::Duration;

    #[test]
    fn frame_times_include_stalls_then_expire_in_arrival_order() {
        let mut stats = FrameStats::new();
        let mut now = Instant::now();
        stats.sample(now);
        stats.sample(now);
        assert_eq!(stats.frames.len, 0);
        for ms in [10; 94].into_iter().chain([20; 4]).chain([150, 300]) {
            now += Duration::from_millis(ms);
            stats.sample(now);
        }
        assert_eq!(stats.frames.readout, Some([14.7, 20., 150., 300.]));
        let mut frame = Frame::default();
        stats.draw(&mut Canvas::new(&mut frame, &test_input()));
        assert!(frame.texts.iter().any(|t| t.text == "68.0"));

        for _ in 0..150 {
            now += Duration::from_millis(16);
            stats.sample(now);
        }
        assert_eq!(stats.frames.readout, Some([16.; 4]));
    }

    #[test]
    fn physics_time_is_per_step_and_clears_when_idle() {
        let mut stats = FrameStats::new();
        let start = Instant::now();
        stats.sample(start);
        stats.record_step(0.1);
        stats.record_step(0.4);
        stats.sample(start + Duration::from_millis(33));
        assert_eq!(stats.physics.readout, Some([0.25, 0.4, 0.4, 0.4]));
        stats.sample(start + Duration::from_millis(300));
        assert_eq!(stats.physics.readout, None);
        let mut frame = Frame::default();
        stats.draw(&mut Canvas::new(&mut frame, &test_input()));
        assert_eq!(frame.texts.iter().filter(|t| t.text == "--").count(), 4);
        stats.record_step(0.125);
        stats.sample(start + Duration::from_millis(550));
        assert_eq!(stats.physics.readout, Some([0.125; 4]));
    }

    #[test]
    fn physics_percentiles_keep_individual_ticks_across_skipped_publications() {
        use astral_explorers::{
            craft::Craft,
            flight::Body,
            recording::{Session, Start},
        };

        let mut run = Session::new(Craft::default(), Start::Orbit(Body::Earth)).unwrap();
        let mut stats = FrameStats::new();
        let start = Instant::now();
        stats.sample(start);
        // The first publication contains 100 distinct ticks. Its average
        // alone would hide both stalls and give the wrong percentiles.
        for ms in [1; 94].into_iter().chain([2; 4]).chain([15, 30]) {
            run.account_step(Duration::from_millis(ms));
        }
        stats.record_published(&run.run().timing, 0);
        stats.record_published(&run.run().timing, 100);
        stats.sample(start + Duration::from_millis(16));
        assert_eq!(stats.physics.len, 100);
        assert_eq!(stats.physics.readout, Some([1.47, 2., 15., 30.]));
        let mut frame = Frame::default();
        stats.draw(&mut Canvas::new(&mut frame, &test_input()));
        for (label, value) in [
            ("AVG", "1.470"),
            ("P95", "2.000"),
            ("P99", "15.000"),
            ("MAX", "30.000"),
        ] {
            let row = frame.texts.iter().find(|t| t.text == label).unwrap();
            let cell = frame.texts.iter().find(|t| t.text == value).unwrap();
            assert!((row.y - cell.y).abs() < 2. && cell.x > row.x);
        }

        // A blocked renderer can miss more than one entire window.
        for _ in 0..WINDOW + 5 {
            run.account_step(Duration::from_micros(125));
        }
        assert_eq!(run.run().timing.steps_since(100).count(), WINDOW);
        stats.record_published(&run.run().timing, 100);
        stats.sample(start + Duration::from_millis(270));
        assert_eq!(stats.physics.readout, Some([0.125; 4]));
        assert_eq!(run.checkpoint().run().timing.steps_since(0).count(), 0);
    }

    #[test]
    fn menu_toggles_stats_without_resuming_or_resetting_flight() {
        let mut game = Game::default();
        game.launch();
        let mut escape = test_input();
        escape.hits[27] = 1;
        let mut frame = Frame::default();
        let has = |frame: &Frame, label: &str| {
            frame.texts[..frame.active_labels]
                .iter()
                .any(|t| t.text == label)
        };
        let click = |frame: &Frame, label| {
            let button = frame.texts[..frame.active_labels]
                .iter()
                .find(|text| text.text == label)
                .unwrap();
            let mut input = test_input();
            input.pressed = true;
            input.mx = button.x + measure(label, button.size, button.font) * 0.5;
            input.my = button.y + button.size * 0.5;
            input
        };
        game.render(&escape, &mut frame);
        assert!(!has(&frame, "FRAME STATS   F"));
        game.render(&click(&frame, "GRAPHICS"), &mut frame);
        assert!(!has(&frame, "FRAME STATS   F") && !has(&frame, "FPS"));
        game.render(&click(&frame, "DEBUG"), &mut frame);
        assert!(has(&frame, "OFF") && !has(&frame, "FPS"));
        game.render(&click(&frame, "FRAME STATS   F"), &mut frame);
        assert!(has(&frame, "ON") && has(&frame, "FLIGHT MENU"));
        assert!(has(&frame, "FPS") && has(&frame, "P99"));
        game.render(&escape, &mut frame);
        assert!(has(&frame, "PHYS STEP") && !has(&frame, "FLIGHT MENU"));

        game.launch();
        assert!(game.frame_stats.as_ref().unwrap().last.is_none());
        let mut ignite = test_input();
        ignite.hits[b' ' as usize] = 1;
        ignite.dt = 0.05;
        game.render(&ignite, &mut frame);
        assert_eq!(game.frame_stats.as_ref().unwrap().physics.len, 3);
        let time = game.mission().run.sim.time;
        let mut map = test_input();
        map.hits[b'M' as usize] = 1;
        map.hits[b'P' as usize] = 1;
        game.render(&map, &mut frame);
        assert!(has(&frame, "ORBITAL MAP") && has(&frame, "P99"));
        game.render(&escape, &mut frame);
        game.render(&click(&frame, "DEBUG"), &mut frame);
        let mut shortcut = test_input();
        shortcut.hits[b'F' as usize] = 1;
        game.render(&shortcut, &mut frame);
        assert!(has(&frame, "OFF") && !has(&frame, "FPS"));
        game.render(&escape, &mut frame);
        assert!(has(&frame, "ORBITAL MAP") && !has(&frame, "P99"));
        assert_eq!(game.mission().run.sim.time, time);
    }
}
