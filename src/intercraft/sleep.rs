use super::*;

fn horizontal_tanks(craft_above: bool, gap: f64, axis: Vec3) -> Flight {
    let mut tank = Craft::decode("KSP7 0 Ba").unwrap();
    tank.set_config(
        0,
        crate::craft::Config {
            fuel: 0,
            oxidizer: 0,
            ..Default::default()
        },
    )
    .unwrap();
    let mut world = Flight::formation(&tank, Site::Orbit).unwrap();
    world.set_sas(false);
    world.attitude.basis = rotation::Basis {
        nose: axis,
        right: if axis == Vec3::X { Vec3::Z } else { Vec3::X },
    };
    world
        .attitude
        .match_surface_spin(world.body, world.airframe.properties(&world.stages).inertia);
    let mut piece = debris::release_whole(&world);
    let diameter = f64::from(Part::Tank.spec().width);
    let floor = Vec3::Y * (EARTH_RADIUS + diameter * 0.5);
    let top = floor + Vec3::Y * (diameter + gap);
    (world.pos, piece.pos) = if craft_above {
        (top, floor)
    } else {
        (floor, top)
    };
    world.vel = Body::Earth.surface_velocity(world.pos);
    piece.vel = Body::Earth.surface_velocity(piece.pos);
    world.debris.push(piece);
    world
}

#[test]
fn narrow_hulls_at_rest_on_another_vehicle_can_sleep() {
    // Both line orientations must settle at the ordinary control rate.
    for (axis, steps) in [(Vec3::Z, 1), (Vec3::X, 1), (Vec3::X, 8)] {
        for craft_above in [true, false] {
            let mut f = horizontal_tanks(craft_above, 0., axis);
            for _ in 0..240 * steps {
                f.step(CONTROL_DT / f64::from(steps));
                assert!(!f.encounters.limited);
                if f.time < ground::rest_interval(false) {
                    assert!(!f.grounded() && !f.debris[0].parked());
                }
            }
            assert!(
                f.grounded() && f.debris[0].parked(),
                "craft above = {craft_above}, axis = {axis:?}"
            );
            assert_eq!(f.supports.sleeping.len(), 2);
            let before = [f.pos, f.debris[0].pos];
            f.step(180.);
            for (old, new) in before.into_iter().zip([f.pos, f.debris[0].pos]) {
                assert!((f.body.rotation().carry(old, 180.) - new).len() < 1e-6);
            }
            if craft_above {
                f.remove_debris(&[0]).unwrap();
                assert!(!f.grounded());
            } else {
                f.focus_ship(0).unwrap();
                assert!(!f.grounded() && !f.debris[0].parked());
            }
        }
    }
}

#[test]
fn a_slow_slide_across_a_narrow_support_is_not_rest() {
    let mut f = horizontal_tanks(true, 0., Vec3::Z);
    let top = f.pos;
    let bottom = f.debris[0].pos;
    let drift = Vec3::X * 0.02;
    assert!(ground::quiet(drift, Vec3::ZERO));
    for _ in 0..60 {
        let rotation = f.body.rotation();
        f.pos = rotation.carry(top + drift * f.time, f.time);
        f.vel = f.body.surface_velocity(f.pos);
        f.debris[0].pos = rotation.carry(bottom, f.time);
        f.debris[0].vel = f.body.surface_velocity(f.debris[0].pos);
        f.step(CONTROL_DT);
        assert!(!f.grounded() && !f.debris[0].parked());
    }
}

#[test]
fn falling_vehicle_wakes_a_parked_hull_in_either_role() {
    for craft_above in [true, false] {
        let mut f = horizontal_tanks(craft_above, 0.02, Vec3::Z);
        let bottom = usize::from(craft_above);
        f.park_body(bottom);
        if craft_above {
            f.vel.y -= 2.;
        } else {
            f.debris[0].vel.y -= 2.;
        }
        assert!(f.collider(bottom).rest);
        f.step(CONTROL_DT);
        assert!(f.collision_count > 0);
        assert!(!f.collider(bottom).rest);
        assert_eq!(f.time, CONTROL_DT);
    }
}

#[test]
fn t05_dormant_piles_wake_locally_on_impact_and_removal() {
    // The piloted hull is on the bottom. Only it touches terrain.
    let mut f = horizontal_tanks(false, 0., Vec3::Z);
    let d = f64::from(Part::Tank.spec().width);
    let mut next = f.debris[0].clone();
    next.pos = next.pos + Vec3::Y * d;
    next.vel = f.body.surface_velocity(next.pos);
    f.debris.push(next);
    // A second stack shares the ground, not the load path.
    for i in 0..2 {
        let mut p = f.debris[0].clone();
        p.pos = (f.pos + Vec3::Y * (d * i as f64)).rotated(Vec3::Z, 0.0002);
        p.vel = f.body.surface_velocity(p.pos);
        f.debris.push(p);
    }
    for _ in 0..90 {
        f.step(CONTROL_DT);
    }
    let asleep = |f: &Flight| [0, 1, 2, 3, 4].map(|i| f.collider(i).rest);
    assert_eq!(asleep(&f), [true; 5]);
    let before = [0, 1, 2, 3, 4].map(|id| f.collider(id).pos);
    let start = f.time;
    f.time_warp_to(start + 1800., 1000.);
    assert_eq!(f.time, start + 1800.);
    assert_eq!(
        (
            f.encounters.trials,
            f.encounters.batches,
            f.encounters.casts
        ),
        (0, 0, 0)
    );
    for (id, old) in before.into_iter().enumerate() {
        let now = f.collider(id);
        assert!((now.pos - f.body.rotation().carry(old, 1800.)).len() < 1e-6);
    }
    let mut piloted = f.clone();
    piloted.steer(1., 0., 0.);
    piloted.step(CONTROL_DT);
    assert_eq!(asleep(&piloted), [false, false, false, true, true]);
    let mut removed = f.clone();
    removed.remove_debris(&[0]).unwrap();
    assert!(!removed.grounded() && !removed.debris[0].parked());
    assert!(removed.debris[1..].iter().all(Debris::parked));
    let mut falling = f.debris[1].clone();
    falling.wake();
    let up = f.up();
    falling.pos = falling.pos + up * (d + 0.02);
    falling.vel = f.body.surface_velocity(falling.pos) - up * 2.;
    f.debris.push(falling);
    let impacts = f.collision_count;
    f.step(CONTROL_DT);
    assert!(f.collision_count > impacts);
    assert_eq!(asleep(&f), [false, false, false, true, true]);
}

#[test]
fn a_tall_stack_can_settle_in_either_body_order() {
    for reverse in [false, true] {
        let d = f64::from(Part::Tank.spec().width) + 0.001;
        let mut f = horizontal_tanks(false, 0.001, Vec3::Z);
        for level in 2..8 {
            let mut p = f.debris[0].clone();
            p.pos = f.pos + Vec3::Y * (d * f64::from(level));
            p.vel = f.body.surface_velocity(p.pos);
            f.debris.push(p);
        }
        if reverse {
            f.debris.reverse()
        }
        for _ in 0..90 {
            f.step(CONTROL_DT);
        }
        assert_eq!(f.supports.sleeping.len(), 8);
        assert!(f.grounded() && f.debris.iter().all(Debris::parked));
    }
}
