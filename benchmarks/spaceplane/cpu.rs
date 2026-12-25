//! Opt-in diagnostic. Transport is split at the actual immutable frame packet:
//! these CPU measurements do not include a graphics API call or presentation.
use super::{Frame, Host, Input, test_input};
use crate::{Game, thread_clock::thread_ns};
use astral_explorers::{
    flight::{
        Status,
        road::{Input as Drive, Pedal, Road},
    },
    recording::Session,
};
use std::{cell::RefCell, hint::black_box, time::Instant};

const WARM: usize = 30;
const SAMPLES: usize = 360;
#[derive(Default)]
struct Series(Vec<(u64, u64)>);
impl Series {
    fn time<T>(&mut self, i: usize, f: impl FnOnce() -> T) -> T {
        let w = Instant::now();
        let t = thread_ns();
        let r = f();
        let c = thread_ns() - t;
        let w = w.elapsed().as_nanos() as u64;
        if i >= WARM {
            self.0.push((c, w));
        }
        r
    }
    fn print(&self, case: &str, scope: &str) {
        assert_eq!(self.0.len(), SAMPLES);
        for (i, (c, w)) in self.0.iter().enumerate() {
            println!("sample,{case},{scope},{i},{c},{w}");
        }
    }
}
// Optional correctness probe, separate from callback timings. Compare
// every scalar bit of a repeated producer revision, including signed zeros
// and both tree batches. Retain the last nonempty batch across an empty draw.
#[derive(Default)]
struct SceneryTrace {
    revision: Option<u64>,
    ground: Vec<crate::landscape::Vertex>,
    trees: Vec<crate::landscape::Tree>,
    sprites: Vec<crate::landscape::Tree>,
}

impl SceneryTrace {
    fn requested() -> Option<Self> {
        std::env::var_os("ASTRAL_EXPLORERS_VERIFY_SCENERY_REVISION").map(|_| Self::default())
    }

    fn observe(&mut self, case: &str, i: usize, scenery: &crate::landscape::Landscape) -> bool {
        let rev = scenery.output_revision();
        let vertices = &scenery.vertices;
        let trees = &scenery.trees.models;
        let sprites = &scenery.trees.sprites;
        let nonempty = !vertices.is_empty() || !trees.is_empty() || !sprites.is_empty();
        let reused = nonempty && self.revision == Some(rev);
        if reused {
            let ground_bits = |v: &crate::landscape::Vertex| {
                (
                    v.view.map(f32::to_bits),
                    v.normal.map(f32::to_bits),
                    v.material.to_bits(),
                    v.biome,
                    v.cover,
                )
            };
            let tree_bits = |v: &crate::landscape::Tree| {
                (
                    v.view.map(f32::to_bits),
                    v.up.map(f32::to_bits),
                    v.height.to_bits(),
                    v.style,
                )
            };
            assert_eq!(vertices.len(), self.ground.len());
            assert!(
                vertices
                    .iter()
                    .zip(&self.ground)
                    .all(|(a, b)| ground_bits(a) == ground_bits(b)),
                "changed terrain in an unchanged output revision"
            );
            for (a, b) in [(trees, &self.trees), (sprites, &self.sprites)] {
                assert_eq!(a.len(), b.len());
                assert!(
                    a.iter().zip(b).all(|(a, b)| tree_bits(a) == tree_bits(b)),
                    "changed instances in an unchanged output revision"
                );
            }
        } else if nonempty {
            self.revision = Some(rev);
            self.ground.clone_from(vertices);
            self.trees.clone_from(trees);
            self.sprites.clone_from(sprites);
        }
        println!(
            "scenery,{case},{i},{rev},{},{},{},{}",
            vertices.len(),
            trees.len(),
            sprites.len(),
            u8::from(reused)
        );
        reused
    }
}

#[test]
#[ignore = "release diagnostic; writes per-sample thread and wall nanoseconds"]
fn civilian_workloads() {
    run("all").unwrap();
}

pub(crate) fn run(case: &str) -> Result<(), &'static str> {
    let mut input = test_input();
    input.width = 1440.;
    input.height = 900.;
    match case {
        "all" => {
            bay(&input);
            ascent(false, &input);
            ascent(true, &input);
            rover();
        }
        "bay" => bay(&input),
        "ascent" => ascent(false, &input),
        "map" => ascent(true, &input),
        "rover" => rover(),
        "ground-view" => view_packet(false, false, false, &input),
        "coast-view" => view_packet(true, false, false, &input),
        "map-nav" => view_packet(true, true, false, &input),
        "map-hover" => view_packet(true, true, true, &input),
        _ => {
            return Err(
                "Expected all, bay, ascent, map, rover, ground-view, coast-view, map-nav or map-hover",
            );
        }
    }
    Ok(())
}

fn bay(input: &Input) {
    for wind in [false, true] {
        let mut game = Game::default();
        if wind {
            game.editor.open_wind().unwrap();
        }
        let mut host = Host::new(Some(|i: &Input, f: &mut Frame| game.render(i, f)));
        let mut rows = Series::default();
        for i in 0..WARM + SAMPLES {
            let p = rows.time(i, || black_box(host.draw(input)));
            assert!(p.count > 0 && p.letter_count > 0);
        }
        rows.print(if wind { "bay-wind" } else { "bay" }, "packet");
    }
}

