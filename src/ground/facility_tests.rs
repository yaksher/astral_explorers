use super::*;

// Measure against the pad's rotating tangent plane, independently of the
// contact query. A radial altimeter includes curvature off the pad axis.
fn at_pad(f: &Flight) -> Vec3 {
    f.body.rotation().carry(f.pos, -f.time) - Vec3::Y * EARTH_RADIUS
}

#[test]
fn t07_lander_sleeps_on_the_vab_roof_and_lifts_off_again() {
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaFaHa").unwrap()).unwrap();
    f.launch();
    f.set_throttle(0.);
    f.ground.release();
    let roof = Vec3::new(-85., 133.125, -56.);
    let standing = roof + Vec3::Y * f.center_altitude();
    f.pos = Vec3::Y * EARTH_RADIUS + standing + Vec3::Y * 0.05;
    f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 0.2;
    // The building stays at deck level even if the bed below is excavated.
    f.excavate_below(64., 16.).unwrap();
    f.step(3.);
    assert_eq!(f.status, Status::Landed, "at {:?}", at_pad(&f));
    assert!(f.ground.stationary().is_some());
    assert!((0.8..1.2).contains(&f.touchdown_speed));
    assert_eq!(f.impact_damage(), [0; 3]);
    let parked = at_pad(&f);
    assert!(
        (parked - standing).len() < 0.01,
        "{parked:?} vs {standing:?}"
    );
    f.step(120.);
    assert!((at_pad(&f) - parked).len() < 1e-6);
    f.set_throttle(1.);
    f.step(0.5);
    assert!(f.under_thrust() && !f.grounded());
    assert!(at_pad(&f).y > parked.y + 0.1);
}

#[test]
fn t07_only_the_loaded_roof_can_carry_a_short_slide() {
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    f.launch();
    f.set_throttle(0.);
    f.ground.release();
    let roof = Vec3::new(-85., 133.125, -56.);
    f.pos = site_world(roof + Vec3::Y * f.center_altitude(), 0.);
    f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 0.05;
    f.step(0.005);

    // Restart 20 micrometres off the same roof, moving 10 mm along it
    // in 1 ms. A fresh approach crosses the plane at about 250 µs.
    let sweep = f.sweep(f.airframe.properties(&f.stages), None);
    let down = f
        .attitude
        .basis
        .local(f.body.rotation().carry(Vec3::Y * -1., f.time));
    let height = sweep
        .hull
        .solids()
        .iter()
        .map(|s| {
            let p = sweep
                .hull
                .member_piece(s, f.gear)
                .deformed(sweep.hull.pose(s.slot));
            (p.support(down) - sweep.center).dot(down)
        })
        .fold(0., f64::max);
    let span = |f: &Flight, speed: f64, gap: f64, duration: f64| {
        let sweep = f.sweep(f.airframe.properties(&f.stages), Some(Vec3::ZERO));
        let sample = |t: f64| {
            let mut a = f.arc();
            a.time = t;
            let v = Vec3::new(10., -speed, 0.);
            a.local.r = site_world(roof + Vec3::Y * (height + gap) + v * (t - f.time), t);
            a.local.v = a.body.surface_velocity(a.local.r) + a.body.rotation().carry(v, t);
            Ok(a)
        };
        let start = sample(f.time).unwrap();
        let end = sample(f.time + duration).unwrap();
        sweep
            .building_event(start, end, &sample)
            .unwrap()
            .map(|(a, _)| a.time - start.time)
    };
    let probe = |f: &Flight, speed, gap| span(f, speed, gap, 0.001);
    assert_eq!(probe(&f, 0.08, 20e-6), None);
    let fast = probe(&f, 1600., 20e-6).unwrap();
    assert!((fast * 1600. - 20e-6).abs() < 1e-6, "{fast}");
    // A flexible member can withdraw twice before the predicted hit.
    // Bound the retry by a skin, but still recast a fast return exactly.
    let mut retry = f.clone();
    retry.ground.hulls[0].deform(&[Deflection {
        translation: Vec3::X * 1e-7,
        ..Default::default()
    }]);
    retry.time += 0.001;
    let t = retry.time;
    retry.ground.hulls[0].probed(t - 0.0002, t - 0.0001);
    retry.ground.hulls[0].probed(t - 0.0001, t);
    let check = probe(&retry, 0.6, 20e-6).unwrap();
    let overlap = check * 0.6 - 20e-6;
    assert!(
        (0.75 * contact::SKIN..=contact::SKIN).contains(&overlap),
        "{overlap}"
    );
    // With no gap to cross the normal contact solve can take this
    // whole millisecond. Repeating the skin limit could take 1,200
    // retries on a long rotating assembly already through a wall.
    assert_eq!(probe(&retry, 0.6, -0.0001), None);
    let fast = probe(&retry, 1600., 20e-6).unwrap();
    assert!((fast * 1600. - 20e-6).abs() < 1e-6, "{fast}");

    f.ground.hulls[0].invalidate_contact();
    let fresh = probe(&f, 0.08, 20e-6).unwrap();
    assert!((fresh - 250e-6).abs() < 2e-6, "{fresh}");

    // At a fresh touch, axial rotation sweeps the rim along the roof.
    // It should neither cut the slow slide short nor hide an inward kick.
    let basis = f.attitude.basis;
    let up = f.body.rotation().carry(Vec3::Y, f.time);
    let inertia = f.airframe.properties(&f.stages).inertia.body;
    f.attitude.momentum = basis.world(inertia.apply(basis.local(up * 20.)));
    assert_eq!(probe(&f, 0.08, 0.), None);
    // A whole frame of tangential spin used to allow less than 0.1 ms
    // per step. A shorter chord can certify much more of the slide.
    let slow = span(&f, 0.08, 0., CONTROL_DT).unwrap_or(CONTROL_DT);
    assert!(slow > 0.0005, "{slow}");
    let fast = span(&f, 1600., 0., CONTROL_DT).unwrap();
    assert!((0.0019..=0.002001).contains(&(fast * 1600.)), "{fast}");
    let strike = probe(&f, 1600., 0.).unwrap();
    assert!((0.0019..=0.002001).contains(&(strike * 1600.)), "{strike}");
}

