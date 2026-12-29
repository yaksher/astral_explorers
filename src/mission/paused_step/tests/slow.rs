use super::*;
use astral_explorers::recording::{LunarApproach, StrikeSpeed};

const PLAY: &str = "SLOW 0.1x  9";
const STOP: &str = "STOP 0.1x  9";

fn press(key: u8) -> Input {
    let mut i = test_input();
    i.hits[key as usize] = 1;
    i
}

fn late() -> Input {
    Input {
        dt: 3.,
        ..test_input()
    }
}

// The writer blocks at this FIFO position until the test reads the value.
// No sleep or assumption about the relative speeds of the two threads.
fn inspect<T: Send + 'static>(
    m: &Mission,
    read: impl FnOnce(&Session) -> T + Send + 'static,
) -> mpsc::Receiver<T> {
    let (send, receive) = mpsc::sync_channel(0);
    m.worker
        .as_ref()
        .unwrap()
        .send(Writer::Inspect(Box::new(move |s| {
            let _ = send.send(read(s));
        })));
    receive
}

#[test]
fn cadence_waits_for_the_exact_publication_and_discards_overruns() {
    let mut s = paused(approach());
    let mut slow = SlowMotion::default();
    slow.toggle();
    for frame in 1..=60 {
        let cmd = slow.frame(1. / 60., s.run().timing.steps);
        assert_eq!(cmd.is_some(), frame % 10 == 0);
        if let Some(cmd) = cmd {
            assert!(Session::publish_after(&cmd));
            Simulation::command(&mut s, cmd);
        }
    }
    assert_eq!(s.run().timing.steps, 6);
    let auto = slow.frame(20., 6).unwrap();
    // Two earlier manual steps are still in the FIFO.
    step(&mut s);
    step(&mut s);
    assert!(slow.frame(20., 8).is_none());
    Simulation::command(&mut s, auto);
    assert_eq!(s.run().timing.steps, 9);
    for visible in [6, 7, 8, 8] {
        assert!(slow.frame(20., visible).is_none());
    }
    assert!(slow.frame(0., 9).is_none());
    assert!(slow.frame(0.1, 9).is_none());
    assert!(slow.frame(0.07, 9).is_some());
}

#[test]
fn stalled_writer_cancels_queued_play_and_keeps_rapid_manual_steps() {
    let s = paused(approach());
    let mut m = live(s.clone());
    let barrier = inspect(&m, |s| s.run().timing.steps);
    draw(&mut m, &press(SLOW));
    for _ in 0..8 {
        draw(&mut m, &late());
    }
    let first = m.slow.pending.clone().unwrap();
    assert!(first.completed.get().is_none());
    draw(&mut m, &press(SLOW));
    draw(&mut m, &press(SLOW));
    draw(&mut m, &late());
    assert!(Arc::ptr_eq(&first, m.slow.pending.as_ref().unwrap()));
    let mut both = input();
    both.hits[SLOW as usize] = 1;
    both.dt = 1.;
    draw(&mut m, &both);
    draw(&mut m, &input());
    assert!(!m.slow.active());
    assert_eq!(barrier.recv_timeout(TIMEOUT).unwrap(), 0);
    reached(&mut m, 2);
    assert_eq!(first.completed.get(), Some(&None));
    let mut manual = s;
    step(&mut manual);
    step(&mut manual);
    assert!(checkpoint(&mut m) == snapshot(&manual));
}

#[test]
fn navigation_focus_and_suspension_withdraw_pending_requests() {
    for key in [b'M', b'/', 27, b'.', SLOW, 0] {
        let mut m = live(paused(approach()));
        let barrier = inspect(&m, |_| ());
        draw(&mut m, &press(SLOW));
        draw(&mut m, &late());
        let mut cancel = press(key);
        cancel.focus_lost = key == 0;
        draw(&mut m, &cancel);
        assert!(!m.slow.active());
        barrier.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(
            inspect(&m, |s| s.run().timing.steps)
                .recv_timeout(TIMEOUT)
                .unwrap(),
            0
        );
    }
    for label in ["?", "MENU", "MAP  M", "RESUME    P", "PLAY"] {
        let mut m = live(paused(approach()));
        let frame = draw(&mut m, &press(SLOW));
        let mut cancel = click(&frame, label);
        cancel.dt = 1.;
        draw(&mut m, &cancel);
        assert!(!m.slow.active() && m.slow.pending.is_none(), "{label}");
    }
}

