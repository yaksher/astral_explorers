
// Integration-only tests appended to a copy of the reviewed slow tests.
#[test]
fn review_slow_native_frames() {
    use crate::platform::test_record;
    let output = std::path::PathBuf::from(std::env::var_os("REVIEW_CAPTURES").unwrap());
    for (layout, width, height, angle, tick) in [
        ("wide", 1440, 900, LunarApproach::Vertical, 1),
        ("narrow", 800, 450, LunarApproach::Angled, 4),
    ] {
        let mission = Mission::lunar_impact(angle, true).unwrap();
        let mut game = Game {
            screen: Screen::Flight(Box::new(mission)),
            ..Default::default()
        };
        let mut idle = test_input();
        idle.width = width as f32;
        idle.height = height as f32;
        idle.dt = 0.;
        let mut frame = Frame::default();
        idle.hits[FLASHES as usize] = 1;
        game.render(&idle, &mut frame);
        assert!(game.mission().hide_flashes);
        idle.hits[FLASHES as usize] = 0;
        idle.hits[SLOW as usize] = 1;
        game.render(&idle, &mut frame);
        idle.hits[SLOW as usize] = 0;
        for step in 1..=tick {
            let mut request = idle.clone();
            request.dt = 0.17;
            game.render(&request, &mut frame);
            reached(game.mission(), step);
        }
        let epoch = game.mission().run.sim.time;
        let capture = |label: &str, active: bool, hidden: bool, game: &mut Game| {
            let file = output.join(format!("{layout}-{label}.kfr"));
            let mut input = test_input();
            input.width = width as f32;
            input.height = height as f32;
            input.dt = 0.;
            let hud = draw(game.mission(), &input);
            let button = if active { STOP } else { PLAY };
            let (x, y) = location(&hud, button);
            assert!(x > 0. && x < input.width && y > 0. && y < input.height);
            let recorded = test_record(game, &input);
            std::fs::write(file, recorded.encode().unwrap()).unwrap();
            assert_eq!(game.mission().run.sim.time, epoch);
            assert_eq!(game.mission().run.timing.steps, tick);
            assert_eq!(game.mission().slow.active(), active);
            assert_eq!(game.mission().hide_flashes, hidden);
        };
        capture("active-hidden", true, true, &mut game);
        idle.hits[SLOW as usize] = 1;
        game.render(&idle, &mut frame);
        idle.hits[SLOW as usize] = 0;
        capture("held-hidden", false, true, &mut game);
        idle.hits[FLASHES as usize] = 1;
        game.render(&idle, &mut frame);
        idle.hits[FLASHES as usize] = 0;
        capture("held-shown", false, false, &mut game);
        idle.hits[FLASHES as usize] = 1;
        game.render(&idle, &mut frame);
        capture("held-hidden-again", false, true, &mut game);
        eprintln!("{layout} {width}x{height}, step {tick}, accepted time {epoch:.17}");
    }
}

#[test]
fn review_slow_stops_at_menu_save_load_and_retry() {
    use crate::editor::Editor;
    let output = std::path::PathBuf::from(std::env::var_os("REVIEW_SLOT").unwrap());
    let mut m = Mission::lunar_impact(LunarApproach::Vertical, true).unwrap();
    m.files.dir = Some(output);
    let mut toggle = press(SLOW);
    toggle.dt = 0.;
    draw(&mut m, &toggle);
    assert!(m.slow.active());
    draw(&mut m, &late());
    reached(&mut m, 1);
    let epoch = m.run.sim.time;
    m.set_menu(true);
    assert!(!m.slow.active());
    m.save_run();
    wait(&mut m, |r| r.suspended);
    let end = Instant::now() + TIMEOUT;
    loop {
        m.refresh(None);
        if m.files.dir.as_ref().unwrap().join("1.kms").is_file() {
            break;
        }
        assert!(Instant::now() < end);
        thread::yield_now();
    }
    assert!(!m.slow.active());
    m.poll_files();
    let saved_by = Instant::now() + TIMEOUT;
    while m.files.notice.busy() {
        m.poll_files();
        assert!(Instant::now() < saved_by);
        thread::yield_now();
    }
    m.load_run();
    let end = Instant::now() + TIMEOUT;
    loop {
        m.refresh(None);
        m.poll_files();
        if m.run.timing.steps == 0 { break; }
        assert!(Instant::now() < end);
        thread::yield_now();
    }
    assert_eq!(m.run.sim.time, epoch);
    assert!(!m.slow.active());
    let mut reset = m.retry(&Editor::default()).unwrap();
    draw(&mut reset, &late());
    assert_eq!(reset.run.sim.time, epoch);
    assert_eq!(reset.run.timing.steps, 0);
    assert!(!reset.slow.active());
}