#[test]
fn t07_crumpling_capsule_transfers_momentum_to_the_roof() {
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    f.launch();
    f.set_throttle(0.);
    f.ground.release();
    let roof = Vec3::new(-85., 133.125, -56.);
    f.pos = site_world(roof + Vec3::Y * (f.center_altitude() + 0.001), 0.);
    f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 65.;
    // The first pulse must keep the rim within the wall's sweep
    // allowance. The shell can still spend that work over later ticks.
    f.step(CONTROL_DT);
    let speed = -f.surface_velocity().y;
    assert!((0. ..=WALL_SPEED_LIMIT + 1e-5).contains(&speed), "{speed}");
    assert!(at_pad(&f).y > roof.y);
    f.step_to(0.01);
    let early = f.part_crush()[0].axial;
    assert!(early > 0. && early < 0.5);
    f.step_to(0.05);
    assert!(f.part_crush()[0].axial > 0.9);
    assert!(at_pad(&f).y > roof.y);
}

fn fly_past_vab(z: f64) -> Flight {
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    f.launch();
    f.set_throttle(0.);
    f.ground.release();
    f.pos = Vec3::new(-53., EARTH_RADIUS + 26., z);
    f.vel = f.body.surface_velocity(f.pos) - Vec3::X * 260.;
    f.step(0.3);
    f
}

#[test]
fn t07_fast_capsule_hits_the_side_of_the_vab() {
    let f = fly_past_vab(-56.);
    // At this height the eastern wall is x = -63. The low annex is clear.
    let p = at_pad(&f);
    assert!(p.x > -63. && p.y > 24., "crossed the wall at {p:?}");
    assert!(f.surface_velocity().x > -130.);
    assert_eq!(f.impact_damage(), [100]);
    assert_eq!(f.status, Status::Crashed);
}

#[test]
fn t07_fast_capsule_clears_the_vab_doors() {
    // Same pass just outside the protruding door jambs at z = -36.8.
    let f = fly_past_vab(-34.5);
    let p = at_pad(&f);
    assert!(p.x < -110. && p.y > 24., "stopped short at {p:?}");
    assert!(f.surface_velocity().x < -200.);
    assert_eq!(f.impact_damage(), [0]);
    assert_eq!(f.status, Status::Flying);
}

