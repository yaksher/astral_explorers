//! Construction uses the same hit test, preview and transaction as the mouse.
//! Only a moving finger lifts a part. The draft never outlives that finger.
use super::*;
use crate::controls::Pointer;
use crate::touch_gesture::Outcome;

impl Editor {
    pub(crate) fn places_parts(&self) -> bool {
        self.tools.tool == Tool::Place
    }

    pub(crate) fn cancel_touch(&mut self) {
        self.touch_part = None;
        self.grip = None;
        self.stage_drag = None;
        self.handle = None;
    }

    pub(crate) fn prepare_touch(
        &mut self,
        g: &mut Canvas,
        pointer: Option<Pointer>,
        scene: Outcome,
    ) {
        if scene.paired || pointer.is_none() {
            self.cancel_touch();
        }
        let mut delta = scene.delta;
        if !scene.paired
            && self.places_parts()
            && let Some(p) = pointer
        {
            let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
            if let Some(start) = scene.scene_down {
                // Use this frame's committed mesh, including parked groups.
                // The previous frame may have shown a preview or a different bench.
                self.part_window = None;
                let camera = self.parked_scene.draw(
                    self.view,
                    g,
                    bay,
                    &self.orbit,
                    &self.craft,
                    &self.report,
                );
                let cursor = (g.mx, g.my);
                (g.mx, g.my) = (start.x, start.y);
                self.touch_part = camera.pick(g);
                (g.mx, g.my) = cursor;
            }
            if let Some(index) = self.touch_part {
                // Camera motion is reserved for one finger on empty space.
                delta.orbit_x = 0.;
                delta.orbit_y = 0.;
                if self.grip.is_none() && (p.dragged || p.quick_tap()) {
                    let camera = self.view.camera(bay, &self.orbit);
                    (g.mx, g.my) = (p.start.x / g.scale, p.start.y / g.scale);
                    self.copy = self.closest_copy(g, &camera, index);
                    if p.quick_tap() {
                        self.open_part(g, index);
                    } else {
                        self.selected = Some(index);
                        if index == self.craft.root() {
                            self.pick_up_vehicle(g, &camera);
                        } else {
                            self.pick_up(index, false, false);
                        }
                    }
                }
                if self.grip.is_some() {
                    (g.mx, g.my) = (p.at.x / g.scale, p.at.y / g.scale);
                }
            } else if p.quick_tap() && scene.tap.is_some() {
                self.selected = None;
            }
            if p.released {
                self.touch_part = None;
            }
        }
        self.touch_camera(delta);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Game,
        platform::{
            Frame, Input, TOUCH_CANCEL, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP, TouchEvent, test_input,
        },
        ui_scale::UiScale,
    };

    type XY = (f32, f32);
    fn event(phase: u32, (x, y): XY) -> TouchEvent {
        TouchEvent {
            id: 1,
            phase,
            x,
            y,
            ..TouchEvent::default()
        }
    }
    fn phone(horizontal: bool) -> (Game, Input) {
        let mut game = Game {
            ui_scale: UiScale::MAX,
            ..Game::default()
        };
        if horizontal {
            game.editor = Editor::plane_bench();
        }
        let mut i = test_input();
        // Non-unit UI scaling. The backend supplies contacts only.
        i.width *= 0.5;
        i.height *= 0.5;
        (game, i)
    }
    fn draw(game: &mut Game, i: &Input, events: &[TouchEvent]) {
        game.render_with_touches(i, &mut Frame::default(), events, Some(1), false);
    }
    fn center(e: &Editor, index: usize) -> XY {
        let cam = e
            .view
            .camera(rect(0., TOP, 1340., 850. - TOP - FOOT), &e.orbit);
        let [x, y, z] = e
            .report
            .instances()
            .iter()
            .find(|v| v.index == index)
            .unwrap()
            .center();
        let (x, y) = cam.project(x, -y, z);
        (x * 0.5, y * 0.5)
    }
    fn tile(e: &mut Editor) -> (XY, Part) {
        let index = craft::parts().iter().position(|p| p.axial()).unwrap();
        let tile = e.catalogue_scroll.reveal(850., index);
        ((tile.cx() * 0.5, tile.cy() * 0.5), craft::parts()[index])
    }

    #[test]
    fn first_tile_tap_starts_at_the_default_position() {
        for horizontal in [false, true] {
            for batched in [false, true] {
                let (mut game, i) = phone(horizontal);
                game.editor.replace(Craft::empty());
                let (from, part) = tile(&mut game.editor);
                let focus = game.editor.view.focus;
                let history = game.editor.undo.len();
                let tap = [event(TOUCH_DOWN, from), event(TOUCH_UP, from)];
                if batched {
                    draw(&mut game, &i, &tap);
                } else {
                    draw(&mut game, &i, &tap[..1]);
                    assert!(game.editor.craft.is_empty());
                    draw(&mut game, &i, &tap[1..]);
                }
                let e = &game.editor;
                assert_eq!(e.craft.part(0), Some(part));
                assert!(e.grip.is_none());
                assert_eq!(e.undo.len(), history + 1);
                assert_eq!(
                    e.view.tip + floating::vec3(e.report.instances()[0].center()),
                    focus
                );
            }
        }
    }

