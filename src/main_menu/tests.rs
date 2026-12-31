use super::*;
use crate::{
    Body, Frame, Input,
    platform::{measure, test_input},
    ui_scale::UiScale,
};

fn render(game: &mut Game, input: Input) -> Frame {
    let mut frame = Frame::default();
    game.render(&input, &mut frame);
    frame
}
fn press(game: &mut Game, key: u8) -> Frame {
    let mut input = test_input();
    input.hits[key as usize] = 1;
    render(game, input)
}
fn has(f: &Frame, label: &str) -> bool {
    f.texts[..f.active_labels].iter().any(|t| t.text == label)
}
fn click(game: &mut Game, label: &str) {
    let input = test_input();
    let f = render(game, input.clone());
    let text = f.texts[..f.active_labels]
        .iter()
        .find(|t| t.text == label)
        .unwrap_or_else(|| panic!("Missing {label}"));
    let w = measure(label, text.size, text.font);
    assert!(
        text.x >= 0.
            && text.y >= 0.
            && text.x + w <= input.width
            && text.y + text.size <= input.height,
        "Clipped {label}"
    );
    render(
        game,
        Input {
            pressed: true,
            mx: text.x + w * 0.5,
            my: text.y + text.size * 0.5,
            ..input
        },
    );
}

#[test]
fn menu_back_restores_keyboard_selection_even_with_the_mouse_over_another_row() {
    let mut game = Game::default();
    game.main_menu();
    // Up wraps to Settings, then to Scenarios.
    for key in [platform::UP as u8, platform::UP as u8, 13] {
        press(&mut game, key);
    }
    assert!(matches!(game.menu.page, Page::Scenarios));
    // Work down the list, then return from a briefing to the same row.
    for key in [platform::DOWN as u8, platform::DOWN as u8, 13] {
        press(&mut game, key);
    }
    assert!(matches!(
        game.menu.page,
        Page::Prepare(Scenario::Meteors, _)
    ));
    press(&mut game, 27);
    let mut cursor = test_input();
    let list = render(&mut game, cursor.clone());
    let rover = list.texts[..list.active_labels]
        .iter()
        .find(|t| t.text == "Rover Track")
        .unwrap();
    cursor.mx = rover.x + 5.;
    cursor.my = rover.y + 5.;
    press(&mut game, 13);
    assert!(matches!(
        game.menu.page,
        Page::Prepare(Scenario::Meteors, _)
    ));
    cursor.hits[27] = 1;
    render(&mut game, cursor.clone());
    cursor.hits[27] = 0;
    render(&mut game, cursor.clone());
    cursor.hits[13] = 1;
    render(&mut game, cursor);
    assert!(matches!(
        game.menu.page,
        Page::Prepare(Scenario::Meteors, _)
    ));
    press(&mut game, 27);
    press(&mut game, 27);
    press(&mut game, 13);
    assert!(matches!(game.menu.page, Page::Scenarios));
    press(&mut game, 27);
    press(&mut game, platform::UP as u8);
    press(&mut game, 13);
    assert!(matches!(game.menu.page, Page::Multiplayer));
    press(&mut game, 27);
    press(&mut game, 13);
    assert!(matches!(game.menu.page, Page::Multiplayer));
}

