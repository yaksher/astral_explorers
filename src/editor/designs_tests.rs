use super::*;
use crate::platform::{CONTROL, Frame, Input, SHIFT, test_input};

fn draw(e: &mut Editor, input: Input) -> Frame {
    let mut frame = Frame::default();
    assert!(e.draw(&mut Canvas::new(&mut frame, &input), 0.).is_none());
    frame
}

fn click(e: &mut Editor, label: &str) {
    let frame = draw(e, test_input());
    let item = frame
        .texts
        .iter()
        .find(|t| t.text == label)
        .unwrap_or_else(|| panic!("missing {label}"));
    draw(
        e,
        Input {
            mx: item.x + measure(&item.text, item.size, item.font) * 0.5,
            my: item.y + item.size * 0.5,
            pressed: true,
            ..test_input()
        },
    );
}

fn hit(e: &mut Editor, code: usize) {
    let mut input = test_input();
    input.hits[code] = 1;
    draw(e, input);
}

fn enter(e: &mut Editor, name: &str) {
    let mut input = test_input();
    input.text_edits[..name.len()].copy_from_slice(name.as_bytes());
    for b in name.bytes() {
        input.hits[b.to_ascii_uppercase() as usize] = 1;
    }
    input.hits[13] = 1;
    draw(e, input);
}

