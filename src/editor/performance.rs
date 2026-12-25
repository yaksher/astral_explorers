//! Opt-in CPU diagnostic through Game::render, the desktop frame callback.
//! Excludes native glyph expansion, GPU submission and presentation.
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

const WARM: usize = 20;
const SAMPLES: usize = 180;

fn render(game: &mut Game, frame: &mut Frame, input: &Input) {
    frame.vertices.clear();
    frame.thumbnails.begin();
    game.render(input, frame);
    frame.thumbnails.finish();
}

fn game(horizontal: bool, tanks: usize) -> Game {
    let mut game = Game {
        ui_scale: UiScale::MAX,
        ..Game::default()
    };
    if horizontal {
        game.open_bench(true);
    }
    if tanks != 0 {
        let design = format!("KSP7 0 Aa{}Da", "Ba".repeat(tanks));
        game.editor
            .replace(Craft::decode(&design).expect("civilian long tank stack"));
    }
    game
}

fn run(case: &str, horizontal: bool, tanks: usize, action: &str) {
    let mut game = game(horizontal, tanks);
    let original = game.editor.craft.encode();
    let mut frame = Frame::default();
    let mut input = test_input();
    input.dt = 1. / 60.;
    if action == "held" {
        let tile = catalogue::tile(input.height, 1);
        input.mx = tile.cx();
        input.my = tile.cy();
        input.pressed = true;
        input.released = true;
        render(&mut game, &mut frame, &input);
        assert!(game.editor.grip.is_some());
        input.pressed = false;
        input.released = false;
    }
    let mut digest = std::hash::DefaultHasher::new();
    let mut hits = 0;
    for i in 0..WARM + SAMPLES {
        let t = i as f32;
        (input.mx, input.my) = match action {
            "idle" => (0., 0.),
            "catalogue" => {
                let tile = catalogue::tile(input.height, 0);
                (tile.cx(), tile.cy())
            }
            "held" => (
                LEFT + 80. + (t * 0.37).sin() * 25.,
                230. + (t * 0.17).cos() * 90.,
            ),
            "pick" if tanks > 0 => {
                let view = game.editor.view;
                let bay = rect(0., TOP, input.width, input.height - TOP - FOOT);
                let camera = view.camera(bay, &game.editor.orbit);
                let depth = game.editor.report.size.axial * (0.5 + 0.25 * (t * 0.13).sin());
                let (x, y) = camera.socket(depth);
                // Two thirds of the frames follow an actual projected hull
                // point. The rest deliberately cross just outside the hull.
                let away = if i % 3 == 0 { 18. } else { 0. };
                if horizontal {
                    (x, y + away)
                } else {
                    (x + away, y)
                }
            }
            "pick" if horizontal => (
                input.width * 0.5 + (t * 0.13).sin() * 235.,
                input.height * 0.5 + (t * 0.19).cos() * 25.,
            ),
            "pick" => (
                input.width * 0.5 + (t * 0.19).sin() * 25.,
                input.height * 0.5 + (t * 0.13).cos() * 235.,
            ),
            _ => unreachable!(),
        };
        let wall = Instant::now();
        let start = thread_ns();
        render(&mut game, &mut frame, &input);
        black_box(&frame);
        let c = thread_ns() - start;
        let w = wall.elapsed().as_nanos() as u64;
        assert!(matches!(game.screen, Screen::Bay));
        assert!(frame.active_labels > 0 && !frame.model.mesh.indices.is_empty());
        if i >= WARM {
            frame.scene.map(f32::to_bits).hash(&mut digest);
            frame.model.mesh.indices.len().hash(&mut digest);
            frame.vertices.len().hash(&mut digest);
            frame.model.revision.hash(&mut digest);
            frame.thumbnails.revision.hash(&mut digest);
            frame.active_labels.hash(&mut digest);
            hits += usize::from(frame.scene[70] >= 0.);
            println!("sample,{case},{},{c},{w}", i - WARM);
        }
    }
    assert_eq!(game.editor.craft.encode(), original);
    if action == "pick" {
        assert!(hits > 0, "{case} never hit the craft");
        if tanks > 0 {
            assert!(
                hits >= SAMPLES / 2,
                "{case} should contain at least half genuine hull hits"
            );
        }
    }
    println!(
        "end,{case},{},{},{},{hits},{:016x}",
        game.editor.craft.count(),
        frame.model.mesh.indices.len() / 3,
        frame.model.revision,
        digest.finish()
    );
}

