//! Optional crash and staging replay. One argument selects a release
//! tick at 60 Hz, or --all covers the wider sweep. Each runs four ways.
//! cargo run --release --example wreck_perf -- 60
//! cargo run --release --example wreck_perf -- --all
//! cargo run --release --example wreck_perf -- --scale 60
//! cargo run --release --example wreck_perf -- --case 103 8 powered turn
//! Use --survey instead of --scale to log lost staging opportunities
//! on stderr and keep measuring the remaining configurations.
//! Use --rest to count sleeping bodies after 5,400 ticks and follow any remaining motion.
//! On macOS put --cpu first to add per-thread times to each record.
//! cargo run --release --example wreck_perf -- --cpu --all
//! cargo run --release --example wreck_perf -- --cpu --range 1 300
//! cargo run --release --example wreck_perf -- --energy --all
//! For tick-by-tick comparisons use --trace; --work also includes solver work counts.
#[path = "common/crash_trace.rs"]
mod crash_trace;
#[path = "common/thread_clock.rs"]
mod thread_clock;
use astral_explorers::{
    craft::{Craft, Part, Placement, SYMMETRY, Source},
    flight::Flight,
};
use std::{env, time::Instant};
use thread_clock::thread_ns;

const TICKS: usize = 900;
const RELEASES: &[usize] = &[
    1, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 64, 72, 75, 80, 85, 90, 95, 100, 105, 110,
    115, 120, 125, 135, 145, 150, 160, 170, 180, 210, 240, 270, 300,
];

#[derive(Clone, Copy, PartialEq)]
enum Output {
    Wall,
    Cpu,
    Trace,
    Work,
    Energy,
    Rest,
}

fn sleeping(f: &Flight) -> usize {
    usize::from(f.grounded()) + f.debris().iter().filter(|d| d.parked()).count()
}

// Keep the ordinary 900-step run and its timing buffers unchanged.
// Continue only this diagnostic until the last body parks or 15 minutes.
fn report_rest(f: &mut Flight) {
    const SAMPLE: usize = 90 * 60;
    const LIMIT: usize = 15 * 60 * 60;
    let advance = |f: &mut Flight| {
        let start = f.time;
        f.step(1. / 60.);
        assert!(f.time > start && !f.encounters.limited);
        assert!(f.debris().iter().all(|d| d.time == f.time));
    };
    for _ in TICKS..SAMPLE {
        advance(f);
    }
    let mut tick = SAMPLE;
    print!(",{},{}", 1 + f.debris().len(), sleeping(f));
    while tick < LIMIT && sleeping(f) != 1 + f.debris().len() {
        advance(f);
        tick += 1;
    }
    if sleeping(f) != 1 + f.debris().len() {
        println!(",{tick},false,,,,");
        return;
    }
    // Report any genuine wake as well as any wasted contact work.
    let (mut batches, mut trials, mut casts) = (0, 0, 0);
    let mut held = true;
    for _ in 0..60 {
        advance(f);
        let w = f.encounters;
        batches += w.batches;
        trials += w.trials;
        casts += w.casts;
        held &= sleeping(f) == 1 + f.debris().len();
    }
    println!(",{tick},true,{held},{batches},{trials},{casts}");
}

