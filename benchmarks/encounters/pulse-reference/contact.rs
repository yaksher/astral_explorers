//! Isolate an offset contact at zero elapsed time. Resolve actual impulses,
//! folding, spin and damage without a gravity or propellant term.
use super::*;
use crate::airframe::Loads;

fn tanks(count: usize, branch: bool, gauge: u8) -> Flight {
    let mut craft = Craft::decode(&format!("KSP7 0 {}", "Ba".repeat(count))).unwrap();
    if branch {
        craft.attach(Part::GR1, 0, 0, 0, 2).unwrap();
    }
    for i in 0..count {
        let mut config = crate::craft::Config {
            fuel: 0,
            oxidizer: 0,
            ..Default::default()
        };
        if gauge != 100 {
            let mut shape = config.tank_shape(Part::Tank).unwrap();
            shape.frame_pct = gauge;
            config.tank = Some(shape);
        }
        craft.set_config(i, config).unwrap();
    }
    let mut f = Flight::try_new(&craft).unwrap();
    f.launch();
    f.set_sas(false);
    f.ground.release();
    f.attitude.momentum = Vec3::ZERO;
    f.pos = Vec3::Y * (EARTH_RADIUS + 665_000.);
    f
}

fn end(ship: &Flight) -> (usize, Vec3) {
    let a = ship.collider(0);
    let slot = (0..a.hull.damage.len())
        .filter(|&i| a.hull.member(i).0 == Part::Tank)
        .min_by(|&i, &j| a.hull.load_center(i).y.total_cmp(&a.hull.load_center(j).y))
        .unwrap();
    let lip = a.hull.load_center(slot) - Vec3::Y * (0.5 * f64::from(Part::Tank.spec().height));
    (slot, a.basis.world(lip - a.props.center))
}

fn totals(pair: &Flight, origin: Vec3) -> (Vec3, Vec3, f64) {
    let mut linear = Vec3::ZERO;
    let mut angular = Vec3::ZERO;
    let mut energy = 0.;
    for i in 0..2 {
        let f = pair.collider(i);
        let p = f.vel * f.props.mass;
        let l = if let Some(ship) = pair.ship(i) {
            ship.angular_momentum()
        } else {
            pair.piece(i).angular_momentum()
        };
        linear = linear + p;
        angular = angular + l + (f.pos - origin).cross(p);
        energy += 0.5 * (p.dot(f.vel) + l.dot(pair.collider(i).spin));
    }
    (linear, angular, energy)
}

#[derive(Debug)]
struct Budget {
    dense: f64,
    estimate: Option<f64>,
    fold: f64,
    pending: f64,
    depth: f32,
    spin_delta: f64,
}

impl Budget {
    fn paid(&self) -> f64 {
        self.fold + self.pending
    }
}

// Infer the wrench from changes of the two rigid momenta, separately
// from the solver's row impulses and the post-crush residual pulse.
fn budget(before: &Flight, after: &Flight, slot: usize) -> Budget {
    let basis = before.attitude.basis;
    let original = before.collider(0);
    let row = before.physical_row();
    let fuel = &before.stages[row].loads;
    let mut loads = vec![Loads::default(); fuel.len()];
    let dp = basis.local((after.vel - before.vel) * before.mass());
    let dl = basis.local(after.angular_momentum() - before.angular_momentum());
    let r = original.hull.load_center(slot) - original.props.center;
    loads[slot] = Loads {
        force: dp,
        torque: dl - r.cross(dp),
    };
    let dense = before.structure.dense_pulse_work(row, fuel, &loads);
    let estimate = before
        .structure
        .clone()
        .checked_estimate(row, fuel, &mut loads, false);
    let momentum = basis.local(after.angular_momentum());
    let old = original.props.inertia.inverse.apply(momentum);
    let new = basis.local(after.collider(0).spin);
    Budget {
        dense,
        estimate,
        fold: after.ground.crush.axial_work(after.collider(0).hull),
        pending: after.pending_work(),
        depth: after.part_crush().get(slot).map_or(0., |v| v.axial),
        spin_delta: 0.5 * momentum.dot(new - old),
    }
}

