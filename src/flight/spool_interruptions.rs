use super::*;

fn seeded(after: f64, stand: bool) -> Flight {
    let mut craft = Craft::empty();
    for p in [Part::Capsule, Part::Fuselage, Part::HF120] {
        craft.insert(p, craft.stack_len()).unwrap();
    }
    let mut f = Flight::try_new(&craft).unwrap();
    f.launch();
    if !stand {
        f.ground.release();
        f.pos = Vec3::Y * (EARTH_RADIUS + 5000.);
        f.vel = f.body.surface_velocity(f.pos);
    }
    f.refresh_pressure();
    f.thermal.seed(
        2,
        PartHeat::uniform(0.9 * Part::HF120.spec().heat_limit, 1. - after / 32.),
    );
    f
}

fn failure(f: &Flight) -> f64 {
    let mut times = f
        .events()
        .iter()
        .filter_map(|e| matches!(e.cue, Cue::Failure { part: Part::HF120 }).then_some(e.time));
    let t = times.next().unwrap();
    assert_eq!(times.next(), None);
    t
}

fn same_cut_state(f: &Flight, other: &Flight) {
    assert_eq!(f.time, other.time);
    assert_eq!(f.status, other.status);
    assert_eq!(f.grounded(), other.grounded());
    assert_eq!(f.throttle, other.throttle);
    assert_eq!(f.has_control(), other.has_control());
    assert_eq!(f.load_g, other.load_g);
    assert_eq!(f.events(), other.events());
    assert_eq!(f.engine_response(2), other.engine_response(2));
    assert_eq!(f.propellants(1), other.propellants(1));
    assert_eq!(f.part_heat(2), other.part_heat(2));
    assert_eq!(f.electricity().charge, other.electricity().charge);
    assert!((f.pos - other.pos).len() < 1e-7);
    assert!((f.vel - other.vel).len() < 1e-9);
    assert!((f.angular_velocity() - other.angular_velocity()).len() < 1e-9);
}

#[test]
fn spool_early_thermal_cut_on_stand_in_flight_and_after_release() {
    for after in [0.006, 0.0001] {
        for stand in [false, true] {
            let mut f = seeded(after, stand);
            f.time_warp_to(100., 1_000_000.);
            assert_eq!(f.time, 0.);
            assert_eq!(f.engine_response(2), Some(0.));
            let mut split = f.clone();
            let mut piece = debris::release_whole(&f);
            let initial = f.propellants(1).unwrap()[0];
            let mass = f.mass();
            let rating = f.engine_rating(2);
            let (rise, fall) = Part::HF120.spec().air_response().unwrap();
            let full_flow = rating.thrust / (rating.isp * G0);
            f.step(CONTROL_DT);
            let t = failure(&f);
            assert!((after..after + 0.00001).contains(&t), "{after} {t}");
            let integral = t + rise * (-t / rise).exp_m1();
            let fuel = initial - f.propellants(1).unwrap()[0];
            let error = fuel - full_flow * integral;
            let impulse = rating.thrust * integral;
            let delta = if stand {
                assert_eq!(f.thrust_delta_v, Vec3::ZERO);
                0.
            } else {
                // Recover impulse from the measured propulsive delta-v,
                // accounting for the changing mass in this pulse.
                f.thrust_delta_v.len() * fuel / log_mass_ratio(mass, fuel) - impulse
            };
            println!(
                "HF120 stand={stand}, t={t:.12}, fuel={fuel:.12}, error={error:.12e} kg, impulse={impulse:.12}, error={delta:.12e} Ns"
            );
            assert!(error.abs() < 2e-10 && delta.abs() < 1e-7);
            split.step_to(t);
            let mut restored: Flight =
                bincode::deserialize(&bincode::serialize(&split).unwrap()).unwrap();
            split.step_to(CONTROL_DT);
            restored.step_to(CONTROL_DT);
            same_cut_state(&f, &split);
            same_cut_state(&f, &restored);
            assert_eq!(
                f.status,
                if stand {
                    Status::Landed
                } else {
                    Status::Flying
                }
            );
            let residual = -(-t / rise).exp_m1() * (-(CONTROL_DT - t) / fall).exp();
            assert!((f.engine_response(2).unwrap() - residual).abs() < 1e-9);
            assert!(f.overheated(2) && f.engine_output(2) == 0.);
            let saved = f.propellants(1);
            f.step(CONTROL_DT);
            assert_eq!(f.propellants(1), saved);
            if !stand {
                assert_eq!(piece.time, 0.);
                piece.step_to(CONTROL_DT, &f.terrain);
                assert!(piece.part_heat(2).unwrap().damage == 1.);
                assert_eq!(piece.engine_output(2), 0.);
                let loose_fuel = initial - piece.propellants(1).unwrap()[0];
                assert!((loose_fuel - fuel).abs() < 2e-10, "{fuel} {loose_fuel}");
            }
        }
    }
}