fn rover() {
    let mut road = Road::new(0.);
    let mut rows = Series::default();
    for i in 0..WARM + SAMPLES {
        rows.time(i, || {
            road.drive(
                Drive {
                    pedal: Pedal::Forward,
                    steering: 0,
                },
                Drive::default(),
            )
            .unwrap()
        });
    }
    let rover = road.view();
    assert!(rover.distance > 0. && rover.time > 0.);
    println!(
        "end,rover,{:.17},{:.17},{:.17}",
        rover.time, rover.distance, rover.speed
    );
    rows.print("rover", "physics");
}

fn ascent(map: bool, input: &Input) {
    let mut game = Game {
        terrain_quality: crate::terrain_quality::TerrainQuality::startup().unwrap(),
        ..Game::default()
    };
    game.launch();
    let mut session = Session::unrecorded((*game.mission().run).clone());
    session.command(astral_explorers::pilot::Command::Stage);
    assert_eq!(session.run().sim.status, Status::Flying);
    let case = if map { "ascent-map" } else { "ascent" };
    if map {
        game.mission().view = crate::mission::View::Map;
    }
    let game = RefCell::new(game);
    let mut host = Host::new(Some(|i: &Input, f: &mut Frame| {
        game.borrow_mut().render(i, f)
    }));
    let (mut physics, mut publish, mut packet) =
        (Series::default(), Series::default(), Series::default());
    let mut scenery = SceneryTrace::requested();
    for i in 0..WARM + SAMPLES {
        physics.time(i, || session.tick());
        publish.time(i, || {
            game.borrow_mut().mission().publish_replay(session.run())
        });
        let p = packet.time(i, || black_box(host.draw(input)));
        if map {
            assert!(p.count > 0 && p.letter_count > 0);
        } else {
            assert!(p.active_count > 0 && p.patch_count > 0);
        }
        if let Some(trace) = &mut scenery {
            trace.observe(case, i, &host.frame.terrain);
        }
    }
    let f = &session.run().sim;
    assert!(f.altitude() > 10. && f.time > 6.);
    println!(
        "end,{case},{:.17},{:.17},{:.17}",
        f.time,
        f.altitude(),
        f.fuel_fraction()
    );
    physics.print(case, "physics");
    publish.print(case, "publish");
    packet.print(case, "packet");
}

// Fixed published flight snapshots isolate view/camera work from time
// advancement. Use normal departure and key inputs; no forged positions.
fn view_packet(orbit: bool, map: bool, hover: bool, input: &Input) {
    let mut game = Game::default();
    if orbit {
        game.editor.load_jets();
        game.start_flight(crate::editor::Departure::Orbit(
            astral_explorers::flight::Body::Earth,
        ));
    } else {
        game.launch();
    }
    let run = (*game.mission().run).clone();
    if map {
        game.mission().view = crate::mission::View::Map;
    }
    game.mission().publish_replay(&run);
    let case = if hover {
        "map-hover"
    } else if map {
        "map-nav"
    } else if orbit {
        "coast-view"
    } else {
        "ground-view"
    };
    let mut host = Host::new(Some(|i: &Input, f: &mut Frame| game.render(i, f)));
    let mut rows = Series::default();
    let mut scenery = SceneryTrace::requested();
    for i in 0..WARM + SAMPLES {
        let mut input = input.clone();
        if map {
            // Ordinary camera keys, alternating yaw and zoom directions.
            input.keys[if (i / 100) % 2 == 0 {
                crate::platform::LEFT
            } else {
                crate::platform::RIGHT
            }] = 1;
            input.keys[if (i / 45) % 2 == 0 { b'=' } else { b'-' } as usize] = 1;
        }
        if hover {
            // Sweep only the pointer (no click) through the map viewport
            // so normal path-hover and maneuver preview run as well.
            input.mx = 560. + (i % 200) as f32 * 1.3;
            input.my = 270. + (i % 140) as f32 * 1.2;
        }
        let p = rows.time(i, || black_box(host.draw(&input)));
        assert!(p.count > 0 && p.letter_count > 0 && p.patch_count > 0);
        if let Some(trace) = &mut scenery {
            trace.observe(case, i, &host.frame.terrain);
        }
    }
    // Exercise the producer's empty gap (for example a non-scenery UI
    // draw), returning to the fixed snapshot, and a changed viewport.
    // These extra draws are correctness-only, not part of the timing.
    if !map && let Some(trace) = &mut scenery {
        let old = host.frame.terrain.output_revision();
        host.frame.terrain.begin();
        assert!(host.frame.terrain.vertices.is_empty());
        trace.observe(case, WARM + SAMPLES, &host.frame.terrain);
        host.draw(input);
        assert_eq!(host.frame.terrain.output_revision(), old);
        assert!(trace.observe(case, WARM + SAMPLES + 1, &host.frame.terrain));
        let mut resized = input.clone();
        resized.width *= 0.8;
        host.draw(&resized);
        let changed = host.frame.terrain.output_revision();
        assert_ne!(changed, old);
        trace.observe(case, WARM + SAMPLES + 2, &host.frame.terrain);
        host.draw(input);
        assert_ne!(host.frame.terrain.output_revision(), changed);
        trace.observe(case, WARM + SAMPLES + 3, &host.frame.terrain);
    }
    rows.print(case, "packet");
    let bytes = host
        .into_record(super::Surface::new(input.width as u32, input.height as u32))
        .encode()
        .unwrap();
    println!(
        "frame,{case},{},{:02x?}",
        bytes.len(),
        &bytes[bytes.len() - 4..]
    );
}
