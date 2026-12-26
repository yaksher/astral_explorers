//! Compare a stream of deformed flight geometries to fresh airframes.
//! Include the pose calculation and the first live load in the timing.
use super::{Deflection, Gear, PartPose, Vec3, contact::Hull};
use crate::{
    airframe::{Airframe, Entry, Flow, Loads, Properties, Readings},
    craft::{Craft, Report, structure::Structure},
    series,
    thermal::{Thermal, Zones},
    thread_clock::thread_ns,
};
use std::{
    fmt::Write,
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
};

fn vehicles() -> [(&'static str, Craft); 4] {
    let mut bank = format!("KSP7 0 Aa{}Ha", "Fa".repeat(30));
    for host in 1..=30 {
        write!(bank, " {host},0,0,8,0,0,BaDa").unwrap();
    }
    [
        (
            "arm",
            Craft::decode(include_str!("../examples/inspection-arm.craft")).unwrap(),
        ),
        ("kestrel", Craft::default()),
        (
            "wings",
            Craft::decode(include_str!("../benchmarks/air/panel-stress.craft")).unwrap(),
        ),
        ("columns", Craft::decode(&bank).unwrap()),
    ]
}

struct Assembly {
    hull: Hull,
    air: Airframe,
    row: usize,
    fuel: Vec<f64>,
    heat: Thermal,
}

#[derive(serde::Serialize)]
struct Sample {
    sites: Vec<Loads>,
    watts: Vec<f64>,
    zones: Vec<Zones>,
    stalled: u8,
}

impl Sample {
    fn new(n: usize) -> Self {
        Self {
            sites: vec![Loads::default(); n],
            watts: vec![0.; n],
            zones: vec![[0.; 8]; n],
            stalled: 0,
        }
    }
}

impl Assembly {
    fn new(craft: &Craft, report: &Report) -> Self {
        let group = report.groups.last().unwrap();
        Self {
            hull: Hull::new(&group.instances),
            air: Airframe::new(report),
            row: report.groups.len() - 1,
            fuel: group.stage.loads.clone(),
            heat: Thermal::new(report, &Structure::new(craft, report)),
        }
    }

    fn refresh(&mut self, flex: &[Deflection], rig: &[PartPose]) {
        self.hull
            .update_geometry(flex, rig, &mut self.air, self.row);
    }

    fn sample(&self, out: &mut Sample, speed: f64) -> (Properties, Loads) {
        let props = self.air.moments(self.row, self.fuel.iter().copied());
        let flow = Flow {
            velocity: Vec3::new(0.06, 1., -0.04) * speed,
            omega: Vec3::new(0.031, 0.007, -0.026),
            inverse_sound: 1. / 300.,
            density: 0.41,
            fins: Vec3::ZERO.into(),
        };
        out.stalled = 0;
        out.zones.fill([0.; 8]);
        let total = self.air.loads(
            props,
            Gear::Stowed,
            flow,
            Some(Readings {
                entry: Some(
                    Entry::new(&self.heat, props, flow.density, 223.).resolve(&mut out.zones),
                ),
                sites: &mut out.sites,
                watts: &mut out.watts,
                stalled: &mut out.stalled,
            }),
        );
        (props, total)
    }
}

// The displacement is prescribed, independent of the pressure it generates.
// Alternate through the seal tolerance. Every moving member changes each step.
fn motion(n: usize, first: usize, count: usize, amplitude: f64) -> Vec<Deflection> {
    let mut flex = vec![Deflection::default(); n];
    for (i, d) in flex[first..first + count].iter_mut().enumerate() {
        let scale = if i % 2 == 0 { amplitude } else { -amplitude };
        d.translation = Vec3::new(0.002, 0.0004, -0.001) * scale;
        d.rotation = Vec3::new(0.0003, 0., 0.0002) * scale;
    }
    flex
}

#[test]
fn t07_moving_seams_match_full_refresh_through_recovery() {
    for (name, craft) in vehicles() {
        let report = craft.check();
        let mut live = Assembly::new(&craft, &report);
        let n = live.fuel.len();
        let mut rig = vec![PartPose::IDENTITY; n];
        let mut sample = Sample::new(n);
        let mut control = Sample::new(n);
        let mut step = 0;
        let mut compare = |flex: &[Deflection], rig: &[PartPose]| {
            step += 1;
            live.refresh(flex, rig);
            // Restore all baked connections on a new frame. Move every site
            // and recompute every shoulder even if the input pose repeated.
            let mut fresh = Airframe::new(&report);
            live.hull.update_sites(&mut fresh, live.row);
            let bytes = |air: &Airframe| bincode::serialize(air).unwrap();
            assert!(
                bytes(&live.air) == bytes(&fresh),
                "{name} geometry at {step}"
            );
            for speed in [90., 315., -600., 1500.] {
                let actual = live.sample(&mut sample, speed);
                std::mem::swap(&mut live.air, &mut fresh);
                let expected = live.sample(&mut control, speed);
                std::mem::swap(&mut live.air, &mut fresh);
                assert!(
                    bincode::serialize(&(actual, &sample)).unwrap()
                        == bincode::serialize(&(expected, &control)).unwrap(),
                    "{name} loads at {step}, {speed} m/s"
                );
            }
        };
        let mut flex = motion(n, 0, n, 0.05);
        compare(&flex, &[]);
        for id in [n - 1, n / 2, 0, 1, 63.min(n - 1), 64.min(n - 1)] {
            // Move a second seam while the first still has a shoulder.
            flex[id] = motion(1, 0, 1, 2.)[0];
            compare(&flex, &[]);
        }
        compare(&flex, &[]);
        for count in [n, n / 2, 1, 0] {
            compare(&motion(n, 0, count, -1.), &[]);
        }
        for angle in [0.002, 0.04, 0.04, -0.04, 0.] {
            rig[n / 2] = PartPose::IDENTITY.rotated_about(Vec3::Y, Vec3::Z, angle);
            compare(&flex, &rig);
        }
        compare(&vec![Deflection::default(); n], &[]);
    }
}

type Input = (Vec<Deflection>, Vec<PartPose>);

fn measure(name: &str, case: &str, model: &mut Assembly, inputs: &[Input], repeats: usize) {
    let n = model.fuel.len();
    let mut out = Sample::new(n);
    let mut hash = DefaultHasher::new();
    for (flex, rig) in inputs {
        model.refresh(flex, rig);
        let load = model.sample(&mut out, 315.);
        bincode::serialize(&(flex, rig, &model.hull, &model.air, load, &out))
            .unwrap()
            .hash(&mut hash);
    }
    let batch = repeats * inputs.len();
    let mut times = [0; 101];
    let mut run = || {
        for _ in 0..repeats {
            for (flex, rig) in black_box(inputs) {
                model.refresh(flex, rig);
                black_box(model.sample(&mut out, 315.));
                black_box(&out);
            }
        }
    };
    run();
    for ns in &mut times {
        let start = thread_ns();
        run();
        *ns = (thread_ns() - start) / batch as u64;
    }
    let id = hash.finish();
    let [p50, p95, p99] = series::summarize(name, case, n, id, batch, &mut times);
    eprintln!("{name} {case} {n} {id:016x} {p50} {p95} {p99}");
}

// Freeze the structural inputs at actual tick boundaries. Replay them
// against the same fuel, flow and heating conditions as prescribed bends.
// The flight used to collect the inputs is outside the timed interval.
fn trajectory(craft: &Craft, arm: bool) -> Vec<Input> {
    use crate::{
        flight::Body,
        pilot::Command,
        recording::{Session, Start},
    };
    let start = if arm {
        Start::Orbit(Body::Earth)
    } else {
        Start::Pad
    };
    let mut session = Session::recorded(craft.clone(), start).unwrap();
    if arm {
        for (id, value) in [(1, 100), (2, 100), (3, 48)] {
            session.command(Command::Joint {
                id,
                goal: Some(value),
            });
        }
    } else {
        session.command(Command::Throttle(1.));
        session.command(Command::Stage);
    }
    (0..600)
        .map(|_| {
            session.tick();
            let frame = &session.run().sim.structure;
            (frame.poses().to_vec(), frame.rig.clone())
        })
        .collect()
}

#[test]
#[ignore = "release exposure refresh and first load timing"]
fn flight_exposure_refresh_timing() {
    for (name, craft) in vehicles() {
        let report = craft.check();
        let mut model = Assembly::new(&craft, &report);
        let n = model.fuel.len();
        for (case, first, count) in [
            ("held", 0, 1),
            ("sparse", n / 2, 1),
            ("half", 0, n / 2),
            ("dense", 0, n),
        ] {
            let inputs = [0.15, 1., -1., -0.15].map(|a| {
                let amplitude = if case == "held" { 1. } else { a };
                (motion(n, first, count, amplitude), vec![])
            });
            measure(name, case, &mut model, &inputs, (640 / n).max(1));
        }
        if name == "arm" {
            let steps = trajectory(&craft, true);
            assert!(steps[0].1 != steps[179].1);
            assert!(steps[420..].windows(2).all(|v| v[0] == v[1]));
            measure(name, "drive", &mut model, &steps[..180], 1);
            measure(name, "braked", &mut model, &steps[420..], 1);
        } else if name == "kestrel" {
            let steps = trajectory(&craft, false);
            assert!(steps[0].0 != steps[179].0);
            measure(name, "launch", &mut model, &steps[..180], 1);
        }
    }
}
