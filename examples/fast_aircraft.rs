//! Fly both VAB examples from the pad using player commands only.
//! Supply a fresh directory to save both input recordings as KMR files.
use astral_explorers::{
    craft::{Craft, Part},
    flight::{AeroProbe, Flight, Hold, Status},
    pilot::{Command, Sticks},
    recording::{Recording, Session, Start},
};
use std::{fs, path::Path};

#[derive(Clone, Copy)]
struct Trial {
    name: &'static str,
    design: &'static str,
    engine: Part,
    inlet: Part,
    early_m: f64,
}

const SHRIKE: Trial = Trial {
    name: "Shrike",
    design: include_str!("shrike-ramjet.craft"),
    engine: Part::LanceRamjet,
    inlet: Part::SpikeInlet,
    early_m: 4500.,
};
const PEREGRINE: Trial = Trial {
    name: "Peregrine",
    design: include_str!("peregrine-scramjet.craft"),
    engine: Part::ArrowScramjet,
    inlet: Part::RampInlet,
    early_m: 14600.,
};

fn slot(f: &Flight, part: Part) -> usize {
    f.display_group()
        .instances
        .iter()
        .position(|p| p.part == part)
        .unwrap()
}

// Exercise the same stock part edit as a player. Leave the air motor and
// all fuel settings alone when swapping just the pair of inlets.
fn exchange(craft: &Craft, from: Part, to: Part) -> Craft {
    let report = craft.check();
    let index = |part| {
        report
            .instances()
            .iter()
            .rfind(|p| p.part == part)
            .unwrap()
            .index
    };
    let inlet = index(from);
    assert_eq!(craft.copies(inlet), 2);
    let mut edited = craft.removed(inlet).unwrap();
    edited
        .attach(to, index(Part::SparFuselage), 0, 0, 2)
        .unwrap();
    edited
}

fn tick(session: &mut Session) -> &Flight {
    assert!(session.run().running());
    session.tick();
    let f = &session.run().sim;
    assert_eq!(f.status, Status::Flying);
    assert_eq!(f.hold(), Hold::Stability);
    assert!(f.has_control());
    assert!(f.stress.utilization < 1. && f.stress.damage == 0.);
    assert_eq!(f.heat_damage(), 0.);
    assert!(f.impact_damage().iter().all(|&x| x == 0));
    f
}

fn restart(s: &Session) -> Session {
    let mut saved = s.checkpoint();
    saved.command(Command::Suspend(true));
    let payload = saved.snapshot().unwrap();
    let mut restored = Session::from_snapshot(&payload).unwrap();
    assert_eq!(restored.snapshot().unwrap(), payload);
    restored.command(Command::Suspend(false));
    restored
}

fn compare(mut a: Session, mut b: Session) {
    a.command(Command::Suspend(true));
    b.command(Command::Suspend(true));
    assert_eq!(a.snapshot().unwrap(), b.snapshot().unwrap());
}

fn launch(craft: Craft, power: f64) -> Session {
    assert_eq!(Craft::decode(&craft.encode()).unwrap(), craft);
    assert_eq!(craft.check().stages().unwrap().len(), 2);
    let mut session = Session::recorded(craft, Start::Pad).unwrap();
    session.command(Command::Hold(Hold::Stability));
    session.command(Command::Throttle(power));
    session.command(Command::Stage);
    session
}

fn separate(s: &mut Session) {
    s.command(Command::Stage);
    assert_eq!(s.run().sim.stages().len(), 1);
    assert_eq!(s.run().sim.throttle, 0.);
}

fn main() {
    let output = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    if let Some(dir) = &output {
        fs::create_dir(dir).unwrap();
    }
    for trial in [SHRIKE, PEREGRINE] {
        fly(trial, output.as_deref());
    }
}

#[test]
fn airbreathers_from_the_pad() {
    for trial in [SHRIKE, PEREGRINE] {
        fly(trial, None);
    }
}