#[test]
fn both_hangars_keep_diagnostics_in_debug_and_escape_returns_one_level() {
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut game = Game {
            ui_scale: scale,
            ..Game::default()
        };
        game.home();
        for room in ["VAB", "Plane Hangar"] {
            click(&mut game, room);
            let bench = game.editor.craft.clone();
            let bay = render(&mut game, test_input());
            for control in ["Space Center", "New", "Load", "Save", "Save As", "Debug"] {
                assert!(has(&bay, control), "{room} missing {control}");
            }
            for old in [
                "Demo",
                "Jets",
                "LAN    /",
                "I   Orbit",
                "Loads",
                "Rover Track",
                "Meteor Watch",
                "Docking",
                "Scenarios",
            ] {
                assert!(!has(&bay, old), "{room} still shows {old}");
            }
            for key in [b'/', b'I', b'U', b'K', b'P', b'O'] {
                press(&mut game, key);
                let f = render(&mut game, test_input());
                assert!(has(&f, "Space Center") && !has(&f, "IGNITION LOADS"));
            }
            click(&mut game, "Debug");
            click(&mut game, "IGNITION LOADS   U");
            press(&mut game, 13);
            assert!(has(&render(&mut game, test_input()), "Close    Esc"));
            press(&mut game, 27);
            assert!(has(&render(&mut game, test_input()), "IGNITION LOADS"));
            click(&mut game, "Debug");
            press(&mut game, b'U');
            click(&mut game, "Close    Esc");
            assert!(!has(&render(&mut game, test_input()), "IGNITION LOADS"));
            click(&mut game, "Load");
            press(&mut game, 27);
            assert!(matches!(game.screen, Screen::Bay));
            click(&mut game, "Translate");
            press(&mut game, 27);
            assert!(matches!(game.screen, Screen::Bay));
            press(&mut game, 27);
            assert!(matches!(game.screen, Screen::Center));
            assert!(has(&press(&mut game, 27), "PAUSE MENU"));
            press(&mut game, 27);
            assert_eq!(game.editor.craft, bench);
        }
    }
}

#[test]
fn t10_multiplayer_opens_on_join_and_can_borrow_a_craft_without_a_world() {
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut game = Game {
            ui_scale: scale,
            ..Game::default()
        };
        let bench = game.editor.craft.clone();
        game.main_menu();
        click(&mut game, "Multiplayer");
        let form = render(&mut game, test_input());
        assert!(has(&form, "HOST IPv4 ADDRESS") && has(&form, "Mercury RCS"));
        click(&mut game, "JOIN    ENTER");
        let form = render(&mut game, test_input());
        assert!(has(&form, "Enter a complete IPv4 address"));
        click(&mut game, "HOST    H");
        click(&mut game, "AUTO");
        click(&mut game, "JOIN    J");
        click(&mut game, "ORBIT    I");
        click(&mut game, "Load craft");
        click(&mut game, "Use workbench");
        let form = render(&mut game, test_input());
        assert!(has(&form, game.editor.design_name()) && has(&form, "JOIN    ENTER"));
        click(&mut game, "BACK    ESC");
        assert!(!has(&render(&mut game, test_input()), "Resume"));
        click(&mut game, "Multiplayer");
        press(&mut game, 27);
        assert!(matches!(game.menu.page, Page::Main));
        assert_eq!(game.editor.craft, bench);
        assert!(game.lan.is_none() && !game.world.persistent);
    }
}

