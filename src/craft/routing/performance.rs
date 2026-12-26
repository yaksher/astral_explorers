//! Opt-in release diagnostic for the flight and forecast feed schedules.
#[path = "../../../examples/common/series.rs"]
mod series;

use super::*;
use crate::thread_clock::thread_ns;
use std::{
    fmt::Write,
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
};

fn time<T>(repeats: usize, mut job: impl FnMut() -> T) -> [u64; 101] {
    let mut ns = [0; 101];
    for _ in 0..repeats {
        black_box(job());
    }
    for sample in &mut ns {
        let start = thread_ns();
        for _ in 0..repeats {
            black_box(job());
        }
        *sample = (thread_ns() - start) / repeats as u64;
    }
    ns
}

fn columns(rings: usize, rail: bool) -> Craft {
    let mut text = format!("KSP7 0 Aa{}Ha", "Fa".repeat(rings));
    for host in 1..=rings {
        write!(text, " {host},0,0,8,{},0,BaDa", u8::from(rail)).unwrap();
    }
    Craft::decode(&text).unwrap()
}

#[test]
#[ignore = "release broken-feed reconstruction and first powered schedules"]
fn routing_cut_timing() {
    println!("case,parts,hash,craft50,craft95,craft99,fragment50,fragment95,fragment99");
    for (name, craft) in [
        ("kestrel", Craft::default()),
        ("saturn", Craft::lunar()),
        ("shared", columns(30, false)),
        ("private", columns(20, true)),
        ("isolated", columns(30, false)),
    ] {
        let report = craft.check().at_pressure(0.5);
        let n = craft.count();
        let row = report.groups.len() + usize::from(report.pad.is_some()) - 1;
        let frame = structure::Structure::new(&craft, &report);
        let paths: Vec<_> = frame
            .attachments(row)
            .filter(|&(child, _, _)| name != "isolated" && child % 13 != 1)
            .map(|(child, parent, id)| {
                assert_eq!(child, id);
                (parent, child)
            })
            .collect();
        let mut feed = report.routing;
        let mut fragment = feed.release(row, &Slots::all(n), Valves::direct(0.8));
        let damage = vec![0; n];
        let mut hash = DefaultHasher::new();
        // Repeating a cut must be idempotent. Only surviving paths are
        // supplied, so no removed fitting can reconnect on the next pass.
        let repeats = (3_000 / n).max(5);
        let mut craft_ns = time(repeats, || {
            feed.restrict(black_box(&paths).iter().copied());
            black_box(&feed).pulse(row, 0.8)
        });
        let mut fragment_ns = time(repeats, || {
            fragment.restrict(black_box(&paths).iter().copied());
            black_box(&mut fragment).plan(&damage)
        });
        let burn = feed.pulse(row, 0.8);
        bincode::serialize(&(
            &feed,
            &fragment,
            burn.flow,
            burn.thrust,
            burn.axis,
            burn.duration,
            burn.usable,
            &*burn.outputs,
            &*burn.rates,
        ))
        .unwrap()
        .hash(&mut hash);
        let id = hash.finish();
        let [a, b, c] = series::summarize(name, "craft_cut", n, id, repeats, &mut craft_ns);
        let [d, e, f] = series::summarize(name, "fragment_cut", n, id, repeats, &mut fragment_ns);
        println!("{name},{n},{id:016x},{a},{b},{c},{d},{e},{f}");
    }
}

