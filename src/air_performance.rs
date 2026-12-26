//! Time the production aerodynamic kernel outside the wind-tunnel cache.
//! Run in release with one test thread. Timings are observations, not gates.
use super::*;
use crate::craft::Craft;
use std::{hint::black_box, time::Instant};

#[test]
#[ignore = "release air-load timing"]
fn aerodynamic_kernel_timing() {
    for (name, craft) in [
        ("Kestrel", Craft::default()),
        (
            "Dove",
            Craft::decode(include_str!("../examples/aileron-jet.craft")).unwrap(),
        ),
        (
            "Section",
            Craft::decode(include_str!("../benchmarks/air/cambered-jet.craft")).unwrap(),
        ),
        (
            "Stress",
            Craft::decode(include_str!("../benchmarks/air/panel-stress.craft")).unwrap(),
        ),
    ] {
        let report = craft.check();
        let frame = Airframe::new(&report);
        let props = frame.properties(&report.stages().unwrap());
        let n = report.instances().len();
        let mut sites = vec![Loads::default(); n];
        let mut watts = vec![0.; n];
        let mut stalled = 0;
        for spin in [false, true] {
            let samples: [_; 256] = std::array::from_fn(|i| {
                let (s, c) = ((i as f64 % 41. - 20.).to_radians()).sin_cos();
                let speed = 300. * [0.18, 0.3, 0.8, 1., 1.05, 1.2, 2., 5.][i % 8];
                Flow {
                    density: 0.41,
                    inverse_sound: 1. / 300.,
                    velocity: Vec3::new(0., c * speed, -s * speed),
                    omega: if spin {
                        Vec3::new(0.14, 0.09, -0.03)
                    } else {
                        Vec3::ZERO
                    },
                    fins: Vec3::new(0.1, (i % 3) as f64 * 0.5 - 0.5, 0.).into(),
                }
            });
            let mut elapsed = [0.; 11];
            let mut sum = 0.;
            for batch in &mut elapsed {
                let start = Instant::now();
                for _ in 0..16 {
                    for flow in &samples {
                        let loads = frame.loads(
                            props,
                            Gear::Stowed,
                            black_box(*flow),
                            Some(Readings {
                                entry: Some(Entry::cold(0.41, 223.)),
                                sites: &mut sites,
                                watts: &mut watts,
                                stalled: &mut stalled,
                            }),
                        );
                        black_box((&sites, &watts, stalled));
                        sum += loads.force.y + loads.torque.x;
                    }
                }
                *batch = start.elapsed().as_nanos() as f64 / 4096.;
            }
            elapsed.sort_by(f64::total_cmp);
            eprintln!(
                "{name} spin={spin} {:.2} ns/sample sum={sum:.5}",
                elapsed[5]
            );
        }
    }
}