#[test]
#[ignore = "release CPU diagnostic; writes raw per-frame thread and wall times"]
fn civilian_assembly_frames() {
    let only = std::env::var("ASTRAL_EDITOR_PERF_CASE").ok();
    for (name, horizontal, tanks, action) in [
        ("vab-stock-idle", false, 0, "idle"),
        ("vab-stock-pick", false, 0, "pick"),
        ("hangar-stock-pick", true, 0, "pick"),
        ("vab-catalogue-hover", false, 0, "catalogue"),
        ("vab-192-pick", false, 192, "pick"),
        ("hangar-192-pick", true, 192, "pick"),
        ("vab-512-pick", false, 512, "pick"),
        ("vab-48-held", false, 48, "held"),
    ] {
        if only.as_deref().is_none_or(|s| s == name) {
            run(name, horizontal, tanks, action);
        }
    }
}

// Freshly warmed viewport, then a real pointer dwelling on the same tile or
// revisiting a few visible catalogue tiles. Record every pixel-page change
// outside the measured callback so the compared render work stays identical.
#[test]
#[ignore = "release catalogue CPU diagnostic with exact thumbnail-page digests"]
fn civilian_catalogue_frames() {
    for (horizontal, revisits) in [(false, false), (false, true), (true, true)] {
        let mut game = game(horizontal, 0);
        let original = game.editor.craft.encode();
        let mut frame = Frame::default();
        let mut input = test_input();
        input.dt = 1. / 60.;
        input.mx = 0.;
        input.my = 0.;
        for _ in 0..WARM {
            render(&mut game, &mut frame, &input);
        }
        let name = if horizontal {
            "hangar-revisit"
        } else if revisits {
            "vab-revisit"
        } else {
            "vab-rotation"
        };
        let n = if revisits { 360 } else { 720 };
        let mut digest = std::hash::DefaultHasher::new();
        let mut changed = 0usize;
        for i in 0..n {
            // 300 ms on a tile, then 100 ms away; after three tiles the
            // pointer returns to the first. Continuous hover spans two turns.
            let tile = (i / 24) % 3;
            let over = !revisits || i % 24 < 18;
            (input.mx, input.my) = if over {
                let tile = catalogue::tile(input.height, if revisits { tile } else { 0 });
                (tile.cx(), tile.cy())
            } else {
                (0., 0.)
            };
            let prior = frame.thumbnails.revision;
            let wall = Instant::now();
            let start = thread_ns();
            render(&mut game, &mut frame, &input);
            black_box(&frame);
            let c = thread_ns() - start;
            let w = wall.elapsed().as_nanos() as u64;
            let updated = frame.thumbnails.revision != prior;
            changed += usize::from(updated);
            if updated {
                frame.thumbnails.pixels.hash(&mut digest);
            }
            frame.thumbnails.revision.hash(&mut digest);
            frame.scene.map(f32::to_bits).hash(&mut digest);
            frame.vertices.len().hash(&mut digest);
            frame.active_labels.hash(&mut digest);
            println!("catalogue,{name},{i},{c},{w},{}", u8::from(updated));
        }
        assert!(changed >= 70);
        assert_eq!(game.editor.craft.encode(), original);
        assert!(matches!(game.screen, Screen::Bay));
        println!(
            "catalogue-end,{name},{n},{changed},{:016x}",
            digest.finish()
        );
    }
}

// Keep the original eight-case diagnostic stable. Larger held movement
// stresses per-frame neutral mesh retention independently of picking.
#[test]
#[ignore = "release large held-member CPU diagnostic; run in isolation"]
fn civilian_large_held_frames() {
    let only = std::env::var("ASTRAL_EDITOR_PERF_CASE").ok();
    for (name, horizontal, tanks) in [
        ("vab-stock-held", false, 0),
        ("vab-48-held", false, 48),
        ("vab-192-held", false, 192),
        ("hangar-192-held", true, 192),
        ("vab-512-held", false, 512),
    ] {
        if only.as_deref().is_none_or(|s| s == name) {
            run(name, horizontal, tanks, "held");
        }
    }
}