#[test]
fn spool_short_jet_sample_reuses_the_mixer_and_spends_wheel_charge_once() {
    use crate::{control::Wrench, craft::EngineRole};
    let mut craft = Craft::empty();
    for p in [Part::Probe, Part::Fuselage, Part::HF120] {
        craft.insert(p, craft.stack_len()).unwrap();
    }
    let mut cfg = craft.config(2).unwrap();
    cfg.role = EngineRole::Reaction;
    craft.set_config(2, cfg).unwrap();
    let mut pose = craft.pose(2).unwrap();
    pose.rotation[2] = 5;
    craft.set_pose(2, pose).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.launch();
    f.set_sas(false);
    f.ground.release();
    f.pos = Vec3::Y * (EARTH_RADIUS + 5000.);
    f.vel = f.body.surface_velocity(f.pos);
    f.refresh_pressure();
    f.set_rcs(true);
    f.set_rcs_supply(Some(0.02)).unwrap();
    let props = f.airframe.properties(&f.stages);
    let (point, axis) = f.airframe.nozzle(0, 2);
    let goal = Wrench::at(point - props.center, axis * 4000.);
    assert!(goal.torque.len() > 1.);
    f.request_rcs(Some(goal)).unwrap();
    f.steer(0.35, 0., 0.);
    f.thermal.seed(
        2,
        PartHeat::uniform(0.9 * Part::HF120.spec().heat_limit, 1. - 0.006 / 32.),
    );
    let charge = f.electricity().charge;
    let initial = f.propellants(1).unwrap()[0];
    let mut explicit = f.clone();
    rcs::MIXER_CALLS.set(0);
    f.step(CONTROL_DT);
    let calls = rcs::MIXER_CALLS.get();
    let t = failure(&f);
    rcs::MIXER_CALLS.set(0);
    explicit.step_to(t);
    let accepted = explicit.rcs_allocation().unwrap();
    assert!(accepted.flow > 0. && accepted.flow <= 0.02);
    assert!(accepted.achieved.torque.len() > 0.);
    assert!((initial - explicit.propellants(1).unwrap()[0] - accepted.flow * t).abs() < 1e-11);
    explicit.step_to(CONTROL_DT);
    assert!(calls > 0);
    assert_eq!(calls, rcs::MIXER_CALLS.get());
    assert_eq!(f.propellants(1), explicit.propellants(1));
    assert!(f.electricity().charge < charge - 0.1 * CONTROL_DT);
    assert_eq!(f.electricity().charge, explicit.electricity().charge);
    assert_eq!(f.engine_response(2), explicit.engine_response(2));
    assert_eq!(f.part_heat(2), explicit.part_heat(2));
    assert!((f.pos - explicit.pos).len() < 1e-7);
    assert!((f.vel - explicit.vel).len() < 1e-9);
    assert!((f.angular_velocity() - explicit.angular_velocity()).len() < 1e-9);
    assert!((f.direction() - explicit.direction()).len() < 1e-10);
    assert!((f.thrust_delta_v - explicit.thrust_delta_v).len() < 1e-10);
}