fn strike(long: usize, short: usize, gauge: u8, reverse: bool) -> [Budget; 2] {
    let mut a = tanks(long, true, 100);
    let mut b = tanks(short, false, gauge);
    let normal = a.attitude.basis.nose * -1.;
    let offset = a.attitude.basis.right * 0.5;
    b.attitude.basis.nose = normal;
    a.vel = normal * 25.;
    b.vel = normal * -25.;
    let (x, left) = end(&a);
    let (y, right) = end(&b);
    b.pos = a.pos + left - right + offset;
    let (mut pair, other, slots, arm_a, arm_b, normal) = if reverse {
        (
            b,
            a,
            [y, x],
            right - offset * 0.5,
            left + offset * 0.5,
            normal * -1.,
        )
    } else {
        (
            a,
            b,
            [x, y],
            left + offset * 0.5,
            right - offset * 0.5,
            normal,
        )
    };
    pair.companions.push(other.into());
    let before = pair.clone();
    let mut w = Workspace::default();
    w.contacts.push(Constraint::new(
        [0, 1],
        slots,
        Touch {
            time: 0.,
            normal,
            arm_a,
            arm_b,
            penetration: 0.,
        },
    ));
    w.resolve(&mut pair, 0., false);
    let hit = pair.last_collision.unwrap();
    assert_eq!(hit.parts, [Part::Tank; 2]);
    assert_eq!(pair.collision_count, 1);
    assert!((hit.closing_speed - 50.).abs() < 1e-9);
    let origin = pair.pos + Vec3::new(3., 4., 5.);
    let (p, l, e) = totals(&before, origin);
    let (q, k, after) = totals(&pair, origin);
    assert!((q - p).len() < 1e-7 && (l - k).len() < 1e-6);
    assert!((e - after - hit.dissipated).abs() < 1e-5);
    let mut sides =
        [0, 1].map(|i| budget(before.ship(i).unwrap(), pair.ship(i).unwrap(), slots[i]));
    if reverse {
        sides.reverse();
    }
    let loss = hit.dissipated + sides.iter().map(|s| s.spin_delta).sum::<f64>();
    eprintln!(
        "tanks {long}/{short} gauge={gauge} reverse={reverse} original_loss={loss} {sides:?}"
    );
    assert!((sides[0].paid() + sides[1].paid() - loss).abs() < 1e-5);
    for s in &sides {
        assert!(s.fold >= 0. && s.pending >= 0.);
        if let Some(work) = s.estimate {
            assert!((work - s.dense).abs() < 1e-7 * (1. + s.dense));
        }
    }
    sides
}

#[test]
fn pulse_reference_contact() {
    for (long, short, gauge) in [
        (2, 1, 100),
        (12, 1, 100),
        (12, 2, 100),
        (12, 2, 200),
        (12, 3, 50),
    ] {
        let first = strike(long, short, gauge, false);
        let second = strike(long, short, gauge, true);
        assert!(first[0].fold > 0. && first[0].depth > 0.);
        if long == 2 {
            assert!(first[0].estimate.is_some());
            assert_eq!(first[1].paid(), 0.);
            assert_eq!(first[1].depth, 0.);
        } else {
            assert!(first[0].estimate.is_none());
            assert!((first[0].paid() - first[1].paid()).abs() < 1e-5);
            assert!(first[1].fold > 0. && first[1].depth > 0.);
            if gauge == 200 {
                let share = first[1].dense / (first[0].dense + first[1].dense);
                assert!(share < 0.06);
                assert!(first[1].fold > 9. * share * (first[0].paid() + first[1].paid()));
            }
        }
        for (a, b) in first.iter().zip(second) {
            assert_eq!(a.depth, b.depth);
            assert!((a.fold - b.fold).abs() < 1e-5);
            assert!((a.paid() - b.paid()).abs() < 1e-5);
        }
    }
}

