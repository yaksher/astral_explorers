//! Accepted-time checks use independent constant-air exponential integrals.
use super::*;
use crate::craft::stock::{Capsule, Fuselage, Turbofan};

fn assembly(parts: &[Part]) -> Craft {
    let mut craft = Craft::empty();
    for &part in parts {
        craft.insert(part, craft.stack_len()).unwrap();
    }
    craft
}

fn check(a: f64, b: f64) {
    assert!(
        (a - b).abs() < 1e-9 * b.abs().max(1.),
        "got {a}, expected {b}"
    );
}

fn commit(feed: &mut Routing, valves: Valves<'_>, now: f64, dt: f64) -> Pulse {
    let pulse = feed.live(0, valves, 1., now, dt);
    assert!(pulse.duration >= dt);
    feed.rotate(&pulse, now, dt);
    feed.consume(&pulse, dt);
    pulse
}

#[test]
fn spool_jet_queries_do_not_ignite_and_split_intervals_conserve_fuel_and_impulse() {
    for (part, duct) in [
        (Turbofan, None),
        (Part::HF120, None),
        (Part::PW1524G, None),
        (Part::Ghost, Some(Part::RootInlet)),
        (Part::JT8D, Some(Part::SDuct)),
        (Part::Spear, Some(Part::SDuct)),
    ] {
        let mut c = assembly(&[Capsule, Fuselage, part]);
        if let Some(duct) = duct {
            c.attach(duct, 1, 0, 0, 1).unwrap();
        }
        let mut feed = c.check().at_pressure(1.).routing;
        let start = bincode::serialize(&feed).unwrap();
        let full = feed.pulse(0, 1.);
        let (rise, fall) = part.spec().air_response().unwrap();
        let command = Valves::direct(1.);
        let cold = feed.live(0, command, 1., 0., 0.);
        assert_eq!((cold.thrust, cold.flow), (0., 0.));
        assert_eq!(feed.rotor_angle(2, 0.), None);
        assert_eq!(feed.rotor_hz(2, 0.), None);
        for _ in 0..10 {
            let probe = feed.live(0, command, 1., 0., rise);
            check(probe.thrust, full.thrust / std::f64::consts::E);
            check(probe.flow, full.flow / std::f64::consts::E);
        }
        assert_eq!(start, bincode::serialize(&feed).unwrap());
        let mut split = feed.clone();
        let impulse = commit(&mut feed, command, 0., rise).thrust * rise;
        let mut sum = 0.;
        for i in 0..64 {
            let step = rise / 64.;
            sum += commit(&mut split, command, f64::from(i) * step, step).thrust * step;
        }
        check(impulse, sum);
        check(feed.tanks[1][0], split.tanks[1][0]);
        let peak = 1. - (-1_f64).exp();
        check(feed.response(2, rise).unwrap(), peak);
        check(split.response(2, rise).unwrap(), peak);
        let low = Valves::direct(0.03);
        check(feed.live(0, low, 1., rise, 0.).thrust, full.thrust * peak);
        let down = commit(&mut feed, low, rise, fall);
        check(down.flow, full.flow * (0.03 + (peak - 0.03) * peak));
        let now = rise + fall;
        let reduced = feed.response(2, now).unwrap();
        check(reduced, 0.03 + (peak - 0.03) / std::f64::consts::E);
        commit(&mut feed, command, now, 0.1 * rise);
        let now = now + 0.1 * rise;
        assert!(feed.response(2, now).unwrap() > reduced);
        commit(&mut feed, low, now, 36. * fall);
        let settled = feed.live(0, low, 1., now + 36. * fall, 0.);
        check(settled.thrust, 0.03 * full.thrust);
        check(settled.flow, 0.03 * full.flow);
        assert!(settled.flow > 0.);
    }
}