#[test]
#[ignore = "opens a loopback TCP socket on the game port"]
fn t10_menu_host_join_park_leave_and_rejoin_the_same_ship() {
    use std::time::{Duration, Instant};
    fn wait(game: &mut Game, ready: impl Fn(&Game) -> bool) {
        let start = Instant::now();
        loop {
            let frame = render(game, test_input());
            if ready(game) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "Last screen {:?}",
                frame.texts[..frame.active_labels]
                    .iter()
                    .map(|t| &t.text)
                    .collect::<Vec<_>>()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn pilots(mask: u8) -> impl Fn(&Game) -> bool {
        move |game| matches!(&game.screen, Screen::Flight(m) if m.brief().is_some_and(|b| b.active == mask))
    }
    let mut host = Game::default();
    let mut guest = Game::default();
    for (game, hosting) in [(&mut host, true), (&mut guest, false)] {
        game.main_menu();
        click(game, "Multiplayer");
        if hosting {
            click(game, "HOST    H");
        }
        click(game, "ORBIT    I");
        let mut address = test_input();
        address.address_edits[..10].copy_from_slice(b"\x01127.0.0.1");
        render(game, address);
        click(
            game,
            if hosting {
                "HOST    ENTER"
            } else {
                "JOIN    ENTER"
            },
        );
        wait(game, pilots(if hosting { 1 } else { 3 }));
    }
    wait(&mut host, pilots(3));
    let first = guest.mission().brief().unwrap();
    press(&mut guest, 27);
    click(&mut guest, "RETURN TO SPACE CENTER");
    wait(&mut guest, |game| {
        game.lan.as_ref().is_some_and(|m| !m.lan_pending())
    });
    assert!(has(&press(&mut guest, 27), "PAUSE MENU"));
    click(&mut guest, "MAIN MENU");
    let online = render(&mut guest, test_input());
    assert!(has(&online, "Resume") && !has(&online, "New World"));
    click(&mut guest, "Disconnect");
    click(&mut guest, "Leave Session");
    wait(&mut host, pilots(1));
    assert!(!has(&render(&mut guest, test_input()), "Resume"));
    click(&mut guest, "Multiplayer");
    click(&mut guest, "JOIN    ENTER");
    wait(&mut guest, pilots(3));
    let rejoined = guest.mission().brief().unwrap();
    assert_eq!((rejoined.pilot, rejoined.ship), (first.pilot, first.ship));
    assert_eq!(guest.mission().lan_ships().len(), 2);
    for (game, label) in [
        (&mut guest, "LEAVE FLIGHT"),
        (&mut host, "END HOSTED FLIGHT"),
    ] {
        press(game, 27);
        click(game, label);
        assert!(matches!(game.screen, Screen::Menu));
        assert!(game.lan.is_none() && !game.editor.connected && !game.world.persistent);
    }
}

#[test]
fn hypervelocity_menu_keys_touch_and_camera_follow_the_real_approach() {
    use astral_explorers::flight::Reference;
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut game = Game {
            ui_scale: scale,
            ..Game::default()
        };
        game.scenarios();
        click(&mut game, "Rendezvous");
        let frame = render(&mut game, test_input());
        assert!(has(&frame, "1 m/s   /   Use RCS to brake or move sideways"));
        press(&mut game, b'6');
        let preview = render(&mut game, test_input());
        assert!(has(&preview, "START RANGE   64 km"));
        assert!(has(&preview, "Preview spacing reduced"));
        for label in ["PILOT", "TARGET"] {
            // Identification callout in the scene and the design readout.
            assert_eq!(
                preview.texts[..preview.active_labels]
                    .iter()
                    .filter(|t| t.text == label)
                    .count(),
                2
            );
        }
        press(&mut game, b'3');
        let fast = render(&mut game, test_input());
        assert!(has(&fast, "Head-on pass at 25 m/s"));
        let key = fast.texts[..fast.active_labels]
            .iter()
            .find(|t| t.text == "6  8 km/s")
            .unwrap();
        let x = key.x + measure(&key.text, key.size, key.font) * 0.5;
        let y = key.y + key.size * 0.5;
        let tap = platform::TouchEvent {
            id: 1,
            phase: platform::TOUCH_DOWN,
            x,
            y,
            _reserved: 0,
        };
        game.render_with_touches(&test_input(), &mut Frame::default(), &[tap], Some(1), false);
        press(&mut game, 13);
        let flight = &game.mission().run.sim;
        assert_eq!(flight.reference, Reference::Target);
        assert!((flight.relative_motion().unwrap().range - 64_000.).abs() < 2.);
        let hud = render(&mut game, test_input());
        assert!(has(&hud, "CLOSING") && has(&hud, "8.00 km/s"));
        assert_eq!(game.mission().camera.active(), spatial::Follow::Orbital);
        game.mission().advance(7.8);
        render(&mut game, test_input());
        assert_eq!(game.mission().camera.active(), spatial::Follow::Pair);
        // Impact ends the current batch of ticks. Continue on the next frame.
        for _ in 0..42 {
            game.mission().advance(1. / 60.);
        }
        let damage = render(&mut game, test_input());
        assert!(has(&damage, "VEHICLE DAMAGE"));
        assert!(game.mission().run.sim.time >= 8.5);
        press(&mut game, 27);
        click(&mut game, "RESTART SCENARIO");
        assert!((game.mission().run.sim.relative_motion().unwrap().range - 64_000.).abs() < 2.);
        let mut thrust = Input {
            dt: 0.,
            ..test_input()
        };
        thrust.keys[b'U' as usize] = 1;
        render(&mut game, thrust);
        game.mission().advance(3.);
        render(
            &mut game,
            Input {
                dt: 0.,
                ..test_input()
            },
        );
        game.mission().advance(5.);
        let f = &game.mission().run.sim;
        assert_eq!(f.collision_count, 0);
        assert!((5.5..6.).contains(&f.relative_motion().unwrap().range));
    }
}

#[test]
fn saturn_strike_chooser_supports_small_screens_keyboard_touch_and_mouse() {
    for scale in [UiScale::MIN, UiScale::default(), UiScale::MAX] {
        let mut game = Game {
            ui_scale: scale,
            ..Game::default()
        };
        game.editor.load_jets();
        let bench = game.editor.craft.clone();
        game.scenarios();
        let small = Input {
            width: 800.,
            height: 450.,
            ..test_input()
        };
        let checked = |game: &mut Game| {
            let frame = render(game, small.clone());
            for t in &frame.texts[..frame.active_labels] {
                assert!(
                    t.x >= 0.
                        && t.y >= 0.
                        && t.x + measure(&t.text, t.size, t.font) <= small.width
                        && t.y + t.size <= small.height,
                    "Clipped {}",
                    t.text
                );
            }
            frame
        };
        assert!(has(&checked(&mut game), "Saturn V impact"));
        press(&mut game, platform::UP as u8); // wrap from Rover Track
        press(&mut game, 13);
        let preview = checked(&mut game);
        assert!(has(&preview, "500 m/s") && has(&preview, "250 m/s"));
        press(&mut game, 27);
        assert!(matches!(game.menu.page, Page::Scenarios));

        click(&mut game, "Saturn V impact");
        let speed = if scale == UiScale::MIN {
            click(&mut game, "500 m/s");
            500.
        } else if scale == UiScale::MAX {
            let t = preview.texts[..preview.active_labels]
                .iter()
                .find(|t| t.text == "250 m/s")
                .unwrap();
            let tap = platform::TouchEvent {
                id: 1,
                phase: platform::TOUCH_DOWN,
                x: t.x + 2.,
                y: t.y + t.size * 0.5,
                _reserved: 0,
            };
            game.render_with_touches(&small, &mut Frame::default(), &[tap], Some(1), false);
            250.
        } else {
            press(&mut game, b'2');
            250.
        };
        let hud = render(&mut game, small.clone());
        assert!(has(&hud, "Flight paused"));
        assert!(has(&hud, &format!("{speed:.1} m/s")));
        let m = game.mission();
        assert!(m.in_scenario() && m.run.paused() && !m.run.suspended);
        assert!(m.camera.distance > 200.);
        let opening = m.run.sim.sample();
        m.advance(1.);
        assert_eq!(m.run.sim.sample(), opening);
        assert_eq!(m.run.sim.collision_count, 0);
        press(&mut game, b'V');
        assert_eq!(game.mission().camera.mode, spatial::Follow::Free);
        press(&mut game, b'C');
        assert_eq!(game.mission().camera.mode, spatial::Follow::Auto);
        assert_eq!(game.mission().run.sim.sample(), opening);
        press(&mut game, b'P');
        game.mission().advance(1. / 60.);
        assert!(game.mission().run.sim.collision_count > 0);
        let damage = render(&mut game, test_input());
        assert!(has(&damage, "VEHICLE DAMAGE"));
        assert!(game.mission().camera.distance > 200.);
        press(&mut game, 27);
        click(&mut game, "RESTART SCENARIO");
        assert!(game.mission().run.paused());
        assert_eq!(game.mission().run.sim.sample(), opening);
        press(&mut game, 27);
        click(&mut game, "BACK TO SCENARIOS");
        assert!(matches!(game.menu.page, Page::Scenarios));
        assert_eq!(game.editor.craft, bench);
        assert!(game.world.parked.is_none());
    }
}

#[test]
fn scenarios_run_from_the_title_screen_and_return_to_the_list_without_a_world() {
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut game = Game {
            ui_scale: scale,
            ..Game::default()
        };
        game.main_menu();
        click(&mut game, "Scenarios");
        for name in [
            "Sea Drop",
            "Meteor Watch",
            "Start in Orbit",
            "Asteroid Flyby",
            "Rendezvous",
            "Docking",
            "Station Docking",
        ] {
            click(&mut game, name);
            if name == "Start in Orbit" {
                click(&mut game, "Choose World    Enter");
                click(&mut game, "Earth");
            } else {
                press(&mut game, 13);
            }
            let mission = game.mission();
            assert!(mission.in_scenario());
            let f = &mission.run.sim;
            let initial = f.sample();
            match name {
                "Sea Drop" => assert!((f.altitude() - 2.5).abs() < 2.),
                "Meteor Watch" => assert!(f.debris().len() >= 3),
                "Start in Orbit" => assert_eq!(f.body, Body::Earth),
                "Asteroid Flyby" => assert!(f.target().is_some() && f.debris().len() >= 4),
                "Rendezvous" => assert!(f.target().is_some() && f.has_rcs()),
                "Docking" => assert!(f.dock_telemetry().unwrap().armed),
                "Station Docking" => assert!(f.live_target().is_some()),
                _ => unreachable!(),
            }
            let menu = press(&mut game, 27);
            assert!(has(&menu, "PAUSE MENU") && has(&menu, "BACK TO SCENARIOS"));
            for label in ["RESET WORLD", "REVERT TO VAB", "RETURN TO SPACE CENTER"] {
                assert!(!has(&menu, label));
            }
            click(&mut game, "RESTART SCENARIO");
            assert_eq!(game.mission().run.sim.sample(), initial);
            press(&mut game, 27);
            click(&mut game, "BACK TO SCENARIOS");
            assert!(
                matches!(game.screen, Screen::Menu) && matches!(game.menu.page, Page::Scenarios)
            );
            assert!(!game.world.persistent && game.world.parked.is_none());
        }
        press(&mut game, 27);
        assert!(!has(&render(&mut game, test_input()), "Resume"));
    }
}

