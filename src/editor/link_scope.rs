//! Shared manual link controls. Each tool starts with symmetry enabled.
use super::*;
use crate::platform::{ALT, OPTION_CLICK};

#[derive(Default)]
pub(super) struct Scope {
    single: bool,
}

impl Scope {
    pub fn grouped(&self, g: &Canvas) -> bool {
        // The modifier may have changed since mouse-down. Hover follows
        // the live key, but the edit belongs to the original press.
        let option = if g.i.pressed {
            g.i.hits[OPTION_CLICK]
        } else {
            g.i.keys[ALT]
        };
        !self.single && option == 0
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
    use super::Craft;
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
        let tap = |game: &mut Game, frame: &mut Frame, text: &str| {
            let label = frame.texts.iter().find(|t| t.text == text).unwrap();
            let events = [TOUCH_DOWN, TOUCH_UP].map(|phase| TouchEvent {
                id: 1,
                phase,
                x: label.x + 3.,
                y: label.y + 3.,
                ..TouchEvent::default()
            });
            draw(game, frame, &events);
        };
        for weld in [false, true] {
            if weld {
                let pair = include_str!("../../examples/tapered-weld.craft");
                game.editor.replace(Craft::decode(pair).unwrap());
                game.editor.open_welds();
            } else {
                game.editor.open_struts();
            }
            let before = game.editor.craft.clone();
            draw(&mut game, &mut frame, &[]);
            for (from, to, row, remaining) in [
                ("Symmetry on", "Single copy", "01", 1),
                ("Single copy", "Symmetry on", "02", 0),
            ] {
                tap(&mut game, &mut frame, from);
                draw(&mut game, &mut frame, &[]);
                assert!(frame.texts.iter().any(|t| t.text == to));
                if weld {
                    // First deselect one of two seams, then the whole pair.
                    tap(&mut game, &mut frame, row);
                    let selected = frame.texts.iter().filter(|t| t.text == "ADD").count();
                    assert_eq!(selected, remaining);
                }
                assert_eq!(game.editor.craft, before);
            }
            game.editor.struts = None;
            game.editor.welding = None;
        }
    }
}
