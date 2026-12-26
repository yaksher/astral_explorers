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