fn replay(
    craft: &Craft,
    release: usize,
    powered: bool,
    tilt: bool,
    copies: u8,
    output: Output,
    survey: bool,
) -> Result<(), &'static str> {
    let cpu = output == Output::Cpu;
    let mut flight = Flight::try_new(craft).unwrap();
    flight.launch();
    let mut times = [0.; TICKS];
    let mut thread = [0_u64; TICKS];
    let mut thread_worst = 0;
    let mut thread_trials = 0;
    let mut thread_casts = 0;
    let mut peak = 0.;
    let mut worst = 0;
    let mut trials = 0;
    let mut casts = 0;
    let mut max_trials = 0;
    for (i, sample) in times.iter_mut().enumerate() {
        if i == release {
            if !flight.stage() {
                // A long delay can put the rocket on the ground before
                // the command. Never report a partial flight as a sample.
                assert!(
                    !flight.has_control() || flight.stages().len() < 2,
                    "stage failed at {release} with {copies} boosters, powered {powered}, steer {tilt}"
                );
                eprintln!(
                    "unavailable,{release},{powered},{tilt},{copies},{:?},{},{}",
                    flight.status,
                    flight.stages().len(),
                    flight.has_control()
                );
                return if survey {
                    Ok(())
                } else {
                    Err("No controllable stage remained at the requested tick")
                };
            }
            if !powered {
                flight.set_throttle(0.);
            }
        }
        if tilt && i == release / 2 {
            flight.steer(0., 1., 0.);
        }
        if tilt && i == release + 5 {
            flight.steer(0., 0., 0.);
        }
        let before = flight.time;
        let cpu_start = cpu.then(thread_ns);
        let start = Instant::now();
        flight.step(1. / 60.);
        *sample = start.elapsed().as_secs_f64() * 1000.;
        let work = flight.encounters;
        if let Some(t0) = cpu_start {
            thread[i] = thread_ns()
                .checked_sub(t0)
                .expect("thread clock went backwards");
            if i == 0 || thread[i] > thread[thread_worst] {
                thread_worst = i;
                thread_trials = work.trials;
                thread_casts = work.casts;
            }
        }
        assert!(
            flight.time > before
                && !work.limited
                && flight.debris().iter().all(|d| d.time == flight.time),
            "release {release} boosters {copies} powered {powered} tilt {tilt} tick {i} at {before} s {work:?}"
        );
        if output == Output::Energy {
            let e = work.release;
            if e.released != 0. {
                assert!(e.sink() >= -1e-9 * e.released, "overspent at {i}: {e:?}");
                println!(
                    "{release},{powered},{tilt},{copies},{i},{},{},{},{},{}",
                    e.released,
                    e.kinetic,
                    e.structural,
                    e.heat,
                    e.sink()
                );
            }
            continue;
        }
        if output == Output::Work {
            println!(
                "{release},{powered},{tilt},{copies},{i},{},{},{},{},{},{:016x}",
                work.trials,
                work.casts,
                work.refinements,
                work.warm_starts,
                work.coupled_steps,
                crash_trace::digest(&flight)
            );
            continue;
        }
        if output == Output::Trace {
            println!(
                "{release},{powered},{tilt},{copies},{i},{:016x}",
                crash_trace::digest(&flight)
            );
            continue;
        }
        max_trials = max_trials.max(work.trials);
        if *sample > peak {
            peak = *sample;
            worst = i;
            trials = work.trials;
            casts = work.casts;
        }
    }
    if output == Output::Rest {
        print!("{release},{powered},{tilt},{copies}");
        report_rest(&mut flight);
        return Ok(());
    }
    if matches!(output, Output::Trace | Output::Energy | Output::Work) {
        return Ok(());
    }
    let wall_at_cpu_peak = times[thread_worst];
    times.sort_unstable_by(f64::total_cmp);
    print!(
        "{release},{powered},{tilt},{:.6},{},{},{:.4},{:.4},{:.4},{peak:.4},{worst},{trials},{casts},{max_trials},{copies},{}",
        flight.time,
        flight.debris().len(),
        flight.collision_count,
        times[TICKS / 2],
        times[TICKS * 95 / 100],
        times[TICKS * 99 / 100],
        craft.count()
    );
    if cpu {
        let ms = |ns: u64| ns as f64 * 1e-6;
        let cpu_at_wall_peak = ms(thread[worst]);
        thread.sort_unstable();
        print!(
            ",{:.4},{:.4},{:.4},{:.4},{thread_worst},{thread_trials},{thread_casts},{cpu_at_wall_peak:.4},{wall_at_cpu_peak:.4},{:.4},{:.4}",
            ms(thread[TICKS / 2]),
            ms(thread[TICKS * 95 / 100]),
            ms(thread[TICKS * 99 / 100]),
            ms(thread[TICKS - 1]),
            ms(thread.iter().sum()),
            times.iter().sum::<f64>(),
        );
    }
    println!();
    Ok(())
}

