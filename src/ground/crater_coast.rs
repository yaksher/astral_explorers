//! Independent contact checks for inland impact bowls and wet excavations.
use super::*;
use crate::{
    pilot::{Command, Run},
    recording::Session,
};

const EARTH: Body = Body::Earth;
const RIM: f64 = 8.;
const DEPTH: f64 = 0.22 * RIM;

fn site(x: f64) -> Vec3 {
    Vec3::new(x, EARTH_RADIUS, -120.).normalized()
}

// Transfer a stock Sea Drop capsule to a specified point. Its original
// lowest feature starts 2.5 m clear of the reference sphere.
fn capsule(terrain: Terrain, fixed: Vec3, keel: f64, descent: f64) -> Flight {
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    f.drop_offshore();
    f.set_terrain(terrain);
    f.pos = fixed * (f.pos.len() - 2.5 + keel);
    f.vel = EARTH.surface_velocity(f.pos) - fixed * descent;
    f.attitude.basis.nose = fixed;
    f.attitude.basis.right = fixed.clockwise().normalized();
    f.attitude
        .match_surface_spin(EARTH, f.airframe.properties(&f.stages).inertia);
    f
}

#[test]
fn hardware_strike_leaves_a_dry_floor_across_the_meridian() {
    let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
    let mut tank = craft.config(1).unwrap();
    tank.fuel = 0;
    tank.oxidizer = 0;
    craft.set_config(1, tank).unwrap();
    for x in [90., 0.01] {
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_autopilot(false);
        f.set_throttle(0.);
        f.pos = site(x) * (f.pos.len() + 0.001);
        f.vel = EARTH.surface_velocity(f.pos) - Vec3::Y * 160.;
        f.step(0.01);
        assert!(f.time > 0. && !f.encounters.limited);
        let (_, center, _, radius) = f.terrain.damage_regions().next().unwrap();
        let up = EARTH.rotation().carry(center.normalized(), f.time);
        let s = f.terrain.survey(EARTH, up, f.time);
        let floor = s.surface.floor(EARTH);
        eprintln!(
            "strike x={x} radius={radius} floor={floor} visible={}",
            s.surface.height
        );
        assert!(s.surface.scar > 0.99 && (floor + 0.22 * radius).abs() < 1e-7);
        assert_eq!(s.surface.height, floor);
        assert_eq!(f.terrain.height(EARTH, up, f.time), floor);
    }
}

#[test]
fn support_lost_to_a_bowl_rests_again_below_sea_level_after_restore() {
    let p = site(0.);
    let mut f = capsule(Terrain::default(), p, 0.05, 0.2);
    f.step(3.);
    assert_eq!(f.status, Status::Landed);
    let original = f.center_altitude();
    let mut ground = f.terrain.clone();
    ground.crater(EARTH, p, RIM).unwrap();
    assert_eq!(f.set_terrain(ground), 1);
    assert_eq!(f.status, Status::Flying);
    let gap = f.altitude();

    // Resume while the keel has crossed the old waterline. Keep an
    // uninterrupted simulation as the control for the saved writer.
    let mut live = Session::unrecorded(Run::new(f));
    for _ in 0..12 {
        live.tick();
    }
    live.command(Command::Suspend(true));
    let saved = live.snapshot().unwrap();
    let mut loaded = Session::from_snapshot(&saved).unwrap();
    assert_eq!(saved, loaded.snapshot().unwrap());
    let mut wet = false;
    for session in [&mut live, &mut loaded] {
        session.command(Command::Suspend(false));
        for _ in 0..180 {
            let start = session.run().sim.time;
            session.tick();
            let f = &session.run().sim;
            assert!(f.time > start && !f.encounters.limited);
            wet |= f.attitude.water.is_some();
        }
        session.command(Command::Suspend(true));
    }
    assert_eq!(live.snapshot().unwrap(), loaded.snapshot().unwrap());
    let f = &loaded.run().sim;
    let drop = original - f.center_altitude();
    eprintln!(
        "support gap={gap} drop={drop} water={wet} guidance={} touchdown={}",
        f.guidance(),
        f.touchdown_speed
    );
    assert!((gap - DEPTH).abs() < 1e-4 && (drop - DEPTH).abs() < 0.001);
    assert!(!wet && f.touchdown_speed > 5. && f.altitude() < 0.001);
    assert_eq!(f.status, Status::Landed);
    let mut held = f.clone();
    held.step(21_600.);
    assert!((held.center_altitude() - f.center_altitude()).abs() < 1e-7);
    assert!(held.altitude() < 0.001 && held.surface_velocity().len() < 1e-8);
}