// Apply the actual post-contact pulse by itself on a clone. Holding
// external loads and spin at zero isolates its first material interval.
fn first_step(ship: &Flight) {
    let mut frame = ship.structure.clone();
    let mut tail = ship.ground.pending.clone();
    let loads = vec![Loads::default(); tail.len()];
    let (s, elapsed) = frame.respond(
        &ship.stages,
        Vec3::ZERO,
        &loads,
        &mut tail,
        (1. / 960.).into(),
        |_, _| {},
    );
    let remaining = tail.iter().map(|p| p.joules).sum::<f64>();
    let transferred = s.elastic_energy + s.vibration_energy + s.plastic_energy + s.damping_loss;
    eprintln!(
        "step seconds={elapsed} work={} transferred={transferred} plastic={} flex={} remaining={remaining}",
        s.pulse_work, s.plastic_energy, s.flex
    );
    assert!(elapsed > 0. && s.flex > 0. && s.pulse_work > 0.);
    assert!(s.pulse_loss >= 0. && remaining >= 0.);
    assert!((ship.pending_work() - remaining - s.pulse_loss - s.pulse_work).abs() < 1e-6);
    assert!((transferred - s.pulse_work).abs() < 1e-6 * s.pulse_work);
}

// Same geometry as the hard-impact probe, launched through the full
// contact search. Both top caps have bonded backing and no free end.
#[test]
fn pulse_reference_offset_caps() {
    for (left, right) in [(12, 3), (3, 12), (16, 8), (8, 16)] {
        let mut pilot = tanks(left, true, 100);
        let mut target = tanks(right, true, 100);
        let n = pilot.attitude.basis.nose;
        target.attitude.basis = target.attitude.basis.turn(Vec3::Z * std::f64::consts::PI);
        let spacing = pilot.collider(0).reach(n) + target.collider(0).reach(n * -1.) + 0.04;
        target.pos = pilot.pos + n * spacing + pilot.attitude.basis.right * 0.5;
        pilot.vel = n * 25.;
        target.vel = n * -25.;
        pilot.debris.push(debris::release_whole(&target));
        let mut free = pilot.clone();
        pilot.time_warp_to(1., 1_000.);
        let hit = pilot.last_collision.unwrap();
        assert_eq!(hit.time, pilot.time);
        assert!((hit.time - 0.0008).abs() < 1e-9);
        assert!((hit.closing_speed - 50.).abs() < 1e-6);
        assert_eq!(hit.parts, [Part::Tank; 2]);
        assert_eq!(pilot.collision_count, 1);
        assert!(free.unopposed(pilot.time, None).is_none());
        let (p, l, e) = totals(&free, free.pos);
        let (q, k, after) = totals(&pilot, free.pos);
        assert!((q - p).len() < 1e-6 && (l - k).len() < 1e-5);
        assert!((e - after - hit.dissipated).abs() < 1e-4);
        let mut dense = [0.; 2];
        for (id, model) in [&free, &target].into_iter().enumerate() {
            let view = free.collider(id);
            let dp = view
                .basis
                .local((pilot.collider(id).vel - view.vel) * view.props.mass);
            let delta = if id == 0 {
                pilot.angular_momentum() - free.angular_momentum()
            } else {
                pilot.debris[0].angular_momentum() - free.debris[0].angular_momentum()
            };
            let r = view.hull.load_center(0) - view.props.center;
            let row = model.physical_row();
            let fuel = &model.stages[row].loads;
            let mut loads = vec![Loads::default(); fuel.len()];
            loads[0] = Loads {
                force: dp,
                torque: view.basis.local(delta) - r.cross(dp),
            };
            dense[id] = model.structure.dense_pulse_work(row, fuel, &loads);
            let estimate =
                model
                    .structure
                    .clone()
                    .checked_estimate(row, fuel, &mut loads.clone(), true);
            eprintln!(
                "caps {left}/{right} body={id} source={:?} estimate={estimate:?}",
                loads[0]
            );
            if env!("PULSE_CHECK") == "candidate" {
                assert!((estimate.unwrap() - dense[id]).abs() < 1e-7 * dense[id]);
            }
        }
        let share = dense[0] / (dense[0] + dense[1]);
        let actual = pilot.pending_work() / hit.dissipated;
        let expected = if env!("PULSE_CHECK") == "candidate" {
            share
        } else {
            0.5
        };
        eprintln!(
            "caps {left}/{right} loss={} dense={dense:?} share={share} actual={actual}",
            hit.dissipated
        );
        assert!((share - 0.5).abs() > 0.1);
        assert!((actual - expected).abs() < 1e-8);
        assert!(
            (pilot.pending_work() + pilot.debris[0].pending_work() - hit.dissipated).abs() < 1e-5
        );
        assert!(pilot.part_crush().is_empty() && pilot.debris[0].part_crush().is_empty());
        first_step(&pilot);
    }
}

