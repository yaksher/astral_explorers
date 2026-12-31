//! Diagnostic inserted in the 281eab45 archive by instrument.py.
use super::*;
use crate::{
    airframe::Hinges,
    pilot::{Command, Sticks},
    recording::{Session, Start},
};
use std::cell::{Cell, RefCell};

thread_local! {
    pub(super) static MODE: Cell<u8> = const { Cell::new(0) };
    pub(super) static BOUND: Cell<bool> = const { Cell::new(false) };
    static COUNTS: Cell<[usize;4]> = const { Cell::new([0;4]) };
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static NOW: Cell<Sample> = Cell::default();
    static RECORDS: RefCell<Vec<Sample>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn count(height: bool) {
    let mut counters = COUNTS.get();
    counters[usize::from(BOUND.get()) * 2 + usize::from(height)] += 1;
    COUNTS.set(counters);
}

#[derive(Copy, Clone, Debug, Default)]
struct Sample {
    dt: f64,
    motor: f64,
    elapsed: f64,
    at: f64,
    retry: bool,
    ramp: bool,
    axes: Vec3,
    command: Vec3,
    requested: Vec3,
    force: Vec3,
    moment: Vec3,
    drive_moment: Vec3,
    wheel: Vec3,
    slot: usize,
    initial: f64,
    target: f64,
    sampled: f64,
    commit: f64,
    flow: f64,
    spent: f64,
    thrust: f64,
    drive: f64,
    end_drive: f64,
    goal: f64,
    omega: f64,
    pitch: f64,
}

pub(super) fn load(
    dt: f64,
    command: Vec3,
    requested: Vec3,
    force: Vec3,
    moment: Vec3,
    drive_moment: Vec3,
    wheel: Vec3,
) {
    if ACTIVE.get() {
        NOW.set(Sample {
            dt,
            command,
            requested,
            force,
            moment,
            drive_moment,
            wheel,
            ..Default::default()
        });
    }
}

pub(super) fn sample(
    f: &Flight,
    row: usize,
    center: Vec3,
    hinges: Hinges,
    motor: f64,
    p: &Pulse,
    retry: bool,
) {
    if !ACTIVE.get() {
        return;
    }
    let mut s = NOW.get();
    s.at = f.time;
    s.axes = f.attitude.axes;
    s.motor = motor;
    s.thrust = p.thrust;
    s.flow = p.flow;
    s.ramp = p.ramping;
    s.retry = retry;
    s.drive = f.engine_response(5).unwrap();
    s.goal = p.drives.first().map_or(0., |v| v.1);
    let surface = |command| f.airframe.control_surfaces(row, center, command);
    let selected = surface(hinges.command.into())
        .max_by(|a, b| a.angle.abs().total_cmp(&b.angle.abs()))
        .unwrap();
    s.slot = selected.slot;
    s.target = selected.angle.to_degrees();
    let angle = |h| {
        surface(h)
            .find(|x| x.slot == s.slot)
            .unwrap()
            .angle
            .to_degrees()
    };
    s.initial = angle(Default::default());
    s.sampled = angle(hinges);
    NOW.set(s);
}

pub(super) fn log(f: &Flight, elapsed: f64, spent: f64) {
    if !ACTIVE.get() {
        return;
    }
    let mut s = NOW.get();
    s.elapsed = elapsed;
    s.spent = spent;
    s.commit = f
        .control_surfaces()
        .find(|p| p.slot == s.slot)
        .unwrap()
        .angle
        .to_degrees();
    s.end_drive = f.layout.routing.response(5, f.time + elapsed).unwrap();
    s.omega = f.angular_velocity().x;
    s.pitch = pitch(f);
    RECORDS.with_borrow_mut(|v| v.push(s));
}

fn pitch(f: &Flight) -> f64 {
    f.direction().dot(f.up()).asin().to_degrees()
}

fn start() -> Session {
    let c = Craft::decode(include_str!("../../examples/sonic-jet.craft")).unwrap();
    flight(c)
}
fn flight(c: Craft) -> Session {
    let mut s = Session::recorded(c, Start::Runway).unwrap();
    s.command(Command::Hold(Hold::Stability));
    s.command(Command::Throttle(1.));
    s
}

fn display(f: &Flight, case: &str) {
    println!(
        "END,{},{case},{:.12},{:.9},{:.9},{:.9},{:.12},{:.12},{:.12},{:.12},{:.12},{:.12},{:?},{}",
        MODE.get(),
        f.time,
        f.air_data().unwrap().speed,
        f.altitude(),
        pitch(f),
        f.angular_velocity().x,
        f.engine_response(5).unwrap_or(0.),
        f.mass(),
        f.propellants(3).unwrap()[0],
        f.electricity().charge,
        f.stress.utilization,
        f.status,
        f.parts_lost
    );
}

fn trace(case: &str) -> Vec<Sample> {
    ACTIVE.set(false);
    let list = RECORDS.take();
    for s in &list {
        println!(
            "ROW,{},{case},{:.12},{},{},{:.12},{:.12},{:.12},{:.9},{:.9},{:.9},{},{:.10},{:.10},{:.10},{:.10},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{:.12},{:.12},{:.15},{:.15},{:.15},{:.12},{:.12}",
            MODE.get(),
            s.at,
            u8::from(s.retry),
            u8::from(s.ramp),
            s.motor,
            s.dt,
            s.elapsed,
            s.axes.x,
            s.command.x,
            s.requested.x,
            s.slot,
            s.initial,
            s.target,
            s.sampled,
            s.commit,
            s.force.y,
            s.force.z,
            s.moment.x,
            s.drive_moment.x,
            s.wheel.x,
            s.command.y,
            s.command.z,
            s.thrust,
            s.flow,
            s.spent,
            s.drive,
            s.end_drive,
            s.omega,
            s.pitch
        );
    }
    list
}

fn run(mut f: Flight, case: &str, split: bool) -> (Flight, Vec<Sample>) {
    COUNTS.set([0; 4]);
    let before = f.propellants(3).unwrap()[0];
    let end = f.time + CONTROL_DT;
    ACTIVE.set(true);
    if split {
        f.step_to(f.time + CONTROL_DT / 2.);
    }
    f.step_to(end);
    let list = trace(case);
    let mut total = 0.;
    for p in &list {
        total += p.spent;
        assert!((p.spent - p.flow * p.elapsed).abs() < 1e-10);
        if p.elapsed == 0. {
            assert_eq!(p.initial, p.commit);
            assert_eq!(p.drive, p.end_drive);
            continue;
        }
        let (rise, fall) = Part::Spear.spec().air_response().unwrap();
        let tau = if p.drive > p.goal { fall } else { rise };
        assert!(
            (p.goal + (p.drive - p.goal) * (-p.elapsed / tau).exp() - p.end_drive).abs() < 1e-11
        );
        assert!((p.commit - p.initial).abs() <= 360. * p.elapsed + 1e-9);
    }
    display(&f, case);
    println!("BOUNDS,{},{case},{:?}", MODE.get(), COUNTS.get());
    assert!((before - f.propellants(3).unwrap()[0] - total).abs() < 1e-9);
    (f, list)
}

fn over(seed: &Flight, drive: f64, command: f64) -> Flight {
    let mut f = seed.clone();
    let props = f.airframe.properties(&f.stages);
    f.airframe.advance_surfaces(props, Vec3::ZERO.into());
    f.set_sas(false);
    f.steer(command, 0., 0.);
    let mut p = f.layout.routing.live(0, f.valves(), 1., f.time, CONTROL_DT);
    assert_eq!(p.drives.len(), 1);
    assert_eq!(p.drives[0].0, 5);
    p.drives[0].1 = drive;
    f.layout.routing.rotate(&p, f.time - 100., 100.);
    assert!((f.engine_response(5).unwrap() - drive).abs() < 1e-14);
    f
}

#[test]
fn ramp_hinge_edge() {
    let mut real = start();
    for _ in 0..187 {
        real.tick();
    }
    let strip = real.run().sim.clone();
    let mut seed = strip.clone();
    display(&seed, "pre187");
    seed.pos = seed.pos + seed.up() * 0.5;
    seed.refresh_pressure();
    let mut p = seed.clone();
    let target = p.motor_pulse(0, true, CONTROL_DT).0.drives[0].1;
    println!("GOAL,{target}");
    for mode in [0, 2] {
        MODE.set(mode);
        for (name, gap) in [
            ("steady", 0.),
            ("below", 0.99e-10),
            ("above", 1.02e-10),
            ("cold", target),
        ] {
            let f = over(&seed, target - gap, 1.);
            let (out, samples) = run(f.clone(), name, false);
            let first = samples.iter().find(|x| x.elapsed > 0.).unwrap();
            assert!(first.target.abs() > 6.);
            assert!((first.elapsed - CONTROL_DT * 0.5).abs() < 1e-10);
            assert_eq!(samples[0].ramp, matches!(name, "above" | "cold"));
            let (split, _) = run(f.clone(), &format!("{name}-split"), true);
            println!(
                "SPLIT,{mode},{name},{:.12},{:.12},{:.12}",
                (out.vel - split.vel).len(),
                (out.angular_velocity() - split.angular_velocity()).len(),
                out.mass() - split.mass()
            );
            if mode == 2 {
                assert!((first.sampled - first.commit).abs() < 1e-10);
                assert!((out.vel - split.vel).len() < 1e-9);
                assert!((out.angular_velocity() - split.angular_velocity()).len() < 1e-9);
            }
            let restored = bincode::deserialize(&bincode::serialize(&f).unwrap()).unwrap();
            let (restored, _) = run(restored, &format!("{name}-restore"), false);
            assert_eq!(restored.vel, out.vel);
            assert_eq!(restored.angular_velocity(), out.angular_velocity());
            assert_eq!(restored.mass(), out.mass());
        }
        controls(&seed, &strip);
        run(over(&seed, target, 0.05), "small", false);
        run(over(&seed, target - 1.02e-10, 0.05), "small-above", false);
    }
}

#[test]
fn ramp_hinge_spear() {
    for mode in [0, 2] {
        MODE.set(mode);
        for (turn, release) in [(187, 252), (250, 313)] {
            let mut s = start();
            for i in 0..(turn + 120) {
                if i == turn {
                    s.command(Command::Sticks(Sticks {
                        pitch: 1,
                        ..Default::default()
                    }));
                }
                if i == release {
                    s.command(Command::Sticks(Default::default()));
                }
                if i == turn || i == release {
                    ACTIVE.set(true);
                }
                s.tick();
                if ACTIVE.get() {
                    trace(&format!("turn{turn}-at{i}"));
                }
                if [
                    0,
                    119,
                    turn - 1,
                    turn,
                    turn + 1,
                    turn + 59,
                    release,
                    turn + 119,
                ]
                .contains(&i)
                {
                    display(&s.run().sim, &format!("turn{turn}-tick{}", i + 1));
                }
            }
        }
    }
}

fn controls(seed: &Flight, strip: &Flight) {
    for (name, drive) in [("below", 1. - 0.99e-10), ("above", 1. - 1.02e-10)] {
        let mut mixed = over(seed, drive, 1.);
        mixed.steer(0.85, 0.4, 0.3);
        let (f, _) = run(mixed, &format!("mixed-{name}"), false);
        assert_eq!(f.attitude.axes, Vec3::new(0.85, 0.3, -0.4));
        let runway = over(strip, drive, 1.);
        run(runway, &format!("wheels-{name}"), false);
        let mut loaded = over(seed, drive, 1.);
        loaded.toggle_gear();
        assert!(loaded.gear.requested());
        // Keep the deployed geometry but seed a jack at half its free rate.
        loaded
            .gear_groups
            .map(&mut loaded.gear, |g| g.with_speed(0.5));
        assert!(loaded.gear.under_load());
        let (_, rows) = run(loaded, &format!("loaded-{name}"), false);
        let r = rows.iter().find(|r| r.elapsed > 0.).unwrap();
        assert!((r.elapsed - 1. / 480.).abs() < 1e-10);
        if MODE.get() == 2 {
            assert!((r.sampled.abs() - 0.75).abs() < 1e-9);
        }
        let mut high = over(seed, drive, 1.);
        high.pos = high.pos + high.up() * 12000.;
        high.refresh_pressure();
        let (_, rows) = run(high, &format!("high-{name}"), false);
        assert!((rows[0].elapsed - CONTROL_DT).abs() < 1e-9);
    }
    let mut cut = over(seed, 1., 1.);
    let (burn, _) = cut.motor_pulse(0, false, 0.006);
    cut.layout.routing.consume(&burn, burn.duration - 0.006);
    cut.layout.routing.update(0, &mut cut.stages[0]);
    cut.refresh_pressure();
    let (out, steps) = run(cut.clone(), "last-lf", false);
    assert!((steps[0].elapsed - 0.006).abs() < 1e-9);
    assert!(out.propellants(3).unwrap()[0] < 1e-9 && out.engine_output(5) == 0.);
    let (restored, _) = run(
        bincode::deserialize(&bincode::serialize(&cut).unwrap()).unwrap(),
        "last-lf-restore",
        false,
    );
    assert_eq!(out.vel, restored.vel);
    assert_eq!(out.angular_velocity(), restored.angular_velocity());
    let mut coast = over(seed, 1., 1.);
    coast.set_throttle(0.);
    let (idle, _) = run(coast, "hot-X", false);
    assert_eq!(idle.engine_output(5), 0.);
    assert!(idle.engine_response(5).unwrap() < 1.);
    let mut rest = start().run().sim.clone();
    rest.set_throttle(0.);
    rest.steer(1., 0., 0.);
    run(rest, "rest", false);
    let mut rest = start().run().sim.clone();
    rest.steer(1., 0., 0.);
    run(rest, "cold-from-rest", false);
    let mut terrain = over(seed, 1., 1.);
    terrain.pos = terrain.pos + terrain.up() * 1000.;
    terrain.refresh_pressure();
    run(terrain, "terrain", false);
}

#[test]
fn ramp_hinge_unchanged() {
    let mut plain = Craft::empty();
    for p in [Part::Capsule, Part::Tank, Part::Engine] {
        plain.insert(p, plain.stack_len()).unwrap();
    }
    let mut bare = Craft::empty();
    for p in [Part::Capsule, Part::Fuselage, Part::HF120] {
        bare.insert(p, bare.stack_len()).unwrap();
    }
    let mut dry = Craft::empty();
    dry.insert(Part::Capsule, 0).unwrap();
    let mut cut = Craft::decode(include_str!("../../examples/sonic-jet.craft")).unwrap();
    cut.insert(Part::StackSeparator, 5).unwrap();
    for (name, craft) in [
        ("rocket", plain),
        ("no-panel", bare),
        ("unpowered", dry),
        ("separated", cut),
    ] {
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.ground.release();
        f.pos = Vec3::Y * (EARTH_RADIUS + 30.);
        f.vel = f.body.surface_velocity(f.pos) + f.direction() * 64.;
        f.refresh_pressure();
        if name == "separated" {
            assert!(f.decouple(5));
            assert!(
                !f.display_group()
                    .instances
                    .iter()
                    .any(|p| p.part.spec().airbreathing)
            );
            assert!(f.airframe.has_panels(f.stages.len() - 1));
        }
        f.steer(1., 0., 0.);
        f.set_throttle(1.);
        if name == "no-panel" {
            let mut p = f.motor_pulse(0, false, CONTROL_DT).0;
            assert_eq!(p.drives.len(), 1);
            p.drives[0].1 = 1.;
            f.layout.routing.rotate(&p, -100., 100.);
        }
        let mut expected = None;
        for mode in [0, 2] {
            MODE.set(mode);
            COUNTS.set([0; 4]);
            let mut actual = f.clone();
            actual.step(CONTROL_DT);
            println!(
                "CHECK,{mode},{name},{:?},{},{}",
                COUNTS.get(),
                actual.time,
                actual.thrust_delta_v.len()
            );
            assert_eq!(COUNTS.get()[2], 0);
            let bytes = bincode::serialize(&actual).unwrap();
            if let Some(ref baseline) = expected {
                assert!(baseline == &bytes, "{name}");
            }
            expected = Some(bytes);
        }
    }
}

#[test]
fn ramp_hinge_departures() {
    let stock = include_str!("../../examples/sonic-jet.craft");
    let weighted = stock.trim().replacen("KSP19", "KSP22", 1).replacen(
        ';',
        " 3,0,0,m2,0,0,~0321a,570,1000,760,6000,0,8000;",
        1,
    );
    for (frame, design) in [("stock", stock), ("weighted", &weighted)] {
        for (turn, release, gear, cycle, stop) in [
            (187, 252, 336, 504, 660),
            (187, 252, 336, 0, 1350),
            (250, 315, 399, 567, 711),
            (250, 315, 399, 0, 711),
        ] {
            let label = format!("{frame}-{turn}-{cycle}");
            let mut base = None;
            let mut samples = Vec::new();
            for mode in [0, 2] {
                MODE.set(mode);
                COUNTS.set([0; 4]);
                let mut s = flight(Craft::decode(design).unwrap());
                let mut first = None;
                for i in 0..stop {
                    if i == turn {
                        s.command(Command::Sticks(Sticks {
                            pitch: 1,
                            ..Default::default()
                        }));
                    }
                    if i == release {
                        s.command(Command::Sticks(Default::default()));
                    }
                    if i == gear || (i != 0 && i == cycle) {
                        s.command(Command::Gear);
                    }
                    s.tick();
                    let f = &s.run().sim;
                    let state = (
                        f.pos,
                        f.vel,
                        f.angular_velocity(),
                        f.direction(),
                        f.mass(),
                        f.electricity().charge,
                        f.engine_response(5),
                        f.gear(),
                        f.status,
                        f.parts_lost,
                    );
                    if mode == 0 {
                        samples.push(state);
                    } else if samples.get(i) != Some(&state) {
                        first.get_or_insert(i + 1);
                    }
                    if i == 599 || i == turn + 119 {
                        display(f, &format!("{label}-{}", i + 1));
                    }
                    if f.parts_lost > 0 || f.status == Status::Crashed {
                        break;
                    }
                }
                let f = &s.run().sim;
                let bytes = bincode::serialize(f).unwrap();
                let same = mode == 0 || base.as_ref() == Some(&bytes);
                println!(
                    "FLIGHT,{mode},{label},{},{:?},{:.8},{:.8},{:?},{same},{:?}",
                    s.recording().unwrap().ticks(),
                    f.status,
                    f.altitude(),
                    pitch(f),
                    first,
                    COUNTS.get()
                );
                if mode == 0 {
                    base = Some(bytes);
                }
            }
        }
    }
}
