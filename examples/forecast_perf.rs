//! Recompute a moving forecast each tick. Use --trace to compare every
//! knot, turn, patch and impulse between two builds without Metal.
use astral_explorers::{
    craft::Craft,
    flight::{Flight, Forecast, Maneuver},
    recording::Recording,
};
use std::{fs, hint::black_box, time::Instant};

const USAGE: &str = "forecast_perf START_SECONDS [--burn] [--trace] | --recording FILE [--trace]";

fn header(trace: bool) {
    if !trace {
        println!("frame,time_s,step_ns,forecast_ns,samples,patches,nodes,impact_s");
    }
}

fn report(
    frame: usize,
    f: &Flight,
    forecast: &Forecast,
    step_ns: u128,
    forecast_ns: u128,
    trace: bool,
) {
    if trace {
        println!(
            "{frame} {:?} {:?} {} {forecast:?}",
            f.sample(),
            f.status,
            f.mass()
        );
        for body in f.debris() {
            println!("  {:?} {}", body.sample(), body.mass());
        }
    } else {
        println!(
            "{},{},{},{},{},{},{},{}",
            frame,
            f.time,
            step_ns,
            forecast_ns,
            forecast.samples.len(),
            forecast.patches.len(),
            forecast.nodes.len(),
            forecast.impact.map_or(-1., |s| s.time)
        );
    }
}

fn recording(path: &str, trace: bool) -> Result<(), &'static str> {
    let bytes = fs::read(path).map_err(|_| "Cannot read recording")?;
    let tape = Recording::decode(&bytes).map_err(|_| "Invalid recording")?;
    let mut replay = tape.playback().map_err(|_| "Cannot start playback")?;
    let mut forecast = Forecast::default();
    header(trace);
    while replay.tick() < tape.ticks() {
        let frame = replay.tick() as usize;
        let begin = Instant::now();
        if !replay.advance().map_err(|_| "Playback failed")? {
            return Err("Playback ended early");
        }
        let predict = Instant::now();
        let f = &replay.run().sim;
        f.forecast_into(&mut forecast, &[]);
        black_box(&forecast);
        let cost = predict.elapsed();
        report(
            frame,
            f,
            &forecast,
            (predict - begin).as_nanos(),
            cost.as_nanos(),
            trace,
        );
    }
    Ok(())
}

fn main() -> Result<(), &'static str> {
    let mut args = std::env::args().skip(1);
    let first = args.next().ok_or(USAGE)?;
    if first == "--recording" {
        let path = args.next().filter(|s| !s.starts_with("--")).ok_or(USAGE)?;
        let trace = match args.next().as_deref() {
            None => false,
            Some("--trace") if args.next().is_none() => true,
            _ => return Err(USAGE),
        };
        return recording(&path, trace);
    }
    let start: usize = first.parse().map_err(|_| USAGE)?;
    if start > 60_000 {
        return Err(USAGE);
    }
    let (mut burn, mut trace) = (false, false);
    for arg in args {
        match arg.as_str() {
            "--burn" => burn = true,
            "--trace" => trace = true,
            _ => return Err(USAGE),
        }
    }
    let mut f = Flight::try_new(&Craft::default())?;
    f.set_autopilot(true);
    f.launch();
    for _ in 0..start * 60 {
        f.step(1. / 60.);
    }
    let node = burn.then_some(Maneuver {
        time: f.time + 9.125,
        prograde: 12.,
        normal: -7.,
        radial: 5.,
    });
    let mut forecast = Forecast::default();
    header(trace);
    for tick in 0..390 {
        let begin = Instant::now();
        f.step(1. / 60.);
        let predict = Instant::now();
        f.forecast_into(&mut forecast, node.as_slice());
        black_box(&forecast);
        let cost = predict.elapsed();
        if trace || tick >= 30 {
            report(
                if trace { tick } else { tick - 30 },
                &f,
                &forecast,
                (predict - begin).as_nanos(),
                cost.as_nanos(),
                trace,
            );
        }
    }
    Ok(())
}
