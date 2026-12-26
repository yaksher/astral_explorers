//! Neutral visual input tests through the application's actual render callback.
//! Synthetic touch slices avoid changing the native desktop Input structure.
use super::*;
use crate::platform::{self, TouchEvent, test_input};

fn event(id: u64, phase: u32, x: f32, y: f32) -> TouchEvent {
    TouchEvent {
        id,
        x,
        y,
        phase,
        _reserved: 0,
    }
}

fn route(game: &mut Game, input: &Input, id: u64, events: &[TouchEvent]) -> Input {
    game.route_touch(
        input,
        controls::Touches {
            events,
            primary: Some(id),
            cancelled: false,
        },
        false,
    )
}

fn draw_touch(
    game: &mut Game,
    frame: &mut Frame,
    input: &Input,
    events: &[TouchEvent],
    primary: Option<u64>,
) {
    *frame = Frame::default();
    game.render_with_touches(input, frame, events, primary, false);
}

#[test]
fn mobile_bay_and_hangar_camera_gesture_reaches_visual_callback() {
    for horizontal in [false, true] {
        let mut game = Game::default();
        if horizontal {
            game.editor = Editor::plane_bench();
        }
        let mut frame = Frame::default();
        let mut input = test_input();
        // Exercise a non-unit UI scale from the real Canvas layout formula.
        input.width = 1608.;
        input.height = 1020.;
        let scale = Canvas::layout_scale(&input, game.ui_scale);
        let (x, y) = (420. * scale, 230. * scale);
        let initial = game.editor.touch_camera_values();
        let original_name = game.editor.design_name().to_owned();
        let original_count = game.editor.craft.count();
        input.pressed = true;
        input.down = true;
        input.mx = x;
        input.my = y;
        draw_touch(
            &mut game,
            &mut frame,
            &input,
            &[event(1, platform::TOUCH_DOWN, x, y)],
            Some(1),
        );
        assert_eq!(game.editor.touch_camera_values(), initial);
        assert!(game.editor.touch_camera_enabled());
        assert_eq!(frame.scene[2], 0.);
        input.pressed = false;
        input.mx = x + 20. * scale;
        draw_touch(
            &mut game,
            &mut frame,
            &input,
            &[event(1, platform::TOUCH_MOVE, input.mx, y)],
            Some(1),
        );
        let moved = game.editor.touch_camera_values();
        assert!((moved.0 - (initial.0 - 0.008 * 16.)).abs() < 1e-5);
        assert_eq!(moved.2, initial.2);
        // A second finger immediately changes the gesture mode, not zoom.
        let x2 = x + 100. * scale;
        let y2 = y + 20. * scale;
        draw_touch(
            &mut game,
            &mut frame,
            &input,
            &[event(2, platform::TOUCH_DOWN, x2, y2)],
            Some(1),
        );
        assert_eq!(game.editor.touch_camera_values(), moved);
        let center = (frame.scene[32], frame.scene[33]);
        input.mx += 25. * scale;
        input.my = y - 40. * scale;
        draw_touch(
            &mut game,
            &mut frame,
            &input,
            &[
                event(1, platform::TOUCH_MOVE, input.mx, input.my),
                event(2, platform::TOUCH_MOVE, x2 + 25. * scale, y2 - 40. * scale),
            ],
            Some(1),
        );
        assert_eq!(game.editor.touch_camera_values(), moved);
        assert!((frame.scene[32] - center.0 - 25.).abs() < 1e-4);
        assert!((frame.scene[33] - center.1 + 40.).abs() < 1e-4);
        draw_touch(
            &mut game,
            &mut frame,
            &input,
            &[
                event(
                    1,
                    platform::TOUCH_MOVE,
                    input.mx - 40. * scale,
                    input.my - 10. * scale,
                ),
                event(2, platform::TOUCH_MOVE, x2 + 65. * scale, y2 - 30. * scale),
            ],
            Some(1),
        );
        let zoomed = game.editor.touch_camera_values();
        assert_eq!(zoomed.0, moved.0);
        assert_eq!(zoomed.1, moved.1);
        assert!((zoomed.2 - moved.2 * 2.).abs() < 1e-5);
        assert_eq!(game.editor.design_name(), original_name);
        assert_eq!(game.editor.craft.count(), original_count);
        assert!(game.editor.touch_camera_enabled());
    }
}

