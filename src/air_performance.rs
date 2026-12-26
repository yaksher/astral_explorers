//! Time the production aerodynamic kernel outside the wind-tunnel cache.
//! Run in release with one test thread. Timings are observations, not gates.
use super::*;
use crate::craft::Craft;
use std::{hint::black_box, time::Instant};

fn sweep(spin: bool) -> [Flow; 256] {
    std::array::from_fn(|i| {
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
    })
}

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
            let samples = sweep(spin);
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

/// Time the two consumers in flight separately. Force-only Runge-Kutta
/// stages must actually discard the torque, which a combined timer hides.
#[test]
#[ignore = "release flight load timing"]
fn flight_air_load_timing() {
    use crate::{craft::structure::Structure, thermal::Thermal, thread_clock::thread_ns};
    fn measure(name: &str, spin: bool, mut sample: impl FnMut(Flow) -> f64) {
        let flows = sweep(spin);
        let mut elapsed = [0; 7];
        let mut sum = 0.;
        for batch in &mut elapsed {
            let start = thread_ns();
            for _ in 0..8 {
                for &flow in &flows {
                    sum += sample(black_box(flow));
                }
            }
            *batch = thread_ns() - start;
        }
        elapsed.sort_unstable();
        let ns = elapsed[3] as f64 / (8 * flows.len()) as f64;
        eprintln!("{name} spin={spin} {ns:.2} ns/sample sum={sum:.17}");
    }
    for (name, craft) in [
        ("Kestrel", Craft::default()),
        (
            "Spear",
            Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap(),
        ),
        (
            "Dove",
            Craft::decode(include_str!("../examples/aileron-jet.craft")).unwrap(),
        ),
        (
            "Stress",
            Craft::decode(include_str!("../benchmarks/air/panel-stress.craft")).unwrap(),
        ),
    ] {
        let report = craft.check();
        let frame = Airframe::new(&report);
        let props = frame.properties(&report.stages().unwrap());
        let heat = Thermal::new(&report, &Structure::new(&craft, &report));
        let n = report.instances().len();
        let mut sites = vec![Loads::default(); n];
        let mut watts = vec![0.; n];
        let mut zones = vec![[0.; 8]; n];
        for spin in [false, true] {
            measure(&format!("Force{name}"), spin, |flow| {
                let force = frame.loads(props, Gear::Stowed, flow, None).force;
                black_box(force).y
            });
            measure(&format!("Live{name}"), spin, |flow| {
                let mut stalled = 0;
                zones.fill([0.; 8]);
                let entry = Entry::new(&heat, props, flow.density, 223.).resolve(&mut zones);
                let loads = frame.loads(
                    props,
                    Gear::Stowed,
                    flow,
                    Some(Readings {
                        entry: Some(entry),
                        sites: &mut sites,
                        watts: &mut watts,
                        stalled: &mut stalled,
                    }),
                );
                black_box((&sites, &watts, &zones, stalled, loads));
                loads.force.y + loads.torque.x
            });
        }
    }
}