fn in_library(label: &str, run: impl FnOnce(&mut Editor)) {
    let dir = std::env::temp_dir().join(format!("bay-{label}-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut editor = Editor {
        library: files::Library::at(dir.clone()),
        ..Default::default()
    };
    run(&mut editor);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn former_file_shortcuts_do_not_write_or_open_dialogs() {
    in_library("no-hotkeys", |e| {
        for (key, shift) in [(b'S', false), (b'S', true), (b'L', false)] {
            let mut input = test_input();
            input.hits[key as usize] = 1;
            input.keys[SHIFT] = u8::from(shift);
            draw(e, input);
            assert!(e.dialog.is_none());
            assert!(e.library.names().unwrap().is_empty());
        }
    });
}

#[test]
fn save_as_and_load_restore_named_craft_and_their_history() {
    in_library("save-as", |e| {
        let original = e.craft.clone();
        click(e, "Kestrel");
        enter(e, "Sky Lab 11");
        assert_eq!(e.title.text, "Sky Lab 11");
        assert_eq!(e.craft, original);
        assert!(e.library.names().unwrap().is_empty());
        click(e, "Save");
        click(e, "Save As");
        enter(e, "Sky Lab 12");
        assert_eq!(e.title.text, "Sky Lab 12");
        e.remove(8);
        assert_ne!(e.craft, original);
        let second = e.craft.clone();
        click(e, "Save");
        assert_eq!(e.library.load("Sky Lab 11").unwrap(), original);
        assert_eq!(e.library.load("Sky Lab 12").unwrap(), second);
        click(e, "Load");
        click(e, "Sky Lab 11");
        click(e, "Load");
        assert_eq!(e.title.text, "Sky Lab 11");
        assert_eq!(e.craft, original);
        e.history(true);
        assert_eq!(e.title.text, "Sky Lab 12");
        assert_eq!(e.craft, second);
        e.history(false);
        assert_eq!(e.title.text, "Sky Lab 11");
        click(e, "Load");
        click(e, "Rename");
        enter(e, "Station");
        assert_eq!(e.library.names().unwrap(), ["Sky Lab 12", "Station"]);
        assert_eq!(e.title.text, "Station");
        hit(e, 27);
        click(e, "New");
        assert_eq!(e.title.text, "Untitled");
        click(e, "Load");
        click(e, "Sky Lab 12");
        hit(e, 13);
        assert_eq!(e.craft, second);
        assert_eq!(e.title.text, "Sky Lab 12");
    });
}

#[test]
fn edits_are_ordered_and_duplicate_saves_require_confirmation() {
    in_library("confirm", |e| {
        click(e, "Save");
        click(e, "Load");
        click(e, "Examples");
        enter(e, "Mercury RCS");
        let vernier = e.craft.clone();
        click(e, "Save As");
        enter(e, "Kestrel");
        assert_eq!(e.library.load("Kestrel").unwrap(), Craft::default());
        assert_eq!(e.title.text, "Mercury RCS");
        click(e, "Cancel");
        click(e, "Save As");
        enter(e, "../bad");
        assert!(matches!(e.dialog, Some(Dialog::Edit(_))));
        hit(e, 27);
        assert_eq!(e.title.text, "Mercury RCS");
        click(e, "Save As");
        enter(e, "KestreXl\x02\x08");
        click(e, "Replace");
        assert_eq!(e.library.load("Kestrel").unwrap(), vernier);
        assert_eq!(e.title.text, "Kestrel");
    });
}

#[test]
fn the_browser_reaches_saved_craft_beyond_the_first_page() {
    in_library("browse", |e| {
        click(e, "Load");
        click(e, "Saved");
        hit(e, 13);
        assert!(matches!(e.dialog, Some(Dialog::Browse(_))));
        hit(e, 27);
        for i in 10..22 {
            e.library
                .save(&format!("Test {i}"), &Craft::empty(), false)
                .unwrap();
        }
        click(e, "Load");
        let frame = draw(
            e,
            Input {
                mx: 670.,
                my: 425.,
                scroll: -4.,
                ..test_input()
            },
        );
        assert!(frame.texts.iter().any(|label| label.text == "Test 21"));
        assert!(!frame.texts.iter().any(|label| label.text == "Test 10"));
        for _ in 0..7 {
            hit(e, DOWN);
        }
        click(e, "Load");
        assert_eq!(e.title.text, "Test 21");
        assert!(e.craft.is_empty());
    });
}

#[test]
fn catalogue_find_filters_clickable_parts_without_editing_a_design() {
    use astral_explorers::craft::stock::Ghost;
    for mut e in [Editor::default(), Editor::plane_bench()] {
        let original = e.craft.clone();
        let title = e.title.text.clone();
        e.capture_category("Electrical").unwrap();
        click(&mut e, "Find");
        enter(&mut e, "lAnD gHo");
        let frame = draw(&mut e, test_input());
        assert!(frame.texts.iter().any(|t| t.text == "All parts"));
        assert!(frame.texts.iter().any(|t| t.text == "01"));
        assert!(frame.texts.iter().any(|t| t.text == "Ghost"));
        assert!(frame.texts.iter().all(|t| t.text != "S-IC"));
        click(&mut e, "Ghost");
        assert!(matches!(e.grip.as_ref().map(|g| g.source), Some(Source::New(p)) if p == Ghost));
        click(&mut e, "Find *");
        assert!(e.grip.is_some() && e.dialog.is_none());
        hit(&mut e, 27);
        click(&mut e, "Find *");
        enter(&mut e, "not-a-stock-part");
        assert!(
            draw(&mut e, test_input())
                .texts
                .iter()
                .any(|t| t.text == "No matching parts")
        );
        click(&mut e, "Find *");
        hit(&mut e, 27);
        assert_eq!(e.part_query, "not-a-stock-part");
        click(&mut e, "Find *");
        click(&mut e, "Clear");
        assert!(
            draw(&mut e, test_input())
                .texts
                .iter()
                .any(|t| t.text == "S-IC")
        );
        assert_eq!(e.title.text, title);
        assert_eq!(e.craft, original);
        assert!(e.undo.is_empty());
    }
}

#[test]
fn cancelling_rename_restores_the_exact_browse_page_and_selection() {
    in_library("rename-cancel", |e| {
        let original = e.craft.clone();
        for i in 10..24 {
            e.library
                .save(&format!("Test {i}"), &Craft::empty(), false)
                .unwrap();
        }
        click(e, "Load");
        draw(
            e,
            Input {
                mx: 670.,
                my: 425.,
                scroll: -4.,
                ..test_input()
            },
        );
        click(e, "Test 18");
        let before = draw(e, test_input());
        let rows = |f: &Frame| {
            f.texts
                .iter()
                .filter(|t| t.text.starts_with("Test ") || t.text == "9 / 14")
                .map(|t| (t.text.clone(), t.color, t.y))
                .collect::<Vec<_>>()
        };
        assert!(before.texts.iter().any(|t| t.text == "9 / 14"));
        for escape in [true, false] {
            click(e, "Rename");
            let mut input = test_input();
            input.text_edits[0..4].copy_from_slice(b"oops");
            draw(e, input);
            if escape {
                hit(e, 27);
            } else {
                click(e, "Cancel");
            }
            assert_eq!(rows(&draw(e, test_input())), rows(&before));
            assert_eq!(e.library.names().unwrap().len(), 14);
            assert_eq!(e.craft, original);
        }
        hit(e, 13);
        assert_eq!(e.title.text, "Test 18");
        assert!(e.craft.is_empty());
    });
}

#[test]
fn browser_modifier_arrows_move_pages_and_endpoints() {
    in_library("browse-keys", |e| {
        for i in 10..33 {
            e.library
                .save(&format!("Test {i}"), &Craft::empty(), false)
                .unwrap();
        }
        click(e, "Load");
        click(e, "Test 12");
        let key = |e: &mut Editor, arrow, modifier| {
            let mut input = test_input();
            input.hits[arrow] = 1;
            input.keys[modifier] = 1;
            draw(e, input)
        };
        let check = |f: &Frame, first: usize, last: usize, selected: usize| {
            let expected = (first..=last)
                .map(|n| format!("Test {n}"))
                .collect::<Vec<_>>();
            let visible = f
                .texts
                .iter()
                .filter(|t| t.text.starts_with("Test "))
                .collect::<Vec<_>>();
            assert_eq!(
                visible.iter().map(|t| t.text.clone()).collect::<Vec<_>>(),
                expected
            );
            assert_eq!(
                visible
                    .iter()
                    .filter(|t| t.color == MINT)
                    .map(|t| t.text.clone())
                    .collect::<Vec<_>>(),
                [format!("Test {selected}")]
            );
        };
        check(&key(e, DOWN, SHIFT), 18, 25, 20);
        check(&key(e, DOWN, SHIFT), 25, 32, 28);
        check(&key(e, DOWN, SHIFT), 25, 32, 32);
        check(&key(e, UP, SHIFT), 17, 24, 24);
        check(&key(e, RIGHT, SHIFT), 25, 32, 32);
        check(&key(e, LEFT, SHIFT), 10, 17, 10);
        hit(e, DOWN);
        hit(e, 13);
        assert_eq!(e.title.text, "Test 11");
        assert!(e.craft.is_empty());
    });
}

#[test]
fn catalogue_find_keyboard_shortcut_is_separate_from_snap_and_held_parts() {
    for mut e in [Editor::default(), Editor::plane_bench()] {
        let original = e.craft.clone();
        let snap = e.tools.snap;
        let mut input = test_input();
        input.hits[b'F' as usize] = 1;
        input.keys[CONTROL] = 1;
        let frame = draw(&mut e, input.clone());
        assert!(frame.texts.iter().any(|t| t.text == "Find parts"));
        assert_eq!(e.tools.snap, snap);
        enter(&mut e, "tank");
        assert_eq!(e.part_query, "tank");
        assert_eq!(e.craft, original);
        hit(&mut e, b'F' as usize);
        assert_eq!(e.tools.snap, !snap);
        click(&mut e, "LM tanks");
        assert!(e.grip.is_some());
        draw(&mut e, input.clone());
        assert!(e.grip.is_some() && e.dialog.is_none());
        assert_eq!(e.tools.snap, !snap);
        hit(&mut e, 27);
        // The modifier may have been released between the key events and the
        // frame; its down edge still distinguishes the shortcut.
        input.keys[CONTROL] = 0;
        input.hits[CONTROL] = 1;
        draw(&mut e, input);
        assert!(matches!(e.dialog, Some(Dialog::Edit(_))));
        hit(&mut e, 27);
        assert_eq!(e.part_query, "tank");
        assert_eq!(e.craft, original);
        assert!(e.undo.is_empty());
    }
}

#[test]
fn double_click_loads_only_the_clicked_saved_craft_row() {
    in_library("double-load", |e| {
        let original = e.craft.clone();
        for i in 10..22 {
            e.library
                .save(&format!("Test {i}"), &Craft::empty(), false)
                .unwrap();
        }
        click(e, "Load");
        let twice = |x, y| {
            let mut input = Input {
                mx: x,
                my: y,
                pressed: true,
                ..test_input()
            };
            input.hits[DOUBLE_CLICK] = 1;
            input
        };
        // Double-clicking the scrollbar is scrolling, never loading.
        draw(e, twice(923., 506.));
        assert!(matches!(e.dialog, Some(Dialog::Browse(_))));
        assert_eq!(e.craft, original);
        // The list's narrow left margin is not a craft row.
        draw(e, twice(411., 320.));
        assert!(matches!(e.dialog, Some(Dialog::Browse(_))));
        assert_eq!(e.craft, original);
        click(e, "Test 16");
        assert!(matches!(e.dialog, Some(Dialog::Browse(_))));
        // A stale double-click edge without a pointer press cannot load.
        let mut input = twice(0., 0.);
        input.pressed = false;
        draw(e, input);
        assert_eq!(e.craft, original);
        let frame = draw(e, test_input());
        let row = frame.texts.iter().find(|t| t.text == "Test 19").unwrap();
        draw(e, twice(row.x + 2., row.y + 4.));
        assert!(e.dialog.is_none());
        assert_eq!(e.title.text, "Test 19");
        assert!(e.craft.is_empty());
        e.history(true);
        assert_eq!(e.craft, original);
        assert_eq!(e.title.text, "Kestrel");
    });
}

#[test]
fn typing_a_saved_design_prefix_selects_without_loading() {
    in_library("prefix", |e| {
        let original = e.craft.clone();
        let type_text = |e: &mut Editor, bytes: &[u8]| {
            let mut input = test_input();
            input.text_edits[..bytes.len()].copy_from_slice(bytes);
            draw(e, input)
        };
        click(e, "Load");
        type_text(e, b"ze");
        hit(e, 13);
        assert!(matches!(e.dialog, Some(Dialog::Browse(_))));
        assert_eq!(e.craft, original);
        hit(e, 27);
        for i in 10..24 {
            e.library
                .save(&format!("Test {i}"), &Craft::empty(), false)
                .unwrap();
        }
        e.library.save("Zephyr", &Craft::empty(), false).unwrap();
        click(e, "Load");
        type_text(e, b"zE");
        let frame = draw(e, test_input());
        assert!(
            frame
                .texts
                .iter()
                .any(|t| t.text == "Zephyr" && t.color == MINT)
        );
        assert!(frame.texts.iter().all(|t| t.text != "Test 10"));
        assert_eq!(e.craft, original);
        type_text(e, b"x");
        assert!(
            draw(e, test_input())
                .texts
                .iter()
                .any(|t| t.text.starts_with("No match: zEx"))
        );
        hit(e, 13);
        assert!(matches!(e.dialog, Some(Dialog::Browse(_))));
        assert_eq!(e.craft, original);
        type_text(e, b"");
        assert!(
            draw(e, test_input())
                .texts
                .iter()
                .any(|t| t.text.starts_with("Find: zE"))
        );
        click(e, "Rename");
        type_text(e, b"changed");
        hit(e, 27);
        let frame = draw(e, test_input());
        assert!(frame.texts.iter().any(|t| t.text.starts_with("Find: zE")));
        assert!(
            frame
                .texts
                .iter()
                .any(|t| t.text == "Zephyr" && t.color == MINT)
        );
        assert_eq!(e.library.names().unwrap().last().unwrap(), "Zephyr");
        hit(e, 13);
        assert_eq!(e.title.text, "Zephyr");
        assert!(e.craft.is_empty());
    });
}

#[test]
fn an_example_never_renames_or_silently_overwrites_a_personal_design() {
    in_library("separate-examples", |e| {
        let original = e.craft.clone();
        let target = e.rendezvous_start();
        let name = "Ion Probe";
        click(e, "Save As");
        enter(e, name);
        assert!(e.title.saved);
        click(e, "Load");
        click(e, "Examples");
        let frame = draw(e, test_input());
        assert!(!frame.texts.iter().any(|t| t.text == "Rename"));
        assert!(
            frame
                .texts
                .iter()
                .any(|t| t.text == name && t.color == MINT)
        );
        hit(e, 13);
        assert!(e.dialog.is_none());
        assert_eq!(e.title.text, name);
        assert!(!e.title.saved);
        assert_eq!(
            e.craft,
            Craft::decode(include_str!("../../examples/ion-probe.craft")).unwrap()
        );
        assert_eq!(e.rendezvous_start(), target);

        e.history(true);
        assert_eq!(e.craft, original);
        assert!(e.title.saved);
        e.history(false);
        assert!(!e.title.saved);
        click(e, "Save");
        assert!(matches!(e.dialog, Some(Dialog::Replace(_))));
        assert_eq!(e.library.load(name).unwrap(), original);
        click(e, "Save As");
        enter(e, "My Ion Probe");
        assert!(e.title.saved);
        assert_eq!(e.library.load("My Ion Probe").unwrap(), e.craft);
        assert_eq!(e.library.load(name).unwrap(), original);
    });
}

#[test]
fn both_workshops_load_the_guided_stack_jet_and_rcs_examples_with_undo() {
    for mut e in [Editor::default(), Editor::plane_bench()] {
        let original = e.craft.clone();
        let horizontal = e.is_hangar();
        let toolbar = draw(&mut e, test_input());
        assert!(
            !toolbar
                .texts
                .iter()
                .any(|t| matches!(t.text.as_str(), "Demo" | "Jets"))
        );
        for (title, expected) in [
            ("Saturn V", Craft::lunar()),
            ("Mercury RCS", Craft::rcs_trainer()),
            (
                "Reach Gear",
                Craft::decode(include_str!("../../examples/reach-gear.craft")).unwrap(),
            ),
            (
                "Shrike Ramjet",
                Craft::decode(include_str!("../../examples/shrike-ramjet.craft")).unwrap(),
            ),
            (
                "Peregrine Scramjet",
                Craft::decode(include_str!("../../examples/peregrine-scramjet.craft")).unwrap(),
            ),
            ("Dove Jet", Editor::survey()),
        ] {
            click(&mut e, "Load");
            click(&mut e, "Examples");
            enter(&mut e, title);
            assert_eq!(e.craft, expected);
            assert_eq!(e.design_name(), title);
            assert!(!e.title.saved);
            assert_eq!(e.is_hangar(), horizontal);
            hit(&mut e, b'Z' as usize);
            assert_eq!(e.craft, original);
        }
    }
}

#[test]
fn load_starts_on_examples_until_the_first_personal_save() {
    in_library("first-load", |e| {
        click(e, "Load");
        assert!(matches!(&e.dialog, Some(Dialog::Browse(b)) if b.show_examples));
        click(e, "Saved");
        assert!(
            draw(e, test_input())
                .texts
                .iter()
                .any(|t| t.text == "No saved craft")
        );
        hit(e, b'\t' as usize);
        enter(e, "Mercury RCS");
        assert_eq!(e.craft, Craft::rcs_trainer());
        click(e, "Save");
        click(e, "Load");
        let Some(Dialog::Browse(b)) = &e.dialog else {
            panic!()
        };
        assert!(!b.show_examples);
        assert_eq!(b.saved.names, ["Mercury RCS"]);
        click(e, "Examples");
        enter(e, "Dove Jet");
        assert_eq!(e.craft, Editor::survey());
    });
}

#[test]
fn wren_trainer_edits_survive_a_personal_save_without_changing_the_example() {
    in_library("wren", |e| {
        let mut plane = Editor::plane_bench();
        std::mem::swap(&mut plane.library, &mut e.library);
        *e = plane;
        assert_eq!(e.design_name(), "Dove Jet");
        assert_eq!(e.craft, Editor::survey());
        let load_wren = |e: &mut Editor| {
            click(e, "Load");
            click(e, "Examples");
            enter(e, "Wren");
            assert_eq!(e.design_name(), "Wren Trainer");
            assert!(e.is_hangar() && !e.title.saved);
        };
        load_wren(e);
        let stock = Craft::decode(include_str!("../../examples/wren-trainer.craft")).unwrap();
        assert_eq!(e.craft, stock);
        let tank = e
            .report
            .instances()
            .iter()
            .find(|p| {
                p.tank
                    .is_some_and(|t| t.contents == astral_explorers::craft::Contents::Fuel)
            })
            .unwrap()
            .index;
        let mut edited = stock.clone();
        let mut cfg = edited.config(tank).unwrap();
        cfg.fuel += 1;
        edited.set_config(tank, cfg).unwrap();
        e.apply(Ok((edited.clone(), tank)));
        assert_ne!(e.craft, stock);
        assert_eq!(e.craft.struts(), stock.struts());
        click(e, "Save As");
        enter(e, "Local Wren");
        load_wren(e);
        assert_eq!(e.craft, stock);
        click(e, "Load");
        click(e, "Local Wren");
        hit(e, 13);
        assert!(e.title.saved);
        assert_eq!(e.craft, edited);
        assert!(e.report.stages().is_ok());
    });
}

#[test]
fn trail_rover_loads_in_the_hangar_and_saves_edits_to_a_separate_copy() {
    use crate::ui_scale::UiScale;

    in_library("trail", |e| {
        let mut plane = Editor::plane_bench();
        std::mem::swap(&mut plane.library, &mut e.library);
        *e = plane;
        let stock = Craft::decode(include_str!("../../examples/trail-rover.craft")).unwrap();
        for scale in [UiScale::MIN, UiScale::MAX] {
            click(e, "Load");
            click(e, "Examples");
            let mut input = test_input();
            input.text_edits[..5].copy_from_slice(b"trail");
            let mut frame = Frame::default();
            assert!(
                e.draw(&mut Canvas::scaled(&mut frame, &input, scale), 0.)
                    .is_none()
            );
            let label = frame
                .texts
                .iter()
                .find(|t| t.text == "Trail Rover")
                .unwrap();
            let hint = frame
                .texts
                .iter()
                .find(|t| t.text.contains("J L steer"))
                .unwrap();
            assert_eq!(label.color, MINT);
            assert!(label.x + measure(&label.text, label.size, label.font) < hint.x);
            assert!(hint.x + measure(&hint.text, hint.size, hint.font) < input.width);
            let mut activate = test_input();
            if scale == UiScale::MIN {
                activate.mx = label.x + label.size;
                activate.my = label.y + 0.5 * label.size;
                activate.pressed = true;
                activate.hits[DOUBLE_CLICK] = 1;
            } else {
                activate.hits[13] = 1;
            }
            assert!(
                e.draw(&mut Canvas::scaled(&mut frame, &activate, scale), 0.)
                    .is_none()
            );
            assert!(e.is_hangar() && e.dialog.is_none() && !e.title.saved);
            assert_eq!(e.craft, stock);
            assert_eq!(e.design_name(), "Trail Rover");
            if scale == UiScale::MIN {
                let camera = e
                    .report
                    .instances()
                    .iter()
                    .find(|p| p.part.spec().label.as_ref() == "Mastcam-Z")
                    .unwrap();
                e.remove(camera.index);
                assert_ne!(e.craft, stock);
                click(e, "Save As");
                enter(e, "Local Trail");
                assert_eq!(e.library.load("Local Trail").unwrap(), e.craft);
            }
        }
        let mut input = test_input();
        input.hits[13] = 1;
        assert!(matches!(
            e.draw(&mut Canvas::new(&mut Frame::default(), &input), 0.),
            Some(Destination::Flight(Departure::Runway))
        ));
        click(e, "Load");
        click(e, "Local Trail");
        hit(e, 13);
        assert!(e.title.saved && e.report.stages().is_ok());
        assert_eq!(e.craft, e.library.load("Local Trail").unwrap());
        assert_ne!(e.craft, stock);
    });
}

#[test]
fn trail_support_preview_survives_save_as_and_matches_the_runway() {
    in_library("trail-stance", |e| {
        let mut plane = Editor::plane_bench();
        std::mem::swap(&mut plane.library, &mut e.library);
        *e = plane;
        click(e, "Load");
        click(e, "Examples");
        enter(e, "Trail Rover");
        let stock = e.craft.encode();
        let preview = |e: &mut Editor, key: u8, loading: &str| {
            hit(e, key as usize);
            let frame = draw(e, test_input());
            let has = |label: &str| frame.texts.iter().any(|t| t.text == label);
            assert!(has("RUNWAY") && has("4/4 touching") && has("Inside"));
            // Trail is battery powered. Neither preview should drain its cells.
            assert!(has(&format!("{loading} 971 kg")));
        };
        preview(e, b'H', "Loaded");
        preview(e, b'F', "Dry");
        hit(e, 27);
        click(e, "Save As");
        enter(e, "Trail Test");
        click(e, "New");
        click(e, "Load");
        enter(e, "Trail Test");
        assert!(e.title.saved);
        assert_eq!(e.craft.encode(), stock);
        preview(e, b'H', "Loaded");
        hit(e, 27);

        let mut input = test_input();
        input.hits[13] = 1;
        let mut frame = Frame::default();
        let Some(Destination::Flight(Departure::Runway)) =
            e.draw(&mut Canvas::new(&mut frame, &input), 0.)
        else {
            panic!("Runway departure expected");
        };
        let mut m = crate::mission::Mission::depart(e, Departure::Runway, false).unwrap();
        assert_eq!(m.run.sim.mass().round(), 971.);
        m.advance(2.);
        let mut forward = test_input();
        forward.keys[b'I' as usize] = 1;
        forward.dt = 0.1;
        let mut pilot = Frame::default();
        m.draw(
            &mut Canvas::new(&mut pilot, &forward),
            0.,
            &mut None,
            &mut Default::default(),
        );
        assert!(m.run.sim.wheel_supported());
        assert_eq!(m.run.sim.wheel_drive_input(), [0, 1]);
        assert!(pilot.texts.iter().any(|t| t.text == "DRIVE"));
        assert!(!pilot.texts.iter().any(|t| t.text.contains("IMPACT")));
    });
}

#[test]
fn mercury_visitor_loads_the_orbital_docking_craft() {
    in_library("mercury-visitor", |e| {
        click(e, "Load");
        click(e, "Examples");
        enter(e, "mercury vi");
        assert!(e.dialog.is_none());
        assert_eq!(e.title.text, "Mercury Visitor");
        assert_eq!(e.craft, Craft::station_visitor());
        assert!(!e.title.saved);
        assert!(e.library.names().unwrap().is_empty());
    });
}

#[test]
fn switching_sources_keeps_each_page_prefix_and_selection_in_both_workshops() {
    for horizontal in [false, true] {
        in_library("switch-examples", |e| {
            if horizontal {
                let mut plane = Editor::plane_bench();
                std::mem::swap(&mut plane.library, &mut e.library);
                *e = plane;
            }
            for i in 10..22 {
                e.library
                    .save(&format!("Job {i}"), &Craft::empty(), false)
                    .unwrap();
            }
            let type_text = |e: &mut Editor, bytes: &[u8]| {
                let mut input = test_input();
                input.text_edits[..bytes.len()].copy_from_slice(bytes);
                draw(e, input);
            };
            click(e, "Load");
            type_text(e, b"job 20");
            hit(e, b'\t' as usize);
            type_text(e, b"sur");
            let example = draw(e, test_input());
            assert!(
                example
                    .texts
                    .iter()
                    .any(|t| t.text == "Survey Rover" && t.color == MINT)
            );
            click(e, "Saved");
            let saved = draw(e, test_input());
            assert!(
                saved
                    .texts
                    .iter()
                    .any(|t| t.text == "Job 20" && t.color == MINT)
            );
            assert!(
                saved
                    .texts
                    .iter()
                    .any(|t| t.text.starts_with("Find: job 20"))
            );
            hit(e, b'\t' as usize);
            let example = draw(e, test_input());
            assert!(
                example
                    .texts
                    .iter()
                    .any(|t| t.text.starts_with("Find: sur"))
            );
            hit(e, 13);
            assert_eq!(
                e.craft,
                Craft::decode(include_str!("../../examples/survey-rover.craft")).unwrap()
            );
            assert_eq!(e.is_hangar(), horizontal);
            assert_eq!(e.library.names().unwrap().len(), 12);
        });
    }
}

#[test]
fn examples_remain_available_when_the_personal_directory_cannot_be_read() {
    let mut e = Editor {
        library: files::Library::at(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
        ),
        ..Editor::default()
    };
    click(&mut e, "Load");
    assert!(
        draw(&mut e, test_input())
            .texts
            .iter()
            .any(|t| t.text == "Craft folder unavailable")
    );
    click(&mut e, "Examples");
    enter(&mut e, "adapter");
    assert_eq!(
        e.craft,
        Craft::decode(include_str!("../../examples/adapter-fit.craft")).unwrap()
    );
    assert!(!e.title.saved);
}

#[test]
fn full_saved_filename_fits_browser_and_replace_at_both_scales() {
    use crate::ui_scale::UiScale;
    in_library("filename-width", |e| {
        let name = "W".repeat(48);
        let original = e.craft.clone();
        e.library.save(&name, &original, false).unwrap();
        for scale in [UiScale::MIN, UiScale::MAX] {
            let input = test_input();
            e.browse();
            let mut frame = Frame::default();
            let (right, physical_scale) = {
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                let right = (g.w - 560.) * 0.5 + 560. - 20. - 19.;
                let physical_scale = g.scale;
                assert!(e.draw(&mut g, 0.).is_none());
                (right * physical_scale, physical_scale)
            };
            let row = frame.texts.iter().find(|t| t.text == name).unwrap();
            assert!(row.x + measure(&row.text, row.size, row.font) <= right);
            assert!(row.size <= 15. * physical_scale);
            let Some(Dialog::Browse(list)) = &e.dialog else {
                panic!("expected browser")
            };
            assert_eq!(list.saved.names[list.saved.selected], name);
            e.write_design(&name, false);
            assert!(matches!(&e.dialog, Some(Dialog::Replace(n)) if n == &name));
            let mut frame = Frame::default();
            let right = {
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                let right = ((g.w - 560.) * 0.5 + 560. - 20.) * g.scale;
                assert!(e.draw(&mut g, 0.).is_none());
                right
            };
            let label = frame.texts.iter().find(|t| t.text == name).unwrap();
            assert!(label.x + measure(&label.text, label.size, label.font) <= right);
            assert_eq!(e.library.load(&name).unwrap(), original);
            assert_eq!(e.craft, original);
            // Force the measured-width branch with a narrow width rather
            // than relying on the default font to overflow a real row.
            let mut frame = Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            filename(&mut g, 20., 10., 80., 15., WHITE, &name);
            let label = &g.f.texts[0];
            assert_eq!(label.text, name);
            assert!(label.size < 15. * g.scale);
            assert!(label.x + measure(&label.text, label.size, label.font) <= 80. * g.scale);
        }
    });
}

#[test]
fn field_layout_uses_real_caret_boundaries_and_fits_wide_text() {
    // A deliberately nonuniform font: M is not representative of narrow
    // lowercase letters or wide capitals, as with a custom MONO override.
    let widths = |text: &str, size: f32| {
        text.bytes()
            .map(|b| match b {
                b'i' => 4.,
                b'W' => 17.,
                _ => 9.,
            })
            .sum::<f32>()
            * (size / FIELD_FONT)
    };
    let text = "WiWi";
    let layout = FieldLayout::new(text, 496., widths);
    assert_eq!(layout.size, FIELD_FONT);
    assert_eq!(layout.width, 42.);
    for (cursor, x) in [0., 17., 21., 38., 42.].into_iter().enumerate() {
        assert_eq!(layout.caret(text, cursor, widths), x);
        assert_eq!(layout.nearest(text, x, widths), cursor);
    }
    assert_eq!(layout.nearest(text, -20., widths), 0);
    assert_eq!(layout.nearest(text, 999., widths), text.len());
    assert_eq!(layout.nearest(text, 8.4, widths), 0);
    assert_eq!(layout.nearest(text, 8.5, widths), 1);
    assert_eq!(layout.nearest(text, 19., widths), 2);
    let long = "W".repeat(files::MAX_NAME_CHARS);
    let fitted = FieldLayout::new(&long, 496., widths);
    assert!(fitted.size < FIELD_FONT);
    assert!((fitted.width - 496.).abs() < 0.001);
    assert_eq!(fitted.nearest(&long, fitted.width, widths), long.len());
    assert_eq!(fitted.nearest(&long, fitted.width * 0.5, widths), 24);
    let empty = FieldLayout::new("", 496., widths);
    assert_eq!(empty.size, FIELD_FONT);
    assert_eq!(empty.width, 0.);
    assert_eq!(empty.nearest("", 30., widths), 0);
}

#[test]
fn find_dialog_measured_cursor_and_max_text_at_both_ui_scales() {
    use crate::ui_scale::UiScale;
    for horizontal in [false, true] {
        for ui in [UiScale::MIN, UiScale::MAX] {
            let mut e = Editor::default();
            if horizontal {
                e = Editor::with_design(Craft::default(), "Test", true);
            }
            e.filter_parts("cabin").unwrap();
            let before = e.craft.encode();
            e.find_parts();
            let input = test_input();
            let mut frame = Frame::default();
            let layout = {
                let mut g = Canvas::scaled(&mut frame, &input, ui);
                let r = rect((g.w - 560.) * 0.5, (g.h - 218.) * 0.5, 560., 218.);
                let field = rect(r.x + 20., r.y + 66., r.w - 40., 44.);
                let scale = g.scale;
                assert!(e.draw(&mut g, 0.).is_none());
                (field, scale)
            };
            let (field, scale) = layout;
            let label = frame.texts.iter().find(|t| t.text == "cabin").unwrap();
            assert_eq!(label.size, FIELD_FONT * scale);
            let x = field.x + 12.;
            assert_eq!(label.x, x * scale);

            // Click the exact displayed boundary after "ca", insert a
            // character, and leave the existing accepted filter untouched.
            let width = measure("ca", FIELD_FONT, MONO);
            let mut click = Input {
                mx: (x + width) * scale,
                my: field.cy() * scale,
                pressed: true,
                ..test_input()
            };
            click.text_edits[0] = b'X';
            let mut frame = Frame::default();
            assert!(
                e.draw(&mut Canvas::scaled(&mut frame, &click, ui), 0.)
                    .is_none()
            );
            let Some(Dialog::Edit(f)) = &e.dialog else {
                panic!()
            };
            assert_eq!(f.text, "caXbin");
            assert_eq!(f.cursor, 3);
            assert_eq!(e.part_query, "cabin");

            // Committed select-all + a 48-character replacement stays
            // fully visible, and does not apply until Enter.
            let long = "W".repeat(files::MAX_NAME_CHARS);
            let mut input = test_input();
            input.text_edits[0] = 1;
            input.text_edits[1..=long.len()].copy_from_slice(long.as_bytes());
            let mut frame = Frame::default();
            assert!(
                e.draw(&mut Canvas::scaled(&mut frame, &input, ui), 0.)
                    .is_none()
            );
            let text = frame.texts.iter().find(|t| t.text == long).unwrap();
            assert!(
                text.x + measure(&text.text, text.size, text.font) <= (field.right() - 10.) * scale
            );
            let Some(Dialog::Edit(f)) = &e.dialog else {
                panic!()
            };
            assert_eq!(f.cursor, long.len());
            assert_eq!(e.part_query, "cabin");
            let mut input = test_input();
            input.hits[27] = 1;
            assert!(
                e.draw(&mut Canvas::scaled(&mut Frame::default(), &input, ui), 0.)
                    .is_none()
            );
            assert!(e.dialog.is_none());
            assert_eq!(e.part_query, "cabin");
            assert_eq!(e.craft.encode(), before);
        }
    }
}

#[test]
fn caret_and_deletion_follow_whole_cluster_symbols() {
    let mut field = Field::new(Purpose::FindParts, "5 × F-1");
    field.edit(2);
    for _ in 0..3 {
        field.edit(6);
    }
    assert_eq!(&field.text[..field.cursor], "5 ×");
    field.edit(2);
    assert_eq!(&field.text[..field.cursor], "5 ");
    field.edit(6);
    field.edit(8);
    assert_eq!(field.text, "5  F-1");
    assert_eq!(field.cursor, 2);
}
