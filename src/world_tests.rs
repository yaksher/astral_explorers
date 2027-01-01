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
    publish(
        &dir,
        Generation {
            parked: Some(Arc::new(live.clone())),
            ..Generation::default()
        },
    )
    .unwrap();
    assert!(!dir.join("1.kmc").exists());
    CheckpointStore::open_existing(&dir)
        .unwrap()
        .restore(LIMIT, |bytes| {
            assert_eq!(&bytes[..4], b"KMW\x1d");
            let header = Generation::default().encode()?;
            assert_eq!(&bytes[..header.len()], &header);
            assert!(bytes[header.len()..] == initial);
            Ok(())
        })
        .unwrap();
    let mut restored = Arc::unwrap_or_clone(restore(&dir).unwrap().parked.unwrap());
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
    publish(
        &dir,
        Generation {
            parked: Some(Arc::new(restored)),
            ..Generation::default()
        },
    )
    .unwrap();
    assert!(!dir.join("0.kmc").exists());
    assert!(restore(&dir).unwrap().parked.unwrap().snapshot().unwrap() == next);
    fs::write(dir.join("0.kms"), b"torn").unwrap();
    assert!(restore(&dir).unwrap().parked.unwrap().snapshot().unwrap() == initial);
    publish(&dir, Generation::default()).unwrap();
    assert!(restore(&dir).unwrap().parked.is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn world_rejects_other_versions_and_practice_snapshots() {
    use astral_explorers::craft::Craft;
    for magic in [b"KMW\x1c", b"KMW\x1e"] {
        let mut bytes = Generation::default().encode().unwrap();
        bytes[..4].copy_from_slice(magic);
        assert_eq!(
            decode(&bytes).err().unwrap().kind(),
            io::ErrorKind::InvalidData
        );
    }
    let mut practice = Session::new(Craft::default(), Start::Splash).unwrap();
    practice.command(Command::Suspend(true));
    let mut bytes = Generation::default().encode().unwrap();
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
            publish(
                &dir,
                Generation {
                    parked: Some(saved.clone()),
                    ..Generation::default()
                },
            )
            .unwrap();
        }
        dir
    };
    let start = Instant::now();
    let first = restore(&dir).unwrap().parked.unwrap();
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
        let next = restore(&dir).unwrap().parked.unwrap();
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

fn press(game: &mut Game, key: usize) -> Frame {
    let mut input = test_input();
    input.hits[key] = 1;
    let mut frame = Frame::default();
    game.render(&input, &mut frame);
    wait(game);
    frame
}