#[test]
fn t07_sea_drop_shows_waterline_and_restarts_dry_at_both_scales() {
    use astral_explorers::craft::{Craft, Part};

    let mut pod = Craft::empty();
    pod.insert(Part::FriendshipCommand, 0).unwrap();
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut game = Game {
            ui_scale: scale,
            ..Game::default()
        };
        game.main_menu();
        click(&mut game, "Scenarios");
        click(&mut game, "Sea Drop");
        let Page::Prepare(Scenario::Sea, ship) = &game.menu.page else {
            panic!("Expected Sea Drop briefing");
        };
        assert_eq!(ship.design_name(), "Friendship 7");
        assert_eq!(ship.craft, pod);
        click(&mut game, "Start Flight    Enter");
        let f = &game.mission().run.sim;
        let initial = f.sample();
        assert_eq!(f.body, Body::Earth);
        assert!(f.center_altitude() > 0. && f.immersion().is_none());
        assert!(!has(&render(&mut game, test_input()), "WATERLINE"));

        let mission = game.mission();
        for _ in 0..600 {
            if mission.run.sim.immersion().is_some() {
                break;
            }
            mission.advance(1. / 60.);
        }
        assert!(mission.run.sim.immersion().is_some());
        let wet = render(&mut game, test_input());
        for label in ["WATERLINE", "WATER DEPTH", "SUBMERGED", "BUOYANCY / WEIGHT"] {
            assert!(has(&wet, label), "Missing {label}");
        }
        press(&mut game, 27);
        click(&mut game, "RESTART SCENARIO");
        let f = &game.mission().run.sim;
        assert_eq!(f.sample(), initial);
        assert!(f.center_altitude() > 0. && f.immersion().is_none());
        assert!(!has(&render(&mut game, test_input()), "WATERLINE"));
    }
}

