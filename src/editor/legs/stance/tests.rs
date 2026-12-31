use super::*;
use crate::{
    Game,
    platform::{self, Frame, TOUCH_DOWN, TOUCH_UP, TouchEvent, test_input},
    ui_scale::UiScale,
};
use astral_explorers::flight::Flight;

const WREN: &str = include_str!("../../../../examples/wren-trainer.craft");
const SPEAR: &str = include_str!("../../../../examples/sonic-jet.craft");
const LANDER: &str = include_str!("../../../../examples/gear-fit.craft");

#[test]
fn signed_margin_and_tipping_edge_survive_duplicates_and_reordering() {
    let square = [
        (-1., -1.),
        (1., -1.),
        (1., 1.),
        (-1., 1.),
        (1., -1.),
        (0., 0.),
    ];
    for (x, expected) in [(0.4, 0.6), (1., 0.), (1.35, -0.35)] {
        let points: Vec<_> = square
            .iter()
            .enumerate()
            .map(|(slot, &(a, y))| Point {
                x: a - x,
                y,
                slot,
                unit: 0,
            })
            .collect();
        for ring in [
            hull(points.clone()),
            hull(points.into_iter().rev().collect()),
        ] {
            assert_eq!(ring.len(), 4);
            let edge = tipping_edge(&ring).unwrap();
            assert_eq!((edge.a.slot, edge.b.slot), (1, 2));
            assert!((edge.margin - expected).abs() < 1e-12);
        }
    }
    for n in 0..=4 {
        let line = (0..n)
            .map(|i| Point {
                x: i as f64,
                y: 2. * i as f64,
                ..Point::default()
            })
            .collect();
        assert!(tipping_edge(&hull(line)).is_none());
    }
}

#[test]
fn runway_uses_seated_gravity_and_flight_mass_for_fixed_and_folding_wheels() {
    for source in [WREN, SPEAR] {
        let craft = Craft::decode(source).unwrap();
        let report = craft.check();
        let group = report
            .pad
            .as_ref()
            .unwrap_or_else(|| report.groups.last().unwrap());
        let ship = Flight::runway(&craft).unwrap();
        let ground = GearFootprint::deployed(group, true, false).unwrap();
        let center = ship.model_tip_offset() * -1.;
        let local = |p: Vec3| {
            Vec3::new(
                p.dot(ship.right()),
                p.dot(ship.direction()),
                p.dot(ship.right().cross(ship.direction())),
            )
        };
        assert!((local(ship.up()) - ground.up).len() < 1e-8);
        assert!((local(center) - ground.center).len() < 1e-6);
        assert!((ship.mass() - ground.mass).abs() < 1e-6);
        assert_eq!(ground.units, 3);
        assert_eq!(ground.obstruction, None);
        let loaded = Stance::project(ground, true);
        let dry_ground = GearFootprint::deployed(group, true, true).unwrap();
        // Independently drain the installed design and run actual runway
        // setup. The Spear's dry mass can move behind its main gear.
        let mut drained = craft.clone();
        for i in 0..drained.logical_len() {
            let mut config = drained.config(i).unwrap();
            if config.mass(drained.part(i).unwrap()) > 0. {
                config.fuel = 0;
                drained.set_config(i, config).unwrap();
            }
        }
        let empty = Flight::runway(&drained).unwrap();
        assert!((empty.mass() - dry_ground.mass).abs() < 1e-6);
        assert!((empty.direction().dot(empty.up()) - dry_ground.up.y).abs() < 1e-8);
        let dry = Stance::project(dry_ground, true);
        assert_eq!(loaded.centers.len(), 3);
        let margin = loaded.edge.unwrap().margin;
        eprintln!(
            "{:.3} kg margin {margin:+.6} m, dry {:.3} kg, {}/3 touching, dry margin {:?}",
            loaded.mass,
            dry.mass,
            dry.centers.len(),
            dry.edge.as_ref().map(|e| e.margin)
        );
        assert!(margin > 0.);
        assert!(loaded.mass > dry.mass);
        if source == WREN {
            assert!((margin - 0.157061).abs() < 1e-5);
            assert!((dry.edge.unwrap().margin - 0.275743).abs() < 1e-5);
        } else {
            assert!((margin - 0.217663).abs() < 1e-5);
            assert!(dry.centers.len() < 3 && dry.edge.is_none());
            assert_eq!(dry.centers.len() + dry.raised.len(), 3);
        }
        assert!(Stance::new(group, false, false).unwrap().edge.is_none());
    }
}

