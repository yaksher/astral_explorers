//! A leaking radial tank moves the reference point for the next inlet
//! sample. The duct draws from a separate, higher-priority fuselage.
use super::*;

fn spinning(release: bool, mach: f64) -> Flight {
    let mut c = Craft::empty();
    for part in [
        Part::SwiftCockpit,
        Part::StackSeparator,
        Part::SparFuselage,
        Part::DartRamjet,
    ] {
        c.insert(part, c.stack_len()).unwrap();
    }
    c.attach(Part::ConeInlet, 2, 90, 0, 2).unwrap();
    c.attach(Part::Tank, 2, 0, 0, 1).unwrap();
    let mut cfg = c.config(2).unwrap();
    cfg.priority = 5;
    c.set_config(2, cfg).unwrap();
    let mut f = Flight::try_new(&c).unwrap();
    f.set_autopilot(false);
    f.launch();
    f.ground.release();
    f.set_sas(false);
    f.pos = Vec3::Y * (EARTH_RADIUS + 5000.);
    f.vel = f.body.surface_velocity(f.pos) + f.direction() * 420.;
    for _ in 0..3 {
        f.step(CONTROL_DT);
    }
    assert!(f.engine_output(3) > 0.);
    let spin = Vec3::X * -3.;
    let velocity = |r: Vec3, nose: Vec3| {
        let layer = atmosphere::Layer::at(Body::Earth, r.len() - EARTH_RADIUS).unwrap();
        Body::Earth.surface_velocity(r) + nose * (mach / layer.inverse_sound())
    };
    let puncture = |slot, basis: rotation::Basis| intercraft::Strike {
        slot,
        arm: basis.world(Vec3::Z),
        impulse: basis.world(Vec3::Z) * -1000.,
        joules: 0.,
        work: Part::Tank.spec().impact * 0.75,
    };
    if release {
        assert!(f.stage());
        let d = &mut f.debris[0];
        let b = d.attitude.basis;
        d.dock_pose(
            d.pos,
            velocity(d.pos, b.nose),
            b,
            b.world(d.props.inertia.body.apply(spin)),
        );
        d.strike(puncture(5, b));
    } else {
        f.vel = velocity(f.pos, f.direction());
        let props = f.airframe.properties(&f.stages);
        f.attitude.momentum = f.attitude.basis.world(props.inertia.body.apply(spin));
        f.strike(puncture(6, f.attitude.basis));
    }
    f
}

fn axial(air: InletAir) -> f64 {
    air.mach * air.velocity.y / air.velocity.len()
}

#[test]
fn spinning_leak_resamples_the_released_duct_before_its_next_burn() {
    let (rise, fall) = Part::DartRamjet.spec().air_response().unwrap();
    // Just above axial Mach 1 before the leak, then below. The second
    // speed remains well inside the envelope through the whole step.
    for (mach, lit) in [(1.00352445, false), (1.04, true)] {
        let mut f = spinning(true, mach);
        let wet = f.debris[0].mass();
        let rate = f.leak_rate(1, 5);
        assert_eq!(rate, 75.);
        assert!(check_dart(&f.debris[0]) > 0.);
        // Advance the same hull without the world's end-of-step debit.
        let mut before = f.debris[0].clone();
        before.step_to(f.time + CONTROL_DT, &f.terrain);
        assert!(check_dart(&before) > 0.);
        f.step(CONTROL_DT);
        let d = &f.debris[0];
        assert_eq!(d.time, before.time);
        assert_eq!(f.collision_count, 0);
        assert!((before.mass() - d.mass() - rate * CONTROL_DT).abs() < 1e-9);
        assert!(wet > before.mass());
        assert_eq!(before.propellants(1), d.propellants(1));
        assert_eq!(drive(&before), drive(d));
        let shift = d.pos - before.pos;
        let spin = before.attitude.basis.world(before.angular_velocity());
        assert!(shift.len() > 1e-4 && spin.len() > 2.);
        assert!((d.vel - before.vel - spin.cross(shift)).len() < 1e-8);
        let fuel = d.propellants(1).unwrap()[0];
        let start = drive(d);
        let flow = check_dart(d);
        assert_eq!(flow > 0., lit);
        let dt = 0.001;
        let draw = flow * (dt + (1. - start) * rise * (-dt / rise).exp_m1());
        let end = if lit {
            1. - (1. - start) * (-dt / rise).exp()
        } else {
            start * (-dt / fall).exp()
        };
        let mut replay: Flight = bincode::deserialize(&bincode::serialize(&f).unwrap()).unwrap();
        println!(
            "axial Mach {:.10} -> {:.10}, {:.9} N, LF {:.13} kg",
            axial(before.feed.inlet_air.unwrap()),
            axial(d.feed.inlet_air.unwrap()),
            d.engine_output(2),
            draw
        );
        for run in [&mut f, &mut replay] {
            assert_eq!(check_dart(&run.debris[0]), flow);
            run.step(dt);
            let d = &run.debris[0];
            assert_eq!(d.time, before.time + dt);
            assert!((drive(d) - end).abs() < 1e-12);
            let used = fuel - d.propellants(1).unwrap()[0];
            assert!((used - draw).abs() < 1e-11);
            assert_eq!(used > 0., lit);
            check_dart(d);
        }
        assert_eq!(
            bincode::serialize(&f.debris[0]).unwrap(),
            bincode::serialize(&replay.debris[0]).unwrap()
        );
    }
}

