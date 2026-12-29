#[path = "common/crash_trace.rs"]
mod crash_trace;
use astral_explorers::{
    flight::{Flight, fixture, scene},
    pilot::Run,
};
use std::{
    env,
    hash::{DefaultHasher, Hash, Hasher},
    time::Instant,
};

// DIGEST

fn main() {
    let mut args = env::args().skip(1);
    let trace = args.next().unwrap() == "trace";
    let repeats = args.next().unwrap().parse::<usize>().unwrap();
    println!(
        "case,run,tick,time_s,step_ns,trials,refinements,casts,batches,swept,candidates,debris,hits,edits,status,limited,state"
    );
    for case in args {
        let floor = case.starts_with("ground-");
        let ticks = if case == "ground-clear" {
            3
        } else if floor {
            4
        } else {
            5
        };
        for run in 0..repeats {
            let mut world = Run::new(if floor {
                fixture(&case).0
            } else {
                scene(&case)
            });
            for tick in 0..ticks {
                let before = world.sim.time;
                let watch = Instant::now();
                if floor {
                    world.tick();
                } else {
                    world.sim.step(1. / 60.);
                }
                let ns = if trace { 0 } else { watch.elapsed().as_nanos() };
                let f = &world.sim;
                let w = f.encounters;
                let state = if trace { digest(f) } else { 0 };
                println!(
                    "{case},{run},{tick},{},{ns},{},{},{},{},{},{},{},{},{},{:?},{},{state:016x}",
                    f.time,
                    w.trials,
                    w.refinements,
                    w.casts,
                    w.batches,
                    w.swept_pairs,
                    w.candidates,
                    f.debris().len(),
                    f.collision_count,
                    f.terrain().revision(),
                    f.status,
                    w.limited
                );
                assert!(f.time > before && !w.limited);
            }
        }
    }
}