#[test]
fn upright_uses_whole_sole_and_rejects_a_lower_bell() {
    let report = Craft::decode("KSP7 0 AaBaCaDa").unwrap().check();
    let mut stage = report.groups[0].clone();
    let stance = Stance::new(&stage, false, false).unwrap();
    assert_eq!(stance.centers.len(), 4);
    // The most distant X or Z corner is a radial and tangential half-width
    // beyond the deployed ankle, at 45 degrees to both axes.
    let expected = (1.475 + 0.115 + 0.14) / 2_f64.sqrt();
    assert!((stance.edge.unwrap().margin - expected).abs() < 1e-6);
    // A displaced pod shifts the mass line toward one edge. Emptying
    // the tank increases that offset until the craft tips.
    stage.instances[0].x += 4.;
    let loaded = Stance::new(&stage, false, false).unwrap().edge.unwrap();
    let dry = Stance::new(&stage, false, true).unwrap().edge.unwrap();
    assert!(loaded.margin > 0. && dry.margin < 0.);
    let last = stage.instances.len() - 1;
    stage.instances[last].depth += 5.;
    let low = Stance::new(&stage, false, false).unwrap();
    assert_eq!(low.obstruction, Some(last));
    assert!(low.edge.is_none());
}

#[test]
fn mixed_heights_and_twins_count_only_grounded_tyres() {
    let mut craft = Craft::empty();
    craft.insert(Part::Probe, 0).unwrap();
    craft.insert(Part::SIVB, 1).unwrap();
    for offset in [-500, 500] {
        for degrees in [160, 200] {
            craft
                .attach(Part::KestrelGear, 1, degrees, offset, 1)
                .unwrap();
        }
    }
    let mut group = craft.check().groups.last().unwrap().clone();
    let baseline = Stance::new(&group, true, false).unwrap();
    assert_eq!(baseline.centers.len(), 4);
    assert!(baseline.edge.unwrap().margin > 0.);
    group.instances[2].z += 0.05;
    let tripod = Stance::new(&group, true, false).unwrap();
    assert_eq!(tripod.centers.len(), 3);
    assert!(tripod.centers.iter().all(|p| p.slot != 2));
    group.instances[4].z += 0.05;
    let pair = Stance::new(&group, true, false).unwrap();
    assert_eq!(pair.centers.len(), 2);
    assert_eq!(pair.raised.len(), 2);
    assert!(pair.edge.is_none());
    for part in &mut group.instances[2..] {
        part.part = Part::MammothGear;
    }
    let twins = Stance::new(&group, true, false).unwrap();
    assert_eq!(twins.units, 8);
    // A canted twin lands on the outside shoulder of only its lower tyre.
    assert_eq!(twins.centers.len(), 2);
    assert!(twins.edge.is_none());
}

fn assert_layout(frame: &Frame, width: f32, height: f32) {
    let labels = &frame.texts[..frame.active_labels];
    let end = |t: &platform::Text| t.x + platform::measure(&t.text, t.size, t.font);
    for (i, t) in labels.iter().enumerate() {
        assert!(
            t.x >= 0. && end(t) <= width && t.y >= 0. && t.y + t.size <= height,
            "{}",
            t.text
        );
        for other in &labels[..i] {
            assert!(
                end(other) <= t.x
                    || end(t) <= other.x
                    || other.y + other.size <= t.y
                    || t.y + t.size <= other.y,
                "{} / {}",
                t.text,
                other.text
            );
        }
    }
}

#[test]
fn many_wheels_leave_space_for_the_edge_ids_and_mass() {
    let mut source = format!("KSP19 0 0 Pa{}", "~0195a".repeat(15));
    for tank in 1..=15 {
        for offset in [-450, -150, 150, 450] {
            for angle in [160, 200] {
                source.push_str(&format!(" {tank},{angle},{offset},1,0,0,~0325a"));
            }
        }
    }
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut game = Game {
            editor: Editor::with_design(Craft::decode(&source).unwrap(), "Long", true),
            ui_scale: scale,
            ..Game::default()
        };
        game.editor.open_legs().unwrap();
        let mut frame = Frame::default();
        let mut i = test_input();
        i.width = 670.;
        i.height = 425.;
        game.render(&i, &mut frame);
        assert_layout(&frame, i.width, i.height);
        assert!(frame.texts.iter().any(|t| t.text == "120/120 down"));
        assert!(frame.texts.iter().any(|t| t.text == "Loaded 1786 t"));
    }
}

