//! A presentation-only cut to the lost suit, including from the map.
//! Neither the replay clock nor the saved flight camera owns this animation.
use super::*;
use astral_explorers::flight::{Flight, astronaut::PILOT};

pub(super) struct Loss {
    age: f32,
    cause: &'static str,
}

impl Loss {
    fn new(f: &Flight, age: f32) -> Self {
        let cause = if f.suit().is_some_and(|s| s.overheated(0)) {
            "SUIT BURNUP"
        } else {
            "FATAL IMPACT"
        };
        Self { age, cause }
    }

    pub(super) fn restored(f: &Flight) -> Option<Self> {
        f.eva_lost().then(|| Self::new(f, 5.))
    }
}

impl Mission {
    // A seek advances over every committed input tick without drawing.
    // Reconstruct the visual phase without replaying the audio cue.
    pub(super) fn observe_replay_loss(&mut self, f: &Flight) {
        if let Some(loss) = &mut self.loss {
            loss.age = (loss.age + 1. / 60.).min(5.);
        } else if f.eva_lost() {
            self.loss = Some(Loss::new(f, 0.));
        }
    }

    pub(super) fn draw_loss(&mut self, g: &mut Canvas, viewport: Rect, time: f32) {
        let f = &self.run.sim;
        let first = self.loss.is_none();
        let loss = self.loss.get_or_insert_with(|| Loss::new(f, 0.));
        let age = loss.age;
        loss.age = (age + g.i.dt.clamp(0., 0.1)).min(5.);
        g.scene(1, viewport, time);
        let mut camera = self.camera.loss_shot(age);
        let (_, observer) = spatial::pilot_scene(g, viewport, &mut camera, f.display_group(), f);
        self.effects.begin(&self.run, false, g.i.dt);
        self.effects.draw(g, &observer, f);
        if let Some(mix) = &mut self.effects.mix {
            mix.eva_loss(first);
        }
        if overlay(g, age, loss.cause) {
            self.set_menu(true);
        }
    }
}

fn overlay(g: &mut Canvas, age: f32, cause: &str) -> bool {
    let (w, h) = (g.w, g.h);
    let (cx, cy) = (w * 0.5, h * 0.49);
    let flash = (1. - age / 0.16).max(0.).powi(2);
    let closing = 1. - (-4. * age).exp();
    let pulse = (1. - (age - 0.2).abs() * 6.).max(0.);
    g.fill(rect(0., 0., w, h), mix(0x101624a8, 0xffdfcba8, flash));

    // Quad rings keep the vignette smooth at any aspect and UI scale.
    let tint = mix(0x040612ff, 0x8e121bff, pulse);
    let ring = |r: f32, a: f32| (cx + r * cx * a.cos(), cy + r * h * 0.5 * a.sin());
    for i in 0..48 {
        let a = std::f32::consts::TAU * i as f32 / 48.;
        let b = std::f32::consts::TAU * (i + 1) as f32 / 48.;
        let clear = alpha(tint, 0);
        let dark = alpha(tint, 230);
        g.quad(
            [ring(0.28, a), ring(0.28, b), ring(1.46, b), ring(1.46, a)],
            [clear, clear, dark, dark],
        );
    }
    let bar = h * 0.078 * closing;
    g.fill(rect(0., 0., w, bar), 0x06070aff);
    g.fill(rect(0., h - bar, w, bar), 0x06070aff);

    // The title hits on the second thump. Let the shock settle before the
    // report appears, while keeping Esc and the touch target live throughout.
    let size = (h * 0.155).min(w * 0.122);
    if age >= 0.14 {
        let t = (age - 0.2).max(0.);
        let scale =
            1. + 0.30 * (1. - t * 12.).max(0.).powi(2) - 0.035 * (t * 19.).sin() * (-6. * t).exp();
        let fade = ((age - 0.14) / 0.06).min(1.);
        let band = rect(0., cy - 0.97 * size, w, 1.94 * size);
        g.fill(band, alpha(0x08080cff, (155. * fade) as u8));
        let s = size * scale;
        title(
            g,
            cx,
            cy - size * 0.14 + s * 0.052,
            s,
            alpha(0x090204ff, (210. * fade) as u8),
            0x090204ff,
        );
        title(
            g,
            cx,
            cy - size * 0.14,
            s,
            mix(0xff5546ff, WHITE, pulse * 0.48),
            0xe51c30ff,
        );
    }
    let fade = ((age - 0.30) * 4.).clamp(0., 1.);
    let font = (size * 0.137).clamp(12., 24.);
    if fade > 0. {
        g.center(
            cx,
            cy + 0.56 * size,
            font,
            alpha(WHITE, (255. * fade) as u8),
            MONO,
            format_args!("{PILOT}   /   {cause}"),
        );
    }
    let button = rect(cx - 106., h - bar.max(52.) - 56., 212., 46.);
    if fade > 0. {
        let color = if g.over(button) { WHITE } else { 0xc3c9d3ff };
        g.rounded(button, 6., alpha(0x070a0eff, (150. * fade) as u8));
        g.center(
            cx,
            button.y + 13.,
            16.,
            alpha(color, (255. * fade) as u8),
            BOLD,
            "Esc    Flight menu",
        );
    }
    g.clicked(button)
}