#[test]
fn spool_runway_cast_matches_the_first_half_tick_on_live_and_detached_motors() {
    for (name, design) in [
        ("Dove", include_str!("../../examples/ducted-jet.craft")),
        (
            "Caravan",
            include_str!("../../examples/caravan-pusher.craft"),
        ),
    ] {
        let craft = Craft::decode(design).unwrap();
        let mut f = Flight::runway(&craft).unwrap();
        // Let the tyres settle onto the runway before a cold start.
        for _ in 0..30 {
            f.step(CONTROL_DT);
        }
        assert!(
            f.load_g > 0.5 || f.ground.transmitting || f.grounded(),
            "{name} {}",
            f.load_g
        );
        f.set_throttle(1.);
        let motor = f
            .display_group()
            .instances
            .iter()
            .position(|p| p.part.spec().airbreathing)
            .unwrap();
        assert_eq!(f.engine_output(motor), 0.);
        let half = CONTROL_DT / 2.;
        let start = f.time;
        let props = f.airframe.properties(&f.stages);
        let bound = f
            .sweep(props, Some(Vec3::ZERO))
            .for_motion(f.arc(), props.mass)
            .limit(f.arc(), start + CONTROL_DT, false, false);
        assert_eq!(bound, start + half);
        let mut split = f.clone();
        let mut loose = debris::release_whole(&f);
        let mut split_loose = loose.clone();
        let initial = f.mass();
        let end = start + CONTROL_DT;
        // Compare the first uninterrupted cast. Forcing a new public
        // tick after a tyre strike changes the later contact sequence.
        let mut whole = f.clone();
        let mut first = f.clone();
        let mut long = end;
        let mut short = bound;
        whole.advance_loaded(VehicleStep::Sweep(&mut long), None);
        first.advance_loaded(VehicleStep::Sweep(&mut short), None);
        assert!(long > start && long <= bound);
        assert_eq!(long, short);
        assert_eq!(whole.mass(), first.mass());
        assert_eq!(whole.thrust_delta_v, first.thrust_delta_v);
        assert_eq!(whole.engine_response(motor), first.engine_response(motor));
        assert_eq!(whole.vel, first.vel);
        assert_eq!(whole.angular_velocity(), first.angular_velocity());
        f.step_to(end);
        split.step_to(bound);
        split.step_to(end);
        assert_eq!(f.time, end);
        assert!(f.mass() < initial);
        // Once an extra step after onset is requested, allow the measured
        // change in tire impulse and in the nonlinear propeller map.
        assert!((f.mass() - split.mass()).abs() < 1e-8);
        assert!((f.thrust_delta_v - split.thrust_delta_v).len() < 1e-5);
        assert!((f.vel - split.vel).len() < 0.03);
        assert!((f.angular_velocity() - split.angular_velocity()).len() < 0.003);
        assert!(
            (f.engine_response(motor).unwrap() - split.engine_response(motor).unwrap()).abs()
                < 1e-10
        );
        loose.step_to(end, &f.terrain);
        split_loose.step_to(bound, &f.terrain);
        split_loose.step_to(end, &f.terrain);
        assert_eq!(loose.time, end);
        assert!(loose.mass() < initial);
        assert!((loose.mass() - split_loose.mass()).abs() < 1e-8);
        assert!((loose.vel - split_loose.vel).len() < 0.03);
        assert!((loose.angular_velocity() - split_loose.angular_velocity()).len() < 0.003);
        assert!((loose.mass() - f.mass()).abs() < 1e-8);
        println!(
            "{name} loaded at {start}, bound {bound}, fuel {:.12} kg, delta-v {:.12} m/s, released fuel {:.12} kg",
            initial - f.mass(),
            f.thrust_delta_v.len(),
            initial - loose.mass()
        );
    }
}