#[test]
fn touch_inspection_and_dry_toggle_preserve_the_design_and_history() {
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut game = Game {
            editor: Editor::with_design(Craft::decode(WREN).unwrap(), "Wren", true),
            ui_scale: scale,
            ..Game::default()
        };
        let original = game.editor.craft.encode();
        let report = bincode::serialize(&game.editor.report).unwrap();
        let mut i = test_input();
        i.width = 670.;
        i.height = 425.;
        let s = Canvas::layout_scale(&i, scale);
        let mut frame = Frame::default();
        let mut tap = |game: &mut Game, button: Rect| {
            let events = [TOUCH_DOWN, TOUCH_UP].map(|phase| TouchEvent {
                id: 1,
                phase,
                x: button.cx() * s,
                y: button.cy() * s,
                ..TouchEvent::default()
            });
            game.render_with_touches(&i, &mut frame, &events, Some(1), false);
        };
        tap(&mut game, balance::Balance::leg_button(i.height / s));
        assert!(game.editor.legs.as_ref().unwrap().fixed);
        let card = rect(
            16.,
            i.height / s - FOOT - 16. - 76. - HEIGHT - 8.,
            288.,
            HEIGHT,
        );
        tap(&mut game, fuel_button(card));
        assert!(game.editor.legs.as_ref().unwrap().dry);
        assert_layout(&frame, i.width, i.height);
        i.hits[b'F' as usize] = 1;
        game.render(&i, &mut frame);
        assert!(!game.editor.legs.as_ref().unwrap().dry);
        i.hits = [0; 256];
        i.hits[27] = 1;
        game.render(&i, &mut frame);
        assert!(game.editor.legs.is_none());
        assert!(game.editor.undo.is_empty() && game.editor.redo.is_empty());
        assert_eq!(game.editor.craft.encode(), original);
        assert_eq!(bincode::serialize(&game.editor.report).unwrap(), report);
    }
}

#[test]
fn deployment_gates_the_readout_and_stage_changes_invalidate_it() {
    for scale in [UiScale::MIN, UiScale::MAX] {
        for (source, horizontal) in [(LANDER, false), (SPEAR, true)] {
            let mut game = Game {
                editor: Editor::with_design(Craft::decode(source).unwrap(), "Stance", horizontal),
                ui_scale: scale,
                ..Game::default()
            };
            let draw = |game: &mut Game, key: u8| {
                let mut frame = Frame::default();
                let mut i = test_input();
                i.hits[key as usize] = 1;
                game.render(&i, &mut frame);
                assert_layout(&frame, i.width, i.height);
                frame.texts.iter().any(|t| t.text.starts_with("Margin "))
            };
            game.editor.capture_legs(0.).unwrap();
            assert!(!draw(&mut game, 0));
            game.editor.capture_legs(1.).unwrap();
            assert!(!draw(&mut game, 0));
            game.editor.capture_legs(SECONDS).unwrap();
            assert_eq!(draw(&mut game, 0), horizontal);
            if horizontal {
                assert!(draw(&mut game, b'G'));
                assert!(!draw(&mut game, 0));
            } else {
                assert!(!draw(&mut game, b'['));
                game.editor.legs.as_mut().unwrap().seconds = SECONDS;
                // Travel clears, but the engine extends below these feet.
                assert!(!draw(&mut game, 0));
                let stance = game
                    .editor
                    .legs
                    .as_ref()
                    .unwrap()
                    .footprint
                    .as_ref()
                    .unwrap();
                assert_eq!(stance.obstruction, Some(3));
                assert!(!draw(&mut game, b']'));
                assert!(game.editor.legs.as_ref().unwrap().footprint.is_none());
            }
        }
    }
}

#[test]
fn hangar_keys_compare_loaded_and_dry_support_without_changing_the_aircraft() {
    for (name, design, loaded, dry) in [
        ("Spear", SPEAR, "Margin +0.22 m", "Need 3 supports"),
        ("Wren", WREN, "Margin +0.16 m", "Margin +0.28 m"),
    ] {
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut game = Game {
                editor: Editor::with_design(Craft::decode(design).unwrap(), name, true),
                ui_scale: scale,
                ..Game::default()
            };
            let original = game.editor.craft.encode();
            let key = |game: &mut Game, key: u8| {
                let mut input = test_input();
                input.dt = 0.1;
                input.hits[key as usize] = 1;
                let mut frame = Frame::default();
                game.render(&input, &mut frame);
                frame
            };
            key(&mut game, b'H');
            // Let retractable gear run to the end of its real preview stroke.
            for _ in 0..25 {
                key(&mut game, 0);
            }
            for (step, pressed, expected) in [
                ("loaded", 0, loaded),
                ("dry", b'F', dry),
                ("restored", b'F', loaded),
            ] {
                let frame = key(&mut game, pressed);
                let has = |label: &str| frame.texts.iter().any(|t| t.text == label);
                assert!(has(expected) && has("RUNWAY"), "{name} {step}");
                assert_eq!(game.editor.legs.as_ref().unwrap().dry, step == "dry");
                assert_eq!(game.editor.craft.encode(), original);
                if let Some(out) = std::env::var_os("ASTRAL_STANCE_FRAMES") {
                    let size = if scale == UiScale::MIN { 70 } else { 120 };
                    let path = std::path::Path::new(&out).join(format!("{name}-{step}-{size}.kfr"));
                    let frame = platform::test_record(&mut game, &test_input());
                    std::fs::write(path, frame.encode().unwrap()).unwrap();
                }
            }
            key(&mut game, b'H');
            assert!(game.editor.legs.is_none());
            assert!(game.editor.undo.is_empty() && game.editor.redo.is_empty());
            assert_eq!(game.editor.craft.encode(), original);
        }
    }
}