#[test]
#[ignore = "release feed scheduling CPU timings"]
fn routing_schedule_timing() {
    println!(
        "case,parts,hash,zero50,zero95,zero99,pulse50,pulse95,pulse99,forecast50,forecast95,forecast99"
    );
    for (name, craft) in [
        ("lander", Craft::decode("KSP7 0 AaBaDa").unwrap()),
        ("kestrel", Craft::default()),
        ("saturn", Craft::lunar()),
        (
            "jet",
            Craft::decode(include_str!("../../../examples/aileron-jet.craft")).unwrap(),
        ),
        ("shared", columns(30, false)),
        ("private", columns(20, true)),
    ] {
        let report = craft.check().at_pressure(0.5);
        let count = report.groups.len();
        let feed = report.routing;
        let mut hash = DefaultHasher::new();
        for row in 0..count {
            for throttle in [0., 0.45, 0.8, 1.] {
                let burn = feed.pulse(row, throttle);
                let mut tanks = feed.tanks.clone();
                burn.debit(&mut tanks, burn.duration.min(1.));
                let fields = (
                    burn.thrust,
                    burn.flow,
                    burn.axis,
                    burn.duration,
                    burn.usable,
                );
                bincode::serialize(&(fields, &*burn.outputs, &*burn.rates, tanks))
                    .unwrap()
                    .hash(&mut hash);
            }
        }
        bincode::serialize(&feed.forecast(count, 0.5))
            .unwrap()
            .hash(&mut hash);
        let n = craft.count();
        let repeats = (12_000 / n).max(1);
        let id = hash.finish();
        let pulse = |power, label| {
            let mut ns = time(repeats, || black_box(&feed).pulse(count - 1, power));
            series::summarize(name, label, n, id, repeats, &mut ns)
        };
        let [zero, zero95, zero99] = pulse(0., "zero");
        let [burn, burn95, burn99] = pulse(0.8, "pulse");
        let repeats = (repeats / 4).max(1);
        let mut ns = time(repeats, || black_box(&feed).forecast(count, 0.5));
        let [forecast, forecast95, forecast99] =
            series::summarize(name, "forecast", n, id, repeats, &mut ns);
        println!(
            "{name},{n},{id:016x},{zero},{zero95},{zero99},{burn},{burn95},{burn99},{forecast},{forecast95},{forecast99}"
        );
    }
}

#[test]
#[ignore = "release feed scheduling over changing pressures"]
fn routing_pressure_timing() {
    let mut linked = columns(30, false);
    for ring in 0..30 {
        let motor = linked.stack_len() + 2 * ring + 1;
        let mut config = linked.config(motor).unwrap();
        config.engine = Some(EngineDesign {
            pressure_bar: 60 + ring as u16,
            ..EngineDesign::for_part(Engine).unwrap()
        });
        linked.set_config(motor, config).unwrap();
    }

    // Keep the inventories fixed across calls so that a warm-up cannot
    // drain a tank. The curve sample must still follow each new pressure.
    let pressures = [
        1., 0.95, 0.8, 0.5, 0.3, 0.12, 0.01, 0., 0.01, 0.12, 0.3, 0.5, 0.8, 0.95, 1., 5.,
    ];
    println!("case,parts,hash,p50,p95,p99");
    for (name, craft) in [
        ("lander", Craft::decode("KSP7 0 AaBaDa").unwrap()),
        ("kestrel", Craft::default()),
        ("saturn", Craft::lunar()),
        (
            "jet",
            Craft::decode(include_str!("../../../examples/aileron-jet.craft")).unwrap(),
        ),
        ("shared", columns(30, false)),
        ("private", columns(20, true)),
        ("linked", linked.clone()),
        ("restored", linked),
    ] {
        let report = craft.check();
        let row = report.groups.len() - 1;
        let mut feed = report.routing;
        if name == "restored" {
            feed = bincode::deserialize(&bincode::serialize(&feed).unwrap()).unwrap();
        }
        let mut step = |atm| {
            feed.pressure_atm = atm;
            feed.inlet_air = Some(InletAir::still(atm));
            feed.pulse(row, 0.8)
        };
        let mut hash = DefaultHasher::new();
        for atm in pressures {
            let burn = step(atm);
            assert!(burn.flow > 0. || name == "jet");
            bincode::serialize(&(
                burn.thrust,
                burn.flow,
                burn.axis,
                burn.duration,
                burn.usable,
                &*burn.outputs,
                &*burn.rates,
            ))
            .unwrap()
            .hash(&mut hash);
        }
        let id = hash.finish();
        let n = craft.count();
        let repeats = (12_000 / n / pressures.len()).max(1) * pressures.len();
        let mut i = 0;
        let mut ns = time(repeats, || {
            let burn = step(black_box(pressures[i]));
            i = (i + 1) % pressures.len();
            burn
        });
        let [a, b, c] = series::summarize(name, "pressure", n, id, repeats, &mut ns);
        println!("{name},{n},{id:016x},{a},{b},{c}");
    }
}