#[test]
fn a_piloted_leak_changes_the_live_readout_before_the_next_step() {
    let mut f = spinning(false, 1.003866);
    assert_eq!(f.leak_rate(0, 6), 75.);
    let mut before = f.clone();
    before.advance_vehicle(f.time + CONTROL_DT, None);
    assert!(before.engine_output(3) > 0.);
    f.step(CONTROL_DT);
    assert!((before.mass() - f.mass() - 1.25).abs() < 1e-9);
    assert_eq!(f.engine_response(3), before.engine_response(3));
    let sample = f.layout.routing.inlet_air.unwrap();
    assert_eq!(sample.mach, f.air_data().unwrap().mach);
    assert_eq!(
        sample.velocity,
        f.attitude.basis.local(f.surface_velocity())
    );
    assert!(axial(sample) < 1.);
    assert_eq!(f.engine_output(3), 0.);
    assert_eq!(f.thrust(), 0.);
    let fuel = f.propellants(2);
    let impulse = f.thrust_delta_v;
    f.step(0.001);
    assert_eq!(fuel, f.propellants(2));
    assert_eq!(impulse, f.thrust_delta_v);
}

#[test]
fn zero_drain_preserves_the_armed_fragment() {
    let mut f = spinning(true, 1.04);
    let original = bincode::serialize(&f.debris[0]).unwrap();
    assert!(f.begin_leaks());
    f.leak(0.);
    assert_eq!(f.drain_tank(1, 5, 0.), [0.; 3]);
    assert_eq!(bincode::serialize(&f.debris[0]).unwrap(), original);
}

#[test]
fn a_rocket_only_drain_keeps_the_existing_pressure_sample() {
    let mut c = Craft::empty();
    for part in [
        Part::Capsule,
        Part::StackSeparator,
        Part::Tank,
        Part::Engine,
    ] {
        c.insert(part, c.stack_len()).unwrap();
    }
    for throttle in [0., 1.] {
        let mut f = Flight::try_new(&c).unwrap();
        f.launch();
        f.ground.release();
        f.pos = Vec3::Y * (EARTH_RADIUS + 5000.);
        f.vel = f.body.surface_velocity(f.pos);
        f.set_throttle(throttle);
        f.refresh_pressure();
        assert!(f.stage());
        let d = &f.debris[0];
        let state = (d.pressure_atm(), d.engine_output(2), d.thrust_force());
        assert_eq!(state.1 > 0., throttle > 0.);
        let r = d.pos;
        f.drain_tank(1, 1, 0.25);
        let d = &mut f.debris[0];
        assert_ne!(r, d.pos);
        assert_eq!(
            (d.pressure_atm(), d.engine_output(2), d.thrust_force()),
            state
        );
        let wet = d.mass();
        d.step_to(d.time + 0.001, &f.terrain);
        assert_eq!(d.mass() < wet, throttle > 0.);
        println!(
            "rocket {throttle} {:?} {:?} {:?} {:?}",
            d.pos,
            d.vel,
            d.propellants(1),
            d.thrust_force()
        );
    }
}
