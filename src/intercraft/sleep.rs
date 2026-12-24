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
    world.attitude.basis.nose = axis;
    world
        .attitude
        .match_surface_spin(world.body, world.airframe.properties(&world.stages).inertia);
    let mut piece = debris::release_whole(&world);
    let diameter = f64::from(Part::Tank.spec().width);
    let floor = Vec3::Y * (VALE_RADIUS + diameter * 0.5);
    let top = floor + Vec3::Y * (diameter + gap);
    (world.pos, piece.pos) = if craft_above {
        (top, floor)
    } else {
        (floor, top)
    };
    world.vel = Body::Vale.surface_velocity(world.pos);
    piece.vel = Body::Vale.surface_velocity(piece.pos);
    world.debris.push(piece);
    world
}

#[test]
fn narrow_hulls_at_rest_on_another_vehicle_can_sleep() {
    // Parallel to the spin axis, line support settles at the control rate.
    // East-west the shorter tanks can rock end to end at 60 Hz. Resolve
    // that case at 480 Hz and check the same sleep and wake transitions.
    for (axis, steps) in [(Vec3::Z, 1), (Vec3::X, 8)] {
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
            assert!(f.supports.iter().any(|s| s.asleep));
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
        f.time += CONTROL_DT;
        let rotation = f.body.rotation();
        f.pos = rotation.carry(top + drift * f.time, f.time);
        f.debris[0].pos = rotation.carry(bottom, f.time);
        f.supported_pair(0, 1, false, true);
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