#[test]
fn slow_rechecks_the_live_clock_and_excludes_other_views() {
    let mut s = paused(approach());
    for cmd in [
        Command::Pause,
        Command::Suspend(true),
        Command::Select(WarpMode::Time, 1),
    ] {
        let mut stale = s.clone();
        let mut slow = SlowMotion::default();
        slow.toggle();
        let request = slow.frame(1., 0).unwrap();
        stale.command(cmd);
        let before = stale.recording().unwrap().encode().unwrap();
        Simulation::command(&mut stale, request);
        assert_eq!(stale.run().timing.steps, 0);
        assert!(slow.frame(1., 0).is_none() && !slow.active());
        assert!(stale.recording().unwrap().encode().unwrap() == before);
    }
    let mut m = live(s.clone());
    draw(&mut m, &press(SLOW));
    m.free_cam.set_enabled(true);
    assert!(m.free_cam.enabled());
    draw(&mut m, &late());
    assert!(!m.slow.active());
    s.command(Command::Select(WarpMode::Physics, 1));
    let mut replay = Mission::from_run(s.run().clone());
    replay.publish_replay(s.run());
    for mut m in [
        replay,
        live(s),
        live(paused_boarding_or_pad(Start::Boarding)),
        live(paused_boarding_or_pad(Start::Pad)),
    ] {
        let frame = draw(&mut m, &press(SLOW));
        assert!(!frame.texts.iter().any(|t| t.text == PLAY || t.text == STOP));
        assert!(!m.slow.active());
    }
}

fn paused_boarding_or_pad(start: Start) -> Session {
    let mut s = Session::new(Craft::lunar(), start).unwrap();
    s.command(Command::Pause);
    s
}

#[test]
fn touch_mouse_and_held_key_share_the_paused_grid() {
    for scale in [UiScale::MIN, UiScale::default(), UiScale::MAX] {
        for size in [1., 0.5] {
            let mut game = Game {
                ui_scale: scale,
                screen: Screen::Flight(Box::new(live(paused(approach())))),
                ..Game::default()
            };
            let mut i = test_input();
            i.width *= size;
            i.height *= size;
            let mut f = Frame::default();
            game.render(&i, &mut f);
            let (x, y) = location(&f, PLAY);
            let (fx, fy) = location(&f, "HIDE FLASHES  8");
            let (rx, ry) = location(&f, "RESUME    P");
            let (sx, sy) = location(&f, LABEL);
            assert!(0. < x && x < fx && fx < i.width && rx < sx && sx < i.width);
            assert!(0. < y && y < ry && ry < i.height && fy < sy && sy < i.height);
            let touch = [TOUCH_DOWN, TOUCH_UP].map(|phase| TouchEvent {
                id: 1,
                phase,
                x,
                y,
                ..Default::default()
            });
            game.render_with_touches(&i, &mut Frame::default(), &touch, Some(1), false);
            assert!(game.mission().slow.active());
            i.keys[SLOW as usize] = 1;
            game.render(&i, &mut f);
            let mut stop = click(&f, STOP);
            stop.width = i.width;
            stop.height = i.height;
            stop.hits[SLOW as usize] = 1;
            game.render(&stop, &mut Frame::default());
            assert!(!game.mission().slow.active());
            i.hits[SLOW as usize] = 1;
            game.render(&i, &mut f);
            assert!(game.mission().slow.active());
            i.focus_lost = true;
            game.render(&i, &mut f);
            assert!(!game.mission().slow.active());
            assert_eq!(game.mission().run.timing.steps, 0);
        }
    }
}

#[test]
fn camera_flashes_and_short_clock_cut_survive_slow_play() {
    use astral_explorers::control::program::Program;
    let mut manual = approach();
    manual.command(Command::Program {
        revision: manual.run().sim.topology_revision(),
        code: Program::compile("wait until 0.00034\nstop").unwrap().into(),
    });
    let mut manual = paused(manual);
    let mut m = live(manual.clone());
    let mode = m.camera.mode;
    let distance = m.camera.distance;
    draw(&mut m, &press(SLOW));
    let mut i = press(FLASHES);
    i.hits[b'V' as usize] = 1;
    i.scroll = 1.;
    i.dt = 0.1;
    draw(&mut m, &i);
    assert_ne!(m.camera.mode, mode);
    assert!(m.hide_flashes && m.slow.active());
    i.hits.fill(0);
    draw(&mut m, &i);
    reached(&mut m, 1);
    assert_ne!(m.camera.distance, distance);
    step(&mut manual);
    assert_eq!(m.run.sim.time, manual.run().sim.time);
    assert!((m.run.sim.time - 0.00034).abs() < 1e-12);
    assert!(m.hide_flashes && m.slow.active());
    let mut play = press(b'P');
    play.hits[SLOW as usize] = 1;
    play.dt = 1.;
    draw(&mut m, &play);
    assert!(!m.slow.active());
    wait(&mut m, |r| !r.paused && r.timing.steps > 1);
    draw(&mut m, &test_input());
    assert!(!m.hide_flashes);
    let saved = checkpoint(&mut m);
    manual.command(Command::Pause);
    for _ in 1..m.run.timing.steps {
        manual.tick();
    }
    manual.command(Command::Suspend(true));
    assert!(saved == manual.snapshot().unwrap());
}

