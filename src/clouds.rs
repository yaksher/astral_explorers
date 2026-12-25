//! The game retains this visual preference when a flight ends.
use crate::draw::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum CloudQuality {
    Off = 0,
    Fast = 1,
    #[default]
    Balanced = 2,
    High = 3,
}

impl CloudQuality {
    const OPTIONS: [(Self, &'static str, f32); 4] = [
        (Self::Off, "Off", 48.),
        (Self::Fast, "Fast", 56.),
        (Self::Balanced, "Balanced", 89.),
        (Self::High, "High", 56.),
    ];

    fn parse(value: &str) -> Option<Self> {
        Self::OPTIONS
            .into_iter()
            .find(|(_, label, _)| label.eq_ignore_ascii_case(value))
            .map(|(quality, _, _)| quality)
    }

    pub fn startup() -> Result<Self, &'static str> {
        let Some(value) = std::env::var_os("ASTRAL_EXPLORERS_CLOUDS") else {
            return Ok(Self::default());
        };
        value
            .to_str()
            .and_then(Self::parse)
            .ok_or("ASTRAL_EXPLORERS_CLOUDS expects off, fast, balanced or high")
    }

    pub fn selector(&mut self, g: &mut Canvas, row: Rect) {
        well(g, row);
        g.txt(row.x + 14., row.y + 14., 12., WHITE, BOLD, "CLOUDS");
        let mut x = row.x + 84.;
        let options = Self::OPTIONS.map(|(quality, label, width)| {
            let button = rect(x, row.y + 5., width, row.h - 10.);
            x = button.right() + 4.;
            (quality, label, button)
        });
        for &(quality, _, button) in &options {
            if g.clicked(button) {
                *self = quality;
            }
        }
        for (quality, label, button) in options {
            key(g, button, label, *self == quality);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Game,
        platform::{Frame, Input, measure, test_input},
    };

    fn press(key: u8) -> Input {
        let mut input = test_input();
        input.hits[key as usize] = 1;
        input
    }

    fn click(frame: &Frame, label: &str) -> Input {
        let button = frame.texts[..frame.active_labels]
            .iter()
            .find(|t| t.text == label)
            .expect("menu option");
        let mut input = test_input();
        input.mx = button.x + 0.5 * measure(label, button.size, button.font);
        input.my = button.y + 0.5 * button.size;
        input.pressed = true;
        input
    }

    #[test]
    fn cloud_menu_and_capture_names_select_the_same_shader_modes() {
        let mut game = Game::default();
        game.launch();
        let mut frame = Frame::default();
        game.render(&press(b' '), &mut frame);
        assert_eq!(frame.scene[18], 2.);
        let time = game.mission().run.sim.time;
        game.render(&press(27), &mut frame);
        let shows = |frame: &Frame, label| {
            frame.texts[..frame.active_labels]
                .iter()
                .any(|text| text.text == label)
        };
        assert!(shows(&frame, "REVERT TO VAB") && !shows(&frame, "CLOUDS"));
        game.render(&click(&frame, "GRAPHICS"), &mut frame);
        assert!(shows(&frame, "CLOUDS") && !shows(&frame, "REVERT TO VAB"));
        for (number, label) in ["Off", "Fast", "Balanced", "High"].into_iter().enumerate() {
            game.render(&click(&frame, label), &mut frame);
            assert_eq!(game.mission().run.sim.time, time);
            assert_eq!(frame.scene[18], number as f32);
            assert_eq!(
                CloudQuality::parse(&label.to_lowercase()),
                Some(game.clouds)
            );
        }
        assert_eq!(CloudQuality::parse("unknown"), None);
        game.render(&press(27), &mut frame);
        game.render(&press(b'M'), &mut frame);
        assert_eq!(frame.scene[2], 2.);
        assert_eq!(frame.scene[30], 3.);
        assert!(frame.scene[18] > 3.); // Map focal length.
        game.render(&press(27), &mut frame);
        assert!(shows(&frame, "REVERT TO VAB") && !shows(&frame, "CLOUDS"));
        game.render(&click(&frame, "GRAPHICS"), &mut frame);
        game.render(&click(&frame, "Fast"), &mut frame);
        assert_eq!(frame.scene[2], 1.);
        assert_eq!(frame.scene[18], 1.);
        game.render(&press(27), &mut frame);
        assert_eq!(frame.scene[30], 1.);
    }

    #[test]
    fn cloud_choice_survives_retry_and_return_to_assembly() {
        let mut game = Game::default();
        game.launch();
        let mut frame = Frame::default();
        game.render(&press(27), &mut frame);
        game.render(&click(&frame, "GRAPHICS"), &mut frame);
        game.render(&click(&frame, "High"), &mut frame);
        game.render(&click(&frame, "FLIGHT"), &mut frame);
        game.render(&click(&frame, "REVERT TO LAUNCH"), &mut frame);
        game.render(&test_input(), &mut frame);
        assert_eq!(frame.scene[18], 3.);
        game.render(&press(27), &mut frame);
        game.render(&click(&frame, "REVERT TO VAB"), &mut frame);
        assert!(matches!(game.screen, crate::Screen::Bay));
        game.render(&test_input(), &mut frame);
        assert_eq!(frame.scene[18], 0.);
        game.launch();
        game.render(&test_input(), &mut frame);
        assert_eq!(frame.scene[18], 3.);
    }
}