#[test]
fn neutral_ui_mirror_capture_does_not_join_camera_gesture() {
    let mut game = Game::default();
    let mut frame = Frame::default();
    let mut input = test_input();
    // Top-left empty chrome is an ordinary neutral UI-owned touch; the
    // second finger starts in the scene and remains independently useful.
    input.mx = 10.;
    input.my = 10.;
    input.pressed = true;
    input.down = true;
    draw_touch(
        &mut game,
        &mut frame,
        &input,
        &[
            event(10, platform::TOUCH_DOWN, 10., 10.),
            event(11, platform::TOUCH_DOWN, 700., 350.),
        ],
        Some(10),
    );
    let begin = game.editor.touch_camera_values();
    input.pressed = false;
    // The captured first finger crosses into the scene; it remains UI-owned.
    input.mx = 700.;
    input.my = 300.;
    draw_touch(
        &mut game,
        &mut frame,
        &input,
        &[
            event(10, platform::TOUCH_MOVE, 700., 300.),
            event(11, platform::TOUCH_MOVE, 725., 350.),
        ],
        Some(10),
    );
    let moved = game.editor.touch_camera_values();
    assert!(moved.0 < begin.0);
    assert_eq!(moved.2, begin.2);
    // A focus-lost callback arrives without a drawable and cancels contacts.
    input.focus_lost = true;
    draw_touch(&mut game, &mut frame, &input, &[], None);
    input.focus_lost = false;
    input.down = false;
    draw_touch(
        &mut game,
        &mut frame,
        &input,
        &[event(11, platform::TOUCH_MOVE, 900., 500.)],
        None,
    );
    assert_eq!(game.editor.touch_camera_values(), moved);
}

#[test]
fn center_camera_route_tap_and_resize_preserve_neutral_ui() {
    let mut game = Game::default();
    game.home();
    let mut input = test_input();
    let start = game.center.touch_camera_values();
    input.mx = 700.;
    input.my = 350.;
    input.down = true;
    input.pressed = true;
    let down = route(
        &mut game,
        &input,
        1,
        &[event(1, platform::TOUCH_DOWN, 700., 350.)],
    );
    assert!(!down.pressed && !down.down);
    input.pressed = false;
    route(
        &mut game,
        &input,
        1,
        &[event(1, platform::TOUCH_MOVE, 720., 350.)],
    );
    let moved = game.center.touch_camera_values();
    assert!(moved.0 < start.0);
    input.width += 200.;
    route(
        &mut game,
        &input,
        1,
        &[event(1, platform::TOUCH_MOVE, 900., 350.)],
    );
    assert_eq!(game.center.touch_camera_values(), moved);
    let blocked = route(
        &mut game,
        &input,
        1,
        &[event(1, platform::TOUCH_UP, 900., 350.)],
    );
    assert!(!blocked.pressed);
    // A fresh stationary scene tap remains a click, delivered only on release.
    let tap = route(
        &mut game,
        &input,
        2,
        &[
            event(2, platform::TOUCH_DOWN, 700., 350.),
            event(2, platform::TOUCH_UP, 700., 350.),
        ],
    );
    assert!(tap.pressed && tap.released && !tap.down);
    assert_eq!(tap.mx, 700.);
    assert_eq!(tap.my, 350.);
}

#[test]
fn station_observer_touch_camera_reserves_controls_and_draws_neutral_map() {
    let mut game = Game::default();
    game.home();
    game.center.open_tracking();
    // Selector test coordinates are layout points. Unlike the earlier
    // scaled bay fixture, choose the unit layout scale explicitly here.
    game.ui_scale = ui_scale::UiScale::MAX;
    let input = test_input();
    // The station's right-hand selector and left-side list remain UI owned.
    assert!(
        route(
            &mut game,
            &input,
            20,
            &[event(20, platform::TOUCH_DOWN, 1250., 100.)]
        )
        .pressed
    );
    assert!(
        route(
            &mut game,
            &input,
            20,
            &[event(20, platform::TOUCH_UP, 1250., 100.)]
        )
        .released
    );
    assert!(
        route(
            &mut game,
            &input,
            21,
            &[event(21, platform::TOUCH_DOWN, 100., 400.)]
        )
        .pressed
    );
    // The UI-held finger never counts. A second contact orbits the map.
    route(
        &mut game,
        &input,
        21,
        &[event(22, platform::TOUCH_DOWN, 700., 350.)],
    );
    route(
        &mut game,
        &input,
        21,
        &[
            event(21, platform::TOUCH_MOVE, 500., 500.),
            event(22, platform::TOUCH_MOVE, 724., 350.),
        ],
    );
    let before = game
        .center
        .station_touch_camera_values()
        .expect("map camera created");
    assert!((before.0 - 0.1).abs() < 1e-8);
    assert_eq!(before.2, 1.);
    // A second camera finger (three total contacts including the UI thumb)
    // spreads the two scene contacts. The UI thumb remains excluded.
    route(
        &mut game,
        &input,
        21,
        &[event(23, platform::TOUCH_DOWN, 850., 380.)],
    );
    route(
        &mut game,
        &input,
        21,
        &[
            event(22, platform::TOUCH_MOVE, 661., 335.),
            event(23, platform::TOUCH_MOVE, 913., 395.),
        ],
    );
    let after = game.center.station_touch_camera_values().unwrap();
    assert_eq!(after.0, before.0);
    assert_eq!(after.1, before.1);
    assert!((after.2 - 2.).abs() < 1e-6);

    // Render the actual center/station UI with an observer-only empty map,
    // no Flight, no rows, no clock or current world mutation.
    let mut frame = Frame::default();
    let mut canvas = Canvas::scaled(&mut frame, &input, game.ui_scale);
    let action = game
        .center
        .draw(&mut canvas, "Preview", &[], None, None, None);
    assert!(action.is_none());
    assert_eq!(frame.scene[2], 2.);
    assert_eq!(
        game.center.station_touch_camera_values().unwrap().0,
        after.0
    );
}
