//! The full pilot screen owns the press. Check that the camera and model
//! continue to receive only their own gestures, at either interface scale.
use super::*;

fn angles(m: &Mission) -> (f64, f64) {
    let c = m.hud.inspection.camera;
    (c.yaw, c.pitch)
}

fn drag(m: &mut Mission, ui: UiScale, mut press: Input, dx: f32, dy: f32) -> Frame {
    press.pressed = true;
    press.down = true;
    draw(m, ui, press.clone());
    press.pressed = false;
    press.mx += dx;
    press.my += dy;
    draw(m, ui, press.clone());
    press.down = false;
    press.released = true;
    draw(m, ui, press)
}

#[test]
fn a_paused_turn_preserves_the_selected_socket_and_the_outside_view() {
    for ui in [UiScale::MIN, UiScale::MAX] {
        for (width, height) in [(1340., 850.), (670., 425.)] {
            let mut m =
                mission(Craft::decode(include_str!("../../examples/struts.craft")).unwrap());
            m.run.paused = true;
            let mut i = Input {
                width,
                height,
                dt: 0.,
                ..test_input()
            };
            i.hits[b']' as usize] = 1;
            let before = draw(&mut m, ui, i.clone());
            i.hits[b']' as usize] = 0;
            let field = glass(&before);
            let link = m.run.sim.attachment_loads().next().unwrap();
            let [a, b] = link.slots;
            let selected = format!("{} {}-{}", load_path::kind(&link), a + 1, b + 1);
            find(&before, &selected);
            let sim = saved(&m);
            let flight = m.camera.touch_camera_values();
            i.mx = field.cx();
            i.my = field.cy();
            find(&draw(&mut m, ui, i.clone()), "DRAG TO TURN");
            // Release over open sky. Returning to the HUD with the button
            // held after an unrelated press must not resume the turn.
            drag(&mut m, ui, i.clone(), -0.75 * field.w, 0.1 * field.w);
            let (yaw, pitch) = angles(&m);
            assert!((yaw + std::f64::consts::PI).abs() < 1e-5 && pitch > 0.3);
            i.down = true;
            draw(&mut m, ui, i.clone());
            assert_eq!(angles(&m), (yaw, pitch));
            assert_eq!(m.camera.touch_camera_values(), flight);
            // Hover previews another link without disturbing the selection.
            i.mx = 0.;
            i.my = 0.;
            i.down = false;
            let rotated = draw(&mut m, ui, i);
            find(&rotated, &selected);
            let mut reset = click(&rotated, "RESET");
            reset.width = width;
            reset.height = height;
            draw(&mut m, ui, reset);
            assert_eq!(angles(&m), (0., 0.));
            assert!(!m.hud.folded && !m.hud.data);
            assert_eq!(saved(&m), sim);
        }
    }
}

#[test]
fn a_rear_view_click_selects_a_strut_but_a_drag_from_it_does_not() {
    for ui in [UiScale::MIN, UiScale::MAX] {
        let mut m = mission(Craft::decode(include_str!("../../examples/struts.craft")).unwrap());
        let initial = draw(&mut m, ui, test_input());
        let field = glass(&initial);
        let press = Input {
            mx: field.cx(),
            my: field.cy(),
            ..test_input()
        };
        let mut rear = drag(&mut m, ui, press, -field.w * 0.75, 0.);
        let link = m
            .run
            .sim
            .attachment_loads()
            .find(|l| l.strut.is_some())
            .unwrap();
        let (mx, my) = socket(&m, ui, &mut rear, &link);
        let mut click = Input {
            mx,
            my,
            ..test_input()
        };
        let [i, j] = link.slots;
        let name = format!("STRUT {}-{}", i + 1, j + 1);
        find(&draw(&mut m, ui, click.clone()), &name);
        drag(&mut m, ui, click.clone(), 0.5, 0.);
        find(&draw(&mut m, ui, test_input()), &name);
        click.mx = field.x + 0.05 * field.w;
        click.my = field.y + 0.05 * field.h;
        drag(&mut m, ui, click, 0.25 * field.w, 0.18 * field.h);
        find(&draw(&mut m, ui, test_input()), &name);
    }
}

