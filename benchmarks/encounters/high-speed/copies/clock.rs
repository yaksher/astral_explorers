//! Uninstrumented library. Buffer clocks and outcomes until after the trajectory.
#[path = "common/copy_cases.rs"]
mod cases;
#[path = "common/thread_clock.rs"]
mod thread_clock;
use std::time::Instant;
use thread_clock::thread_ns;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mut c = cases::Case::new(&args[0], args[1].parse().unwrap(), args[2].parse().unwrap());
    let mut rows = Vec::with_capacity(c.steps);
    for i in 0..c.steps {
        let before = c.flight.time;
        let cpu = thread_ns();
        let wall = Instant::now();
        c.advance(i);
        let wall_ns = wall.elapsed().as_nanos();
        let cpu_ns = thread_ns() - cpu;
        c.check(before);
        let f = &c.flight;
        rows.push((
            before,
            f.time,
            f.encounters,
            f.collision_count,
            f.parts_lost,
            f.debris().len(),
            wall_ns,
            cpu_ns,
        ));
    }
    println!("step,start_s,end_s,trials,refinements,casts,coupled,hits,lost,debris,wall_ns,cpu_ns");
    for (i, (start, end, w, hits, lost, debris, wall, cpu)) in rows.into_iter().enumerate() {
        println!(
            "{i},{start},{end},{},{},{},{},{hits},{lost},{debris},{wall},{cpu}",
            w.trials, w.refinements, w.casts, w.coupled_steps
        );
    }
}