fn compare(name: &str, mut manual: Session, ticks: u64, cut: Option<(u64, f64)>) {
    let mut m = live(manual.clone());
    let start = m.run.sim.time;
    assert!(m.run.can_step_paused());
    draw(&mut m, &press(SLOW));
    assert_eq!(m.run.sim.time, start);
    for n in 1..=ticks {
        // Two host frames per request. Read every writer publication before
        // the next frame so the test is independent of machine speed.
        let i = Input {
            dt: 1. / 12.,
            ..test_input()
        };
        draw(&mut m, &i);
        assert_eq!(m.run.timing.steps, n - 1);
        draw(&mut m, &i);
        assert_eq!(m.run.timing.steps, n - 1);
        reached(&mut m, n);
        step(&mut manual);
        let f = &manual.run().sim;
        assert_eq!(m.run.sim.time, f.time);
        if let Some((tick, endpoint)) = cut
            && tick == n
        {
            assert_eq!(f.time, endpoint);
        }
        assert!(m.run.sim.events() == f.events());
        assert!(
            bincode::serialize(&m.run.sim).unwrap() == bincode::serialize(f).unwrap(),
            "{name} published flight at {n}"
        );
        let starts = inspect(&m, |s| s.run().sim.collision_starts().to_vec());
        assert_eq!(starts.recv_timeout(TIMEOUT).unwrap(), f.collision_starts());
    }
    let tape = inspect(&m, |s| s.recording().unwrap().encode().unwrap())
        .recv_timeout(TIMEOUT)
        .unwrap();
    assert!(
        tape == manual.recording().unwrap().encode().unwrap(),
        "{name} KMR"
    );
    let replay = Recording::decode(&tape).unwrap().resume().unwrap();
    let bytes = checkpoint(&mut m);
    assert!(!m.slow.active());
    assert!(
        bytes == snapshot(&manual) && bytes == snapshot(&replay),
        "{name} KSS"
    );
    let f = &m.run.sim;
    eprintln!(
        "{name} steps={ticks} from={start:.17} to={:.17} contacts={} debris={} kmr={} kss={}",
        f.time,
        f.collision_count,
        f.debris().len(),
        tape.len(),
        bytes.len()
    );
    let mut m = live(Session::from_snapshot(&bytes).unwrap());
    draw(&mut m, &late());
    assert!(!m.slow.active() && m.slow.pending.is_none());
    reached(&mut m, 0);
    draw(&mut m, &press(SLOW));
    draw(&mut m, &late());
    reached(&mut m, 1);
    // Match the actual suspension edges, including clearing held steering.
    manual.command(Command::Suspend(true));
    manual.command(Command::Suspend(false));
    step(&mut manual);
    assert!(
        checkpoint(&mut m) == snapshot(&manual),
        "{name} next tick after restore"
    );
}

#[test]
fn slow_and_manual_saturn_match_through_both_interrupted_ticks() {
    for (speed, name, cut, end) in [
        (
            StrikeSpeed::Mps500,
            "saturn500",
            (21, 0.35034975371799548),
            34,
        ),
        (
            StrikeSpeed::Mps250,
            "saturn250",
            (40, 0.67652014103076130),
            46,
        ),
    ] {
        let s = Session::recorded(Craft::lunar(), Start::SaturnStrike(speed)).unwrap();
        compare(name, s, end, Some(cut));
    }
}

#[test]
fn slow_and_manual_match_moon_rendezvous_and_guided_launch() {
    for (angle, name, first) in [
        (LunarApproach::Vertical, "vertical", 0.004531606141816321),
        (LunarApproach::Angled, "angled", 0.0022475961891135353),
    ] {
        let s = Session::recorded(LunarApproach::craft(), Start::LunarImpact(angle)).unwrap();
        compare(name, s, 8, Some((1, first)));
    }
    let mut s = approach();
    for _ in 0..479 {
        s.tick();
    }
    compare("rendezvous", paused(s), 3, None);
    let mut s = Session::recorded(Craft::lunar(), Start::Pad).unwrap();
    s.command(Command::Stage);
    assert!(s.run().sim.autopilot);
    compare("guided", paused(s), 12, None);
}
