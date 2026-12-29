//! Shared manual link controls. Each tool starts with symmetry enabled.
use super::*;

#[derive(Default)]
pub(super) struct Scope {
    single: bool,
}

impl Scope {
    pub fn grouped(&self, g: &Canvas) -> bool {
        !self.single && g.i.keys[crate::platform::ALT] == 0
    }

    pub fn draw(&mut self, g: &mut Canvas) {
        let button = rect(620., g.h - FOOT + 3., 140., FOOT - 6.);
        if g.clicked(button) {
            self.single = !self.single;
        }
        let grouped = self.grouped(g);
        key(
            g,
            button,
            if grouped {
                "Symmetry on"
            } else {
                "Single copy"
            },
            grouped,
        );
        g.txt(
            button.right() + 14.,
            button.cy() - 8.,
            13.,
            STEEL,
            NORMAL,
            "Hold Option / Alt for one",
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Game,
        platform::{Frame, TOUCH_DOWN, TOUCH_UP, TouchEvent, test_input},
        ui_scale::UiScale,
    };

    #[test]
    fn both_link_tools_offer_the_same_touch_override() {
        let mut game = Game {
            ui_scale: UiScale::MAX,
            ..Game::default()
        };
        let mut input = test_input();
        input.width *= 0.5;
        input.height *= 0.5;
        let mut frame = Frame::default();
        let draw = |game: &mut Game, frame: &mut Frame, events: &[TouchEvent]| {
            *frame = Frame::default();
            game.render_with_touches(&input, frame, events, Some(1), false);
        };
        for weld in [false, true] {
            if weld {
                game.editor.open_welds();
            } else {
                game.editor.open_struts();
            }
            let before = game.editor.craft.clone();
            draw(&mut game, &mut frame, &[]);
            for (from, to) in [
                ("Symmetry on", "Single copy"),
                ("Single copy", "Symmetry on"),
            ] {
                let label = frame.texts.iter().find(|t| t.text == from).unwrap();
                let events = [TOUCH_DOWN, TOUCH_UP].map(|phase| TouchEvent {
                    id: 1,
                    phase,
                    x: label.x + 3.,
                    y: label.y + 3.,
                    ..TouchEvent::default()
                });
                draw(&mut game, &mut frame, &events);
                assert!(frame.texts.iter().any(|t| t.text == to));
                assert_eq!(game.editor.craft, before);
            }
            game.editor.struts = None;
            game.editor.welding = None;
        }
    }
}
