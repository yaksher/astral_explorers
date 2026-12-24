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
        _ => return Err("Expected all, bay, ascent, map or rover"),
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