#[test]
fn spool_ground_arrival_keeps_frozen_force_and_fuel_paired_through_contact() {
    let mut craft = Craft::empty();
    for p in [Part::Capsule, Part::Fuselage, Part::HF120] {
        craft.insert(p, craft.stack_len()).unwrap();
    }
    let mut f = Flight::try_new(&craft).unwrap();
    f.drop_test(0., 5.);
    f.ground.release();
    f.set_throttle(1.);
    f.refresh_pressure();
    let rating = f.engine_rating(2);
    let tau = Part::HF120.spec().air_response().unwrap().0;
    let flow = rating.thrust / (rating.isp * G0);
    let mass = f.mass();
    let before = f.propellants(1).unwrap()[0];
    let mut previous = f64::INFINITY;
    for dt in [CONTROL_DT, CONTROL_DT / 4., CONTROL_DT / 8.] {
        let mut trial = f.clone();
        let mut end = dt;
        trial.advance_loaded(VehicleStep::Sweep(&mut end), None);
        let t = trial.time;
        assert_eq!(t, end);
        assert!(t > 0. && t < dt, "{t} {dt}");
        let fuel = before - trial.propellants(1).unwrap()[0];
        let impulse = trial.thrust_delta_v.len() * fuel / log_mass_ratio(mass, fuel);
        let exact = t + tau * (-t / tau).exp_m1();
        let sampled = dt.min(CONTROL_DT * 0.5);

        let error = impulse - rating.thrust * exact;
        println!(
            "HF120 contact trial {dt:.9}, sampled {sampled:.9}, accepted {t:.12}, error {error:.9} Ns, {:.12e} kg",
            fuel - flow * exact
        );
        // There may be a second, shorter cast before contact onset.
        // The local Mach and pressure can change a little between probes.
        assert!((impulse / rating.thrust - fuel / flow).abs() < 2e-10);
        assert!((fuel - flow * exact).abs() < 2e-7);
        assert!((trial.engine_response(2).unwrap() + (-t / tau).exp_m1()).abs() < 1e-10);
        assert!(error > 0. && error < 0.02 && error < previous);
        previous = error;
    }
}

#[test]
fn spool_air_cutoff_cannot_reclamp_a_flying_stack_or_park_an_active_one() {
    let mut active = seeded(0.006, true);
    active.steer(0.5, 0., 0.);
    active.step(CONTROL_DT);
    assert!(active.overheated(2));
    assert_eq!(active.status, Status::Flying);
    assert!(!active.grounded());

    let mut craft = Craft::empty();
    for p in [Part::Capsule, Part::Fuselage, Part::HF120] {
        craft.insert(p, craft.stack_len()).unwrap();
    }
    craft.toggle_auto_stands();
    let mut raised = Flight::try_new(&craft).unwrap();
    assert!(raised.launch_stands().is_some());
    raised.launch();
    assert!(raised.launch_stands().is_none());
    raised.thermal.seed(
        2,
        PartHeat::uniform(0.9 * Part::HF120.spec().heat_limit, 1. - 0.006 / 32.),
    );
    raised.step(CONTROL_DT);
    assert!(raised.overheated(2));
    assert_eq!(raised.status, Status::Flying);
    assert!(!raised.grounded());
    assert!(raised.altitude() > 0.29);
}

