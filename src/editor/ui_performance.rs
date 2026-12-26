//! Profile the real warmed editor callback, not a synthetic drawing primitive.
use super::*;
use crate::{
    Game, Screen,
    platform::{Frame, Input, test_input},
    thread_clock::thread_ns,
    ui_scale::UiScale,
};
use std::{
    hash::{Hash, Hasher},
    hint::black_box,
    time::Instant,
};

const WARM: usize = 24;
const SAMPLES: usize = 360;

fn render(game: &mut Game, frame: &mut Frame, input: &Input) {
    frame.vertices.clear();
    frame.thumbnails.begin();
    game.render(input, frame);
    frame.thumbnails.finish();
}

fn run(name: &str, profile: bool) {
    let mut game = Game {
        ui_scale: UiScale::MAX,
        ..Game::default()
    };
    if matches!(name, "hangar-stock" | "hangar-airfoil") {
        game.open_bench(true);
    }
    let mut input = test_input();
    input.dt = 1. / 60.;
    if name == "vab-parked" {
        let craft = Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(96))).unwrap();
        let (craft, _) = craft.duplicated(1, [600, 500, 500]).unwrap();
        assert!(craft.floating_count() >= 96);
        game.editor.replace(craft);
    } else if name == "vab-mass" {
        let craft = Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(512))).unwrap();
        game.editor.replace(craft);
    } else if name == "vab-stages" {
        let craft = Craft::decode(&format!("KSP7 0 Aa{}Ba", "BaEa".repeat(48))).unwrap();
        game.editor.replace(craft);
        assert!(game.editor.report.groups.len() >= 20);
    } else if name == "vab-engine" {
        game.editor.capture_engine().unwrap();
    } else if name == "hangar-airfoil" {
        game.editor.capture_airfoil().unwrap();
    } else if name == "vab-filtered" {
        game.editor.filter_parts("tank").unwrap();
    }
    let original = game.editor.craft.encode();
    let mut frame = Frame::default();
    if name == "vab-mass" {
        input.hits[b'M' as usize] = 1;
        render(&mut game, &mut frame, &input);
        input.hits[b'M' as usize] = 0;
    }
    let mut digest = std::collections::hash_map::DefaultHasher::new();
    let mut count = 0;
    let samples = if profile { 6000 } else { SAMPLES };
    let slider = match name {
        "vab-engine" => Some(engine::pressure_track(&Canvas::new(&mut frame, &input))),
        "hangar-airfoil" => Some(airfoil::height_slider(&Canvas::new(&mut frame, &input))),
        _ => None,
    };
    for i in 0..WARM + samples {
        input.scroll = 0.;
        (input.mx, input.my) = if let Some(bar) = slider {
            // Keep changing the draft during the measured frames.
            input.pressed = i == 0;
            input.down = true;
            (bar.cx() + bar.w * 0.48 * (i as f32 * 0.13).sin(), bar.cy())
        } else if name == "vab-stages" {
            if i % 24 == 0 {
                input.scroll = if (i / 240) % 2 == 0 { 1. } else { -1. };
            }
            (input.width - 70., input.height - 170.)
        } else {
            // No animated catalogue tile, no mesh edit: ordinary idle or
            // diagnostic UI drawing, with the workbench still on screen.
            (0., 0.)
        };
        let wall = Instant::now();
        let start = thread_ns();
        render(&mut game, &mut frame, &input);
        black_box(&frame);
        let c = thread_ns() - start;
        let w = wall.elapsed().as_nanos() as u64;
        if i >= WARM && !profile {
            frame.scene.map(f32::to_bits).hash(&mut digest);
            for v in &frame.vertices {
                [v.x.to_bits(), v.y.to_bits(), v.color].hash(&mut digest);
            }
            for t in &frame.texts[..frame.active_labels] {
                [
                    t.x.to_bits(),
                    t.y.to_bits(),
                    t.size.to_bits(),
                    t.color,
                    t.font,
                ]
                .hash(&mut digest);
                t.text.hash(&mut digest);
            }
            for t in &frame.thumbnails.draws {
                [
                    t.x.to_bits(),
                    t.y.to_bits(),
                    t.size.to_bits(),
                    t.before,
                    t.page,
                ]
                .hash(&mut digest);
            }
            frame.thumbnails.revision.hash(&mut digest);
            frame.model.revision.hash(&mut digest);
            frame.model.mesh.indices.len().hash(&mut digest);
            count += frame.vertices.len();
            println!("ui,{name},{},{c},{w}", i - WARM);
        }
    }
    assert!(matches!(game.screen, Screen::Bay));
    assert_eq!(game.editor.craft.encode(), original);
    println!("ui-end,{name},{samples},{count},{:016x}", digest.finish());
}

#[test]
#[ignore = "release editor UI profiling and exact packet diagnostic"]
fn civilian_editor_ui_frames() {
    let only = std::env::var("ASTRAL_EDITOR_UI_CASE").ok();
    let profile = std::env::var_os("ASTRAL_EDITOR_UI_PROFILE").is_some();
    for name in [
        "vab-stock",
        "hangar-stock",
        "vab-stages",
        "vab-mass",
        "vab-parked",
        "vab-filtered",
    ] {
        if only.as_deref().is_none_or(|s| s == name) {
            run(name, profile);
        }
    }
}

#[test]
#[ignore = "release engine editor callback timing with a moving pressure slider"]
fn engine_designer_frames() {
    run("vab-engine", false);
}

#[test]
#[ignore = "release airfoil editor callback timing with a moving surface handle"]
fn airfoil_designer_frames() {
    run("hangar-airfoil", false);
}