    #[test]
    fn touch_catalogue_drops_only_on_release_and_accepts_batched_drags() {
        for horizontal in [false, true] {
            for batched in [false, true] {
                let (mut game, i) = phone(horizontal);
                game.editor.replace(Craft::empty());
                let (from, part) = tile(&mut game.editor);
                let to = (335., 215.);
                let undo = game.editor.undo.len();
                let events = [
                    event(TOUCH_DOWN, from),
                    event(TOUCH_MOVE, to),
                    event(TOUCH_UP, to),
                ];
                if batched {
                    draw(&mut game, &i, &events);
                } else {
                    draw(&mut game, &i, &events[..1]);
                    draw(&mut game, &i, &events[1..2]);
                    assert!(game.editor.grip.is_some() && game.editor.craft.is_empty());
                    draw(&mut game, &i, &events[2..]);
                }
                assert_eq!(game.editor.craft.part(0), Some(part));
                assert!(game.editor.grip.is_none());
                assert_eq!(game.editor.undo.len(), undo + 1);
                game.editor.history(true);
                assert!(game.editor.craft.is_empty());
            }
        }
    }

    #[test]
    fn touch_part_tap_opens_settings_without_picking_up_or_mutating() {
        for horizontal in [false, true] {
            let (mut game, i) = phone(horizontal);
            let at = center(&game.editor, game.editor.craft.root());
            let before = game.editor.craft.clone();
            draw(&mut game, &i, &[event(TOUCH_DOWN, at)]);
            assert!(game.editor.grip.is_none() && game.editor.part_window.is_none());
            draw(&mut game, &i, &[event(TOUCH_UP, (at.0 + 1., at.1))]);
            assert!(
                game.editor.part_window.is_some(),
                "tap at {at:?}, hangar {horizontal}"
            );
            assert_eq!(game.editor.craft, before);
            assert!(game.editor.undo.is_empty() && game.editor.grip.is_none());
        }
    }

    #[test]
    fn touch_and_mouse_drafts_do_not_cross_control_paths() {
        use crate::controls::Controls;
        let (mut game, mut i) = phone(false);
        game.editor.replace(Craft::empty());
        let undo = game.editor.undo.len();
        let (from, _) = tile(&mut game.editor);
        draw(&mut game, &i, &[event(TOUCH_DOWN, from)]);
        assert!(game.editor.grip.is_some());
        let mut mouse = |game: &mut Game, (x, y), pressed| {
            (i.mx, i.my) = (x, y);
            i.pressed = pressed;
            i.down = pressed;
            i.released = !pressed;
            game.render_with_controls(&i, &mut Frame::default(), Controls::KeyboardMouse);
        };
        mouse(&mut game, (335., 215.), true);
        assert!(game.editor.craft.is_empty() && game.editor.grip.is_none());
        mouse(&mut game, from, true);
        mouse(&mut game, (335., 215.), false);
        assert!(!game.editor.craft.is_empty() && game.editor.grip.is_none());
        mouse(&mut game, from, true);
        assert!(game.editor.grip.is_some());
        draw(&mut game, &i, &[event(TOUCH_DOWN, (335., 215.))]);
        assert!(game.editor.grip.is_none());
        assert_eq!(game.editor.undo.len(), undo + 1);
    }

    #[test]
    fn touch_translate_handle_keeps_the_drag_and_commits_once() {
        let (mut game, i) = phone(false);
        let e = &mut game.editor;
        e.tools.tool = Tool::Translate;
        e.orbit.zoom = 0.75;
        e.selected = Some(1);
        let cam = e
            .view
            .camera(rect(0., TOP, 1340., 850. - TOP - FOOT), &e.orbit);
        let [x, y, z] = e.report.instances()[1].center();
        let shaft = |offset| {
            let (x, y) = cam.project(x + offset, -y, z);
            (x * 0.5, y * 0.5)
        };
        draw(&mut game, &i, &[event(TOUCH_DOWN, shaft(1.7))]);
        assert!(game.editor.handle.is_some());
        draw(&mut game, &i, &[event(TOUCH_MOVE, shaft(2.7))]);
        assert!(game.editor.undo.is_empty());
        draw(&mut game, &i, &[event(TOUCH_UP, shaft(2.7))]);
        assert_eq!(game.editor.craft.pose(1).unwrap().offset, [100, 0, 0]);
        assert_eq!(game.editor.undo.len(), 1);
    }

