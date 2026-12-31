use super::{Allocation, InletAir};
use crate::{
    craft::{
        Craft, Part, Slots,
        routing::{Routing, Valves},
        stock::*,
    },
    flight::Vec3,
};

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-10 * expected.abs().max(1.),
        "{actual} != {expected}"
    );
}

fn sample(atm: f64, mach: f64) -> Option<InletAir> {
    Some(InletAir {
        mach,
        velocity: Vec3::Y * (mach * 300.),
        density: 1.225 * atm,
    })
}

fn installation(motor: Part, inlet: Part, atm: f64, mach: f64) -> Routing {
    let mut craft = Craft::empty();
    for part in [Capsule, Fuselage, motor] {
        craft.insert(part, craft.stack_len()).unwrap();
    }
    craft.attach(inlet, 1, 0, 0, 1).unwrap();
    let mut feed = craft.check().routing;
    feed.pressure_atm = atm;
    feed.inlet_air = sample(atm, mach);
    feed
}

fn starved(feed: &Routing) {
    let burn = feed.pulse(0, 1.);
    assert_eq!((burn.thrust, burn.flow), (0., 0.));
    assert_eq!(feed.part_supply(2, 0).intake, 0.);
}

#[test]
fn only_matching_forward_inlets_supply_an_operating_engine() {
    for (motor, inlet, wrong, atm, mach) in [
        (DartRamjet, ConeInlet, RootInlet, 0.2, 2.4),
        (LanceRamjet, SpikeInlet, RampInlet, 0.08, 4.6),
        (ArrowScramjet, RampInlet, SpikeInlet, 0.08, 4.6),
        (MeteorScramjet, WedgeInlet, ConeInlet, 0.04, 6.),
    ] {
        let mut feed = installation(motor, inlet, atm, mach);
        let burn = feed.pulse(0, 1.);
        assert!(burn.thrust > 0. && burn.flow > 0., "{motor:?}");
        assert_eq!(burn.rates[1], [burn.flow, 0., 0.]);
        let air = feed.inlet_air;
        let draw = motor.spec().air_demand(atm, air, Vec3::Y);
        let capture = inlet.spec().air_capture(atm, air, Vec3::Y);
        assert!(draw > 0. && capture > 0.);
        close(feed.part_supply(2, 0).intake, (capture / draw).min(1.));
        feed.sites[3].spec = wrong.spec();
        starved(&feed);
        feed.sites[3].spec = inlet.spec();
        feed.sites[3].axis = Vec3::Y * -1.;
        starved(&feed);
        feed.sites[3].axis = Vec3::Y;
        feed.sites[2].axis = Vec3::Y * -1.;
        starved(&feed);
        feed.sites[2].axis = Vec3::Y;
        feed.inlet_air.as_mut().unwrap().velocity = Vec3::Y * (-mach * 300.);
        starved(&feed);
        feed.inlet_air = None;
        starved(&feed);
        feed.inlet_air = sample(atm, 0.);
        starved(&feed);
    }
}

#[test]
fn a_same_class_duct_can_reach_its_own_pressure_or_mach_limit_first() {
    // The narrower cone can feed the Lance on the way up. At either
    // edge below only the wider-range spike still captures useful air.
    let mut feed = installation(LanceRamjet, ConeInlet, 0.16, 3.);
    assert!(feed.pulse(0, 1.).thrust > 0.);
    for (atm, mach) in [(0.008, 3.), (0.08, 4.8)] {
        feed.pressure_atm = atm;
        feed.inlet_air = sample(atm, mach);
        feed.sites[3].spec = ConeInlet.spec();
        starved(&feed);
        feed.sites[3].spec = SpikeInlet.spec();
        assert!(feed.pulse(0, 1.).thrust > 0.);
        assert!(feed.part_supply(2, 0).intake > 0.);
    }
}

#[test]
fn unequal_requests_share_two_damaged_inlets_by_kg_per_second() {
    let (atm, mach) = (0.16, 3.);
    let mut dart = installation(DartRamjet, ConeInlet, atm, mach);
    let mut lance = installation(LanceRamjet, SpikeInlet, atm, mach);
    dart.apply_damage(0, &[0, 0, 0, 50]);
    lance.apply_damage(0, &[0, 0, 0, 75]);
    let air = dart.inlet_air;
    let (a, b) = (&dart.sites[2], &lance.sites[2]);
    let (cone, spike) = (&dart.sites[3], &lance.sites[3]);
    let captured = 0.5 * cone.spec.air_capture(atm, air, Vec3::Y)
        + 0.25 * spike.spec.air_capture(atm, air, Vec3::Y);
    let demand_a = 0.4 * a.spec.air_demand(atm, air, Vec3::Y);
    let demand_b = b.spec.air_demand(atm, air, Vec3::Y);
    assert!(demand_a > 0. && demand_b > 0. && captured > 0. && captured < demand_a + demand_b);
    let requests = [(a, 0.4), (spike, 0.), (b, 1.), (cone, 0.)];
    let allocation = Allocation::new(atm, air, None, requests.into_iter());
    let reversed = Allocation::new(atm, air, None, requests.into_iter().rev());
    assert_eq!(allocation.fraction(a), allocation.fraction(b));
    assert_eq!(reversed.fraction(a), allocation.fraction(a));
    close(
        demand_a * allocation.fraction(a) + demand_b * allocation.fraction(b),
        captured,
    );
    // At small throttle the remaining engine can use its whole request.
    let low = [(a, 0.01), (b, 0.), (cone, 0.), (spike, 0.)];
    assert_eq!(
        Allocation::new(atm, air, None, low.into_iter()).fraction(a),
        1.
    );
}