#[test]
fn practice_browsing_copies_a_workbench_and_never_edits_either_bench_or_the_fleet() {
    let mut g = Game::default();
    g.launch();
    g.mission().capture_menu(true);
    g.return_to_center();
    let parked = g.world.parked.clone().unwrap();
    let rocket = g.editor.craft.clone();
    g.editor.load_jets();
    let rcs = g.editor.craft.clone();
    g.open_bench(true);
    let plane = g.editor.craft.clone();
    g.editor.replace(rocket.clone());
    click(&mut g, "Space Center");
    press(&mut g, 27);
    click(&mut g, "MAIN MENU");
    click(&mut g, "Scenarios");
    click(&mut g, "Rendezvous");
    click(&mut g, "Load craft");
    click(&mut g, "Use workbench");
    let Page::Prepare(_, ship) = &g.menu.page else {
        panic!()
    };
    assert_eq!(ship.craft, rocket);
    click(&mut g, "Copy pilot here");
    click(&mut g, "Load craft");
    click(&mut g, "Saved");
    assert!(!has(&render(&mut g, test_input()), "Rename"));
    click(&mut g, "Examples");
    let mut choice = test_input();
    choice.text_edits[..11].copy_from_slice(b"Mercury RCS");
    choice.hits[13] = 1;
    render(&mut g, choice);
    let Page::Prepare(_, ship) = &g.menu.page else {
        panic!()
    };
    assert_eq!(ship.craft, rcs);
    press(&mut g, 13);
    assert_eq!(
        g.mission().run.sim.target().unwrap().instances().len(),
        rocket.count()
    );
    press(&mut g, 27);
    click(&mut g, "BACK TO SCENARIOS");
    click(&mut g, "Sea Drop");
    click(&mut g, "Load craft");
    press(&mut g, 27);
    assert!(has(&render(&mut g, test_input()), "Friendship 7"));
    for _ in 0..2 {
        press(&mut g, 27);
    }
    click(&mut g, "Resume");
    assert!(matches!(g.screen, Screen::Center));
    assert!(std::sync::Arc::ptr_eq(
        &parked,
        g.world.parked.as_ref().unwrap()
    ));
    click(&mut g, "Plane Hangar");
    assert_eq!(g.editor.craft, rocket);
    press(&mut g, b'Z');
    assert_eq!(g.editor.craft, plane);
    click(&mut g, "Space Center");
    click(&mut g, "VAB");
    assert_eq!(g.editor.craft, rcs);
    press(&mut g, b'Z');
    assert_eq!(g.editor.craft, rocket);
}

