use super::*;
use crate::thread_clock::thread_ns;
use std::hint::black_box;

#[test]
#[ignore = "run in release mode with --ignored --nocapture"]
fn airfoil_search_timing() {
    let wing = Wing::for_preset(Part::Wing).unwrap();
    for (low, high) in [(4, 10), (12, 18), (24, 40), (1, 100)] {
        let click = || {
            black_box(search(
                black_box(wing),
                black_box(Airfoil::CAMBERED),
                black_box(Target {
                    low,
                    high,
                    angle: 8,
                }),
            ))
        };
        for _ in 0..5 {
            click();
        }
        let mut samples = [0_u64; 41];
        for sample in &mut samples {
            let start = thread_ns();
            click();
            *sample = thread_ns() - start;
        }
        samples.sort_unstable();
        eprintln!(
            "Mach {:.2}–{:.2}, 4°: median {:.3} ms, p95 {:.3} ms per click",
            low as f64 * 0.05,
            high as f64 * 0.05,
            samples[20] as f64 / 1e6,
            samples[38] as f64 / 1e6
        );
    }
}