#[test]
fn fast_sweep_crosses_the_old_waterline_before_touching_the_bowl() {
    let p = site(0.);
    let speed = 8000.;
    let mut ground = Terrain::default();
    ground.crater(EARTH, p, RIM).unwrap();
    ground.trough(EARTH, site(-2.), site(2.), 1., 0.10).unwrap();
    let f = capsule(ground, p, 0.25, speed);
    let props = f.airframe.properties(&f.stages);
    let first = f.arc();
    assert!(first.high_energy(props.mass, &f.attitude, props.inertia));
    let sweep = f
        .sweep(props, Some(Vec3::ZERO))
        .for_motion(first, props.mass);
    let sample = |t| {
        let mut a = first;
        a.time = t;
        let up = EARTH.rotation().carry(p, t);
        a.local.r = up * (first.local.r.len() - speed * t);
        a.local.v = EARTH.surface_velocity(a.local.r) - up * speed;
        a
    };
    let arrive = |t| {
        sweep
            .advance(first, sample(t), |u| Ok(sample(u)), &mut None)
            .unwrap()
    };
    let (at, event) = arrive(0.0003);
    let expected = (0.25 + DEPTH) / speed;
    eprintln!("sweep t={} event={event:?} expected={expected}", at.time);
    assert_eq!(event, Some(Boundary::Ground));
    assert!((at.time - expected).abs() < 1e-9);
    let clear = expected - 1e-6;
    let (end, event) = arrive(clear);
    assert_eq!((end.time, event), (clear, None));
    assert!((sweep.gap(end, clear) - 0.008).abs() < 1e-6);
}

#[test]
fn tilted_dry_patch_crosses_the_apron_edge_on_a_rotating_earth() {
    // The crater straddles the 300 m apron edge. Its inner half has no rim.
    let center = Vec3::new(300., EARTH_RADIUS, 0.).normalized();
    let mut ground = Terrain::default();
    ground.crater(EARTH, center, RIM).unwrap();
    let floor = |u: Vec3| {
        let d = (u - center).len() * EARTH_RADIUS;
        assert!(d < 0.68 * RIM);
        crate::terrain::height(EARTH, u, 0.) - DEPTH * (1. - (d / RIM).powi(2)).powi(2)
    };
    for t in [0., 21_600., 127_000.] {
        for dx in [-3., -0.01, 0.01, 3.] {
            let fixed = Vec3::new(300. + dx, EARTH_RADIUS, 0.).normalized();
            let up = EARTH.rotation().carry(fixed, t);
            let h = floor(fixed);
            let ground_point = fixed * (EARTH_RADIUS + h);
            let east = fixed.clockwise().normalized();
            let north = fixed.cross(east);
            let slope = |d| {
                (floor((ground_point + d).normalized()) - floor((ground_point - d).normalized()))
                    * 0.5
            };
            let n = (fixed - east * slope(east) - north * slope(north)).normalized();
            let normal = EARTH.rotation().carry(n, t);
            let survey = ground.survey(EARTH, up, t);
            assert!((survey.surface.height - h).abs() < 1e-7);
            assert!((survey.normal - normal).len() < 1e-7);
            assert!(
                (survey.velocity - EARTH.surface_velocity(up * (EARTH_RADIUS + h))).len() < 1e-7
            );
            let r = up * (EARTH_RADIUS + h + 0.1);
            let q = Location {
                body: EARTH,
                time: t,
                r,
            };
            let (patch, solid) = q.patch(0.11, false, &ground).unwrap();
            assert!(solid);
            assert!((patch.tangent(r).1 - 0.1 * normal.dot(up)).abs() < 1e-6);
            assert!(q.patch(0.09, false, &ground).is_err());
        }
    }
}