#[test]
fn lunar_impact_picker_and_live_controls_fit_small_screens() {
    use astral_explorers::recording::{LunarApproach, Start};
    let small = Input {
        width: 800.,
        height: 450.,
        ..test_input()
    };
    for scale in [UiScale::MIN, UiScale::default(), UiScale::MAX] {
        for (angle, label, key) in [
            (LunarApproach::Vertical, "Vertical", b'1'),
            (LunarApproach::Angled, "Angled", b'2'),
        ] {
            let mut game = Game {
                ui_scale: scale,
                realtime: true,
                ..Game::default()
            };
            game.editor.load_jets();
            let bench = game.editor.craft.clone();
            game.scenarios();
            let checked = |game: &mut Game| {
                let f = render(game, small.clone());
                for t in &f.texts[..f.active_labels] {
                    assert!(
                        t.x >= 0.
                            && t.y >= 0.
                            && t.x + measure(&t.text, t.size, t.font) <= small.width
                            && t.y + t.size <= small.height,
                        "Clipped {} at {} {}",
                        t.text,
                        t.x,
                        t.y
                    );
                }
                f
            };
            assert!(has(&checked(&mut game), "Moon impact"));
            press(&mut game, platform::UP as u8);
            press(&mut game, platform::UP as u8);
            press(&mut game, 13);
            let preview = checked(&mut game);
            assert!(has(&preview, "Vertical") && has(&preview, "Angled"));
            press(&mut game, 27);
            click(&mut game, "Moon impact");
            if scale == UiScale::MIN {
                click(&mut game, label);
            } else if scale == UiScale::MAX {
                let t = preview.texts[..preview.active_labels]
                    .iter()
                    .find(|t| t.text == label)
                    .unwrap();
                let tap = platform::TouchEvent {
                    id: 1,
                    phase: platform::TOUCH_DOWN,
                    x: t.x + 2.,
                    y: t.y + t.size * 0.5,
                    _reserved: 0,
                };
                game.render_with_touches(&small, &mut Frame::default(), &[tap], Some(1), false);
                game.render_with_touches(
                    &small,
                    &mut Frame::default(),
                    &[platform::TouchEvent {
                        phase: platform::TOUCH_UP,
                        ..tap
                    }],
                    Some(1),
                    false,
                );
            } else {
                press(&mut game, key);
            }
            let frame = checked(&mut game);
            assert!(has(&frame, "STEP 1 TICK   7") && has(&frame, "HIDE FLASHES  8"));
            let start = Start::LunarImpact(angle)
                .run(&LunarApproach::craft())
                .unwrap();
            assert_eq!(game.mission().run.sim.sample(), start.sim.sample());
            assert!(game.mission().run.can_step_paused());
            press(&mut game, b'V');
            assert!(game.mission().camera.lunar_site(&start.sim).is_none());
            press(&mut game, b'C');
            assert!(game.mission().camera.lunar_site(&start.sim).is_some());
            press(&mut game, 27);
            click(&mut game, "RESTART SCENARIO");
            assert!(game.mission().run.can_step_paused());
            assert_eq!(game.mission().run.sim.sample(), start.sim.sample());
            press(&mut game, 27);
            click(&mut game, "BACK TO SCENARIOS");
            assert!(matches!(game.menu.page, Page::Scenarios));
            assert_eq!(game.editor.craft, bench);
            assert!(game.world.parked.is_none());
        }
    }
}