#[test]
fn spool_structural_jam_and_severance_truncate_the_same_pulse_on_both_hulls() {
    use crate::craft::structure::RESPONSE_STEP;
    for (strength, jam, steps) in [(512_000., true, 2.), (2_048_000., false, 1.)] {
        let mut f = seeded(20., false);
        f.ground.transmitting = true;
        // A synthetic pending impulse at the engine mount, after the
        // bulk collision impulse. The normal structural solver decides
        // where to jam and when the seam breaks.
        f.ground.pending[2].force = Vec3::X * strength;
        f.ground.pending[2].joules = 0.5 * strength * strength / Part::HF120.spec().dry;
        let mut loose = debris::release_whole(&f);
        let initial = f.propellants(1).unwrap()[0];
        let mass = f.mass();
        let rating = f.engine_rating(2);
        let (rise, fall) = Part::HF120.spec().air_response().unwrap();
        let mut end = CONTROL_DT;
        f.advance_loaded(VehicleStep::Sweep(&mut end), None);
        loose.step_to(CONTROL_DT, &f.terrain);
        assert_eq!(end, steps * RESPONSE_STEP);
        assert_eq!(f.time, end);
        assert_eq!(loose.time, end);
        assert!(f.stress.damage >= 1.);
        assert_eq!(f.stress.damage, loose.stress().unwrap().damage);
        assert_eq!(f.jammed(2), jam);
        let fuel = initial - f.propellants(1).unwrap()[0];
        let impulse = f.thrust_delta_v.len() * fuel / log_mass_ratio(mass, fuel);
        // The cast used the full trial rate. One response step was
        // powered. In the jam case a second unpowered step tore the seam.
        let frozen = RESPONSE_STEP * (1. + rise / CONTROL_DT * (-CONTROL_DT / rise).exp_m1());
        let exact = RESPONSE_STEP + rise * (-RESPONSE_STEP / rise).exp_m1();
        let flow = rating.thrust / (rating.isp * G0);
        assert!((impulse - rating.thrust * frozen).abs() < 1e-8);
        assert!((fuel - flow * frozen).abs() < 1e-11);
        assert_eq!(loose.propellants(1), f.propellants(1));
        let residual = -(-RESPONSE_STEP / rise).exp_m1() * (-(end - RESPONSE_STEP) / fall).exp();
        assert!((f.engine_response(2).unwrap() - residual).abs() < 1e-10);
        println!(
            "HF120 jam {jam} end {end:.9}, impulse {impulse:.12}, fuel {fuel:.12}, error {:.12} Ns, {:.12e} kg",
            impulse - rating.thrust * exact,
            fuel - flow * exact
        );
    }
}

fn supported_cut(thermal: bool, offset: i16, cold: bool) -> Flight {
    let mut craft = Craft::empty();
    for p in [Part::Capsule, Part::Fuselage, Part::HF120] {
        craft.insert(p, craft.stack_len()).unwrap();
    }
    let mut pose = craft.pose(2).unwrap();
    pose.offset[0] = offset;
    craft.set_pose(2, pose).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.launch();
    if !cold {
        f.step(30.);
        assert!(f.grounded() && f.engine_response(2).unwrap() > 1. - 1e-12);
    }
    if thermal {
        f.thermal.seed(
            2,
            PartHeat::uniform(0.9 * Part::HF120.spec().heat_limit, 1. - 0.006 / 32.),
        );
    } else {
        // Leave just the final six milliseconds of LF on the stand.
        let (burn, _) = f.motor_pulse(0, false, 0.006);
        f.layout.routing.consume(&burn, burn.duration - 0.006);
        f.layout.routing.update(0, &mut f.stages[0]);
        f.seat_on_pad();
        f.refresh_pressure();
    }
    f
}