#[test]
fn spool_shortening_a_trial_and_rising_or_falling_through_fuel_cutoff() {
    let template = assembly(&[Capsule, Fuselage, Part::HF120])
        .check()
        .at_pressure(1.)
        .routing;
    let (rise, fall) = Part::HF120.spec().air_response().unwrap();
    for (initial, target, tau) in [(0., 1., rise), (1., 0.1, fall)] {
        let mut feed = template.clone();
        let now = 30_000.;
        if initial > 0. {
            commit(
                &mut feed,
                Valves::direct(initial),
                now - 50. * rise,
                50. * rise,
            );
        }
        let duration = 0.009;
        let amount = rated_flow(Part::HF120)
            * (target * duration + (initial - target) * tau * (1. - (-duration / tau).exp()));
        feed.tanks[1][0] = amount;
        let valves = Valves::direct(target);
        let pulse = feed.live(0, valves, 1., now, 1. / 60.);
        check(pulse.duration, duration);
        check(pulse.flow * pulse.duration, amount);
        // A rejected longer probe has no right to spend time on this shaft.
        check(feed.response(2, now).unwrap(), initial);
        feed.rotate(&pulse, now, pulse.duration);
        feed.consume(&pulse, pulse.duration);
        let end = now + duration;
        assert_eq!(feed.tanks[1][0], 0.);
        let cutoff = feed.live(0, valves, 1., end, 0.1);
        assert_eq!((cutoff.thrust, cutoff.flow), (0., 0.));
        assert!(cutoff.drives.is_empty());
        let drive = target + (initial - target) * (-duration / tau).exp();
        check(feed.response(2, end).unwrap(), drive);
        check(
            feed.response(2, end + fall).unwrap(),
            drive / std::f64::consts::E,
        );
        check(feed.response(2, end + 1e8).unwrap(), 0.);
    }
}

#[test]
fn spool_split_commands_detached_and_coasting_save_keep_physical_governors() {
    let mut feed = assembly(&[
        Part::WrenProp,
        Part::WrenCabin,
        Fuselage,
        Part::CaravanTurboprop,
    ])
    .check()
    .at_pressure(1.)
    .routing;
    assert!(feed.set_engine_role(3, EngineRole::Shared));
    let command = Valves {
        main: 0.8,
        reaction: &[0., 0., 0., 0.25],
        reaction_air: 1.,
    };
    let pulse = commit(&mut feed, command, 0., 0.35);
    for (id, target) in [(0, 0.8), (3, 0.25)] {
        assert!(pulse.outputs[id] > 0.);
        let rise = feed.sites[id].spec.air_response().unwrap().0;
        check(
            feed.response(id, 0.35).unwrap(),
            target * (1. - (-0.35 / rise).exp()),
        );
    }
    let mut loose = feed.release(0, &Slots::all(4), command);
    let detached = loose.plan_during(&[0; 4], 0.35, 0.2);
    let intact = commit(&mut feed, command, 0.35, 0.2);
    assert_eq!(&*intact.outputs, &*detached.outputs);
    loose.consume(0.35, 0.55, &detached.drives);
    let mut restored: ReleasedFeed =
        bincode::deserialize(&bincode::serialize(&loose).unwrap()).unwrap();
    for now in [0.55, 0.7, 5., 1e9] {
        for slot in [0, 3] {
            assert_eq!(
                loose.rotor_angle(slot, now),
                restored.rotor_angle(slot, now)
            );
            check(
                loose.rotor_hz(slot, now).unwrap(),
                feed.rotor_hz(slot, now).unwrap(),
            );
        }
    }
    // The exposed nose alone still coasts but can no longer draw liquid.
    let mut nose = restored.subset(&Slots::one(0));
    nose.restrict(std::iter::empty());
    let dry = nose.plan_during(&[0], 0.55, 1.);
    assert_eq!((dry.thrust, dry.flow), (0., 0.));
    assert!(nose.rotor_hz(0, 0.55).unwrap() > nose.rotor_hz(0, 1.55).unwrap());
    // Losing the other engine must leave this one independently operable.
    for f in [&mut loose, &mut restored] {
        let pulse = f.plan_during(&[100, 0, 0, 0], 0.55, 0.3);
        assert_eq!(pulse.outputs[0], 0.);
        assert!(pulse.outputs[3] > 0.);
        f.consume(0.55, 0.85, &pulse.drives);
        f.inlet_air = None;
        let cold = f.plan_during(&[100, 0, 0, 0], 0.85, 0.1);
        assert_eq!((cold.flow, cold.thrust), (0., 0.));
        assert!(f.rotor_hz(3, 1.).unwrap() > 0.);
    }
    assert_eq!(
        bincode::serialize(&loose).unwrap(),
        bincode::serialize(&restored).unwrap()
    );
    let mut coast: ReleasedFeed =
        bincode::deserialize(&bincode::serialize(&restored).unwrap()).unwrap();
    for f in [&mut loose, &mut coast] {
        f.inlet_air = Some(InletAir::still(1.));
        let pulse = f.plan_during(&[100, 0, 0, 0], 1., 0.1);
        assert!(pulse.thrust > 0.);
        f.consume(1., 1.1, &pulse.drives);
    }
    assert_eq!(
        bincode::serialize(&loose).unwrap(),
        bincode::serialize(&coast).unwrap()
    );
}

