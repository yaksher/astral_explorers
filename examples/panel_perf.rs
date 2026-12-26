//! Frozen wind-tunnel workload. Copy this unchanged into the baseline checkout.
//! cargo run --release --locked --no-default-features --example panel_perf [-- plane.craft [--roll]]
use astral_explorers::{
    craft::Craft,
    flight::wind::{Tunnel, Wind},
};
use std::{env, fs, hint::black_box, time::Instant};

fn main() {
    let craft = env::args_os().nth(1).map_or_else(Craft::default, |p| {
        Craft::decode(&fs::read_to_string(p).unwrap()).unwrap()
    });
    let roll = env::args_os().nth(2).is_some_and(|s| s == "--roll");
    let report = craft.check();
    let row = report.groups.len() - 1;
    let mut tunnel = Tunnel::new(&report).unwrap();
    let samples: Vec<_> = (0..1024)
        .map(|i| Wind {
            mach: [0.18, 0.3, 0.8, 1.05, 1.2, 2., 3., 5.][i % 8],
            incidence: (((i * 23 % 53) as f64) - 24.).to_radians(),
            roll: [0., std::f64::consts::FRAC_PI_4, std::f64::consts::FRAC_PI_2][i % 3],
            control: [-0.75, 0., 0.75][(i / 8) % 3],
            roll_control: if roll {
                [-0.75, 0., 0.75][(i / 24) % 3]
            } else {
                0.
            },
            altitude: 10.,
            ..Wind::default()
        })
        .collect();
    for batch in 0..22 {
        let start = Instant::now();
        let mut sum = 0.;
        for _ in 0..16 {
            for w in &samples {
                let r = tunnel.sample(row, black_box(*w)).unwrap();
                sum += r.lift + r.drag + r.pitch;
            }
        }
        if batch > 0 {
            println!(
                "{:.2} {:.4}",
                start.elapsed().as_nanos() as f64 / 16384.,
                black_box(sum)
            );
        }
    }
}