#[test]
fn mixed_ducts_do_not_cross_feed_when_both_classes_are_running() {
    for (motor, inlet, atm, mach) in [
        (Spear, RootInlet, 0.3, 2.1),
        (ArrowScramjet, RampInlet, 0.08, 4.6),
    ] {
        let ram = installation(LanceRamjet, SpikeInlet, atm, mach);
        let other = installation(motor, inlet, atm, mach);
        let (a, b) = (&ram.sites[2], &other.sites[2]);
        let (spike, duct) = (&ram.sites[3], &other.sites[3]);
        let both = [(a, 1.), (b, 0.5), (spike, 0.), (duct, 0.)];
        let share = |n| Allocation::new(atm, ram.inlet_air, None, both.into_iter().take(n));
        let full = share(4);
        assert!(full.fraction(a) > 0. && full.fraction(b) > 0.);
        assert_eq!(share(3).fraction(a), full.fraction(a));
        assert_eq!(share(3).fraction(b), 0.);
        assert_eq!(share(2).fraction(a), 0.);
    }
}

#[test]
fn only_airworthy_fueled_and_commanded_motors_request_a_share() {
    let mut feed = installation(LanceRamjet, ConeInlet, 0.16, 3.);
    let solo = feed.pulse(0, 1.);
    let share = feed.part_supply(2, 0).intake;
    assert!(share > 0. && share < 1.);
    let mut second = feed.sites[2].clone();
    second.network = 4;
    feed.sites.push(second);
    feed.tanks.push([0.; 3]);
    let alone = |feed: &Routing| {
        let burn = feed.pulse(0, 1.);
        assert_eq!(burn.outputs[4], 0.);
        close(burn.outputs[2], solo.thrust);
        close(burn.flow, solo.flow);
        close(feed.part_supply(2, 0).intake, share);
    };
    alone(&feed);
    feed.sites[4].network = feed.sites[2].network;
    feed.set_engine_active(4, 0, false);
    alone(&feed);
    feed.set_engine_active(4, 0, true);
    feed.sites[4].axis = Vec3::Y * -1.;
    alone(&feed);
    feed.sites[4].axis = Vec3::Y;
    feed.set_thrust_limit(4, 50);
    feed.apply_damage(0, &[0, 0, 0, 0, 50]);
    let both = feed.pulse(0, 1.);
    close(feed.part_supply(2, 0).intake, share / 1.25);
    close(both.outputs[2], 0.8 * solo.thrust);
    close(both.outputs[4], 0.2 * solo.thrust);
    close(both.flow, solo.flow);
    close(feed.pulse(0, 0.1 * share).thrust, 0.125 * solo.thrust);
}

#[test]
fn only_the_remaining_hull_shares_air_and_liquid_paths_stay_independent() {
    let mut feed = installation(ArrowScramjet, RampInlet, 0.07, 5.2);
    // Keep only the line between fuel tank and engine. The inlet has no
    // liquid path, but remains on the same airframe.
    feed.restrict([(1, 2)].into_iter());
    let full = feed.pulse(0, 1.);
    assert!(full.thrust > 0. && full.flow > 0.);
    let mut loose = feed.release(0, &Slots::all(4), Valves::direct(1.));
    loose.plan(&[0; 4]);
    close(loose.thrust, full.thrust);
    let mut split = loose.subset(&Slots::all(3));
    split.plan(&[0; 3]);
    assert_eq!((split.thrust, split.flow), (0., 0.));
    loose.isolate(&Slots::one(3));
    loose.plan(&[0; 4]);
    assert_eq!((loose.thrust, loose.flow), (0., 0.));
    // No state leaked back from either detached feed.
    close(feed.pulse(0, 1.).thrust, full.thrust);
    let mut no_fuel = feed.clone();
    no_fuel.restrict(std::iter::empty());
    assert!(!no_fuel.part_supply(2, 0).supplied);
    starved(&no_fuel);
    let mut damaged = feed.clone();
    damaged.apply_damage(0, &[0, 0, 0, 100]);
    starved(&damaged);
    feed.detach(&Slots::one(3));
    starved(&feed);
}

#[test]
fn conventional_integral_engines_do_not_compete_with_external_intakes() {
    let jet = installation(JT8D, RootInlet, 1., 0.);
    let expected = 38. / 148.3;
    for motor in [HF120, PW1524G, CaravanTurboprop] {
        let mut pod = installation(motor, RootInlet, 1., 0.);
        let baseline = pod.pulse(0, 1.);
        assert!(baseline.thrust > 0. && baseline.flow > 0.);
        pod.detach(&Slots::one(3));
        let engine = &pod.sites[2];
        let mixed = [(&jet.sites[2], 1.), (engine, 1.), (&jet.sites[3], 0.)];
        let share = Allocation::new(1., jet.inlet_air, None, mixed.into_iter());
        close(share.fraction(&jet.sites[2]), expected);
        assert_eq!(share.fraction(engine), 1.);
        close(pod.pulse(0, 1.).thrust, baseline.thrust);
    }
}