    #[test]
    fn touch_parks_a_subassembly_on_lift_and_undo_restores_it() {
        let (mut game, i) = phone(false);
        let before = game.editor.craft.clone();
        let camera = game.editor.touch_camera_values();
        let index = game
            .editor
            .report
            .instances()
            .iter()
            .find(|v| v.part == Part::Core)
            .unwrap()
            .index;
        let from = center(&game.editor, index);
        let to = (468.5, 157.5);
        draw(&mut game, &i, &[event(TOUCH_DOWN, from)]);
        draw(&mut game, &i, &[event(TOUCH_MOVE, to)]);
        assert!(game.editor.grip.is_some());
        assert_eq!(game.editor.craft, before);
        draw(&mut game, &i, &[event(TOUCH_UP, to)]);
        let after = &game.editor.craft;
        assert_eq!(
            after.floating_part(game.editor.selected.unwrap()),
            Some(Part::Core)
        );
        assert!(after.floating_count() > 1);
        assert_eq!(game.editor.touch_camera_values(), camera);
        assert_eq!(game.editor.undo.len(), 1);
        game.editor.history(true);
        assert_eq!(game.editor.craft, before);
    }

    #[test]
    fn touch_batched_stage_drag_uses_the_release_row() {
        let (mut game, i) = phone(false);
        let from = (598., 356.5);
        let to = (598., 282.5);
        let row = game
            .editor
            .report
            .groups
            .iter()
            .position(|g| g.actions.contains(&4))
            .unwrap();
        draw(
            &mut game,
            &i,
            &[
                event(TOUCH_DOWN, from),
                event(TOUCH_MOVE, to),
                event(TOUCH_UP, to),
            ],
        );
        assert!(game.editor.report.groups[row].actions.contains(&9));
        assert!(game.editor.part_window.is_none() && game.editor.stage_drag.is_none());
        assert_eq!(game.editor.undo.len(), 1);
    }

    #[test]
    fn touch_long_hold_is_inert_and_quick_stage_icon_tap_opens_menu() {
        let (mut game, mut i) = phone(false);
        i.dt = 0.1;
        let at = center(&game.editor, game.editor.craft.root());
        draw(&mut game, &i, &[event(TOUCH_DOWN, at)]);
        for _ in 0..4 {
            draw(&mut game, &i, &[]);
        }
        draw(&mut game, &i, &[event(TOUCH_UP, at)]);
        assert!(game.editor.part_window.is_none() && game.editor.grip.is_none());
        let icon = (598., 356.5);
        draw(&mut game, &i, &[event(TOUCH_DOWN, icon)]);
        draw(&mut game, &i, &[event(TOUCH_UP, icon)]);
        assert_eq!(game.editor.selected, Some(9));
        assert!(game.editor.part_window.is_some() && game.editor.stage_drag.is_none());
        assert!(game.editor.undo.is_empty());
    }

    #[test]
    fn touch_release_moves_vehicle_once_and_cancel_or_second_contact_aborts() {
        for end in [TOUCH_UP, TOUCH_CANCEL, TOUCH_DOWN] {
            let (mut game, i) = phone(false);
            let at = center(&game.editor, game.editor.craft.root());
            let to = (at.0 + 45., at.1);
            let before = game.editor.view.tip;
            let camera = game.editor.touch_camera_values();
            draw(&mut game, &i, &[event(TOUCH_DOWN, at)]);
            draw(&mut game, &i, &[event(TOUCH_MOVE, to)]);
            assert!(
                game.editor
                    .grip
                    .as_ref()
                    .is_some_and(|g| g.vehicle_grab.is_some())
            );
            assert_eq!(game.editor.view.tip, before);
            assert_eq!(game.editor.touch_camera_values(), camera);
            if end == TOUCH_DOWN {
                let second = TouchEvent {
                    id: 2,
                    ..event(TOUCH_DOWN, (to.0 + 55., to.1))
                };
                draw(&mut game, &i, &[second]);
                draw(
                    &mut game,
                    &i,
                    &[
                        event(TOUCH_UP, to),
                        TouchEvent {
                            phase: TOUCH_UP,
                            ..second
                        },
                    ],
                );
            } else {
                draw(&mut game, &i, &[event(end, to)]);
            }
            assert_eq!(game.editor.undo.len(), usize::from(end == TOUCH_UP));
            assert_eq!(game.editor.view.tip != before, end == TOUCH_UP);
            assert!(game.editor.grip.is_none() && game.editor.part_window.is_none());
        }
    }

    #[test]
    fn touch_catalogue_tap_off_bay_release_and_resize_leave_no_draft() {
        let (mut game, mut i) = phone(false);
        let (from, _) = tile(&mut game.editor);
        for to in [from, (580., 135.)] {
            draw(&mut game, &i, &[event(TOUCH_DOWN, from)]);
            draw(&mut game, &i, &[event(TOUCH_UP, to)]);
            assert!(game.editor.grip.is_none() && game.editor.undo.is_empty());
        }
        draw(&mut game, &i, &[event(TOUCH_DOWN, from)]);
        i.width += 30.;
        draw(&mut game, &i, &[event(TOUCH_UP, (335., 215.))]);
        assert!(game.editor.grip.is_none() && game.editor.undo.is_empty());
    }
}
