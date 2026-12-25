//! Touches use safe-area points. Only the HUD painter converts to Canvas
//! units. No touch IDs or pixels enter the simulation.
use super::{Command, Mission, Status, View};
use crate::{draw::Canvas, platform::*};
use astral_explorers::touch_joystick::{Corner, Insets, Joystick, Layout, Point, Primitive};

#[derive(Default)]
pub(crate) struct FlightTouch {
    stick: Joystick,
    hud: Option<HudFinger>,
}

// UIKit mirrors just the first finger. If it is steering, a new finger
// can still press Stage, drag THR or open the menu. Never promote a move.
struct HudFinger {
    id: u64,
    point: Point,
    pressed: bool,
    released: bool,
}

impl FlightTouch {
    pub(super) fn axes(&self) -> [i8; 2] {
        self.stick.axes().map(|v| (v * 127.).round() as i8)
    }

    pub(crate) fn handle(&mut self, e: &TouchEvent, primary: Option<u64>) -> bool {
        if self.stick.handle_raw(e.id, e.x, e.y, e.phase) {
            return true;
        }
        let point = Point::new(e.x, e.y);
        if let Some(hud) = &mut self.hud {
            if hud.id != e.id {
                return false;
            }
            match e.phase {
                TOUCH_UP => hud.released = true,
                TOUCH_MOVE if !hud.pressed => hud.point = point,
                TOUCH_CANCEL => self.hud = None,
                _ => {}
            }
            return true;
        }
        if e.phase == TOUCH_DOWN
            && self.stick.owner().is_some()
            && (primary.is_none() || primary == self.stick.owner())
            && self.stick.layout().is_some_and(|l| !l.contains(point))
        {
            self.hud = Some(HudFinger {
                id: e.id,
                point,
                pressed: true,
                released: false,
            });
            return true;
        }
        false
    }

    pub(crate) fn mirror_hud(&mut self, input: &mut Input) {
        if let Some(hud) = &mut self.hud {
            input.mx = hud.point.x;
            input.my = hud.point.y;
            input.pressed = std::mem::take(&mut hud.pressed);
            input.down = !hud.released;
            input.released = hud.released;
            if hud.released {
                self.hud = None;
            }
        }
    }

    pub(crate) fn has_hud_finger(&self) -> bool {
        self.hud.is_some()
    }

    pub(super) fn paint(&self, g: &mut Canvas) {
        let s = g.scale;
        let xy = |p: Point| (p.x / s, p.y / s);
        self.stick.paint(|shape| match shape {
            Primitive::Disk { at, radius, color } => {
                g.circle(at.x / s, at.y / s, radius / s, color)
            }
            Primitive::Ring {
                at,
                radius,
                width,
                color,
            } => g.ring(at.x / s, at.y / s, radius / s, width / s, color),
            Primitive::Line {
                from,
                to,
                width,
                color,
            } => g.line(xy(from), xy(to), width / s, color),
        });
    }
}

impl Mission {
    fn can_steer(&self) -> bool {
        self.view == View::Pilot
            && !self.paused()
            && !self.hud.help
            && !self.replaying
            && self.run.sim.eva().is_none()
            && self.run.sim.status != Status::Crashed
            && self.run.sim.has_control()
            && !self.run.sim.blacked_out()
            && !self.run.sim.dock_passenger()
            && (self.network.is_none() || self.brief().is_some())
    }

    pub(crate) fn prepare_touch(
        &mut self,
        input: &Input,
        scale: f32,
        blocked: bool,
    ) -> &mut FlightTouch {
        // Keep clear of the stage stack and navball/SAS controls, even at
        // the largest UI scale. Narrow windows can use the space above stages.
        let layout = if blocked || !self.can_steer() {
            None
        } else {
            let left = 162. * scale;
            let right = input.width * 0.5 + 237. * scale;
            let viewport =
                |safe| Layout::in_viewport(input.width, input.height, safe, Corner::LowerLeft);
            viewport(Insets {
                left,
                right,
                ..Insets::default()
            })
            .or_else(|| {
                viewport(Insets {
                    right,
                    bottom: 236. * scale,
                    ..Insets::default()
                })
            })
        };
        if self.touch.stick.layout() != layout {
            // A blocked world transition can skip Mission::draw entirely.
            self.cancel_touch();
            self.touch.stick.set_layout(layout);
        }
        &mut self.touch
    }

    pub(super) fn cancel_touch(&mut self) {
        if self.touch.has_hud_finger() {
            self.hud.dragging = false;
        }
        self.touch = FlightTouch::default();
        if self.sticks.analog != [0; 2] {
            self.sticks.analog = [0; 2];
            self.command(Command::Sticks(self.sticks));
        }
    }

