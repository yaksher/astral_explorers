//! Read only accepted writer boundaries. Include beside examples/saturn_crash.rs
//! as described in tracker/20.md. All times are simulation seconds.
use super::{Body, DT, Flight, digest};
use std::{fs, path::Path};

fn terrain(bytes: &[u8]) -> ([usize; 3], f64) {
    assert_eq!(&bytes[0..4], b"TER\x07");
    let mut cuts = &bytes[8..];
    let mut profiles = [0; 3];
    let mut reach = 0_f64;
    let value = |cut: &[u8], i: usize| f64::from_le_bytes(cut[i..i + 8].try_into().unwrap());
    let distance = |cut: &[u8], i: usize| {
        let x = value(cut, i);
        let y = value(cut, i + 8) - Body::Earth.radius();
        let z = value(cut, i + 16);
        (x * x + y * y + z * z).sqrt()
    };
    while !cuts.is_empty() {
        assert_eq!(cuts[0], Body::Earth as u8);
        let kind = cuts[41] as usize;
        profiles[kind] += 1;
        let mut far = distance(cuts, 1);
        if kind == 2 {
            far = far.max(distance(cuts, 42));
        }
        // Include the whole raised rim, a conservative bound on any basin.
        reach = reach.max(far + value(cuts, 25) * if kind == 1 { 1.5 } else { 1. });
        cuts = &cuts[if kind == 2 { 66 } else { 42 }..];
    }
    assert_eq!(
        profiles.iter().sum::<usize>(),
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize
    );
    (profiles, reach)
}

fn log(f: &Flight, tick: usize, call: usize, start: f64, end: f64) {
    let e = f.encounters;
    let bytes = f.terrain().encode();
    let ([manual, bowls, skids], reach) = terrain(&bytes);
    let wet = f.ships().filter(|ship| ship.immersion().is_some()).count()
        + f.debris()
            .iter()
            .filter(|part| part.immersion().is_some())
            .count();
    assert!(f.ships().all(|s| s.time == f.time) && f.debris().iter().all(|d| d.time == f.time));
    let starts = f.collision_starts();
    assert!(starts.windows(2).all(|w| w[0].time <= w[1].time));
    assert!(starts.iter().all(|c| (start..=f.time).contains(&c.time)));
    println!(
        "{tick},{call},{start},{end},{},{},{},{},{},{},{},{},{},{manual},{bowls},{skids},{reach},{},{},{wet},{},{},{},{:?},{:016x}",
        f.time,
        e.limited,
        e.trials,
        e.refinements,
        e.casts,
        e.batches,
        e.candidates,
        starts.len(),
        f.terrain().revision(),
        bytes.len(),
        f.debris().len(),
        f.debris().iter().filter(|d| d.parked()).count(),
        f.collision_count,
        f.parts_lost,
        f.status,
        digest(f)
    );
    assert!(start < f.time && f.time <= end && !e.limited);
}

pub fn run(mut f: Flight, pitch: Option<usize>, ticks: usize, mode: &str, folder: &Path) {
    println!(
        "tick,call,start,request,end,limited,trials,refinements,casts,batches,candidates,starts,edits,manual,bowls,skids,reach_m,bytes,debris,wet,parked,hits,lost,status,state"
    );
    let mut target = f.time;
    for tick in 0..ticks {
        if mode == "prefix" {
            // Independent shorter requests from the prepared pair, never
            // substeps of the full first call.
            let mut probe = f.clone();
            let end = f.time + DT * (tick + 1) as f64 / ticks as f64;
            probe.step_to(end);
            log(&probe, tick, 0, f.time, end);
            continue;
        }
        if pitch == Some(tick) {
            f.steer(1., 0., 0.);
        }
        target = if mode == "common" {
            target + DT
        } else {
            f.time + DT
        };
        let mut call = 0;
        loop {
            let before = f.time;
            f.step_to(target);
            log(&f, tick, call, before, target);
            if tick == 0 && call == 0 {
                fs::write(
                    folder.join("starts.txt"),
                    f.collision_starts()
                        .iter()
                        .map(|c| format!("{c:?}\n"))
                        .collect::<String>(),
                )
                .unwrap();
                fs::write(folder.join("first.ter"), f.terrain().encode()).unwrap();
            }
            if mode != "common" || f.time == target {
                break;
            }
            call += 1;
            assert!(call < 32);
        }
    }
    fs::write(folder.join("last.ter"), f.terrain().encode()).unwrap();
}
