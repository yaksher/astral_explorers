use super::*;
use crate::{
    Game, Screen,
    mission::{Action, MapAction, Run, WarpMode},
    platform::{Frame, Input, TOUCH_DOWN, TOUCH_UP, TouchEvent, test_input},
    ui_scale::UiScale,
};
use astral_explorers::{
    craft::Craft,
    flight::{Approach, Body, Status},
    recording::{Recording, Start},
};
use std::{
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(12);
const LABEL: &str = "STEP 1 TICK   7";

fn approach() -> Session {
    Session::recorded(
        Craft::rcs_trainer(),
        Start::Rendezvous(Craft::rcs_target(), Approach::Hypervelocity),
    )
    .unwrap()
}

fn paused(mut s: Session) -> Session {
    s.command(Command::Pause);
    assert!(s.run().can_step_paused());
    s
}

fn live(s: Session) -> Mission {
    Mission::from_origin(Arc::new(s), true, false).unwrap()
}

fn wait(m: &mut Mission, done: impl Fn(&Run) -> bool) {
    let end = Instant::now() + TIMEOUT;
    loop {
        m.refresh(None);
        if done(&m.run) {
            return;
        }
        assert!(Instant::now() < end, "at tick {}", m.run.timing.steps);
        thread::yield_now();
    }
}

fn reached(m: &mut Mission, steps: u64) {
    wait(m, |r| r.timing.steps >= steps);
    assert_eq!(m.run.timing.steps, steps);
    assert!(m.run.paused && !m.run.suspended);
}

fn checkpoint(m: &mut Mission) -> Vec<u8> {
    m.command(Command::Suspend(true));
    let (tx, rx) = mpsc::sync_channel(1);
    m.worker.as_ref().unwrap().send(Writer::Checkpoint(tx));
    let bytes = rx
        .recv_timeout(TIMEOUT)
        .unwrap()
        .unwrap()
        .snapshot()
        .unwrap();
    wait(m, |r| r.suspended);
    bytes
}

fn snapshot(s: &Session) -> Vec<u8> {
    let mut copy = s.checkpoint();
    if !copy.run().paused {
        copy.command(Command::Pause);
    }
    copy.command(Command::Suspend(true));
    copy.snapshot().unwrap()
}

fn step(s: &mut Session) {
    Simulation::command(s, Writer::Step);
}

fn input() -> Input {
    let mut i = test_input();
    i.hits[STEP as usize] = 1;
    i
}

fn draw(m: &mut Mission, i: &Input) -> Frame {
    let mut frame = Frame::default();
    let mut g = Canvas::new(&mut frame, i);
    assert!(matches!(
        m.draw(&mut g, 0., &mut None, &mut Default::default()),
        Action::Stay
    ));
    frame
}

fn location(f: &Frame, text: &str) -> (f32, f32) {
    let label = f.texts.iter().find(|t| t.text == text).unwrap();
    (label.x + label.size * 0.5, label.y + label.size * 0.5)
}

fn click(f: &Frame, text: &str) -> Input {
    let (mx, my) = location(f, text);
    Input {
        mx,
        my,
        pressed: true,
        released: true,
        ..test_input()
    }
}

fn verify_tape(s: &Session, natural: &Session, tick: u32) {
    let recorded = s.recording().unwrap();
    assert_eq!(recorded.ticks(), tick);
    let tape = Recording::decode(&recorded.encode().unwrap()).unwrap();
    let replay = tape.resume().unwrap();
    assert!(s.run().paused && replay.run().paused);
    let expected = snapshot(natural);
    assert!(snapshot(s) == expected, "writer at {tick}");
    assert!(snapshot(&replay) == expected, "replay at {tick}");
    let f = &s.run().sim;
    eprintln!(
        "tick={tick} seconds={:.12} status={:?} contacts={} debris={} pilot_mass={:.6} kss_bytes={} kmr_bytes={}",
        f.time,
        f.status,
        f.collision_count,
        f.debris().len(),
        f.mass(),
        expected.len(),
        recorded.encode().unwrap().len()
    );
}

#[test]
fn hypervelocity_steps_match_natural_motion_replay_and_exact_restart() {
    let mut natural = approach();
    for _ in 0..479 {
        natural.tick();
    }
    let mut inspected = paused(natural.clone());
    verify_tape(&inspected, &natural, 479);
    let mut m = live(inspected.clone());
    assert!(checkpoint(&mut m) == snapshot(&natural));
    m.command(Command::Suspend(false));
    wait(&mut m, |r| !r.suspended);
    let frame = draw(&mut m, &test_input());
    assert!(frame.texts.iter().any(|t| t.text == LABEL));
    assert!(frame.texts.iter().any(|t| t.text == "7.9833 s"));
    assert_eq!(m.run.sim.collision_count, 0);
    let mut press = click(&frame, LABEL);
    press.hits[STEP as usize] = 1; // one activation even when both arrive together
    draw(&mut m, &press);
    // The triggering draw never integrates or swaps a second time.
    assert_eq!(m.run.timing.steps, 0);
    assert_eq!(m.run.sim.time, natural.run().sim.time);
    reached(&mut m, 1);
    let mut held = test_input();
    held.keys[STEP as usize] = 1;
    for _ in 0..3 {
        draw(&mut m, &held);
    }
    assert!(natural.tick(), "first hit stops catch-up");
    step(&mut inspected);
    verify_tape(&inspected, &natural, 480);
    // The mailbox publishes the cursor and last collision. The complete
    // start batch is intentionally transient and belongs to the writer.
    assert_eq!(
        inspected.run().sim.collision_starts(),
        natural.run().sim.collision_starts()
    );
    let hit = &inspected.run().sim.collision_starts()[0];
    assert!((hit.closing_speed - 8000.).abs() < 1e-3);
    assert_eq!(m.run.sim.last_collision, natural.run().sim.last_collision);
    assert_eq!(m.run.sim.sample(), natural.run().sim.sample());
    assert_eq!(m.run.sim.status, Status::Crashed);
    let saved = checkpoint(&mut m);
    assert!(saved == snapshot(&natural));
    let restored = Session::from_snapshot(&saved).unwrap();
    let mut m = live(restored);
    assert!(m.run.paused && !m.run.suspended);
    // Do not wait for a frame between key edges, suspension and checkpoint.
    for _ in 0..2 {
        draw(&mut m, &input());
        natural.tick();
        step(&mut inspected);
    }
    let saved = checkpoint(&mut m);
    verify_tape(&inspected, &natural, 482);
    assert!(saved == snapshot(&natural));
    assert_eq!(m.run.timing.steps, 2);
    assert!(!m.run.sim.debris().is_empty());
}

#[test]
fn guided_moon_launch_keeps_the_same_autopilot_and_tape() {
    let mut natural = Session::recorded(Craft::lunar(), Start::Pad).unwrap();
    natural.command(Command::Stage);
    let mut inspected = paused(natural.clone());
    let mut m = live(inspected.clone());
    for i in 1..=12 {
        m.worker.as_ref().unwrap().send(Writer::Step);
        natural.tick();
        step(&mut inspected);
        if i == 1 || i == 12 {
            verify_tape(&inspected, &natural, i);
        }
    }
    let saved = checkpoint(&mut m);
    assert_eq!(m.run.timing.steps, 12);
    assert!(m.run.sim.autopilot);
    assert!(saved == snapshot(&natural));
}

#[test]
fn writer_rechecks_pause_suspension_requested_warp_and_node_stops() {
    let mut s = approach();
    let unchanged = |s: &mut Session| {
        let before = s.recording().unwrap().encode().unwrap();
        let steps = s.run().timing.steps;
        step(s);
        assert_eq!(s.run().timing.steps, steps);
        assert!(before == s.recording().unwrap().encode().unwrap());
    };
    unchanged(&mut s);
    s.command(Command::Pause);
    s.command(Command::Suspend(true));
    unchanged(&mut s);
    s.command(Command::Suspend(false));
    for mode in [WarpMode::Physics, WarpMode::Time] {
        s.command(Command::Select(mode, 1));
        assert_ne!(s.run().warp(), Warp::REALTIME);
        unchanged(&mut s);
        s.command(Command::CancelWarp);
    }
    let mut pad = Session::recorded(Craft::lunar(), Start::Pad).unwrap();
    pad.command(Command::Pause);
    unchanged(&mut pad);
    let mut pad = Session::recorded(Craft::default(), Start::Pad).unwrap();
    pad.command(Command::Stage);
    pad.command(Command::Gear);
    pad.command(Command::Pause);
    assert!(pad.run().can_step_paused());
    pad.command(Command::Select(WarpMode::Physics, 2));
    assert_eq!(pad.run().warp_rate(), 1.);
    assert_eq!(pad.run().warp_selection(), (WarpMode::Physics, 2));
    unchanged(&mut pad);

    let mut orbit = Session::recorded(Craft::rcs_trainer(), Start::Orbit(Body::Earth)).unwrap();
    orbit.command(Command::Map(MapAction::Warp(0.005)));
    assert!(matches!(orbit.run().warp(), Warp::ToNode(_)));
    orbit.command(Command::Pause);
    unchanged(&mut orbit);
    orbit.command(Command::Pause);
    orbit.tick();
    assert_eq!(orbit.run().warp(), Warp::AtNode);
    unchanged(&mut orbit);

    let mut eva = Session::recorded(Craft::lunar(), Start::Boarding).unwrap();
    eva.command(Command::Pause);
    assert!(eva.run().sim.eva().is_some());
    unchanged(&mut eva);
}

#[test]
fn held_step_camera_menu_help_focus_and_map_never_advance() {
    let s = paused(approach());
    let mut m = live(s.clone());
    let mut i = test_input();
    i.keys[STEP as usize] = 1;
    i.dt = 0.1;
    let initial = m.camera.distance;
    i.scroll = 1.;
    for _ in 0..3 {
        draw(&mut m, &i);
    }
    assert_ne!(initial, m.camera.distance);
    for key in [b'/', b'/', b'M', b'M', 27, 27] {
        let mut i = input();
        i.hits[key as usize] = 1;
        draw(&mut m, &i);
        if m.menu || m.hud.help || m.view == View::Map {
            draw(&mut m, &input());
        }
    }
    let mut lost = input();
    lost.focus_lost = true;
    draw(&mut m, &lost);
    assert!(checkpoint(&mut m) == snapshot(&s));
    assert_eq!(m.run.timing.steps, 0);
    let mut offline = Mission::from_run(s.run().clone());
    offline.publish_replay(s.run());
    assert!(
        !draw(&mut offline, &input())
            .texts
            .iter()
            .any(|t| t.text == LABEL)
    );
    assert_eq!(offline.run.sim.time, s.run().sim.time);
}

#[test]
fn scaled_touch_and_mouse_step_without_resuming() {
    for (scale, small) in [
        (UiScale::MIN, false),
        (UiScale::default(), false),
        (UiScale::MAX, true),
    ] {
        let mut game = Game {
            ui_scale: scale,
            screen: Screen::Flight(Box::new(live(paused(approach())))),
            ..Game::default()
        };
        let mut i = test_input();
        if small {
            i.width *= 0.5;
            i.height *= 0.5;
        }
        let mut frame = Frame::default();
        game.render_with_touches(&i, &mut frame, &[], None, false);
        let (x, y) = location(&frame, LABEL);
        let (resume, _) = location(&frame, "RESUME    P");
        assert!(resume < x && x < i.width && y > 0. && y < i.height);
        let events = [TOUCH_DOWN, TOUCH_UP].map(|phase| TouchEvent {
            id: 1,
            phase,
            x,
            y,
            ..Default::default()
        });
        game.render_with_touches(&i, &mut Frame::default(), &events, Some(1), false);
        reached(game.mission(), 1);
        let mut frame = Frame::default();
        game.render(&i, &mut frame);
        let mut click = click(&frame, LABEL);
        click.width = i.width;
        click.height = i.height;
        game.render(&click, &mut Frame::default());
        reached(game.mission(), 2);
        let mut lost = input();
        lost.focus_lost = true;
        game.render(&lost, &mut Frame::default());
        checkpoint(game.mission());
        assert_eq!(game.mission().run.timing.steps, 2);
    }
}

#[test]
fn a_wreck_steps_until_the_normal_clock_parks() {
    use astral_explorers::flight::{Flight, Vec3};
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    f.launch();
    f.set_throttle(0.);
    f.pos = f.pos + Vec3::Y * 0.1;
    f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 34.;
    let mut natural = Session::unrecorded(Run::new(f));
    let mut inspected = paused(natural.clone());
    for _ in 0..1800 {
        if !natural.run().running() {
            break;
        }
        assert!(inspected.run().can_step_paused());
        natural.tick();
        step(&mut inspected);
    }
    assert_eq!(natural.run().sim.status, Status::Crashed);
    assert!(!natural.run().running());
    assert!(!inspected.run().can_step_paused());
    let before = inspected.run().timing.steps;
    step(&mut inspected);
    assert_eq!(inspected.run().timing.steps, before);
    assert!(snapshot(&inspected) == snapshot(&natural));
}

#[test]
fn stale_steps_behind_resume_and_suspension_do_not_enter_the_tape() {
    let mut s = paused(approach());
    s.command(Command::Pause);
    step(&mut s);
    s.command(Command::Pause);
    step(&mut s);
    s.command(Command::Suspend(true));
    step(&mut s);
    assert_eq!(s.recording().unwrap().ticks(), 1);
    assert_eq!(s.run().timing.steps, 1);
    let mut expected = approach();
    expected.tick();
    assert!(snapshot(&s) == snapshot(&expected));
}

#[test]
fn a_program_wake_ends_a_step_without_filling_the_interval() {
    use astral_explorers::control::program::Program;
    let mut natural = approach();
    natural.command(Command::Program {
        revision: natural.run().sim.topology_revision(),
        code: Program::compile("wait until 0.00034\nstop").unwrap().into(),
    });
    let mut inspected = paused(natural.clone());
    let mut m = live(inspected.clone());
    draw(&mut m, &input());
    natural.tick();
    step(&mut inspected);
    assert!((natural.run().sim.time - 0.00034).abs() < 1e-12);
    reached(&mut m, 1);
    let frame = draw(&mut m, &test_input());
    assert!(frame.texts.iter().any(|t| t.text == "0.0003 s"));
    verify_tape(&inspected, &natural, 1);
    assert!(checkpoint(&mut m) == snapshot(&natural));
}

#[test]
fn live_resume_after_two_clicks_continues_the_same_trajectory() {
    let mut natural = approach();
    let mut m = live(paused(natural.clone()));
    let frame = draw(&mut m, &test_input());
    for label in [LABEL, LABEL, "RESUME    P"] {
        draw(&mut m, &click(&frame, label));
    }
    wait(&mut m, |r| !r.paused && r.timing.steps >= 4);
    m.command(Command::Pause);
    wait(&mut m, |r| r.paused);
    let end = m.run.timing.steps;
    for _ in 0..end {
        natural.tick();
    }
    assert!(checkpoint(&mut m) == snapshot(&natural));
}

#[test]
#[ignore = "opens a loopback TCP socket"]
fn lan_cannot_send_a_solo_step() {
    use crate::{editor::Editor, main_menu::Connection};
    use astral_explorers::flight::Site;
    let connection = Connection {
        address: std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap(),
        site: Site::Orbit,
        guest: None,
    };
    let mut m = Mission::network(&Editor::default(), connection).unwrap();
    let end = Instant::now() + TIMEOUT;
    loop {
        let mut press = input();
        press.hits[FLASHES as usize] = 1;
        press.hits[SLOW as usize] = 1;
        let frame = draw(&mut m, &press);
        assert!(!m.hide_flashes && !m.slow.active());
        assert!(
            !frame
                .texts
                .iter()
                .any(|t| t.text == LABEL || t.text.contains("FLASHES") || t.text.contains("0.1x"))
        );
        assert!(m.worker.is_none());
        if m.brief().is_some_and(|b| b.active == 1) {
            break;
        }
        assert!(Instant::now() < end);
        thread::yield_now();
    }
    assert!(m.pause_for_capture(true).is_err());
}

mod flashes;
mod lunar;
mod saturn;
mod slow;
