//! Session-wide flight effects. Capture overrides use the same settings.

use crate::{clouds::CloudQuality, draw::*};

pub(crate) const HEIGHT: f32 = 272.;

pub(crate) fn settings(g: &mut Canvas, body: Rect, clouds: &mut CloudQuality) {
    let row = |y, height| rect(body.x, body.y + y, body.w, height);
    clouds.selector(g, row(0., 44.));
    crate::terrain_quality::selector(g, row(52., 64.));
    g.f.graphics.lighting = toggle(
        g,
        row(124., 44.),
        "EXHAUST & HEAT LIGHTING",
        g.f.graphics.lighting,
        None,
    );
    g.f.graphics.distortion = toggle(
        g,
        row(176., 44.),
        "HEAT DISTORTION",
        g.f.graphics.distortion,
        None,
    );
    crate::ui_scale::selector(g, row(228., 44.), false);
}

#[derive(Clone, Copy)]
pub(crate) struct Graphics {
    pub lighting: bool,
    pub distortion: bool,
}
impl Default for Graphics {
    fn default() -> Self {
        Self {
            lighting: true,
            distortion: true,
        }
    }
}

fn flag(name: &str, default: bool) -> Result<bool, &'static str> {
    match std::env::var_os(name).as_deref().map(|v| v.to_str()) {
        None => Ok(default),
        Some(Some("on" | "1")) => Ok(true),
        Some(Some("off" | "0")) => Ok(false),
        _ => Err("Expected on or off for the graphics effect"),
    }
}

impl Graphics {
    pub fn startup() -> Result<Self, &'static str> {
        let defaults = Self::default();
        Ok(Self {
            lighting: flag("ASTRAL_EXPLORERS_LOCAL_LIGHTS", defaults.lighting)?,
            distortion: flag("ASTRAL_EXPLORERS_HEAT_DISTORTION", defaults.distortion)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Game,
        platform::{Frame, test_input},
    };

    #[test]
    fn graphics_switches_change_the_frame_without_unpausing() {
        let mut game = Game::default();
        game.launch();
        game.mission().capture_graphics();
        let mut frame = Frame::default();
        game.render(&test_input(), &mut frame);
        let time = game.mission().run.sim.time;
        let mut toggle = |label: &str, slot: usize| {
            let initial = frame.scene[slot];
            for expected in [1. - initial, initial] {
                let t = frame.texts[..frame.active_labels]
                    .iter()
                    .find(|t| t.text == label)
                    .unwrap();
                let mut input = test_input();
                input.mx = t.x + 5.;
                input.my = t.y + t.size * 0.5;
                input.pressed = true;
                game.render(&input, &mut frame);
                assert_eq!(frame.scene[slot], expected);
                assert_eq!(game.mission().run.sim.time, time);
            }
        };
        toggle("EXHAUST & HEAT LIGHTING", 68);
        toggle("HEAT DISTORTION", 83);
    }
}