#[test]
fn real_shore_and_manual_pool_apply_water_force_above_the_deeper_bed() {
    // Find a 5 cm natural shoal along the equatorial Sea Drop route.
    let mut source = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    source.drop_offshore();
    let (mut dry, mut wet) = (Vec3::Y, source.up());
    for _ in 0..48 {
        let p = (dry + wet).normalized();
        if crate::terrain::sample(EARTH, p, 0.).floor(EARTH) < -0.05 {
            wet = p;
        } else {
            dry = p;
        }
    }
    for (p, manual) in [(wet, false), (site(128.), true)] {
        let mut ground = Terrain::default();
        if manual {
            ground.excavate(EARTH, p, 8., 0.05).unwrap();
        }
        ground.crater(EARTH, p, RIM).unwrap();
        let mut f = capsule(Terrain::decode(&ground.encode()).unwrap(), p, 0.05, 1.);
        // Cross the newly raised bank from the water side. A centimetre
        // probe step cannot jump from sea level to the bottom of the bowl.
        let t = 127_000.;
        let mut previous = 0.;
        let mut crossed = false;
        for i in 0..=800 {
            let fixed = (p * EARTH_RADIUS + p.clockwise().normalized() * (0.01 * f64::from(i)))
                .normalized();
            let up = EARTH.rotation().carry(fixed, t);
            let floor = ground.sample(EARTH, fixed, 0.).floor(EARTH);
            let h = f.terrain.height(EARTH, up, t);
            assert!((h - floor.max(0.)).abs() < 1e-7);
            assert!((h - previous).abs() < 0.02);
            crossed |= h > 0.;
            previous = h;
        }
        assert!(crossed);
        assert!((f.altitude() - 0.05).abs() < 1e-6);
        f.step(0.14);
        let w = f.immersion().unwrap();
        eprintln!(
            "wet manual={manual} volume={} depth={} buoyancy={} force={:?}",
            w.volume, w.depth, w.buoyancy, w.force
        );
        assert!((w.depth - DEPTH - 0.05).abs() < 0.001);
        assert!(w.volume > 0. && w.buoyancy > 0. && w.force.y > w.buoyancy);
        assert_eq!(f.touchdown_speed, 0.);
        assert!(f.waterline().is_some());
    }
}

#[test]
fn a_distant_pool_wakes_support_only_when_the_bowls_connect() {
    const WIDTH: f64 = 10.;
    let p = site(0.);
    let mut chain = Terrain::default();
    // Adjacent depressions meet near 0.8 R. At either centre the next
    // raised rim is beyond the one-metre stencil.
    for i in 0..=6 {
        chain
            .crater(EARTH, site(16. * f64::from(i)), WIDTH)
            .unwrap();
    }
    let mut f = capsule(chain.clone(), p, -2.15, 0.25);
    f.step(3.);
    assert_eq!(f.status, Status::Landed);
    assert!(f.immersion().is_none());
    let start = f.center_altitude();
    for (offset, connects) in [(16., false), (12., true)] {
        let mut next = chain.clone();
        next.excavate(EARTH, site(96. + offset), 5., 1.).unwrap();
        let restored = Terrain::decode(&next.encode()).unwrap();
        let s = restored.sample(EARTH, p, 0.);
        assert_eq!(s.height > s.floor(EARTH), connects);
        let mut trial = f.clone();
        assert_eq!(trial.set_terrain(restored), usize::from(connects));
        trial.step(0.1);
        assert_eq!(trial.immersion().is_some(), connects);
        if connects {
            assert!(trial.center_altitude() > start + 0.01);
        } else {
            assert!((trial.center_altitude() - start).abs() < 1e-7);
        }
    }
}