#[test]
fn spool_duct_survives_closed_crossfeed_but_cannot_feed_a_separate_hull() {
    let mut craft = assembly(&[Capsule, Fuselage, Part::Ghost]);
    craft.attach(Part::RootInlet, 1, 0, 0, 1).unwrap();
    let mut feed = craft.check().at_pressure(1.).routing;
    // Keep the duct attached, but with no liquid connection. Give a
    // second engine its own empty liquid circuit on the same aircraft.
    feed.sites[3].network = 3;
    let mut dry = feed.sites[2].clone();
    dry.network = 4;
    feed.sites.push(dry);
    feed.tanks.push([0.; 3]);
    let full = Valves::direct(1.);
    let running = commit(&mut feed, full, 0., 0.2);
    let rise = Part::Ghost.spec().air_response().unwrap().0;
    check(feed.response(2, 0.2).unwrap(), 1. - (-0.2 / rise).exp());
    assert!(running.outputs[2] > 0.);
    assert_eq!(running.outputs[4], 0.);
    assert_eq!(feed.response(4, 0.2), Some(0.));
    let mut separated = feed.release(0, &Slots::all(3), full);
    let cold = separated.plan_during(&[0; 3], 0.2, 0.1);
    assert_eq!((cold.flow, cold.thrust), (0., 0.));
    // A fresh source is required on every trial. A hot motor cannot
    // spend an earlier inlet's capacity after a cut or an air exit.
    let before = feed.tanks.clone();
    feed.inlet_air = None;
    let vacuum = commit(&mut feed, full, 0.2, 0.1);
    assert_eq!((vacuum.flow, vacuum.thrust), (0., 0.));
    feed.inlet_air = Some(InletAir::still(1.));
    feed.apply_damage(0, &[0, 0, 0, 100, 0]);
    let failed = commit(&mut feed, full, 0.3, 0.1);
    assert_eq!((failed.flow, failed.thrust), (0., 0.));
    assert_eq!(feed.tanks, before);
}

fn sample_air(mach: f64, density: f64) -> Option<InletAir> {
    Some(InletAir {
        mach,
        density,
        velocity: Vec3::Y * (mach * 300.),
    })
}

#[test]
fn spool_design_points_reach_full_flow_then_cut_at_every_envelope_edge() {
    for (motor, duct, mach, atm, density) in [
        (Part::DartRamjet, Part::ConeInlet, 2.5, 0.20, 0.30),
        (Part::LanceRamjet, Part::SpikeInlet, 3.4, 0.15, 0.24),
        (Part::ArrowScramjet, Part::RampInlet, 5.2, 0.07, 0.11),
        (Part::MeteorScramjet, Part::WedgeInlet, 6.8, 0.045, 0.07),
    ] {
        let mut craft = assembly(&[Capsule, Fuselage, motor]);
        craft.attach(duct, 1, 0, 0, 2).unwrap();
        let mut feed = craft.check().at_pressure(1.).routing;
        let spec = motor.spec();
        let (rise, fall) = spec.air_response().unwrap();
        let full = Valves::direct(1.);
        let cold = commit(&mut feed, full, 0., 1.);
        assert_eq!((cold.thrust, cold.flow), (0., 0.));
        assert_eq!(feed.response(2, 1.), Some(0.));
        assert_eq!(feed.rotor_hz(2, 1.), None);
        feed.pressure_atm = atm;
        feed.inlet_air = sample_air(mach, density);
        let tank = feed.tanks[1];
        let first = commit(&mut feed, full, 1., rise);
        check(first.thrust, spec.thrust / std::f64::consts::E);
        check(
            tank[0] - feed.tanks[1][0],
            rated_flow(motor) * rise / std::f64::consts::E,
        );
        commit(&mut feed, full, 1. + rise, 35. * rise);
        let now = 1. + 36. * rise;
        let steady = feed.live(0, full, 1., now, 0.);
        check(steady.thrust, spec.thrust);
        check(steady.flow, rated_flow(motor));
        let limits = spec.air_envelope().unwrap();
        for (pressure, speed) in [
            (atm, 0.),
            (atm, limits.min_mach),
            (atm, limits.max_mach),
            (limits.min_atm, mach),
            (limits.max_atm, mach),
        ] {
            let mut starved = feed.clone();
            starved.pressure_atm = pressure;
            starved.inlet_air = sample_air(speed, density);
            let rejected = commit(&mut starved, full, now, fall);
            assert_eq!((rejected.thrust, rejected.flow), (0., 0.));
            assert_eq!(starved.tanks, feed.tanks);
            check(starved.response(2, now + fall).unwrap(), (-1_f64).exp());
        }
        let damage = [0, 0, 0, 100, 0];
        feed.apply_damage(0, &damage);
        let limited = commit(&mut feed, full, now, 0.01);
        let fraction = duct.spec().intake_kg_s / spec.air_draw_kg_s;
        check(limited.thrust, spec.thrust * fraction);
        check(limited.flow, rated_flow(motor) * fraction);
    }
}