fn check_supported_cut(thermal: bool, cold: bool) {
    let mut f = supported_cut(thermal, 0, cold);
    let mut split = f.clone();
    let (pulse, _) = split.motor_pulse(0, false, CONTROL_DT);
    assert_eq!(pulse.ramping, cold);
    let initial = f.propellants(1).unwrap()[0];
    let now = f.time;
    let end = now + CONTROL_DT;
    f.step_to(end);
    let event = if thermal {
        failure(&f)
    } else {
        now + pulse.duration
    };
    assert!((event - now - 0.006).abs() < 1e-5);
    split.step_to(event);
    assert_eq!(split.engine_output(2), 0.);
    let mut restored: Flight = bincode::deserialize(&bincode::serialize(&split).unwrap()).unwrap();
    for until in [end, end + CONTROL_DT] {
        f.step_to(until);
        split.step_to(until);
        restored.step_to(until);
        println!(
            "deck thermal={thermal} cold={cold} dt={} remaining={:?} uninterrupted={:?} split={:?} pos_err={} velocity_err={}",
            event - now,
            f.propellants(1),
            f.status,
            split.status,
            (f.pos - split.pos).len(),
            (f.vel - split.vel).len()
        );
        assert_eq!(split.status, Status::Landed);
        assert_eq!(f.thrust_delta_v, Vec3::ZERO);
        let remaining = f.propellants(1).unwrap()[0];
        assert_eq!(remaining == 0., !thermal);
        assert!((initial - remaining - pulse.flow * (event - now)).abs() < 1e-10);
        same_cut_state(&f, &split);
        same_cut_state(&f, &restored);
    }
}

#[test]
fn spool_supported_steady_heat_cut() {
    check_supported_cut(true, false);
}

#[test]
fn spool_supported_last_drop_of_fuel() {
    check_supported_cut(false, false);
    check_supported_cut(false, true);
}

#[test]
fn spool_supported_cut_still_requires_idle_controls_and_a_balanced_hull() {
    for thermal in [true, false] {
        for offset in [0, 70] {
            let mut f = supported_cut(thermal, offset, false);
            if offset == 0 {
                f.steer(0.5, 0., 0.);
            }
            f.step(CONTROL_DT);
            assert_eq!(f.engine_output(2), 0.);
            assert_eq!(f.status, Status::Flying);
            assert!(!f.grounded());
        }
    }
}

#[test]
fn spool_runway_hinges_follow_the_cast_interval_on_either_side_of_steady() {
    let craft = Craft::decode(include_str!("../../examples/sonic-jet.craft")).unwrap();
    let mut base = Flight::runway(&craft).unwrap();
    // Keep the loaded pose and speed in the runway sweep band without
    // an earlier tyre strike. Both elevator targets exceed six degrees.
    base.pos = base.pos + base.up() * 0.5;
    base.vel = base.vel + base.direction() * 65.;
    base.refresh_pressure();
    base.set_sas(false);
    base.steer(1., 0., 0.);
    for (drive, throttle, ramp) in [
        (1. - 0.99e-10, 1., false),
        (1. - 1.02e-10, 1., true),
        (1., 0., false),
    ] {
        for loaded in [false, true] {
            let mut f = base.clone();
            f.set_throttle(1.);
            let mut seed = f.motor_pulse(0, false, CONTROL_DT).0;
            assert_eq!(seed.drives.len(), 1);
            seed.drives[0].1 = drive;
            f.layout.routing.rotate(&seed, f.time - 100., 100.);
            f.set_throttle(throttle);
            if loaded {
                f.toggle_gear();
                f.gear_groups.map(&mut f.gear, |g| g.with_speed(0.5));
                assert!(f.gear.under_load());
            }
            let dt = if loaded { 1. / 480. } else { CONTROL_DT / 2. };
            assert_eq!(f.motor_pulse(0, false, CONTROL_DT).0.ramping, ramp);
            let mut split = f.clone();
            f.step(CONTROL_DT);
            split.step(dt);
            let hinge = split.control_surfaces().find(|p| p.slot == 9).unwrap();
            assert!((hinge.angle.to_degrees().abs() - 360. * dt).abs() < 1e-8);
            assert!(split.panel_target(9).unwrap().to_degrees().abs() > 6.);
            split.step_to(f.time);
            assert!((f.angular_velocity() - split.angular_velocity()).len() < 1e-9);
            assert!((f.vel - split.vel).len() < 1e-9);
            assert!((f.mass() - split.mass()).abs() < 1e-9);
            assert_eq!(f.gear(), split.gear());
        }
    }
}
