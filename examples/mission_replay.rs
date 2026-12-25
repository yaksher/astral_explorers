//! Work plan 23, T09. Record the real control loop, then change display schedules
//! and replay worker counts. Each physical world retains a single writer.
use astral_explorers::{
    craft::Craft,
    flight::{Approach, Body, Collision, Gear, PartHeat, Sample, Status, Vec3},
    pilot::{Command, Run, Sticks, Warp, WarpMode, WarpStop},
    recording::{Recording, Session, Start},
};
use std::{
    env, fs,
    io::{BufWriter, Write},
    path::Path,
    thread,
    time::Instant,
};
#[path = "common/thread_clock.rs"]
mod thread_clock;
use thread_clock::thread_ns;

const VERNIER: &str = include_str!("vernier.craft");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Phase {
    body: Body,
    stages: usize,
    status: Status,
    topology: u64,
    contacts: u64,
    thrust: bool,
}

impl Phase {
    fn of(r: &Run) -> Self {
        let f = &r.sim;
        Self {
            body: f.body,
            stages: f.stages().len(),
            status: f.status,
            topology: f.topology_revision(),
            contacts: f.collision_count,
            thrust: f.under_thrust(),
        }
    }
}

// Pair IDs are allocated by the writer. Keep a single entry for the
// pairs starting at exactly the same accepted time. Never round epochs
// or group the different instants that happen to fit in one pilot tick.
#[derive(Debug, PartialEq)]
struct ContactGroup {
    first_pair: u64,
    contacts: Vec<Collision>,
}

fn contact_groups(r: &Run) -> Vec<ContactGroup> {
    let events = r.sim.collision_starts();
    let mut cursor = r.sim.collision_count - events.len() as u64;
    events
        .chunk_by(|a, b| a.time == b.time)
        .map(|batch| {
            let first_pair = cursor + 1;
            cursor += batch.len() as u64;
            ContactGroup {
                first_pair,
                contacts: batch.to_vec(),
            }
        })
        .collect()
}

#[derive(Debug, PartialEq)]
struct State {
    tick: u32,
    phase: Phase,
    sample: Sample,
    coast: Option<f64>,
    attitude: [Vec3; 3],
    gear: Gear,
    mass: f64,
    warp: Warp,
    reason: Option<WarpStop>,
    translation: Vec3,
    wear: Vec<u8>,
    power: f64,
    fuel: Vec<Option<[f64; 3]>>,
    heat: Vec<Option<PartHeat>>,
    debris: Vec<(Sample, Vec3, f64, Option<f64>)>,
    groups: Vec<ContactGroup>,
    last: Option<Collision>,
    energy: f64,
    pending: f64,
    touch: f64,
    peak: f64,
}

impl State {
    fn of(tick: u32, r: &Run) -> Self {
        let f = &r.sim;
        let active = 0..f.group(f.stages().len() - 1).instances.len();
        Self {
            tick,
            phase: Phase::of(r),
            sample: f.sample(),
            coast: f.coast_epoch(),
            attitude: [f.direction(), f.right(), f.angular_momentum()],
            gear: f.gear(),
            mass: f.mass(),
            warp: r.warp(),
            reason: r.warp_stop(),
            translation: f.translation(),
            wear: f.impact_damage().to_vec(),
            power: f.throttle,
            fuel: active.clone().map(|i| f.propellants(i)).collect(),
            heat: active.map(|i| f.part_heat(i)).collect(),
            debris: f
                .debris()
                .iter()
                .map(|d| (d.sample(), d.angular_momentum(), d.mass(), d.coast_epoch()))
                .collect(),
            groups: contact_groups(r),
            last: f.last_collision,
            energy: f.cut_energy,
            pending: f.pending_work(),
            touch: f.touchdown_speed,
            peak: f.peak_g,
        }
    }
}

struct Case {
    tape: Recording,
    marks: Vec<State>,
}