#[test]
fn spool_mixed_core_handover_and_released_branch_share_only_their_own_fuel() {
    // Build two independent installations, then put the second nozzle
    // and its pair of inlets on the first vehicle's liquid network.
    for (first, inlet, second, duct, low, high, atm) in [
        (
            Part::Spear,
            Part::RootInlet,
            Part::DartRamjet,
            Part::ConeInlet,
            0.5,
            2.1,
            0.3,
        ),
        (
            Part::LanceRamjet,
            Part::SpikeInlet,
            Part::ArrowScramjet,
            Part::RampInlet,
            3.,
            4.6,
            0.08,
        ),
    ] {
        let install = |motor, inlet| {
            let mut c = assembly(&[Capsule, Fuselage, motor]);
            c.attach(inlet, 1, 0, 0, 2).unwrap();
            c.check().routing
        };
        let mut feed = install(first, inlet);
        let donor = install(second, duct);
        feed.sites.extend_from_slice(&donor.sites[2..]);
        feed.tanks.extend_from_slice(&donor.tanks[2..]);
        feed.pressure_atm = atm;
        feed.inlet_air = sample_air(low, 1.225 * atm);
        let full = Valves::direct(1.);
        let first_burn = commit(&mut feed, full, 0., 0.2);
        assert!(first_burn.outputs[2] > 0.);
        assert_eq!(first_burn.outputs[5], 0.);
        assert_eq!(feed.response(5, 0.2), Some(0.));
        // The other class starts from rest; it cannot inherit drive.
        feed.inlet_air = sample_air(high, 1.225 * atm);
        let mut loose = feed.release(0, &Slots::all(8), full);
        let trial = loose.plan_during(&[0; 8], 0.2, 0.07);
        let before = feed.tanks[1][0];
        let together = commit(&mut feed, full, 0.2, 0.07);
        assert!(together.outputs[2] > 0. && together.outputs[5] > 0.);
        assert_eq!(&*trial.outputs, &*together.outputs);
        loose.consume(0.2, 0.27, &trial.drives);
        check(before - feed.tanks[1][0], together.flow * 0.07);
        check(loose.lines[1].tank[0], feed.tanks[1][0]);
        let mut cut = loose.subset(&Slots::all(6));
        let surviving = cut.plan_during(&[0; 6], 0.27, 0.1);
        assert!(surviving.outputs[2] > 0.);
        assert_eq!(surviving.outputs[5], 0.);
        let both = loose.plan_during(&[0; 8], 0.27, 0.1);
        assert!(both.outputs[5] > 0.);
        check(surviving.outputs[2], both.outputs[2]);
        assert!(surviving.flow < both.flow);
        let mut restored: ReleasedFeed =
            bincode::deserialize(&bincode::serialize(&loose).unwrap()).unwrap();
        let replay = restored.plan_during(&[0; 8], 0.27, 0.1);
        assert_eq!(replay.flow, both.flow);
        loose.consume(0.27, 0.37, &both.drives);
        restored.consume(0.27, 0.37, &replay.drives);
        assert_eq!(
            bincode::serialize(&loose).unwrap(),
            bincode::serialize(&restored).unwrap()
        );
    }
}