#[test]
fn a_skid_connected_pool_still_displaces_a_fast_capsule() {
    let p = site(64.);
    // Repeat the strike until the small-tile contact cache has to fall
    // back to a full walk. The groove connects a pool to the bowl, but
    // misses the point beneath the capsule.
    for (count, radius) in [(1, RIM), (24, 0.8)] {
        let mut t = Terrain::default();
        for _ in 0..count {
            t.crater(EARTH, p, radius).unwrap();
        }
        t.excavate(EARTH, site(80.), 2., 0.4).unwrap();
        let dry = t.clone();
        t.trough(EARTH, site(64.5), site(80.), 0.4, 0.06).unwrap();
        for (speed, fast) in [(24., false), (26., true)] {
            let mut f = capsule(Terrain::decode(&t.encode()).unwrap(), p, -0.1, speed);
            let props = f.airframe.properties(&f.stages);
            assert_eq!(
                f.arc().high_energy(props.mass, &f.attitude, props.inertia),
                fast
            );
            let floor = dry.for_contact(fast).fixed_levels(EARTH, p);
            assert_eq!(floor.height, floor.floor);
            assert_eq!(f.altitude(), 0.);
            f.step(0.0001);
            let wet = f.immersion().unwrap();
            assert!(f.time > 0. && !f.encounters.limited);
            assert!(wet.force.y > wet.buoyancy && wet.buoyancy > 0.);
            assert!((wet.depth + floor.floor).abs() < 1e-4);
        }
    }
}

#[test]
fn a_last_dry_stroke_can_reach_water_when_the_journal_is_full() {
    // Fill with distant, disjoint impacts. Leave precisely three records
    // for the local bowl, short groove and manual pool.
    const LIMIT: usize = 16_384;
    let mut ground = Terrain::default();
    for i in 0..LIMIT - 3 {
        let x = 500. + 32. * (i % 128) as f64;
        let z = 500. + 32. * (i / 128) as f64;
        ground
            .crater(EARTH, Vec3::new(x, EARTH_RADIUS, z), 1.)
            .unwrap();
    }
    let p = site(64.);
    ground.crater(EARTH, p, RIM).unwrap();
    ground
        .trough(EARTH, site(64.5), site(72.), 0.4, 0.06)
        .unwrap();
    ground.excavate(EARTH, site(80.), 2., 0.4).unwrap();
    assert_eq!(ground.revision(), LIMIT);
    let isolated = ground.clone();
    ground
        .trough(EARTH, site(72.), site(80.), 0.4, 0.06)
        .unwrap();
    let saved = ground.encode();
    assert_ne!(saved, isolated.encode());
    assert_eq!(ground.revision(), LIMIT);
    for x in [40., 50., 90.] {
        assert_eq!(
            ground.crater(EARTH, site(x), 1.),
            Err(crate::terrain::EditError::Capacity)
        );
    }
    assert_eq!(saved, ground.encode());
    let loaded = Terrain::decode(&saved).unwrap();
    assert_eq!(saved, loaded.encode());
    for fast in [false, true] {
        let dry = isolated.for_contact(fast).fixed_levels(EARTH, p);
        let wet = loaded.for_contact(fast).fixed_levels(EARTH, p);
        assert!((wet.floor + DEPTH).abs() < 1e-7);
        assert_eq!((dry.height, wet.height), (wet.floor, 0.));
    }
}