// Unlike a second sweep with pilots exchanged, these permutations preserve
// all physical input, including the exact points chosen on both rims.
#[test]
fn pulse_reference_patch_order() {
    let mut pair = tanks(12, true, 100);
    let mut target = tanks(3, true, 100);
    let basis = pair.attitude.basis;
    target.attitude.basis.nose = basis.nose * -1.;
    let arms = [&pair, &target].map(|ship| {
        let view = ship.collider(0);
        let cap = view.hull.load_center(0) + Vec3::Y * (0.5 * f64::from(Part::Tank.spec().height));
        view.basis.world(cap - view.props.center)
    });
    target.pos = pair.pos + arms[0] - arms[1] + basis.right * 0.5;
    pair.companions.push(target.into());
    // 10 and 20 kN s at -0.125 and +0.5 m give a centre of
    // pressure 7/24 m right of the first axis and 5/24 m left of the second.
    let dense = [0, 1].map(|i| {
        let ship = pair.ship(i).unwrap();
        let row = ship.physical_row();
        let fuel = &ship.stages[row].loads;
        let mut loads = vec![Loads::default(); fuel.len()];
        loads[0].force = Vec3::Y * -30_000.;
        loads[0].torque = Vec3::Z * [-8_750., 6_250.][i];
        ship.structure.dense_pulse_work(row, fuel, &loads)
    });
    let share = dense[0] / (dense[0] + dense[1]);
    let expected = if env!("PULSE_CHECK") == "candidate" {
        share
    } else {
        0.5
    };
    assert!((share - 0.5).abs() > 0.1);
    for ids in [[0, 1], [1, 0]] {
        let normal = basis.nose * if ids[0] == 0 { 1. } else { -1. };
        let mut patch = [(-0.125, 10_000.), (0.5, 20_000.)].map(|(x, push)| {
            let levers = [arms[0] + basis.right * x, arms[1] + basis.right * (x - 0.5)];
            let mut c = Constraint::new(
                ids,
                [0; 2],
                Touch {
                    time: 0.,
                    normal,
                    arm_a: levers[ids[0]],
                    arm_b: levers[ids[1]],
                    penetration: 0.,
                },
            );
            c.before = normal * -50.;
            c.push = push;
            c.loss = 25. * push;
            c
        });
        let actual = pair.pulse_share(&patch);
        patch.reverse();
        let permuted = pair.pulse_share(&patch);
        eprintln!(
            "patch {ids:?} dense={dense:?} share={share} actual={actual} permuted={permuted}"
        );
        let expected = if ids[0] == 0 { expected } else { 1. - expected };
        assert!((actual - expected).abs() < 1e-8);
        assert!((permuted - actual).abs() < 1e-12);
    }
}