#[test]
fn spool_unexpected_clipping_keeps_the_trial_force_and_fuel_paired() {
    // Model an interruption discovered after a cast. The trajectory used
    // the original pulse. The shaft must only see the accepted time.
    for (motor, duct, mach, atm, density) in [
        (Part::HF120, None, 0., 1., 1.225),
        (Part::ArrowScramjet, Some(Part::RampInlet), 5.2, 0.07, 0.11),
    ] {
        let mut craft = assembly(&[Capsule, Fuselage, motor]);
        if let Some(inlet) = duct {
            craft.attach(inlet, 1, 0, 0, 2).unwrap();
        }
        let mut template = craft.check().routing;
        template.pressure_atm = atm;
        template.inlet_air = sample_air(mach, density);
        let full = Valves::direct(1.);
        let tau = motor.spec().air_response().unwrap().0;
        for (accepted, repeats) in [(0.006, 1), (0.0001, 1), (0.0001, 10_000)] {
            let t: f64 = accepted * f64::from(repeats);
            let exact = t + tau * (-t / tau).exp_m1();
            let mut previous = f64::INFINITY;
            for proposal in [1. / 60., 1. / 120., 1. / 240., accepted] {
                let proposal = proposal.max(accepted);
                let mut feed = template.clone();
                let mut impulse = 0.;
                for i in 0..repeats {
                    let start = accepted * f64::from(i);
                    let pulse = feed.live(0, full, 1., start, proposal);
                    assert!(pulse.duration > proposal);
                    feed.rotate(&pulse, start, accepted);
                    feed.consume(&pulse, accepted);
                    impulse += pulse.thrust * accepted;
                }
                let force = motor.spec().thrust;
                let gas = rated_flow(motor);
                let fuel = template.tanks[1][0] - feed.tanks[1][0];
                let error = impulse / force - exact;
                println!(
                    "{motor:?}, proposed={proposal:.9}, accepted={accepted:.9}, repeats={repeats}, error={:.9} Ns, {:.9} kg, {:.6}%",
                    force * error,
                    fuel - gas * exact,
                    100. * error / exact
                );
                check(feed.response(2, t).unwrap(), -(-t / tau).exp_m1());
                check(fuel / gas, impulse / force);
                assert!(error.abs() < previous + 1e-12);
                previous = error.abs();
                if repeats > 1 {
                    assert!(error.abs() < 0.015 * exact);
                }
            }
            assert!(previous < 1e-12);
        }
    }
}

#[test]
fn mixed_intake_spent_cap_closes_a_dormant_shared_valve_before_release() {
    let mut c = assembly(&[Capsule, Part::Tank, Part::HF120]);
    c.attach(Part::R4D, 1, 45, 0, 1).unwrap();
    let mut feed = c.check().at_pressure(1.).routing;
    feed.set_engine_role(2, EngineRole::Shared);
    feed.set_engine_role(3, EngineRole::Reaction);
    let now = 0.2;
    commit(&mut feed, Valves::direct(1.), 0., now);
    let drive = feed.response(2, now).unwrap();
    assert!(drive > 0.);
    feed.inlet_air = None;
    feed.pressure_atm = 0.;
    let cost = rated_flow(Part::R4D);
    for (supply, open) in [(None, true), (Some(cost + 0.1), true), (Some(cost), false)] {
        let valves = feed.controlled(0, now, 1., &[0., 0., 1., 1.], supply);
        let p = feed.live(0, valves, 1., now, 0.01);
        check(p.flow, cost);
        check(p.thrust, Part::R4D.spec().thrust);
        assert_eq!(p.outputs[2], 0.);
        // Split off the tank and fan. Pressure and oxygen return, but
        // the latched valve has to respect the other port's last draw.
        let mut loose = feed.release(0, &Slots::all(3), valves);
        loose.pressure_atm = 1.;
        loose.inlet_air = Some(InletAir::still(1.));
        let p = loose.plan_during(&[0; 3], now, 0.01);
        println!(
            "R4D cost={cost} cap={supply:?} fan N={} LF={}",
            p.thrust, p.flow
        );
        assert_eq!(p.thrust > 0., open);
        assert_eq!(p.flow > 0., open);
        let initial = loose.lines[1].tank;
        loose.consume(now, now + 0.01, &p.drives);
        check(initial[0] - loose.lines[1].tank[0], p.flow * 0.01);
        assert_eq!(initial[1], loose.lines[1].tank[1]);
        let after = loose.response(2, now + 0.01).unwrap();
        if open {
            assert!(after > drive);
        } else {
            let fall = Part::HF120.spec().air_response().unwrap().1;
            check(after, drive * (-0.01 / fall).exp());
        }
    }
}