fn record(name: &str, start: Start, dir: &Path, cpu: bool) -> Case {
    let guided = start == Start::Pad;
    let avoid = name == "avoid";
    let miss = avoid || matches!(start, Start::Rendezvous(_, Approach::Formation));
    let craft = if guided {
        Craft::lunar()
    } else {
        Craft::decode(VERNIER).unwrap()
    };
    let mut live = Session::recorded(craft, start).unwrap();
    if guided {
        live.command(Command::Stage);
    } else {
        live.command(Command::Select(WarpMode::Time, 7));
    }
    let mut marks = vec![State::of(0, live.run())];
    let mut previous = marks[0].phase;
    let mut times = Vec::new();
    let mut work = Vec::new();
    // Store 60 times the outstanding nanoseconds to keep the fractional
    // part of a 60 Hz tick, including during consecutive long steps.
    let mut debt = 0i64;
    let mut worst = 0;
    let mut impact = None;
    let mut closest = (f64::INFINITY, 0.);
    for tick in 1..=2_000_000 {
        assert!(live.run().running());
        let start = Instant::now();
        let cpu_start = cpu.then(thread_ns);
        live.tick();
        // Playback exposes all commands at the new tick boundary. Sample the
        // live warp selection there too, including the first coast after cutoff.
        if guided
            && live.run().sim.status == Status::Flying
            && live.run().warp_selection().1 == 0
            && live.run().sim.time_warp_limit().0 > 1.
        {
            live.command(Command::Select(WarpMode::Time, 7));
        }
        if avoid {
            // Branch from the same closing course. Move across the line
            // of sight with Vernier for 1.5 s and coast past the target.
            match tick {
                20 => live.command(Command::Sticks(Sticks {
                    translation: [1, 0, 0],
                    ..Default::default()
                })),
                110 => live.command(Command::Sticks(Sticks::default())),
                111 => live.command(Command::Select(WarpMode::Time, 7)),
                _ => {}
            }
        }
        let used = cpu_start.map(|t| thread_ns() - t);
        let ns = start.elapsed().as_nanos() as i64;
        if let Some(used) = used {
            work.push(used);
        }
        times.push(ns);
        debt = (debt + ns * 60 - 1_000_000_000).max(0);
        worst = worst.max(debt);
        let r = live.run();
        let f = &r.sim;
        assert!(
            !f.encounters.limited,
            "{name} unresolved encounter at {} {:?} {:?}",
            f.time,
            f.encounters,
            f.debris()
                .iter()
                .map(|d| (
                    (d.pos - f.pos).len(),
                    d.radius(),
                    d.angular_velocity().len()
                ))
                .collect::<Vec<_>>()
        );
        let phase = Phase::of(r);
        assert_eq!(
            phase.contacts - previous.contacts,
            f.collision_starts().len() as u64
        );
        if let Some(motion) = f.relative_motion()
            && motion.range < closest.0
        {
            closest = (motion.range, f.time);
        }
        if phase.contacts > 0 {
            impact.get_or_insert(tick);
        }
        let stop = if guided {
            f.status != Status::Flying
        } else if miss {
            f.time >= 120.
        } else {
            impact.is_some_and(|i| tick >= i + 60) || !r.running() || f.time >= 120.
        };
        if phase != previous || stop || tick % 3600 == 0 || avoid && matches!(tick, 20 | 110 | 111)
        {
            let state = State::of(tick, r);
            if phase != previous || stop {
                println!(
                    "{name} {tick} {:?} {:?} t={:.9} stages={} topology={} thrust={} contacts={}",
                    f.body,
                    f.status,
                    f.time,
                    phase.stages,
                    phase.topology,
                    phase.thrust,
                    phase.contacts
                );
                for group in &state.groups {
                    println!("{name} {group:?}");
                }
            }
            marks.push(state);
        }
        previous = phase;
        if stop {
            break;
        }
    }
    let f = &live.run().sim;
    if guided {
        assert_eq!((f.status, f.body), (Status::Landed, Body::Moon));
        assert!(
            f.touchdown_speed < 2. && f.tilt() < 12. && f.fuel_fraction() > 0.,
            "touchdown={} tilt={} fuel={}",
            f.touchdown_speed,
            f.tilt(),
            f.fuel_fraction()
        );
        println!(
            "{name} touchdown={} fuel={} peak={}",
            f.touchdown_speed,
            f.fuel_fraction(),
            f.peak_g
        );
    } else {
        assert_eq!(f.collision_count > 0, !miss);
        if miss {
            assert!(f.time >= 120.);
            if avoid {
                assert!(f.relative_motion().unwrap().closing < 0.);
                assert!(closest.1 > 15. && closest.1 < 40. && closest.0 > 5.);
                println!(
                    "avoid closest sampled range={:.6} m t={:.6} s",
                    closest.0, closest.1
                );
            }
        }
    }
    let max_tick = 1 + times.iter().enumerate().max_by_key(|(_, t)| *t).unwrap().0;
    if cpu {
        let mut log = BufWriter::new(fs::File::create(dir.join(format!("{name}.csv"))).unwrap());
        writeln!(log, "tick,elapsed_ns,thread_ns").unwrap();
        for (i, (elapsed, spent)) in times.iter().zip(&work).enumerate() {
            writeln!(log, "{},{elapsed},{spent}", i + 1).unwrap();
        }
        log.flush().unwrap();
        let slow = work[max_tick - 1];
        work.sort_unstable();
        println!(
            "{name} CPU ms p99={:.6} max={:.6} at_slowest_elapsed={:.6}",
            work[(work.len() * 99).div_ceil(100) - 1] as f64 / 1e6,
            work.last().copied().unwrap() as f64 / 1e6,
            slow as f64 / 1e6
        );
    }
    times.sort_unstable();
    let p = |n: usize| times[(times.len() * n).div_ceil(100) - 1] as f64 / 1e6;
    println!(
        "{name} ticks={} ms p50={:.6} p95={:.6} p99={:.6} max={:.6} max_tick={max_tick} max_debt={:.6} over_16ms={} over_33ms={}",
        times.len(),
        p(50),
        p(95),
        p(99),
        p(100),
        worst as f64 / 60e6,
        times.iter().filter(|&&t| t > 16_666_666).count(),
        times.iter().filter(|&&t| t > 33_333_333).count()
    );
    let path = dir.join(format!("{name}.kmr"));
    let bytes = live.recording().unwrap().encode().unwrap();
    fs::write(&path, &bytes).unwrap();
    let tape = Recording::decode(&fs::read(path).unwrap()).unwrap();
    assert_eq!(bytes, tape.encode().unwrap());
    assert_eq!(tape.ticks(), marks.last().unwrap().tick);
    Case { tape, marks }
}