fn negatives(trial: Trial, craft: &Craft, jet: usize) {
    let wrong = if trial.inlet == Part::SpikeInlet {
        Part::RampInlet
    } else {
        Part::SpikeInlet
    };
    for early in [true, false] {
        let candidate = if early {
            craft.clone()
        } else {
            exchange(craft, trial.inlet, wrong)
        };
        let mut flight = launch(
            candidate,
            if early && trial.engine == Part::LanceRamjet {
                0.7
            } else {
                1.
            },
        );
        let booster = slot(&flight.run().sim, Part::NineRutherford);
        let envelope = trial.engine.spec().air_envelope().unwrap();
        loop {
            let f = tick(&mut flight);
            assert_eq!(f.engine_output(jet), 0.);
            assert!(f.time < 45.);
            if (early && f.center_altitude() > trial.early_m)
                || (!early && f.engine_output(booster) == 0.)
            {
                break;
            }
        }
        flight.command(Command::Throttle(0.));
        separate(&mut flight);
        flight.command(Command::Throttle(1.));
        let mass = flight.run().sim.mass();
        let inlet = if early { trial.inlet } else { wrong }
            .spec()
            .air_envelope()
            .unwrap();
        for n in 0..120 {
            let f = tick(&mut flight);
            let mach = f.air_data().unwrap().mach;
            // The inlet can capture air at release. The wrong type is tested
            // while both its own and the engine's maps are open.
            if n < 30 {
                assert!(mach > inlet.min_mach && mach < inlet.max_mach);
                assert!(f.pressure_atm() > inlet.min_atm && f.pressure_atm() < inlet.max_atm);
            }
            assert!(f.pressure_atm() > envelope.min_atm && f.pressure_atm() < envelope.max_atm);
            if early {
                assert!(mach < envelope.min_mach);
            } else {
                assert!(mach > envelope.min_mach && mach < envelope.max_mach);
                assert_eq!(f.part_supply(jet).unwrap().intake, 0.);
            }
            assert_eq!(f.engine_output(jet), 0.);
            assert_eq!(f.mass(), mass);
            assert!(f.throttle == 1. && f.part_supply(jet).unwrap().supplied);
        }
        let condition = if early {
            "early release"
        } else {
            "wrong inlet"
        };
        println!(
            "{} {condition} gave zero thrust and zero fuel use.",
            trial.name
        );
    }
}

fn steering(s: &Session) {
    let initial = s.run().sim.direction();
    let [a, b] = [-1, 1].map(|pitch| {
        let mut test = s.checkpoint();
        test.command(Command::Sticks(
            Sticks {
                pitch,
                ..Default::default()
            }
            .fine_steering(),
        ));
        let mut deflection = 0_f64;
        for i in 0..60 {
            if i == 12 {
                test.command(Command::Sticks(Sticks::default()));
            }
            for surface in tick(&mut test).control_surfaces() {
                deflection = deflection.max(surface.angle.abs());
            }
        }
        assert!(deflection > 0.);
        test.run().sim.direction() - initial
    });
    assert!(a.dot(b) < 0. && a.len() > 0.001 && b.len() > 0.001);
    println!(
        "Fine W/S taps turned the nose {:.2} and {:.2} degrees in opposite directions.",
        angle(a.len()),
        angle(b.len())
    );
}

fn angle(chord: f64) -> f64 {
    2. * (chord * 0.5).asin().to_degrees()
}

// A pilot gets a useful speed gain even with a second to stage and
// another second to reach the throttle. Check this on a separate flight.
fn delayed_handover(mut test: Session, jet: usize) {
    for _ in 0..60 {
        tick(&mut test);
    }
    separate(&mut test);
    for _ in 0..60 {
        tick(&mut test);
    }
    test.command(Command::Throttle(1.));
    let v0 = test.run().sim.air_data().unwrap().speed;
    for _ in 0..180 {
        assert!(tick(&mut test).engine_output(jet) > 0.);
    }
    let gain = test.run().sim.air_data().unwrap().speed - v0;
    assert!(gain > 5.);
    println!("Two-second handover gained {gain:.1} m/s in the next three seconds.");
}

