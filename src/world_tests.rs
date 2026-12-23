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
    g.world.open();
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
    click(&mut g, "Jets");
    g.start_flight(Departure::Orbit(Body::Azure));
    assert_eq!(g.mission().run.sim.ships().count(), 2);
    assert_eq!(g.mission().run.sim.body, Body::Azure);
    g.mission().set_menu(true);
    click(&mut g, "REVERT TO LAUNCH");
    assert_eq!(g.mission().run.sim.ships().count(), 2);
    assert_eq!(g.mission().run.sim.time, sample.time);
    g.mission().set_menu(true);
    click(&mut g, "REVERT TO VAB");
    assert!(matches!(g.screen, Screen::Bay));
    assert_eq!(g.world.parked.as_ref().unwrap().run().sim.sample(), sample);

    g.start_flight(Departure::Orbit(Body::Azure));
    g.mission().set_menu(true);
    click(&mut g, "RETURN TO SPACE CENTER");
    drop(g);
    let mut g = start(&dir);
    let parked = g.world.parked.as_ref().unwrap();
    assert_eq!(parked.vessels().len(), 2);
    assert_eq!(parked.vessels()[0].name, "Vernier");
    assert_eq!(parked.run().sim.companion_hulls().count(), 1);
    click(&mut g, "Tracking Station");
    click(&mut g, "Kestrel");
    click(&mut g, "Pilot");
    assert_eq!(g.mission().run.sim.body, Body::Vale);
    assert_eq!(g.mission().run.sim.ships().count(), 2);
    g.mission().set_menu(true);
    click(&mut g, "RETURN TO SPACE CENTER");
    click(&mut g, "Tracking Station");
    click(&mut g, "Vernier");
    click(&mut g, "Delete");
    click(&mut g, "Confirm delete");
    assert_eq!(g.world.parked.as_ref().unwrap().vessels().len(), 1);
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
    click(&mut g, "SAVE FLIGHT   S");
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
    click(&mut g, "LOAD FLIGHT   L");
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
    use crate::editor::Connection;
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