#[test]
fn sky_drag_right_button_wheel_and_focus_loss_are_independent() {
    for ui in [UiScale::MIN, UiScale::MAX] {
        let mut m = Mission::new(&Editor::default()).unwrap();
        let field = glass(&draw(&mut m, ui, test_input()));
        let mut i = Input {
            mx: field.cx(),
            my: field.cy(),
            ..test_input()
        };
        let before = m.camera.touch_camera_values();
        let dx = field.w * 1.2;
        drag(
            &mut m,
            ui,
            Input {
                mx: i.mx - dx,
                ..i.clone()
            },
            dx,
            0.,
        );
        let sky = m.camera.touch_camera_values();
        assert_ne!(sky.0, before.0);
        i.right_pressed = true;
        i.right_down = true;
        draw(&mut m, ui, i.clone());
        i.right_pressed = false;
        i.mx += field.w / 5.;
        draw(&mut m, ui, i.clone());
        let right = m.camera.touch_camera_values();
        assert_ne!(sky.0, right.0);
        i.right_down = false;
        i.scroll = 1.;
        draw(&mut m, ui, i.clone());
        assert_ne!(right.2, m.camera.touch_camera_values().2);
        i.scroll = 0.;
        i.pressed = true;
        i.down = true;
        draw(&mut m, ui, i.clone());
        m.release_controls();
        i.pressed = false;
        i.mx -= field.w / 5.;
        draw(&mut m, ui, i);
        assert_eq!(angles(&m), (0., 0.));
    }
}

// Same drop as --capture crumple. Publish every few control ticks, so the
// instrument sees both the intact airframe and the new damage.
fn drop_run() -> Mission {
    let mut m = mission(Craft::decode("KSP7 0 AaBaCaDaEaIaFaHa").unwrap());
    let f = &mut m.run.sim;
    f.launch();
    f.set_autopilot(false);
    f.set_throttle(0.);
    f.pos = Vec3::Y * (f.pos.y + 0.002);
    f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 20.;
    m
}

#[test]
fn fresh_impact_moves_in_holds_and_returns_to_the_pilots_angle() {
    use crate::{Game, Screen, platform::test_record};

    for (ui_scale, tag) in [(UiScale::MIN, "70"), (UiScale::MAX, "120")] {
        let mut game = Game {
            ui_scale,
            screen: Screen::Flight(Box::new(drop_run())),
            ..Default::default()
        };
        let input = Input {
            dt: 0.,
            ..test_input()
        };
        let capture = |game: &mut Game, name: &str| {
            let frame = test_record(game, &input);
            if let Some(out) = std::env::var_os("ASTRAL_HOLO_FRAMES") {
                let path = std::path::Path::new(&out).join(format!("{name}-{tag}.kfr"));
                std::fs::write(path, frame.encode().unwrap()).unwrap();
            }
            frame
        };
        let neutral = draw(game.mission(), ui_scale, input.clone());
        assert!(game.mission().hud.inspection.camera.focus.is_none());
        capture(&mut game, "neutral");
        let field = glass(&neutral);
        let press = Input {
            mx: field.cx(),
            my: field.cy(),
            ..input.clone()
        };
        // One run checks recovery to the original fit. In the other the
        // pilot has already turned the model before impact.
        if ui_scale == UiScale::MIN {
            drag(
                game.mission(),
                ui_scale,
                press.clone(),
                field.w * 0.18,
                field.h * 0.11,
            );
        }
        let angle = angles(game.mission());
        let mut previous = 0.;
        for tick in (3..=135).step_by(3) {
            let m = game.mission();
            m.advance(3. / 60.);
            let view = draw(m, ui_scale, input.clone());
            let c = m.hud.inspection.camera;
            let amount = c.focus.map_or(0., |x| x.amount);
            eprintln!("{tag} tick {tick} at {:.6} s {:?}", m.run.sim.time, c.focus);
            assert_eq!(angles(m), angle);
            assert!(!m.hud.data && !m.hud.folded);
            if tick <= 21 {
                assert!(amount > previous);
            } else if tick <= 93 {
                assert_eq!(amount, 1.);
            } else {
                assert!(amount <= previous);
            }
            previous = amount;
            if let Some(name) = match tick {
                3 => Some("hit"),
                12 => Some("mid"),
                27 => Some("focused"),
                111 => Some("returning"),
                _ => None,
            } {
                find(&view, "VEHICLE DAMAGE");
                capture(&mut game, name);
                assert_eq!(game.mission().hud.inspection.camera.focus, c.focus);
            }
        }
        assert_eq!(previous, 0.);
        let m = game.mission();
        m.run.command(Command::Pause);
        assert!(m.run.paused);
        let before = saved(m);
        let recovered = capture(&mut game, "recovered");
        let m = game.mission();
        let field = glass(&draw(m, ui_scale, input.clone()));
        let rotated = drag(
            m,
            ui_scale,
            Input {
                mx: field.cx(),
                my: field.cy(),
                ..input.clone()
            },
            -field.w * 0.29,
            field.w * 0.13,
        );
        let turned = capture(&mut game, "rotated");
        assert!(
            turned.header == recovered.header
                && turned.poses == recovered.poses
                && turned.draws == recovered.draws
        );
        assert!(turned.shapes != recovered.shapes);
        draw(game.mission(), ui_scale, click(&rotated, "RESET"));
        assert_eq!(angles(game.mission()), (0., 0.));
        let reset = capture(&mut game, "reset");
        assert!(reset.header == recovered.header);
        if ui_scale == UiScale::MAX {
            assert!(reset == recovered);
        }
        assert_eq!(saved(game.mission()), before);
    }
}