fn fly(trial: Trial, output: Option<&Path>) {
    let craft = Craft::decode(trial.design).unwrap();
    let mut live = launch(craft.clone(), 1.);
    let f = &live.run().sim;
    let booster = slot(f, Part::NineRutherford);
    let jet = slot(f, trial.engine);
    negatives(trial, &craft, jet);

    let mut peak_k = 0_f64;
    let mut peak_load = 0_f64;
    let mut observe = |f: &Flight| {
        for i in 0..f.display_group().instances.len() {
            peak_k = peak_k.max(f.part_heat(i).unwrap().kelvin);
        }
        peak_load = peak_load.max(f.stress.utilization);
    };
    // The lit rocket can push a separated test vehicle. Wait for burnout.
    assert!(f.engine_output(booster) > 0.);
    while live.run().sim.engine_output(booster) > 0. {
        let f = tick(&mut live);
        observe(f);
        assert!(f.time < 45.);
        assert_eq!(f.engine_output(jet), 0.);
    }
    let f = &live.run().sim;
    assert_eq!(f.throttle, 0.);
    println!(
        "{} burnout {:.2} s, {:.0} m, Mach {:.3}",
        trial.name,
        f.time,
        f.center_altitude(),
        f.air_data().unwrap().mach
    );
    delayed_handover(live.checkpoint(), jet);
    for _ in 0..30 {
        observe(tick(&mut live));
    }
    separate(&mut live);
    for _ in 0..24 {
        observe(tick(&mut live));
    }
    live.command(Command::Throttle(1.));
    let f = &live.run().sim;
    assert!(
        !f.display_group()
            .instances
            .iter()
            .any(|p| p.part == Part::NineRutherford)
    );
    assert_eq!(f.engine_output(jet), 0.);
    let air = f.air_data().unwrap();
    let start_speed = air.speed;
    let tank = f
        .display_group()
        .instances
        .iter()
        .rposition(|p| p.part == Part::SparFuselage)
        .unwrap();
    let fuel = f.part_supply(tank).unwrap().amounts[0];
    let start = f.time;
    println!(
        "Throttle at {:.2} s, {:.0} m, Mach {:.3}, {:.4} atm, {:.2} m/s",
        start,
        f.center_altitude(),
        air.mach,
        f.pressure_atm(),
        start_speed
    );

    let mut probe = AeroProbe::default();
    let mut restored: Option<Session> = None;
    let mut top_speed = start_speed;
    let mut peak_n = 0_f64;
    let mut margin = f64::INFINITY;
    let mut cutoff = None;
    for n in 1..=60 * 20 {
        let f = tick(&mut live);
        observe(f);
        let air = f.air_data().unwrap();
        let thrust = f.engine_output(jet);
        let supply = f.part_supply(jet).unwrap();
        assert!(air.incidence.to_degrees() < 1.);
        top_speed = top_speed.max(air.speed);
        peak_n = peak_n.max(thrust);
        if n <= 60 * 8 {
            assert!(thrust > 0. && supply.intake > 0.);
        }
        if (60..=240).contains(&n) {
            let sample = probe.sample(f);
            let drag = sample
                .loads()
                .map(|s| -s.drag.dot(sample.along))
                .sum::<f64>();
            // A full Earth gravity allowance is conservative during the climb.
            margin = margin.min(thrust * air.incidence.cos() - drag - 9.81 * f.mass());
        }
        if thrust == 0. {
            let remaining = f.part_supply(tank).unwrap().amounts[0];
            let (epoch, mass, _) = *cutoff.get_or_insert((f.time, remaining, f.center_altitude()));
            assert!(
                f.pressure_atm() < trial.engine.spec().air_envelope().unwrap().min_atm + 0.0001
            );
            assert_eq!(remaining, mass);
            if f.time - epoch >= 1. {
                assert!(!f.under_thrust());
            }
        } else {
            assert!(cutoff.is_none());
        }
        if n == 3 {
            let response = f.engine_response(jet).unwrap();
            assert!(response > 0. && response < 1.);
            restored = Some(restart(&live));
        } else if let Some(s) = &mut restored {
            tick(s);
        }
        if n == 60 {
            steering(&live);
        }
    }
    let f = &live.run().sim;
    let (stop, mass, altitude) = cutoff.unwrap();
    assert!(f.time - stop > 1. && mass < fuel && margin > 0. && top_speed > start_speed + 20.);
    assert!(mass > 0.);
    println!("Flameout at {altitude:.0} m with {mass:.2} kg of liquid fuel left.");
    println!(
        "Peak {:.2} kN, minimum excess {:.2} kN from 1 to 4 s, top {:.2} m/s, {:.2} kg used, {:.2} s powered. Peak {peak_k:.1} K, {:.1}% yield.",
        peak_n / 1000.,
        margin / 1000.,
        top_speed,
        fuel - mass,
        stop - start,
        100. * peak_load
    );
    compare(live.checkpoint(), restored.unwrap());

    let mut bytes = live.recording().unwrap().encode().unwrap();
    if let Some(output) = output {
        let path = output.join(format!("{}.kmr", trial.name));
        fs::write(&path, &bytes).unwrap();
        bytes = fs::read(path).unwrap();
    }
    compare(live, Recording::decode(&bytes).unwrap().resume().unwrap());
    println!("Checkpoint and replay matched.");
}