// Original PASTED lettering. Each row describes the left and right edges of a
// stroke at two heights in the cap box. Slanted faces leave open counters.
fn title(g: &mut Canvas, cx: f32, cy: f32, s: f32, top: Color, bottom: Color) {
    let mut stroke = |x: f32, y0: f32, y1: f32, a: f32, b: f32, c: f32, d: f32| {
        let pt = |dx: f32, y: f32| {
            (
                cx + s * (x + dx - 2.085 + 0.10 * (0.5 - y)),
                cy + s * (y - 0.5),
            )
        };
        let hi = mix(top, bottom, y0);
        let lo = mix(top, bottom, y1);
        g.quad(
            [pt(a, y0), pt(b, y0), pt(d, y1), pt(c, y1)],
            [hi, hi, lo, lo],
        );
    };
    // P
    stroke(0., 0., 0.20, 0., 0.50, 0., 0.62);
    stroke(0., 0.20, 1., 0., 0.24, 0., 0.24);
    stroke(0., 0.20, 0.44, 0.39, 0.62, 0.39, 0.62);
    stroke(0., 0.44, 0.64, 0.24, 0.62, 0.24, 0.50);
    // A
    stroke(0.61, 0., 0.22, 0.17, 0.54, 0.133, 0.577);
    stroke(0.61, 0.22, 1., 0.133, 0.335, 0., 0.24);
    stroke(0.61, 0.22, 1., 0.375, 0.577, 0.47, 0.71);
    stroke(0.61, 0.62, 0.81, 0.28, 0.43, 0.26, 0.45);
    // S
    stroke(1.36, 0., 0.20, 0.12, 0.62, 0., 0.62);
    stroke(1.36, 0.20, 0.39, 0., 0.24, 0., 0.24);
    stroke(1.36, 0.39, 0.61, 0., 0.50, 0.12, 0.62);
    stroke(1.36, 0.61, 0.80, 0.38, 0.62, 0.38, 0.62);
    stroke(1.36, 0.80, 1., 0., 0.62, 0., 0.50);
    // T
    stroke(2.04, 0., 0.21, 0., 0.65, 0., 0.65);
    stroke(2.04, 0.21, 1., 0.20, 0.45, 0.20, 0.45);
    // E
    stroke(2.75, 0., 1., 0., 0.24, 0., 0.24);
    for (y, w) in [(0., 0.61), (0.4, 0.54), (0.8, 0.61)] {
        stroke(2.75, y, y + 0.2, 0.24, w, 0.24, w);
    }
    // D
    stroke(3.43, 0., 0.21, 0., 0.57, 0., 0.74);
    stroke(3.43, 0.21, 0.79, 0., 0.24, 0., 0.24);
    stroke(3.43, 0.21, 0.79, 0.49, 0.74, 0.49, 0.74);
    stroke(3.43, 0.79, 1., 0., 0.74, 0., 0.57);
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::{craft::Craft, flight::EARTH_RADIUS};

    fn bailout(altitude: f64, speed: f64) -> Mission {
        let pod = Craft::decode("KSP7 0 Aa").unwrap();
        let mut run = Start::Splash.run(&pod).unwrap();
        let f = &mut run.sim;
        // Move offshore starts over land for the impact cases.
        f.pos = Vec3::Y * (EARTH_RADIUS + altitude) + Vec3::X * 55.;
        f.vel = f.body.surface_velocity(f.pos) - f.up() * speed;
        run.command(Command::Eva);
        assert!(run.sim.eva().is_some());
        Mission::from_run(run)
    }

    #[test]
    fn eva_loss_cuts_from_map_once_and_leaves_menu_accessible() {
        let mut mission = bailout(160., 24.);
        mission.view = View::Map;
        for _ in 0..600 {
            mission.run.tick();
            if mission.run.sim.eva_lost() {
                break;
            }
        }
        assert!(mission.run.sim.eva_lost());
        let mut frame = platform::Frame::default();
        let mut input = platform::test_input();
        input.dt = 0.1;
        for i in 0..8 {
            let mut g = Canvas::new(&mut frame, &input);
            mission.draw(&mut g, 0., &mut None, &mut CloudQuality::default());
            assert_eq!(g.f.scene[2], 1.);
            let mix = mission.effects.mix.unwrap();
            assert_eq!(mix.loss.gain() > 0., i == 0);
            if i == 7 {
                assert!(
                    g.f.texts[..g.text_count]
                        .iter()
                        .any(|t| t.text.contains("FATAL IMPACT"))
                );
            }
        }
        input.hits[27] = 1;
        mission.keys(&Canvas::new(&mut frame, &input));
        assert!(mission.menu);
        mission.keys(&Canvas::new(&mut frame, &input));
        assert!(!mission.menu);
        input.hits[27] = 0;
        mission.draw(
            &mut Canvas::new(&mut frame, &input),
            0.,
            &mut None,
            &mut Default::default(),
        );
        assert_eq!(mission.effects.mix.unwrap().loss.gain(), 0.);
    }

    #[test]
    fn eva_loss_distinguishes_burnup_from_blackout_and_an_empty_pod_crash() {
        let mut hot = bailout(32000., 5500.);
        for _ in 0..600 {
            hot.run.tick();
            if hot.run.sim.eva_lost() {
                break;
            }
        }
        assert_eq!(Loss::restored(&hot.run.sim).unwrap().cause, "SUIT BURNUP");
        let mut blackout = bailout(2400., 450.);
        for _ in 0..100 {
            blackout.run.tick();
            if blackout.run.sim.blacked_out() {
                break;
            }
        }
        assert!(blackout.run.sim.blacked_out());
        assert!(Loss::restored(&blackout.run.sim).is_none());

        let mut safe = bailout(160., 24.);
        safe.command(Command::SuitChute);
        safe.advance(9.);
        assert_eq!(safe.run.sim.status, Status::Crashed);
        assert!(safe.run.sim.under_canopy());
        assert!(Loss::restored(&safe.run.sim).is_none());
    }
}