fn main() -> Result<(), &'static str> {
    let mut args = env::args().skip(1).peekable();
    let usage = "Use [--cpu | --trace | --energy | --work | --rest] followed by --all, [--scale | --survey] [TICK | --range FIRST LAST] or --case TICK BOOSTERS (powered|cut) (turn|straight), with inclusive ticks from 1 through 894";
    let output = if args.next_if(|s| s == "--cpu").is_some() {
        if !cfg!(target_os = "macos") {
            return Err("--cpu needs macOS");
        }
        Output::Cpu
    } else if args.next_if(|s| s == "--trace").is_some() {
        Output::Trace
    } else if args.next_if(|s| s == "--work").is_some() {
        Output::Work
    } else if args.next_if(|s| s == "--rest").is_some() {
        Output::Rest
    } else if args.next_if(|s| s == "--energy").is_some() {
        Output::Energy
    } else {
        Output::Wall
    };
    let survey = args.next_if(|s| s == "--survey").is_some();
    if survey && !matches!(output, Output::Wall | Output::Cpu) {
        return Err("--survey requires wall or CPU timing output");
    }
    let scale = survey || args.next_if(|s| s == "--scale").is_some();
    let tick = |s: &str| {
        s.parse::<usize>()
            .ok()
            .filter(|t| (1..TICKS - 5).contains(t))
            .ok_or(usage)
    };
    let mut case = None;
    let selected;
    let mut range = 0..0;
    let releases = match args.next().as_deref() {
        None => &[60][..],
        Some("--all") if !scale => RELEASES,
        Some("--case") if !scale => {
            selected = [tick(&args.next().ok_or(usage)?)?];
            let copies = args
                .next()
                .and_then(|v| v.parse::<u8>().ok())
                .filter(|n| SYMMETRY.contains(n))
                .ok_or(usage)?;
            let powered = match args.next().as_deref() {
                Some("powered") => true,
                Some("cut") => false,
                _ => return Err(usage),
            };
            let turn = match args.next().as_deref() {
                Some("turn") => true,
                Some("straight") => false,
                _ => return Err(usage),
            };
            case = Some((copies, powered, turn));
            &selected
        }
        Some("--range") => {
            let first = tick(&args.next().ok_or(usage)?)?;
            let last = tick(&args.next().ok_or(usage)?)?;
            if last < first {
                return Err(usage);
            }
            range = first..last + 1;
            &[]
        }
        Some(n) => {
            selected = [tick(n)?];
            &selected
        }
    };
    if args.next().is_some() {
        return Err(usage);
    }
    if output == Output::Rest {
        print!(
            "stage_tick,powered,steer,boosters,bodies_5400,sleeping_5400,check_tick,all_asleep,held_60,batches_60,trials_60,casts_60"
        );
    } else if output == Output::Trace {
        print!("stage_tick,powered,steer,boosters,tick,digest");
    } else if output == Output::Work {
        print!(
            "stage_tick,powered,steer,boosters,tick,trials,casts,refinements,warm_starts,coupled_steps,digest"
        );
    } else if output == Output::Energy {
        print!(
            "stage_tick,powered,steer,boosters,tick,released_j,kinetic_j,structural_j,heat_j,sink_j"
        );
    } else {
        print!(
            "stage_tick,powered,steer,elapsed_s,debris,hits,median_ms,p95_ms,p99_ms,max_ms,worst_tick,trials_at_worst,casts_at_worst,max_trials,boosters,initial_parts"
        );
    }
    if output == Output::Cpu {
        print!(
            ",cpu_median_ms,cpu_p95_ms,cpu_p99_ms,cpu_max_ms,cpu_worst_tick,cpu_trials_at_worst,cpu_casts_at_worst,cpu_at_wall_peak_ms,wall_at_cpu_peak_ms,cpu_total_ms,wall_total_ms"
        );
    }
    println!();
    let ring: &[u8] = match &case {
        Some((copies, ..)) => std::slice::from_ref(copies),
        None if scale => &SYMMETRY,
        None => &[2],
    };
    for &copies in ring {
        // Preserve the bare, eight-part reference stack at every ring size.
        let mut core = Craft::decode("KSP7 0 AaBaCaDaEaIaFaHa")?;
        let boosters = core.attach(
            Part::Booster,
            6,
            90,
            Part::Core.spec().wall_offset_cm,
            copies,
        )?;
        let (craft, _) = core.placed(
            Source::New(Part::Radial),
            Placement::UnderRing(boosters),
            true,
        )?;
        for release in releases.iter().copied().chain(range.clone()) {
            for powered in [false, true] {
                for steer in [false, true] {
                    if case.is_none_or(|c| c == (copies, powered, steer)) {
                        replay(&craft, release, powered, steer, copies, output, survey)?;
                    }
                }
            }
        }
    }
    Ok(())
}