#[test]
fn moon_landing_briefing_and_restart_preserve_bench_and_world() {
    use astral_explorers::flight::Gear;
    let small = Input {
        width: 800.,
        height: 450.,
        ..test_input()
    };
    let key = |game: &mut Game, code: usize| {
        let mut input = small.clone();
        input.hits[code] = 1;
        render(game, input);
    };
    let choose = |game: &mut Game, label: &str| {
        let frame = render(game, small.clone());
        let text = frame.texts[..frame.active_labels]
            .iter()
            .find(|t| t.text == label)
            .unwrap();
        render(
            game,
            Input {
                pressed: true,
                mx: text.x + 2.,
                my: text.y + text.size * 0.5,
                ..small.clone()
            },
        );
    };
    for scale in [UiScale::MIN, UiScale::default(), UiScale::MAX] {
        let mut game = Game {
            ui_scale: scale,
            ..Game::default()
        };
        game.editor.load_jets();
        let bench = game.editor.craft.clone();
        game.scenarios();
        let check = |game: &mut Game, expected: &str| {
            let frame = render(game, small.clone());
            assert!(has(&frame, expected));
            let labels = &frame.texts[..frame.active_labels];
            for (i, t) in labels.iter().enumerate() {
                let right = t.x + measure(&t.text, t.size, t.font);
                assert!(
                    t.x >= 0. && t.y >= 0. && right <= small.width && t.y + t.size <= small.height,
                    "Clipped {}",
                    t.text
                );
                for u in &labels[..i] {
                    assert!(
                        t.y + t.size <= u.y
                            || u.y + u.size <= t.y
                            || right <= u.x
                            || u.x + measure(&u.text, u.size, u.font) <= t.x,
                        "{} overlaps {}",
                        t.text,
                        u.text
                    );
                }
            }
        };
        check(&mut game, "Moon landing");
        for (label, hint) in [
            ("Saturn V impact", "500 m/s"),
            ("Moon impact", "Vertical"),
            ("Moon landing", "Extend the landing legs."),
        ] {
            key(&mut game, platform::UP);
            key(&mut game, 13);
            check(&mut game, hint);
            key(&mut game, 27);
            choose(&mut game, label);
            check(&mut game, hint);
            if label != "Moon landing" {
                key(&mut game, 27);
            }
        }
        if scale == UiScale::MAX {
            choose(&mut game, "Start Flight    Enter");
        } else {
            key(&mut game, 13);
        }
        let opening = game.mission().run.sim.sample();
        assert!(game.mission().run.can_step_paused());
        key(&mut game, b'P' as usize);
        key(&mut game, b'G' as usize);
        assert!(game.mission().run.sim.gear().extending());
        key(&mut game, 27);
        choose(&mut game, "RESTART SCENARIO");
        assert!(game.mission().run.can_step_paused());
        assert_eq!(game.mission().run.sim.sample(), opening);
        assert_eq!(game.mission().run.sim.gear(), Gear::Stowed);
        key(&mut game, 27);
        choose(&mut game, "BACK TO SCENARIOS");
        assert!(matches!(game.menu.page, Page::Scenarios));
        assert_eq!(game.editor.craft, bench);
        assert!(game.world.parked.is_none());
    }
}
