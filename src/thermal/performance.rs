//! Opt-in release comparison. Copy this module and its declaration into
//! the reference checkout to compare identical workloads on the same host.
use super::*;
use crate::{
    craft::Craft,
    flight::{EARTH_RADIUS, Flight, Vec3},
    thread_clock::thread_ns,
};
use std::hint::black_box;

fn measure(label: &str, repeats: usize, mut run: impl FnMut()) {
    run();
    let mut ns = [0; 31];
    for t in &mut ns {
        let start = thread_ns();
        for _ in 0..repeats {
            run();
        }
        *t = (thread_ns() - start) / repeats as u64;
    }
    ns.sort_unstable();
    println!("{label} median {} ns p95 {} ns", ns[15], ns[29]);
}

#[test]
#[ignore = "release heat network and live flight timing"]
fn thermal_timing() {
    for n in [16, 500, 2000] {
        let craft = Craft::decode(&format!("KSP7 0 {}", "Ba".repeat(n))).unwrap();
        let report = craft.check();
        let stages = report.stages().unwrap();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        let power: Vec<_> = (0..n).map(|i| 1e5 * (i % 5) as f64).collect();
        measure(&format!("{n} tanks, 1 tick"), 20_000 / n, || {
            black_box(heat.advance(&stages, 0.3, black_box(&power), 1. / 60.));
        });
        assert_eq!(heat.damage(&stages), 0.);
    }
    let mut ascent = Flight::try_new(&Craft::default()).unwrap();
    ascent.set_autopilot(true);
    ascent.launch();
    ascent.step(12.);
    let mut entry = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    entry.launch();
    entry.set_throttle(0.);
    entry.pos = Vec3::Y * (EARTH_RADIUS + 65_000.);
    entry.vel = entry.body.surface_velocity(entry.pos) + Vec3::new(3600., -1250., 0.);
    entry.step(12.);
    for (name, source) in [("Kestrel", ascent), ("Aster", entry)] {
        let mut flight = source.clone();
        measure(&format!("{name}, 60 ticks"), 8, || {
            flight.clone_from(&source);
            for _ in 0..60 {
                flight.step(1. / 60.);
            }
            black_box(&flight);
        });
        assert!(flight.hottest_kelvin() > 288.);
    }
}
