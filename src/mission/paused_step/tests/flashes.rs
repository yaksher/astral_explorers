use super::*;
use crate::platform::test_record;
use astral_explorers::render::{Effect, RecordedFrame};

const HIDE: &str = "HIDE FLASHES  8";
const SHOW: &str = "SHOW FLASHES  8";

fn toggle() -> Input {
    let mut i = test_input();
    i.hits[FLASHES as usize] = 1;
    i
}

fn still(game: &mut Game, mut input: Input) -> RecordedFrame {
    input.dt = 0.;
    input.width = 1440.;
    input.height = 900.;
    test_record(game, &input)
}

fn save(tick: u32, name: &str, frame: &RecordedFrame) {
    if let Some(out) = std::env::var_os("ASTRAL_FLASH_TEST_FRAMES") {
        let path = std::path::Path::new(&out).join(format!("{tick}-{name}.kfr"));
        std::fs::write(path, frame.encode().unwrap()).unwrap();
    }
}

#[test]
fn reversible_on_the_same_live_writer_before_at_and_after_impact() {
    let mut natural = approach();
    for _ in 0..479 {
        natural.tick();
    }
    let mut game = Game {
        screen: Screen::Flight(Box::new(live(paused(natural.clone())))),
        ..Default::default()
    };
    for tick in [479_u32, 480, 482] {
        let count = u64::from(tick - 479);
        reached(game.mission(), count);
        if tick == 480 {
            let mut i = test_input();
            i.dt = 0.;
            let frame = draw(game.mission(), &i);
            assert!(frame.texts.iter().any(|t| t.text == "00:00:08"));
            assert!(frame.texts.iter().any(|t| t.text == "8.0000 s"));
            assert!(game.mission().run.sim.time < 8.);
        }
        let shown = still(&mut game, test_input());
        let hidden = still(&mut game, toggle());
        assert!(game.mission().hide_flashes);
        let restored = still(&mut game, toggle());
        assert!(!game.mission().hide_flashes);
        assert_eq!(game.mission().run.timing.steps, count);
        assert_eq!(game.mission().run.sim.time, natural.run().sim.time);
        assert!(game.mission().effects.mix.is_none());
        assert_eq!(shown.effects, restored.effects);
        assert!(shown == restored, "frame changed after restoring at {tick}");
        assert!(shown.header == hidden.header);
        assert!(shown.vertices == hidden.vertices);
        assert!(shown.indices == hidden.indices);
        assert!(shown.draws == hidden.draws);
        assert!(shown.poses == hidden.poses);
        assert!(shown.terrain == hidden.terrain);
        let mut expected = shown.effects.clone();
        expected.retain(|e| !matches!(e.kind, Effect::EXPLOSION | Effect::EJECTA));
        assert_eq!(hidden.effects, expected);
        assert_eq!(shown.effects.len() > hidden.effects.len(), tick >= 480);
        eprintln!(
            "tick={tick} effects={} visible={} draws={}",
            shown.effects.len(),
            hidden.effects.len(),
            hidden.draws.len()
        );
        save(tick, "shown", &shown);
        save(tick, "hidden", &hidden);
        save(tick, "restored", &restored);
        let frozen = checkpoint(game.mission());
        let replay = Recording::decode(&natural.recording().unwrap().encode().unwrap())
            .unwrap()
            .resume()
            .unwrap();
        assert!(frozen == snapshot(&natural));
        assert!(frozen == snapshot(&replay));
        if tick < 482 {
            game.mission().command(Command::Suspend(false));
            wait(game.mission(), |r| !r.suspended);
            for _ in 0..if tick == 479 { 1 } else { 2 } {
                draw(game.mission(), &input());
                natural.tick();
            }
        }
    }
}

#[test]
fn touch_and_mouse_use_separate_rows_on_all_scales() {
    for scale in [UiScale::MIN, UiScale::default(), UiScale::MAX] {
        for size in [1., 0.5] {
            let mut game = Game {
                ui_scale: scale,
                screen: Screen::Flight(Box::new(live(paused(approach())))),
                ..Default::default()
            };
            let mut i = test_input();
            i.width *= size;
            i.height *= size;
            let mut frame = Frame::default();
            game.render(&i, &mut frame);
            let (x, y) = location(&frame, HIDE);
            let (step_x, step_y) = location(&frame, LABEL);
            let (resume_x, _) = location(&frame, "RESUME    P");
            assert!(resume_x < x && resume_x < step_x && x < i.width);
            assert!(0. < y && y < step_y && step_y < i.height);
            let touch = [TOUCH_DOWN, TOUCH_UP].map(|phase| TouchEvent {
                id: 1,
                phase,
                x,
                y,
                ..Default::default()
            });
            game.render_with_touches(&i, &mut Frame::default(), &touch, Some(1), false);
            assert!(game.mission().hide_flashes);
            let mut frame = Frame::default();
            game.render(&i, &mut frame);
            let mut press = click(&frame, SHOW);
            press.width = i.width;
            press.height = i.height;
            game.render(&press, &mut Frame::default());
            assert!(!game.mission().hide_flashes);
            assert!(checkpoint(game.mission()) == snapshot(&approach()));
            assert_eq!(game.mission().run.timing.steps, 0);
        }
    }
}