#[test]
fn split_ridge_low_pass_and_first_contact_on_the_bank() {
    // Fly northeast up the left branch wall. Compare a clear pass and
    // a lower one that meets the slope in the first control tick.
    let left = (Vec3::X - Vec3::Z).normalized();
    let site = (Vec3::new(5000., EARTH_RADIUS, 5000.) + left * 680.).normalized();
    let mut ground = Terrain::default();
    for edited in [false, true] {
        if edited {
            ground.crater(EARTH, site, 16.).unwrap();
        }
        let survey = ground.survey(EARTH, site, 0.);
        assert!(survey.normal.dot(left) < -0.45);
        let mut f = capsule(ground.clone(), site, survey.surface.height + 2., 0.);
        f.vel = f.vel + left * 75.;
        let props = f.airframe.properties(&f.stages);
        let sweep = f.sweep(props, Some(Vec3::ZERO));
        for clear in [true, false] {
            let mut start = f.arc();
            if !clear {
                // Adjust altitude for the tilted keel. The commanded
                // clearance is measured along the terrain normal.
                for _ in 0..3 {
                    let dh = (0.25 - sweep.gap(start, 0.)) / survey.normal.dot(site);
                    start.local.r = start.local.r + site * dh;
                }
            }
            let sample = |t| {
                let mut a = start;
                a.time = t;
                a.local.r = start.local.r + start.local.v * t;
                a
            };
            let gap = |t| sweep.gap(sample(t), t);
            let dt = 1. / 60.;
            assert!(gap(0.) > 0. && (gap(dt) > 0.) == clear);
            let (at, event) = sweep
                .advance(start, sample(dt), |t| Ok(sample(t)), &mut None)
                .unwrap();
            if clear {
                assert_eq!((event, at.time), (None, dt));
            } else {
                let (mut lo, mut hi) = (0., dt);
                for _ in 0..32 {
                    let mid = (lo + hi) * 0.5;
                    if gap(mid) > 0. {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                assert_eq!(event, Some(Boundary::Ground));
                assert!((at.time - hi).abs() < 1e-8 && gap(at.time).abs() < 1e-6);
            }
        }
    }
}

#[test]
fn wren_flies_the_lower_split_ridge_pass() {
    // Start in flight, 900 m short of the saddle, to isolate the route
    // from runway inputs. Use the unchanged aircraft and control clock.
    let craft = Craft::decode(include_str!("../../examples/wren-trainer.craft")).unwrap();
    let mut f = Flight::runway(&craft).unwrap();
    let along = (Vec3::X + Vec3::Z).normalized();
    let left = (Vec3::X - Vec3::Z).normalized();
    let center = Vec3::new(5000., EARTH_RADIUS, 5000.);
    let up = (center - along * 900. + left * 390.).normalized();
    let right = along.cross(up).normalized();
    let forward = up.cross(right);
    f.pos = up * (EARTH_RADIUS + 760.);
    f.vel = EARTH.surface_velocity(f.pos) + forward * 43. + up * 4.;
    f.attitude.basis = rotation::Basis {
        nose: forward,
        right,
    }
    .turn(right * 9_f64.to_radians());
    f.attitude
        .match_surface_spin(EARTH, f.airframe.properties(&f.stages).inertia);
    f.set_throttle(1.);
    let mut live = Session::unrecorded(Run::new(f));
    let mut low = f64::INFINITY;
    let mut distance = -900.;
    for _ in 0..(36 * 60) {
        live.tick();
        let f = &live.run().sim;
        let offset = EARTH.rotation().carry(f.up(), -f.time) * EARTH_RADIUS - center;
        distance = offset.dot(along);
        low = low.min(f.altitude());
        assert_eq!(f.status, Status::Flying);
        assert!((offset.dot(left) - 390.).abs() < 80. && f.parts_lost == 0);
    }
    eprintln!("Wren beyond saddle {distance:.1} m, minimum clearance {low:.1} m");
    assert!(distance > 400. && (20. ..130.).contains(&low));
}