    // Some edge commands (including staging) return from keys early. Always
    // deliver changes and releases before the next local simulation tick.
    pub(super) fn sync_touch(&mut self) {
        if self.touch.stick.layout().is_some() && !self.can_steer() {
            self.cancel_touch();
        }
        let axes = self.touch.axes();
        if axes != self.sticks.analog {
            self.sticks.analog = axes;
            self.command(Command::Sticks(self.sticks));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Game, editor::Departure, ui_scale::UiScale};
    use astral_explorers::flight::Body;

    fn event(id: u64, phase: u32, p: Point) -> TouchEvent {
        TouchEvent {
            id,
            phase,
            x: p.x,
            y: p.y,
            _reserved: 0,
        }
    }

    fn phone() -> (Game, Input, Layout) {
        let mut game = Game::default();
        game.start_flight(Departure::Orbit(Body::Earth));
        let mut i = test_input();
        i.width = 752.;
        i.height = 337.;
        let scale = Canvas::layout_scale(&i, game.ui_scale);
        let layout = game
            .mission()
            .prepare_touch(&i, scale, false)
            .stick
            .layout()
            .unwrap();
        (game, i, layout)
    }

    #[test]
    fn touch_flight_analog_input_reaches_the_writer_and_releases() {
        let (mut game, mut i, layout) = phone();
        let mut frame = Frame::default();
        let center = layout.center();
        let r = layout.travel();
        let mut draw = |game: &mut Game, i: &Input, events: &[TouchEvent]| {
            game.render_with_touches(i, &mut frame, events, Some(7), false);
            game.mission().run.sim.pilot_face().gaze
        };
        i.mx = center.x;
        i.my = center.y;
        i.pressed = true;
        i.down = true;
        let down = event(7, TOUCH_DOWN, Point::new(center.x + 0.1 * r, center.y));
        assert_eq!(draw(&mut game, &i, &[down]), [0.; 2]);
        i.pressed = false;
        let up = Point::new(center.x, center.y - 0.57 * r);
        let [yaw, pitch] = draw(&mut game, &i, &[event(7, TOUCH_MOVE, up)]);
        assert_eq!(yaw, 0.);
        assert!((pitch - 0.5).abs() < 0.005);
        assert_eq!(draw(&mut game, &i, &[]), [yaw, pitch]);
        let outside = Point::new(center.x + 3. * r, center.y + 4. * r);
        let [yaw, pitch] = draw(&mut game, &i, &[event(7, TOUCH_MOVE, outside)]);
        assert!((yaw - 0.6).abs() < 0.005 && (pitch + 0.8).abs() < 0.005);
        i.down = false;
        i.released = true;
        i.keys[b'A' as usize] = 1;
        assert_eq!(
            draw(&mut game, &i, &[event(7, TOUCH_UP, outside)]),
            [-1., 0.]
        );
        i.keys.fill(0);
        assert_eq!(draw(&mut game, &i, &[]), [0.; 2]);
        assert!(frame.vertices.iter().any(|v| v.color == 0x10161cba));
    }

    #[test]
    fn touch_flight_steer_and_drag_throttle_in_either_order() {
        for steer_first in [true, false] {
            let (mut game, mut i, l) = phone();
            let scale = Canvas::layout_scale(&i, game.ui_scale);
            let stick = Point::new(l.center().x + l.travel(), l.center().y);
            let throttle = Point::new(i.width * 0.5 - 125. * scale, i.height - 119. * scale);
            let primary = if steer_first { 1 } else { 2 };
            let pointer = if steer_first { stick } else { throttle };
            (i.mx, i.my) = (pointer.x, pointer.y);
            i.pressed = true;
            i.down = true;
            let mut events = [event(1, TOUCH_DOWN, stick), event(2, TOUCH_DOWN, throttle)];
            if !steer_first {
                events.reverse();
            }
            let mut frame = Frame::default();
            game.render_with_touches(&i, &mut frame, &events, Some(primary), false);
            assert_eq!(game.mission().run.sim.pilot_face().gaze, [1., 0.]);
            assert!((game.mission().run.sim.throttle - 0.5).abs() < 0.001);
            i.pressed = false;
            let top = Point::new(throttle.x, throttle.y - 60. * scale);
            if !steer_first {
                i.my = top.y;
            }
            game.render_with_touches(
                &i,
                &mut frame,
                &[event(2, TOUCH_MOVE, top)],
                Some(primary),
                false,
            );
            assert!(game.mission().run.sim.throttle > 0.8);
            assert_eq!(game.mission().run.sim.pilot_face().gaze, [1., 0.]);
        }
    }

    #[test]
    fn touch_flight_ignite_with_second_finger_and_cancel_without_repeating() {
        let (mut game, mut i, l) = phone();
        game.launch();
        let s = Canvas::layout_scale(&i, game.ui_scale);
        let stick = Point::new(l.center().x + l.travel(), l.center().y);
        let stage = Point::new(80. * s, i.height - 23. * s);
        let mut frame = Frame::default();
        let events = [
            event(1, TOUCH_DOWN, stick),
            event(2, TOUCH_DOWN, stage),
            event(2, TOUCH_UP, stage),
        ];
        i.pressed = true;
        i.down = true;
        (i.mx, i.my) = (stick.x, stick.y);
        game.render_with_touches(&i, &mut frame, &events, Some(1), false);
        assert_eq!(game.mission().run.sim.status, Status::Flying);
        let stages = game.mission().run.sim.stages().len();
        i.pressed = false;
        game.render_with_touches(&i, &mut frame, &[], Some(1), false);
        assert_eq!(game.mission().run.sim.pilot_face().gaze, [1., 0.]);
        i.down = false;
        game.render_with_touches(
            &i,
            &mut frame,
            &[event(1, TOUCH_CANCEL, stage)],
            Some(1),
            false,
        );
        assert_eq!(game.mission().run.sim.stages().len(), stages);
        assert_eq!(game.mission().run.sim.pilot_face().gaze, [0.; 2]);
    }

    #[test]
    fn touch_flight_interruptions_neutralize_and_never_reacquire_on_move() {
        for reason in [
            "cancel", "resize", "focus", "batch", "pause", "map", "help", "menu",
        ] {
            let (mut game, mut i, l) = phone();
            let p = Point::new(l.center().x - l.travel(), l.center().y);
            let mut frame = Frame::default();
            let mut draw = |game: &mut Game, i: &Input, phase, cancelled| {
                game.render_with_touches(i, &mut frame, &[event(1, phase, p)], Some(1), cancelled);
                game.mission().sticks.analog
            };
            assert_eq!(draw(&mut game, &i, TOUCH_DOWN, false), [-127, 0]);
            let toggle = match reason {
                "resize" => {
                    i.height += 40.;
                    None
                }
                "focus" => {
                    i.focus_lost = true;
                    None
                }
                "pause" => Some(b'P'),
                "map" => Some(b'M'),
                "help" => Some(b'/'),
                "menu" => Some(27),
                _ => None,
            };
            if let Some(key) = toggle {
                i.hits[key as usize] = 1;
            }
            let phase = if reason == "cancel" {
                TOUCH_CANCEL
            } else {
                TOUCH_MOVE
            };
            assert_eq!(
                draw(&mut game, &i, phase, reason == "batch"),
                [0; 2],
                "{reason}"
            );
            i.focus_lost = false;
            assert_eq!(draw(&mut game, &i, TOUCH_MOVE, false), [0; 2], "{reason}");
            i.hits.fill(0);
            assert_eq!(draw(&mut game, &i, TOUCH_MOVE, false), [0; 2], "{reason}");
        }
    }

    #[test]
    fn touch_flight_reserves_the_stage_stack_and_dial_and_suppresses_mirrored_pointer() {
        let (mut game, mut i, _) = phone();
        for (w, h) in [
            (667., 310.),
            (752., 337.),
            (1024., 710.),
            (768., 950.),
            (390., 760.),
        ] {
            for size in [UiScale::MIN, UiScale::MAX] {
                game.ui_scale = size;
                (i.width, i.height) = (w, h);
                let s = Canvas::layout_scale(&i, size);
                let l = game
                    .mission()
                    .prepare_touch(&i, s, false)
                    .stick
                    .layout()
                    .unwrap();
                let p = l.center();
                assert!(p.x + l.radius() < w * 0.5 - 237. * s);
                assert!(p.x - l.radius() > 162. * s || p.y + l.radius() < h - 236. * s);
                i.pressed = true;
                i.down = true;
                i.released = true;
                let down = event(9, TOUCH_DOWN, p);
                let up = event(9, TOUCH_UP, p);
                for events in [&[down][..], &[], &[up]] {
                    let routed = game
                        .route_camera_touches(&i, events, Some(9), false, false)
                        .unwrap();
                    assert!(!routed.pressed && !routed.down && !routed.released);
                    assert_eq!((routed.mx, routed.my), (-1., -1.));
                }
            }
        }
    }
}