#[test]
fn flash_choice_survives_camera_and_step_but_clears_on_resume() {
    let mut s = approach();
    for _ in 0..479 {
        s.tick();
    }
    let mut m = live(paused(s.clone()));
    draw(&mut m, &toggle());
    let mut held = test_input();
    held.keys[FLASHES as usize] = 1;
    held.hits[b'V' as usize] = 1;
    held.scroll = 1.;
    let mode = m.camera.mode;
    draw(&mut m, &held);
    assert_ne!(m.camera.mode, mode);
    assert!(m.hide_flashes);
    draw(&mut m, &input());
    reached(&mut m, 1);
    let frame = draw(&mut m, &test_input());
    assert!(m.hide_flashes);
    assert!(!frame.effects.iter().any(|e| e.kind == Effect::EXPLOSION));
    s.tick();
    assert!(checkpoint(&mut m) == snapshot(&s));
    m.command(Command::Suspend(false));
    wait(&mut m, |r| !r.suspended);
    let mut play = toggle();
    play.hits[b'P' as usize] = 1;
    draw(&mut m, &play);
    wait(&mut m, |r| !r.paused);
    let resumed = draw(&mut m, &test_input());
    assert!(!m.hide_flashes);
    assert!(
        !resumed
            .texts
            .iter()
            .any(|t| t.text == HIDE || t.text == SHOW)
    );
    assert!(m.effects.mix.is_some());
    let flash = resumed
        .effects
        .iter()
        .find(|e| e.kind == Effect::EXPLOSION)
        .unwrap();
    assert!(m.run.sim.events().iter().any(|e| {
        e.cue.impact_flash_kg().is_some() && (m.run.sim.time - e.time) as f32 == flash.age
    }));
}

#[test]
fn no_flash_input_on_focus_loss_help_map_menu_or_replay() {
    let s = paused(approach());
    let mut m = live(s.clone());
    let mut lost = toggle();
    lost.focus_lost = true;
    draw(&mut m, &lost);
    assert!(!m.hide_flashes);
    for key in [b'/', b'/', b'M', b'M', 27, 27] {
        let mut i = toggle();
        i.hits[key as usize] = 1;
        draw(&mut m, &i);
        if m.menu || m.hud.help || m.view == View::Map {
            let frame = draw(&mut m, &toggle());
            assert!(!frame.texts.iter().any(|t| t.text == HIDE || t.text == SHOW));
        }
        assert!(!m.hide_flashes);
    }
    assert!(checkpoint(&mut m) == snapshot(&s));
    let mut offline = Mission::from_run(s.run().clone());
    offline.publish_replay(s.run());
    let frame = draw(&mut offline, &toggle());
    assert!(!frame.texts.iter().any(|t| t.text == HIDE || t.text == SHOW));
    assert!(!offline.hide_flashes);
}

#[test]
fn saturn_strike_flashes_restore_the_same_frame_on_the_live_writer() {
    use astral_explorers::recording::StrikeSpeed::{Mps250, Mps500};
    for speed in [Mps500, Mps250] {
        let mut game = Game {
            screen: Screen::Flight(Box::new(Mission::saturn_strike(speed, true).unwrap())),
            ..Default::default()
        };
        draw(game.mission(), &input());
        reached(game.mission(), 1);
        let time = game.mission().run.sim.time;
        let shown = still(&mut game, test_input());
        let hidden = still(&mut game, toggle());
        assert!(game.mission().hide_flashes);
        let restored = still(&mut game, toggle());
        assert!(!game.mission().hide_flashes);
        assert_eq!(game.mission().run.sim.time, time);
        assert_eq!(game.mission().run.timing.steps, 1);
        assert!(shown == restored);
        let mut expected = shown.effects.clone();
        expected.retain(|e| !matches!(e.kind, Effect::EXPLOSION | Effect::EJECTA));
        assert_eq!(hidden.effects, expected);
        assert!(hidden.effects.len() < shown.effects.len());
        for (label, frame) in [
            ("shown", &shown),
            ("hidden", &hidden),
            ("restored", &restored),
        ] {
            save(speed.metres_per_second().into(), label, frame);
        }
    }
}

mod crater;
