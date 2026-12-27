use super::*;
use crate::{
    Game, Screen,
    platform::{Frame, Input, measure, test_input},
};
use astral_explorers::flight::Body;
use std::{fs, thread, time::Duration};

fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "World operation timed out");
        thread::sleep(Duration::from_millis(2));
    }
}

fn wait(game: &mut Game) {
    until(|| {
        game.poll_world();
        !game.world.busy()
    });
}

fn start(dir: &Path) -> Game {
    let mut g = Game {
        realtime: true,
        ..Game::default()
    };
    g.world.files.dir = Some(dir.to_path_buf());
    g.home();
    g.world = g.world.select(HOME, !present(dir).unwrap()).unwrap();
    wait(&mut g);
    g
}

fn click(g: &mut Game, label: &str) {
    let mut frame = Frame::default();
    g.render(&test_input(), &mut frame);
    let button = frame.texts[..frame.active_labels]
        .iter()
        .find(|t| t.text == label)
        .unwrap_or_else(|| panic!("Missing {label}"));
    let input = Input {
        mx: button.x + measure(label, button.size, button.font) * 0.5,
        my: button.y + button.size * 0.5,
        pressed: true,
        ..test_input()
    };
    g.render(&input, &mut frame);
    wait(g);
}

#[test]
fn tracking_controls_advance_a_hidden_orbiter_and_save_before_piloting() {
    let dir = std::env::temp_dir().join(format!("astral-tracking-ui-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut game = start(&dir);
    game.editor.load_jets();
    game.start_flight(Departure::Orbit(Body::Earth));
    game.mission().set_menu(true);
    click(&mut game, "RETURN TO SPACE CENTER");
    click(&mut game, "Tracking Station");
    let mut frame = Frame::default();
    let key = |k: u8| {
        let mut i = test_input();
        i.hits[k as usize] = 1;
        i
    };
    let sample = |g: &Game| g.world.parked.as_ref().unwrap().run().sim.sample();
    let before = sample(&game);
    click(&mut game, "Mercury RCS");
    click(&mut game, "Craft");
    game.render(&test_input(), &mut frame);
    assert_eq!(frame.scene[2], 2.);
    let labels = &frame.texts[..frame.active_labels];
    assert!(
        labels
            .iter()
            .any(|t| t.text == "No objects match these filters.")
    );
    assert!(
        !labels
            .iter()
            .any(|t| t.text == "Mercury RCS" || t.text == "Pilot")
    );
    click(&mut game, "5x");
    assert_eq!(sample(&game), before);
    game.render(&key(b'.'), &mut frame);
    assert_eq!(game.world.tracking_warp(), Some((WarpMode::Time, 2)));
    game.render(&key(b','), &mut frame);
    assert_eq!(game.world.tracking_warp(), Some((WarpMode::Time, 1)));
    game.render(&key(b'P'), &mut frame);
    wait(&mut game);
    assert!(game.world.tracking_warp().is_none());
    let after = sample(&game);
    assert!((after.time - before.time - 20. / 60.).abs() < 1e-8);
    assert_ne!(after.pos, before.pos);
    click(&mut game, "Craft");
    click(&mut game, "Mercury RCS");
    click(&mut game, "5x");
    click(&mut game, "Pilot");
    let resumed = game.mission().run.sim.sample();
    assert!(resumed.time > after.time);
    assert_eq!(resumed, sample(&game));
    drop(game);
    assert_eq!(sample(&start(&dir)), resumed);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn persistent_world_cold_restart_reverts_resume_deletion_and_reset() {
    let dir = std::env::temp_dir().join(format!("astral-world-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut g = start(&dir);
    assert!(g.world.parked.is_none());
    click(&mut g, "Launch Pad");
    g.mission().command(Command::Stage);
    until(|| {
        g.mission().refresh(None);
        g.mission().run.sim.time > 0.12
    });
    g.mission().command(Command::Stage);
    g.mission().set_menu(true);
    click(&mut g, "RETURN TO SPACE CENTER");
    assert!(matches!(g.screen, Screen::Center));
    let original = g.world.parked.as_ref().unwrap();
    let sample = original.run().sim.sample();
    assert!(!original.run().sim.debris().is_empty());
    drop(g);

    let mut g = start(&dir);
    assert_eq!(g.world.parked.as_ref().unwrap().run().sim.sample(), sample);
    click(&mut g, "VAB");
    click(&mut g, "Load");
    click(&mut g, "Examples");
    let mut select = test_input();
    select.text_edits[..11].copy_from_slice(b"Mercury RCS");
    select.hits[13] = 1;
    g.render(&select, &mut Frame::default());
    g.start_flight(Departure::Orbit(Body::Titan));
    assert_eq!(g.mission().run.sim.ships().count(), 2);
    assert_eq!(g.mission().run.sim.body, Body::Titan);
    g.mission().set_menu(true);
    click(&mut g, "REVERT TO LAUNCH");
    assert_eq!(g.mission().run.sim.ships().count(), 2);
    assert_eq!(g.mission().run.sim.time, sample.time);
    g.mission().set_menu(true);
    click(&mut g, "REVERT TO VAB");
    assert!(matches!(g.screen, Screen::Bay));
    assert_eq!(g.world.parked.as_ref().unwrap().run().sim.sample(), sample);

    g.start_flight(Departure::Orbit(Body::Titan));
    g.mission().set_menu(true);
    click(&mut g, "RETURN TO SPACE CENTER");
    drop(g);
    let mut g = start(&dir);
    let parked = g.world.parked.as_ref().unwrap();
    assert_eq!(parked.vessels().len(), 2);
    assert_eq!(parked.vessels()[0].name, "Mercury RCS");
    assert_eq!(parked.run().sim.companion_hulls().count(), 1);
    click(&mut g, "Tracking Station");
    click(&mut g, "Kestrel");
    click(&mut g, "Pilot");
    assert_eq!(g.mission().run.sim.body, Body::Earth);
    assert_eq!(g.mission().run.sim.ships().count(), 2);
    g.mission().set_menu(true);
    click(&mut g, "RETURN TO SPACE CENTER");
    click(&mut g, "Tracking Station");
    click(&mut g, "Mercury RCS");
    click(&mut g, "Delete");
    click(&mut g, "Confirm delete");
    assert_eq!(g.world.parked.as_ref().unwrap().vessels().len(), 1);
    click(&mut g, "Debris cleanup");
    click(&mut g, "Cull debris to 0");
    click(&mut g, "Confirm cull");
    drop(g);

    let mut g = start(&dir);
    let parked = g.world.parked.as_ref().unwrap();
    assert_eq!(parked.vessels().len(), 1);
    assert_eq!(parked.vessels()[0].name, "Kestrel");
    assert!(parked.run().sim.debris().is_empty());
    click(&mut g, "Launch Pad");
    g.mission().set_menu(true);
    let manual = dir.join("manual");
    g.mission().files.dir = Some(manual.clone());
    click(&mut g, "SAVE FLIGHT");
    until(|| {
        g.mission().poll_files();
        !g.mission().files.notice.busy()
    });
    assert!(matches!(g.mission().files.notice, Notice::Saved(_)));
    click(&mut g, "RESET WORLD");
    click(&mut g, "CANCEL    ESC");
    assert!(g.world.parked.is_some());
    click(&mut g, "RESET WORLD");
    click(&mut g, "CONFIRM RESET");
    assert!(matches!(g.screen, Screen::Center));
    assert!(g.world.parked.is_none());
    drop(g);
    let mut g = start(&dir);
    assert!(g.world.parked.is_none());
    g.launch();
    g.mission().set_menu(true);
    g.mission().files.dir = Some(manual);
    click(&mut g, "LOAD FLIGHT");
    until(|| {
        g.mission().poll_files();
        !g.mission().files.notice.busy()
    });
    assert!(matches!(g.mission().files.notice, Notice::Loaded(_)));
    assert_eq!(g.mission().run.sim.ships().count(), 2);
    assert!(g.mission().run.sim.time >= sample.time);
    click(&mut g, "REVERT TO START");
    assert_eq!(g.mission().run.sim.ships().count(), 2);
    assert!(g.world.parked.is_none());
    g.mission().set_menu(true);
    click(&mut g, "RETURN TO SPACE CENTER");
    drop(g);
    assert_eq!(start(&dir).world.parked.unwrap().vessels().len(), 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn persistent_world_failure_keeps_live_flight_and_previous_generation() {
    let dir = std::env::temp_dir().join(format!("astral-world-lock-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut g = start(&dir);
    g.launch();
    g.mission().set_menu(true);
    g.return_to_center();
    wait(&mut g);
    let held = CheckpointStore::open(&dir).unwrap();
    g.launch();
    g.mission().set_menu(true);
    g.return_to_center();
    wait(&mut g);
    assert!(matches!(g.mission().files.notice, Notice::Error(_)));
    assert_eq!(g.world.parked.as_ref().unwrap().vessels().len(), 1);
    assert_eq!(g.mission().run.sim.ships().count(), 2);
    drop(held);
    g.return_to_center();
    wait(&mut g);
    assert!(matches!(g.screen, Screen::Center));
    assert_eq!(start(&dir).world.parked.unwrap().vessels().len(), 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "opens a loopback TCP socket"]
fn t10_center_routes_stay_online_across_vab_pad_and_tracking() {
    use crate::main_menu::Connection;
    use astral_explorers::flight::Site;
    let connection = Connection {
        address: std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap(),
        guest: None,
        site: Site::Orbit,
    };
    let mut g = Game::default();
    g.editor.load_jets();
    g.enter_flight(Mission::network(&g.editor, connection));
    until(|| {
        g.mission().refresh(None);
        g.mission().brief().is_some()
    });
    g.mission().set_menu(true);
    click(&mut g, "RETURN TO SPACE CENTER");
    assert!(matches!(g.screen, Screen::Center));
    until(|| {
        g.poll_world();
        !g.lan.as_ref().unwrap().lan_pending()
    });
    click(&mut g, "VAB");
    assert!(g.editor.connected);
    click(&mut g, "LAUNCH");
    let mut retry = test_input();
    retry.hits[13] = 1;
    until(|| {
        // Pressing Enter while the request is in flight must not ignite
        // the new stack on the frame where the host accepts the launch.
        if !matches!(g.screen, Screen::Flight(_)) {
            g.render(&retry, &mut Frame::default());
        }
        matches!(g.screen, Screen::Flight(_))
    });
    assert_eq!(g.mission().lan_ships().len(), 2);
    assert_eq!(g.mission().run.sim.status, Status::Pad);
    g.mission().set_menu(true);
    click(&mut g, "RETURN TO SPACE CENTER");
    until(|| {
        g.poll_world();
        !g.lan.as_ref().unwrap().lan_pending()
    });
    let mut center = Frame::default();
    g.render(&test_input(), &mut center);
    assert_eq!(center.scene[2], 1.);
    // The pad ship is on site. The other ship is in orbit.
    assert_eq!(center.model.draws.len(), 1);
    click(&mut g, "Tracking Station");
    click(&mut g, "P1  /  Ship 1");
    click(&mut g, "Pilot");
    until(|| {
        g.poll_world();
        matches!(g.screen, Screen::Flight(_))
    });
    assert_eq!(g.mission().run.sim.status, Status::Flying);
    assert_eq!(g.mission().lan_ships().len(), 2);
    assert!(g.world.parked.is_none());
}

#[test]
fn t09_world_slots_are_standalone_snapshots_and_recover_a_torn_generation() {
    use astral_explorers::{craft::Craft, flight::Vec3, terrain::Terrain};
    let dir = std::env::temp_dir().join(format!("astral-world-snapshot-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut live = Session::new(Craft::default(), Start::Pad).unwrap();
    live.command(Command::Stage);
    for _ in 0..30 {
        live.tick();
    }
    live.command(Command::Stage);
    live.command(Command::Suspend(true));
    let mut terrain = Terrain::default();
    terrain.excavate(Body::Moon, Vec3::X, 16., 2.).unwrap();
    live.command(Command::Terrain(terrain));
    live.edit(Edit::Launch {
        name: "Scout".into(),
        craft: Box::new(Craft::default()),
        orbit: Some(Body::Titan),
        boarding: false,
    })
    .unwrap();
    assert!(!live.run().sim.debris().is_empty());
    let initial = live.snapshot().unwrap();
    // A long edit history that leaves state unchanged cannot grow the save.
    for _ in 0..1024 {
        live.edit(Edit::Name("Surveyor".into())).unwrap();
        live.edit(Edit::Name("Scout".into())).unwrap();
    }
    assert_eq!(live.recording(), Err(recording::Error::Unrecorded));
    assert!(live.snapshot().unwrap() == initial);
    publish(&dir, Some(Arc::new(live.clone()))).unwrap();
    assert!(!dir.join("1.kmc").exists());
    CheckpointStore::open_existing(&dir)
        .unwrap()
        .restore(LIMIT, |bytes| {
            assert_eq!(&bytes[..4], b"KMW\x1c");
            assert!(bytes[4..] == initial);
            Ok(())
        })
        .unwrap();
    let mut restored = Arc::unwrap_or_clone(restore(&dir).unwrap().unwrap());
    assert_eq!(restored.recording(), Err(recording::Error::Unrecorded));
    assert_eq!(restored.vessels()[0].name, "Scout");
    let f = &restored.run().sim;
    assert_eq!(f.terrain().revision(), 1);
    assert!(f.ships().all(|s| s.terrain().same_snapshot(f.terrain())));
    for s in [&mut live, &mut restored] {
        s.command(Command::Suspend(false));
        for _ in 0..60 {
            s.tick();
        }
        s.command(Command::Suspend(true));
    }
    let next = live.snapshot().unwrap();
    assert!(next != initial);
    assert!(restored.snapshot().unwrap() == next);
    publish(&dir, Some(Arc::new(restored))).unwrap();
    assert!(!dir.join("0.kmc").exists());
    assert!(restore(&dir).unwrap().unwrap().snapshot().unwrap() == next);
    fs::write(dir.join("0.kms"), b"torn").unwrap();
    assert!(restore(&dir).unwrap().unwrap().snapshot().unwrap() == initial);
    publish(&dir, None).unwrap();
    assert!(restore(&dir).unwrap().is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn world_rejects_other_versions_and_practice_snapshots() {
    use astral_explorers::craft::Craft;
    for bytes in [b"KMW\x1b", b"KMW\x1d"] {
        assert_eq!(
            decode(bytes).err().unwrap().kind(),
            io::ErrorKind::InvalidData
        );
    }
    let mut practice = Session::new(Craft::default(), Start::Splash).unwrap();
    practice.command(Command::Suspend(true));
    let mut bytes = MAGIC.to_vec();
    bytes.extend(practice.snapshot().unwrap());
    assert_eq!(
        decode(&bytes).err().unwrap().kind(),
        io::ErrorKind::InvalidData
    );
}

#[test]
#[ignore = "release timing, set ASTRAL_WORLD_COPY to profile a copy of an existing world"]
fn profile_world_restore() {
    use astral_explorers::craft::Craft;
    let copy = std::env::var_os("ASTRAL_WORLD_COPY");
    let dir = if let Some(path) = &copy {
        std::path::PathBuf::from(path)
    } else {
        let dir = std::env::temp_dir().join(format!("astral-fleet-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let pod = Craft::decode("KSP7 0 Aa").unwrap();
        let mut s = Session::new(pod.clone(), Start::Orbit(Body::Earth)).unwrap();
        s.command(Command::Suspend(true));
        let worlds: Vec<_> = Body::ALL.into_iter().filter(|b| *b != Body::Sun).collect();
        for i in 1..3000 {
            s.edit(Edit::Launch {
                name: format!("Craft {i}"),
                craft: Box::new(pod.clone()),
                orbit: Some(worlds[i % worlds.len()]),
                boarding: false,
            })
            .unwrap();
        }
        let saved = Arc::new(s);
        for _ in 0..2 {
            publish(&dir, Some(saved.clone())).unwrap();
        }
        dir
    };
    let start = Instant::now();
    let first = restore(&dir).unwrap().unwrap();
    let elapsed = start.elapsed();
    assert_eq!(first.recording(), Err(recording::Error::Unrecorded));
    let f = &first.run().sim;
    eprintln!(
        "first={elapsed:?} ships={} debris={} epoch={}",
        f.ships().count(),
        f.debris().len(),
        f.time
    );
    let mut times = [Duration::ZERO; 15];
    for t in &mut times {
        let start = Instant::now();
        let next = restore(&dir).unwrap().unwrap();
        *t = start.elapsed();
        assert_eq!(next.recording(), Err(recording::Error::Unrecorded));
        assert_eq!(first.vessels().len(), next.vessels().len());
        assert_eq!(f.sample(), next.run().sim.sample());
        assert_eq!(f.debris().len(), next.run().sim.debris().len());
    }
    eprintln!("restores={times:?}");
    times.sort_unstable();
    eprintln!("median={:?}", times[times.len() / 2]);
    if copy.is_none() {
        assert_eq!(first.vessels().len(), 3000);
        eprintln!(
            "bytes per slot={}",
            fs::metadata(dir.join("0.kms")).unwrap().len()
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn main_menu_creates_loads_and_resumes_independent_fleets() {
    use crate::ui_scale::UiScale;
    let root = std::env::temp_dir().join(format!("astral-menu-{}", std::process::id()));
    let startup = || {
        let mut game = Game::default();
        game.world.files.dir = Some(root.clone());
        game.main_menu();
        game
    };
    let render = |game: &mut Game, hit: usize, name: &str| {
        let mut frame = Frame::default();
        let mut input = test_input();
        input.hits[hit] = 1;
        input.text_edits[..name.len()].copy_from_slice(name.as_bytes());
        game.render(&input, &mut frame);
        frame
    };
    let loaded = |g: &mut Game| {
        until(|| {
            // A held activation must not reach a building while loading.
            render(g, b'V' as usize, "");
            matches!(g.screen, Screen::Center)
        })
    };
    let mut g = startup();
    g.ui_scale = UiScale::MAX;
    render(&mut g, 27, "");
    assert!(matches!(g.screen, Screen::Menu));
    click(&mut g, "Load World");
    click(&mut g, "New World");
    assert!(!root.exists());
    render(&mut g, 13, &"A".repeat(49));
    assert!(!root.exists());
    render(&mut g, 0, "\x01Home");
    click(&mut g, "Create World");
    loaded(&mut g);
    assert_eq!(g.world.name(), "Home");
    assert!(g.world.parked.is_none());
    g.editor.load_jets();
    g.start_flight(Departure::Orbit(Body::Earth));
    let first_slot = g.mission().files.dir.clone().unwrap();
    g.mission().set_menu(true);
    click(&mut g, "RETURN TO SPACE CENTER");

    let f = render(&mut g, 27, "");
    assert!(matches!(g.screen, Screen::Center));
    assert!(
        f.texts[..f.active_labels]
            .iter()
            .any(|t| t.text == "PAUSE MENU")
    );
    click(&mut g, "MAIN MENU");
    assert!(matches!(g.screen, Screen::Menu));
    click(&mut g, "Settings");
    render(&mut g, 27, "");
    render(&mut g, 27, "");
    assert!(matches!(g.screen, Screen::Center));
    click(&mut g, "Menu   Esc");
    click(&mut g, "MAIN MENU");
    click(&mut g, "New World");
    render(&mut g, 13, "home");
    let f = render(&mut g, 0, "");
    assert!(
        f.texts[..f.active_labels]
            .iter()
            .any(|t| t.text.contains("already exists"))
    );
    render(&mut g, 0, "\x01Second Program");
    render(&mut g, 13, "");
    loaded(&mut g);
    assert_eq!(g.world.names().unwrap(), ["Home", "Second Program"]);
    assert!(g.world.parked.is_none());
    assert_eq!(g.editor.design_name(), "Mercury RCS");
    g.launch();
    let path = first_slot.join("world-Second Program");
    assert_eq!(g.mission().files.dir.as_ref(), Some(&path));
    g.mission().set_menu(true);
    click(&mut g, "REVERT TO LAUNCH");
    assert_eq!(g.mission().files.dir.as_ref(), Some(&path));
    g.mission().set_menu(true);
    click(&mut g, "RETURN TO SPACE CENTER");
    assert_eq!(
        g.world.pilot(0, false).unwrap().files.dir.as_ref(),
        Some(&path)
    );
    assert_eq!(
        g.world.parked.as_ref().unwrap().run().sim.status,
        Status::Pad
    );
    drop(g);

    let mut g = startup();
    g.ui_scale = UiScale::MIN;
    click(&mut g, "Load World");
    click(&mut g, "Home");
    loaded(&mut g);
    let previous = g.world.parked.clone().unwrap();
    assert_eq!(previous.run().sim.status, Status::Flying);
    render(&mut g, 27, "");
    click(&mut g, "MAIN MENU");
    let bad = root.join("world-Damaged");
    fs::create_dir(&bad).unwrap();
    fs::write(bad.join("1.kms"), b"truncated").unwrap();
    click(&mut g, "Load World");
    click(&mut g, "Damaged");
    until(|| {
        let f = render(&mut g, 0, "");
        f.texts[..f.active_labels]
            .iter()
            .any(|t| t.text == "Damaged or incompatible save")
    });
    click(&mut g, "Back   Esc");
    click(&mut g, "Resume");
    assert!(matches!(g.screen, Screen::Center));
    assert_eq!(g.world.name(), "Home");
    assert!(Arc::ptr_eq(g.world.parked.as_ref().unwrap(), &previous));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn main_menu_slot_creation_cannot_overwrite_or_escape_the_world_folder() {
    let root = std::env::temp_dir().join(format!("astral-menu-lock-{}", std::process::id()));
    let mut w = World::default();
    w.files.dir = Some(root.clone());
    for name in ["", "../escape", "a/b", "x\\y", ".", "a:", &"A".repeat(49)] {
        assert!(w.select(name, true).is_err());
    }
    assert!(!root.exists());
    let dir = root.join("world-Shared");
    assert_eq!(restore(&dir).err().unwrap().kind(), io::ErrorKind::NotFound);
    assert!(!dir.exists());
    create(&dir).unwrap();
    let first = fs::read(dir.join("1.kms")).unwrap();
    assert_eq!(
        create(&dir).err().unwrap().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert!(!dir.join("0.kms").exists());
    assert_eq!(fs::read(dir.join("1.kms")).unwrap(), first);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&dir, root.join("world-Alias")).unwrap();
        assert!(w.select("Alias", false).is_err());
        assert!(w.select("Alias", true).is_err());
        assert_eq!(w.names().unwrap(), ["Shared"]);
    }
    fs::remove_dir_all(root).unwrap();
}