fn replay(case: &Case, hz: u32, checkpoints: bool) -> usize {
    let mut player = case.tape.playback().unwrap();
    let mut expected = case.marks.iter();
    assert_eq!(&State::of(0, player.run()), expected.next().unwrap());
    let mut next = expected.next();
    let mut budget = 0;
    let mut restores = 0;
    while player.tick() < case.tape.ticks() {
        budget += 60;
        while budget >= hz && player.tick() < case.tape.ticks() {
            budget -= hz;
            let mark = next.unwrap();
            let check = mark.tick == player.tick() + 1;
            if check && checkpoints && Phase::of(player.run()) != mark.phase {
                let mut restored = player.clone();
                assert!(restored.advance().unwrap());
                assert_eq!(&State::of(restored.tick(), restored.run()), mark);
                restores += 1;
            }
            let previous = Phase::of(player.run());
            assert!(player.advance().unwrap());
            if check {
                assert_eq!(&State::of(player.tick(), player.run()), mark);
                next = expected.next();
            } else {
                assert_eq!(previous, Phase::of(player.run()));
                assert!(player.run().sim.collision_starts().is_empty());
            }
        }
    }
    assert!(next.is_none() && !player.advance().unwrap());
    restores
}

fn main() {
    let mut args = env::args_os().skip(1);
    let dir = args.next().expect("expected an output directory");
    let (mut cpu, mut record_only) = (false, false);
    for arg in args {
        match arg.to_str() {
            Some("--cpu") => cpu = true,
            Some("--record-only") => record_only = true,
            _ => panic!("usage: mission_replay DIR [--cpu] [--record-only]"),
        }
    }
    let dir = Path::new(&dir);
    fs::create_dir_all(dir).unwrap();
    let yard = || Craft::decode("KSP7 0 AaBaDa").unwrap();
    let record = |name, start, dir| record(name, start, dir, cpu);
    let cases = [
        record("lune", Start::Pad, dir),
        record(
            "formation",
            Start::Rendezvous(yard(), Approach::Formation),
            dir,
        ),
        record("closing", Start::Rendezvous(yard(), Approach::Closing), dir),
        record("impact", Start::Rendezvous(yard(), Approach::Impact), dir),
        record("avoid", Start::Rendezvous(yard(), Approach::Closing), dir),
    ];
    let mut closing = cases[2].tape.playback().unwrap();
    let mut avoid = cases[4].tape.playback().unwrap();
    for _ in 0..19 {
        assert!(closing.advance().unwrap() && avoid.advance().unwrap());
        assert_eq!(closing.branch().recording(), avoid.branch().recording());
        assert_eq!(
            State::of(closing.tick(), closing.run()),
            State::of(avoid.tick(), avoid.run())
        );
    }
    if record_only {
        return;
    }
    let rates = [24, 60, 120, 144];
    for workers in [1, 2, 4, 8] {
        let start = Instant::now();
        let restores = thread::scope(|scope| {
            let tasks: Vec<_> = (0..workers)
                .map(|i| {
                    let cases = &cases;
                    scope.spawn(move || {
                        (i..rates.len() * cases.len())
                            .step_by(workers)
                            .map(|index| {
                                let case = &cases[index / rates.len()];
                                let rate = rates[index % rates.len()];
                                replay(case, rate, rate == 60)
                            })
                            .sum::<usize>()
                    })
                })
                .collect();
            tasks
                .into_iter()
                .map(|task| task.join().unwrap())
                .sum::<usize>()
        });
        println!(
            "workers={workers} schedules={rates:?} runs={} pre_event_restores={restores} elapsed={:.3}s",
            rates.len() * cases.len(),
            start.elapsed().as_secs_f64()
        );
    }
}