#[test]
fn t07_debris_strikes_the_tank_and_the_launch_tower() {
    use crate::facilities::{TANK_BANK, TOWER};
    for (target, y) in [(TANK_BANK, 5.), (TOWER, 14.), (TOWER, 99.)] {
        let x = f64::from(target[0]);
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
        let mut piece = Debris::unfired(&f, f.attitude.basis);
        piece.pos = Vec3::new(x, EARTH_RADIUS + y, 0.);
        piece.vel = piece.body.surface_velocity(piece.pos) - Vec3::Z * 120.;
        f.debris.push(piece);
        f.step(0.12);
        let piece = &f.debris[0];
        assert_eq!(piece.time, 0.12);
        assert!(
            piece.pos.z > f64::from(target[2]),
            "passed through x={x} to {:?}",
            piece.pos
        );
        assert!(piece.vel.z > -60., "x={x}, velocity {:?}", piece.vel);
        assert_eq!(piece.impact_damage(), [100]);
    }
}

#[test]
fn t07_wide_stack_gets_an_unobstructed_clamp_on_first_and_later_launches() {
    use crate::craft::stock::Tank;
    let mut design = Craft::decode("KSP7 0 AaBaBaBaBaBaCaDa").unwrap();
    // Two opposing lines of tanks, one pointing through the service arms.
    let mut host = design.attach(Tank, 3, 230, 0, 2).unwrap();
    for _ in 0..10 {
        host = design.attach(Tank, host, 0, 0, 1).unwrap();
    }
    let mut ship = Flight::try_new(&design).unwrap();
    assert!((at_pad(&ship).x - 80.).abs() < 0.01, "{:?}", at_pad(&ship));
    ship.add_ship(&design, Site::Apron).unwrap();
    assert!((at_pad(&ship.companions[0]).x + 80.).abs() < 0.01);
}

#[test]
fn t07_impulse_at_existing_tank_contact_does_not_cross_the_wall() {
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    f.launch();
    f.set_throttle(0.);
    f.ground.release();
    let width = f64::from(f.display_group().instances[0].part.spec().width);
    f.pos = Vec3::new(22., EARTH_RADIUS + 5., -7. + 0.5 * width);
    f.vel = f.body.surface_velocity(f.pos) - Vec3::Z * 1600.;
    let (hull, center) = f.geometry(f.airframe.properties(&f.stages));
    assert!(
        !hull
            .buildings(f.body, f.pos, 0., f.attitude.basis, center, f.gear)
            .is_empty()
    );
    f.step(0.015);
    assert!(at_pad(&f).z > -9., "crossed the tank at {:?}", at_pad(&f));
    assert_eq!(f.impact_damage(), [100]);
}

#[test]
fn t07_forecast_hits_rotating_tracking_station_between_clear_endpoints() {
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    f.launch();
    f.ground.release();
    let epoch = 3200.;
    let sample = |t: f64| {
        let mut arc = f.arc();
        arc.time = t;
        arc.local.r = site_world(Vec3::new(55. + 1200. * (t - epoch), 5., -56.), t);
        arc.local.v =
            arc.body.surface_velocity(arc.local.r) + arc.body.rotation().carry(Vec3::X * 1200., t);
        arc
    };
    let sweep = f.sweep(f.airframe.properties(&f.stages), None);
    let (at, event) = sweep
        .advance(
            sample(epoch),
            sample(epoch + 0.05),
            |t| Ok(sample(t)),
            &mut None,
        )
        .unwrap();
    assert_eq!(event, Some(Boundary::Ground));
    // The forecast holds attitude fixed in inertial axes, so the
    // projection of the capsule onto the office wall changes with time.
    let east = f
        .attitude
        .basis
        .local(f.body.rotation().carry(Vec3::X, at.time));
    let extent = sweep
        .hull
        .solids()
        .iter()
        .map(|solid| {
            let p = sweep.hull.member_piece(solid, f.gear).support(east);
            (p - sweep.center).dot(east)
        })
        .fold(0., f64::max);
    let wall = site_position(at.local.r, at.time).x + extent;
    assert!((wall - 65.5).abs() < 1e-6, "first hit at x = {wall}");
}

#[test]
fn facility_bounds_cover_every_piece_at_all_longitudes() {
    for &piece in crate::facilities::solids() {
        let (center, _) = piece.bounds();
        let half = piece.half_extents();
        for i in 0..8 {
            let sign = |mask| if i & mask == 0 { 1. } else { -1. };
            let corner = center + Vec3::new(half.x * sign(1), half.y * sign(2), half.z * sign(4));
            for t in [0., 2300., 11000.] {
                assert!(
                    buildings::nearby(Body::Earth, site_world(corner, t), t, 0.),
                    "{corner:?}"
                );
            }
        }
    }
}