#[test]
fn board_accepts_only_the_next_mission_and_keeps_worlds_independent() {
    let dir = std::env::temp_dir().join(format!("astral-board-slots-{}", std::process::id()));
    let mut game = start(&dir);
    assert!(game.world.accept(1).is_err());
    click(&mut game, "Missions   M");
    press(&mut game, crate::platform::DOWN);
    press(&mut game, 13);
    assert_eq!(game.world.briefing, Some(1));
    assert!(!game.world.busy() && !game.world.missions.active());
    press(&mut game, 27);
    assert!(game.center.pause.is_none() && game.world.briefing.is_none());

    let held = CheckpointStore::open(&dir).unwrap();
    game.world.accept(0).unwrap();
    assert!(game.world.accept(0).is_err());
    wait(&mut game);
    assert!(!game.world.missions.active());
    drop(held);
    assert!(!start(&dir).world.missions.active());
    press(&mut game, b'M' as usize);
    click(&mut game, "Accept mission    Enter");
    assert!(game.world.missions.active() && game.world.parked.is_none());
    assert!(game.world.accept(0).is_err());
    press(&mut game, b'L' as usize);
    assert!(matches!(game.screen, Screen::Center));
    press(&mut game, 13);
    assert!(matches!(game.screen, Screen::Bay) && game.editor.is_hangar());
    game.home();
    game.world = game.world.select("Sibling", true).unwrap();
    wait(&mut game);
    assert!(!game.world.missions.active());
    drop(game);
    let mut game = start(&dir);
    assert!(game.world.missions.active());
    game.launch();
    game.mission().set_menu(true);
    click(&mut game, "RESET WORLD");
    click(&mut game, "CONFIRM RESET");
    assert!(!start(&dir).world.missions.active());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn board_requires_a_fresh_launch_and_commits_only_the_suspended_writer_result() {
    use astral_explorers::craft::Craft;
    let dir = std::env::temp_dir().join(format!("astral-board-flight-{}", std::process::id()));
    let mut g = start(&dir);
    g.world.accept(0).unwrap();
    wait(&mut g);
    let original = g.world.missions.clone();
    let manual = dir.join("manual");
    g.open_bench(true);
    g.editor
        .replace(Craft::decode(include_str!("../examples/wren-trainer.craft")).unwrap());
    let launch = |g: &mut Game| {
        g.start_flight(Departure::Runway);
        g.mission().files.dir = Some(manual.clone());
    };
    let park = |g: &mut Game| {
        g.mission().set_menu(true);
        g.return_to_center();
        wait(g);
    };
    launch(&mut g);
    g.mission().set_menu(true);
    click(&mut g, "REVERT TO LAUNCH");
    g.mission().set_menu(true);
    g.mission().return_to_hangar = true;
    click(&mut g, "REVERT TO HANGAR");
    assert_eq!(start(&dir).world.missions, original);
    launch(&mut g);
    park(&mut g);
    assert_eq!(g.world.missions.attempts(), 1);
    assert!(g.world.missions.last_miss().is_some());
    assert_eq!(g.world.missions.completed(), 0);
    g.world.edit(Edit::Delete(0)).unwrap();
    wait(&mut g);
    let before = start(&dir).world.missions;
    assert_eq!(before.attempts(), 1);
    press(&mut g, b'M' as usize);
    click(&mut g, "Retry in Plane Hangar    Enter");
    launch(&mut g);
    let m = g.mission();
    m.command(Command::Throttle(1.));
    m.command(Command::Pause);
    for _ in 0..3600 {
        m.worker.as_ref().unwrap().send(Writer::Step);
    }
    // Keep the renderer at rollout while the worker flies the stock Wren.
    m.set_menu(true);
    m.save_run();
    until(|| {
        m.poll_files();
        !m.files.notice.busy()
    });
    assert_eq!(m.files.notice, Notice::Saved(1));
    assert!(m.run.sim.altitude() < 1.);
    let held = CheckpointStore::open(&dir).unwrap();
    g.return_to_center();
    wait(&mut g);
    assert!(matches!(g.mission().files.notice, Notice::Error(_)));
    assert_eq!(g.world.missions, before);
    drop(held);
    assert_eq!(start(&dir).world.missions, before);
    g.return_to_center();
    assert_eq!(g.world.missions, before);
    wait(&mut g);
    assert!(matches!(g.screen, Screen::Center));
    let log = g.world.missions.clone();
    assert_eq!(log.completed(), 1);
    assert!(!log.active());
    let record = log.receipt(0).unwrap();
    assert_eq!(record.flights, 2);
    assert!((59..=61).contains(&record.seconds));
    let parked = g.world.parked.as_ref().unwrap();
    assert!(parked.run().suspended && parked.run().sim.altitude() >= 100.);
    assert_eq!(record.craft, parked.vessels()[0].name);
    assert_eq!(start(&dir).world.missions, log);

    // A new mission cannot be completed by an existing ship or an instant
    // deployment, even when the current cockpit satisfies every orbit test.
    g.world.accept(1).unwrap();
    wait(&mut g);
    let orbit = g.world.missions.clone();
    g.editor.load_jets();
    g.start_flight(Departure::Orbit(Body::Earth));
    assert!(g.mission().run.sim.orbit().periapsis > Body::Earth.atmosphere());
    park(&mut g);
    assert_eq!(g.world.missions, orbit);
    g.enter_flight(g.world.pilot(0, true));
    park(&mut g);
    assert_eq!(g.world.missions, orbit);
    let practice = Mission::practice_orbit(&g.editor, Body::Earth, true).unwrap();
    assert!(g.world.park(&practice).is_err());
    drop(practice);

    // The optional manual slot still holds the exact successful climb.
    // Loading it into a new attempt after reset cannot grant the same credit.
    g.world.save(None);
    wait(&mut g);
    assert_eq!(start(&dir).world.missions, contracts::Log::default());
    g.world.accept(0).unwrap();
    wait(&mut g);
    g.editor
        .replace(Craft::decode(include_str!("../examples/wren-trainer.craft")).unwrap());
    launch(&mut g);
    let m = g.mission();
    m.set_menu(true);
    m.load_run();
    until(|| {
        m.poll_files();
        !m.files.notice.busy()
    });
    assert_eq!(m.files.notice, Notice::Loaded(1));
    assert!(m.run.sim.altitude() >= 100.);
    click(&mut g, "REVERT TO START");
    park(&mut g);
    let restored = restore(&dir).unwrap();
    assert!(restored.parked.unwrap().run().sim.altitude() >= 100.);
    assert_eq!(restored.missions, original);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn runway_receipt_and_pad_survey_survive_the_same_world_restart() {
    use astral_explorers::{craft::Craft, flight::astronaut::FieldSurvey};
    let dir = std::env::temp_dir().join(format!("astral-expedition-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut g = start(&dir);
    g.world.accept(0).unwrap();
    wait(&mut g);
    let rollout = |g: &mut Game, name| {
        let craft = Craft::decode(include_str!("../examples/wren-trainer.craft")).unwrap();
        g.editor = Editor::with_design(craft, name, true);
        g.start_flight(Departure::Runway);
    };
    let park = |g: &mut Game| {
        g.return_to_center();
        wait(g);
        assert!(matches!(g.screen, Screen::Center));
    };
    rollout(&mut g, "Wren");
    let m = g.mission();
    m.command(Command::Throttle(1.));
    m.command(Command::Pause);
    for _ in 0..3600 {
        m.worker.as_ref().unwrap().send(Writer::Step);
    }
    m.set_menu(true);
    park(&mut g);
    drop(g);

    let mut g = start(&dir);
    let log = g.world.missions.clone();
    let receipt = log.receipt(0).unwrap();
    assert_eq!((receipt.craft.as_str(), receipt.flights), ("Wren", 1));
    let winner = g.world.parked.as_ref().unwrap();
    assert!(winner.run().sim.altitude() >= 100.);
    let wren = winner.vessels()[0].pilot_seed;

    // A regular EVA requires an empty companion list. The VAB's manual
    // boarding option starts the second pilot on the arm before fleet entry.
    g.editor = Editor::with_design(Craft::decode("KSP7 0 AaBaDa").unwrap(), "Scout", false);
    g.editor.manual_boarding = true;
    let mut pad = g.world.depart(&g.editor, Departure::Pad, false).unwrap();
    let walk = |m: &mut Mission, direction, ticks: u32| {
        m.command(Command::SuitSticks(direction));
        m.advance(f64::from(ticks) / 60.);
        m.command(Command::SuitSticks(Vec3::ZERO));
        m.advance(1. / 60.);
    };
    walk(&mut pad, Vec3::Z * -1., 200);
    walk(&mut pad, Vec3::Y * -1., 220);
    walk(&mut pad, Vec3::X, 600);
    pad.command(Command::LogSite);
    // The open survey is valid in a manual snapshot, but a player must
    // board before the world can accept this fleet.
    pad.set_menu(true);
    let first = pad.origin.as_ref().unwrap().preview((*pad.run).clone());
    let first = Session::from_snapshot(&first.snapshot().unwrap()).unwrap();
    assert!(matches!(
        first.run().sim.field_survey(),
        Some(FieldSurvey::First { .. })
    ));
    let outside = Generation {
        parked: Some(Arc::new(first)),
        missions: log.clone(),
    };
    assert!(decode(&outside.encode().unwrap()).is_err());
    pad.set_menu(false);
    walk(&mut pad, Vec3::X, 520);
    pad.command(Command::LogSite);
    let Some(FieldSurvey::Ready(pair)) = pad.run.sim.field_survey().copied() else {
        panic!("expected two readings, got {:?}", pad.run.sim.survey_site());
    };
    walk(&mut pad, Vec3::X * -1., 1120);
    walk(&mut pad, Vec3::Y, 220);
    pad.command(Command::Board);
    let report = FieldSurvey::Filed(pair);
    assert_eq!(pad.run.sim.field_survey(), Some(&report));
    // Advance the walk at exact control boundaries, then use the ordinary
    // writer checkpoint and disk publication for the return.
    pad.set_menu(true);
    pad.start_live();
    g.enter_flight(Ok(pad));
    park(&mut g);
    drop(g);

    let mut g = start(&dir);
    let scout = g.world.parked.as_ref().unwrap().vessels()[0].pilot_seed;
    assert_ne!(scout, wren);
    let manual = dir.join("manual");
    for (turn, slot) in [0, 1, 0].into_iter().enumerate() {
        if turn > 0 {
            g.enter_flight(g.world.pilot(1, true));
            let m = g.mission();
            m.set_menu(true);
            if turn == 1 {
                m.files.dir = Some(manual.clone());
                m.save_run();
                until(|| {
                    m.poll_files();
                    !m.files.notice.busy()
                });
                assert_eq!(m.files.notice, Notice::Saved(1));
            }
            park(&mut g);
        }
        let fleet = g.world.parked.as_ref().unwrap();
        assert_eq!(g.world.missions, log);
        assert_eq!(fleet.vessels().len(), 2);
        let pilot = &fleet.vessels()[slot];
        assert_eq!((pilot.name.as_str(), pilot.pilot_seed), ("Scout", scout));
        let plane = &fleet.vessels()[1 - slot];
        assert_eq!((plane.name.as_str(), plane.pilot_seed), ("Wren", wren));
        for (i, ship) in fleet.run().sim.ships().enumerate() {
            assert_eq!(ship.field_survey(), (i == slot).then_some(&report));
        }
    }

    g.world = g.world.select("Sibling", true).unwrap();
    wait(&mut g);
    assert!(g.world.parked.is_none());
    assert_eq!(g.world.missions, contracts::Log::default());
    g.world.accept(0).unwrap();
    wait(&mut g);
    drop(g);
    let mut g = start(&dir);
    assert_eq!(g.world.missions, log);
    g.enter_flight(g.world.pilot(0, true));
    g.mission().set_menu(true);
    click(&mut g, "RESET WORLD");
    click(&mut g, "CONFIRM RESET");
    let cleared = restore(&dir).unwrap();
    assert!(cleared.parked.is_none());
    assert_eq!(cleared.missions, contracts::Log::default());

    // The Wren kept flying during the walk. Restoring the two-ship manual
    // save must neither count an attempt nor transfer the world receipt.
    g.world.accept(0).unwrap();
    wait(&mut g);
    rollout(&mut g, "Retry");
    let m = g.mission();
    m.set_menu(true);
    m.files.dir = Some(manual);
    m.load_run();
    until(|| {
        m.poll_files();
        !m.files.notice.busy()
    });
    assert_eq!(m.files.notice, Notice::Loaded(1));
    assert_eq!(m.run.sim.ships().count(), 2);
    park(&mut g);
    let loaded = restore(&dir).unwrap();
    assert!(loaded.missions.active());
    assert_eq!(
        (loaded.missions.completed(), loaded.missions.attempts()),
        (0, 0)
    );
    let fleet = loaded.parked.unwrap();
    assert_eq!(fleet.vessels()[0].pilot_seed, wren);
    assert_eq!(fleet.vessels()[1].pilot_seed, scout);
    assert_eq!(
        fleet.run().sim.ships().nth(1).unwrap().field_survey(),
        Some(&report)
    );
    let sibling = restore(&dir.join("world-Sibling")).unwrap();
    assert!(sibling.missions.active() && sibling.parked.is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn board_and_fleet_recover_together_after_a_torn_publication() {
    let dir = std::env::temp_dir().join(format!("astral-board-torn-{}", std::process::id()));
    let mut g = start(&dir);
    let empty = Generation::default().encode().unwrap();
    for end in 0..empty.len() {
        assert!(decode(&empty[..end]).is_err());
    }
    let mut oversized = empty.clone();
    oversized[4..6].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(decode(&oversized).is_err());
    g.world.accept(0).unwrap();
    wait(&mut g);
    let active = g.world.missions.clone();
    g.open_bench(true);
    g.start_flight(Departure::Runway);
    g.mission().set_menu(true);
    g.return_to_center();
    wait(&mut g);
    assert_eq!(restore(&dir).unwrap().missions.attempts(), 1);
    fs::write(dir.join("1.kms"), b"torn third generation").unwrap();
    let restored = restore(&dir).unwrap();
    assert_eq!(restored.missions, active);
    assert!(restored.parked.is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn board_and_reset_fit_compact_windows_at_both_interface_limits() {
    use crate::ui_scale::UiScale;
    let mut g = Game::default();
    g.home();
    g.world.persistent = true;
    g.world.name = "W".repeat(48);
    for scale in [UiScale::MIN, UiScale::MAX] {
        g.ui_scale = scale;
        let mut frame = Frame::default();
        let input = Input {
            width: 960.,
            height: 600.,
            ..test_input()
        };
        for key in [b'M', b'1', b'2', b'3', 27] {
            let mut hit = input.clone();
            hit.hits[key as usize] = 1;
            g.render(&hit, &mut frame);
            g.render(&input, &mut frame);
            let labels = &frame.texts[..frame.active_labels];
            for (n, t) in labels.iter().enumerate() {
                let right = t.x + measure(&t.text, t.size, t.font);
                assert!(
                    t.x >= 0. && right <= input.width && t.y >= 0. && t.y + t.size <= input.height,
                    "{}",
                    t.text
                );
                if g.world.briefing.is_some() {
                    for other in &labels[..n] {
                        assert!(
                            right <= other.x
                                || other.x + measure(&other.text, other.size, other.font) <= t.x
                                || t.y + t.size <= other.y
                                || other.y + other.size <= t.y,
                            "{} overlaps {}",
                            t.text,
                            other.text
                        );
                    }
                }
            }
        }
        g.launch();
        g.mission().set_menu(true);
        g.mission().confirm_reset = true;
        for expanded in [false, true] {
            if expanded {
                g.mission().show_data();
            }
            g.render(&input, &mut frame);
            assert_eq!(g.mission().hud.flags() & 2 != 0, expanded);
            let labels = &frame.texts[..frame.active_labels];
            for text in [
                "mission records",
                "manual flight save",
                "CONFIRM RESET",
                "CANCEL    ESC",
            ] {
                let t = labels.iter().find(|t| t.text.contains(text)).unwrap();
                let width = measure(&t.text, t.size, t.font);
                assert!(width < 420. * Canvas::layout_scale(&input, scale));
                assert!(
                    t.x >= 0.
                        && t.x + width <= input.width
                        && t.y >= 0.
                        && t.y + t.size <= input.height
                );
            }
        }
        g.home();
    }
}

#[test]
fn world_and_manual_slots_reject_stale_nested_snapshots() {
    use astral_explorers::recording::STOCK_MODEL;
    let root = std::env::temp_dir().join(format!("astral-world-paths-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let old = root.join("World/v28/model463");
    fs::create_dir_all(&old).unwrap();
    let marker = old.join("1.kms");
    fs::write(&marker, b"previous world").unwrap();

    let world = format!("World/v29/model{STOCK_MODEL}");
    let manual = format!("Flight/v44/model{STOCK_MODEL}");
    let mut g = start(&root.join(&world));
    g.world.accept(0).unwrap();
    wait(&mut g);
    let mut m = g
        .world
        .depart(&Editor::default(), Departure::Pad, false)
        .unwrap();
    if let Some(data) = crate::platform::data_dir() {
        assert_eq!(World::default().files.dir, Some(data.join(world)));
        assert_eq!(m.files.dir, Some(data.join(&manual)));
    }
    m.set_menu(true);
    let parked = Arc::new(m.origin.as_ref().unwrap().preview((*m.run).clone()));
    let kss = parked.snapshot().unwrap();
    assert_eq!(&kss[..4], b"KSS\x37");
    assert_eq!(&kss[4..8], &STOCK_MODEL.to_le_bytes());

    let manual = root.join(manual);
    let display = save::Display::capture(&m);
    let kfs = save::encode(&parked, &display).unwrap();
    assert_eq!(&kfs[..4], b"KFS\x2c");
    assert_eq!(&kfs[8..8 + kss.len()], kss);
    save::publish(&manual, &parked, &display).unwrap();
    assert!(save::load(&manual).unwrap().1.snapshot().unwrap() == kss);
    let kmw = Generation {
        parked: Some(parked),
        missions: g.world.missions.clone(),
    }
    .encode()
    .unwrap();
    assert_eq!(&kmw[..4], b"KMW\x1d");
    let at = 6 + usize::from(u16::from_le_bytes(kmw[4..6].try_into().unwrap()));
    assert_eq!(&kmw[at..], kss);
    assert!(decode(&kmw).is_ok());

    for stale in [None, Some(463_u32), Some(464)] {
        let mut bad = kss.clone();
        if let Some(model) = stale {
            bad[4..8].copy_from_slice(&model.to_le_bytes());
        } else {
            bad[3] = 54;
        }
        let mut wrong = kmw.clone();
        wrong[at..].copy_from_slice(&bad);
        assert!(decode(&wrong).is_err());
        let mut wrong = kfs.clone();
        wrong[8..8 + bad.len()].copy_from_slice(&bad);
        let invalid = root.join(format!("bad-{}", stale.unwrap_or(54)));
        CheckpointStore::open(&invalid)
            .unwrap()
            .publish(LIMIT, &wrong, |_| Ok(()))
            .unwrap();
        assert!(save::load(&invalid).is_err());
    }
    assert_eq!(fs::read(marker).unwrap(), b"previous world");
    fs::remove_dir_all(root).unwrap();
}
