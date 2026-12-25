//! Reproducible coast workloads using real Flight advancement and
//! released parts. No per-frame rendering or trajectory polling.
use super::*;
use std::time::Instant;

const R: f64 = EARTH_RADIUS + 1_200_000.;

fn fleet(n: usize, ring: bool, polar: bool) -> Flight {
    let craft = Craft::decode("KSP7 0 BaEa").unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.orbit_test();
    f.set_sas(false);
    assert!(f.stage());
    let seed = f.debris.pop().unwrap();
    assert_eq!(seed.instances().len(), 1);
    // Move the two fresh components to well-separated circular coasts.
    // None of these paths cross. Spacing stays >= 1750 m for distinct
    // shells and >= 11 km for a shared ring of 1001 bodies.
    f.pos = Vec3::Y * R;
    let side = if polar { Vec3::Z } else { Vec3::X };
    f.vel = side * (EARTH_MU / R).sqrt();
    f.debris.reserve(n);
    for i in 1..=n {
        let radius = R + if ring { 0. } else { 1750. * i as f64 };
        let phase = if ring {
            i as f64 / (n + 1) as f64
        } else {
            i as f64 * 0.61803398875
        };
        let (s, c) = (phase * TAU).sin_cos();
        let mut b = seed.clone();
        b.pos = (side * s + Vec3::Y * c) * radius;
        b.vel = (side * c - Vec3::Y * s) * (EARTH_MU / radius).sqrt();
        f.debris.push(b);
    }
    f
}

fn sample(name: &str, world: &Flight) {
    let n = world.debris.len();
    for rate in [1., 1000.] {
        let mut costs = [0.; 7];
        let mut last = EncounterStats::default();
        let t = if rate == 1. { CONTROL_DT } else { 64. };
        for us in &mut costs {
            let mut trial = world.clone();
            let start = Instant::now();
            if rate == 1. {
                trial.step(t);
            } else {
                trial.time_warp_to(t, rate);
            }
            *us = start.elapsed().as_secs_f64() * 1e6;
            assert_eq!(trial.collision_count, 0);
            assert_eq!(trial.time, t);
            assert!(!trial.encounters.limited);
            assert!(trial.debris.iter().all(|b| b.time == trial.time));
            last = trial.encounters;
        }
        costs.sort_by(f64::total_cmp);
        println!(
            "{n} {name} {rate} {t:.4} {} {} {} {} {} {} {:.2} {:.2}",
            last.batches,
            last.swept_pairs,
            last.candidates,
            last.curved_intervals,
            last.hull_gaps,
            last.casts,
            costs[3],
            costs[6]
        );
    }
}

#[test]
#[ignore]
fn warp_population() {
    println!(
        "distant scene rate seconds batches sweep candidates intervals gaps casts median_us max_us"
    );
    for n in [10, 63, 1000] {
        sample("shells_xy", &fleet(n, false, false));
        sample("shells_yz", &fleet(n, false, true));
        sample("ring_xy", &fleet(n, true, false));
        sample("ring_yz", &fleet(n, true, true));
        sample("formation", &formation(n, 10.));
        sample("tight", &formation(n, 4.));
    }
}

fn crossing(n: usize, polar: bool, body: Body, meeting: f64) -> (Flight, f64, f64) {
    let mut f = fleet(n, false, polar);
    let speed = (body.mu() / R).sqrt();
    let w = speed / R;
    let phase = w * meeting;
    let (s, c) = (phase * 2.).sin_cos();
    let side = if polar { Vec3::Z } else { Vec3::X };
    let b = f.debris.last_mut().unwrap();
    b.pos = (side * s + Vec3::Y * c) * R;
    b.vel = (Vec3::Y * s - side * c) * speed;
    if body == Body::Moon {
        let origin = body.center(0.);
        f.body = body;
        f.pos = origin.r + f.pos;
        f.vel = origin.v + side * speed;
        for b in &mut f.debris {
            assert!(b.pos.len() < MOON_SOI);
            b.body = body;
            b.vel = origin.v + b.vel.normalized() * (body.mu() / b.pos.len()).sqrt();
            b.pos = origin.r + b.pos;
        }
    }
    // The two counter-orbiting centres meet at a known epoch. Separation
    // is along the tangent there and has length 2R sin(w (meeting - t)).
    // The cylinders stay parallel to X. Either the round walls meet
    // in the YZ plane or their flat caps overlap along X first.
    let gap = if polar {
        f64::from(Part::Tank.spec().width)
    } else {
        (f64::from(Part::Tank.spec().height) + f64::from(Part::Split.spec().height)) * 0.5
            / phase.cos()
    };
    let angle = (gap / (2. * R)).asin();
    let projection = if polar { 1. } else { phase.cos() };
    (
        f,
        meeting - angle / w,
        2. * speed * angle.cos() * projection,
    )
}

#[test]
fn t02_fleet_catches_an_offscreen_counter_orbit_in_both_planes() {
    for polar in [false, true] {
        let (mut f, expected, closing) = crossing(1000, polar, Body::Earth, 32.);
        f.time_warp_to(64., 1000.);
        eprintln!(
            "polar={polar} expected={expected:.12} time={:.12} stats={:?}",
            f.time, f.encounters
        );
        let hit = f.last_collision.unwrap();
        assert_eq!(hit.bodies, [0, 1000]);
        assert_eq!(hit.time, f.time);
        assert!(
            (hit.closing_speed - closing).abs() < 1e-6,
            "{hit:?} {closing}"
        );
        assert!(f.debris.iter().all(|b| b.time == f.time));
        assert!(!f.encounters.limited);
        assert!((hit.time - expected).abs() < 5e-8);
        assert!(f.encounters.swept_pairs < 50_000);
        assert_eq!(f.encounters.casts, 1);
        let mut clear = fleet(1000, true, polar);
        clear.time_warp_to(64., 1000.);
        assert_eq!(clear.time, 64.);
        assert_eq!(clear.encounters.curved_intervals, 0);
        assert_eq!(clear.collision_count, 0);
    }
}

#[test]
fn t02_fleet_warp_schedules_share_the_same_first_hit() {
    for body in [Body::Earth, Body::Moon] {
        let (original, expected, closing) = crossing(9, true, body, 32.);
        for stride in [1, 20, 3840] {
            let mut f = original.clone();
            let mut intervals = 0;
            let mut cache_hits = 0;
            let mut casts = 0;
            // All schedules stop on an event. A 20-tick stride
            // exercises 20x cadence without adding a new UI rate.
            for end in (stride..=3840).step_by(stride) {
                f.time_warp_to(end as f64 / 60., 1.);
                let s = f.encounters;
                assert!(!s.limited);
                intervals += s.curved_intervals;
                cache_hits += s.cache_hits;
                casts += s.casts;
                if f.collision_count != 0 {
                    break;
                }
                assert_eq!(f.time, end as f64 / 60.);
            }
            eprintln!(
                "{body:?} stride={stride} expected={expected:.12} hit={:.12} intervals={intervals} cached={cache_hits} casts={casts}",
                f.time
            );
            assert_eq!(f.collision_count, 1);
            let hit = f.last_collision.unwrap();
            assert_eq!(hit.bodies, [0, 9]);
            assert!(
                (hit.closing_speed - closing).abs() < 1e-6,
                "{hit:?} {closing}"
            );
            assert!((f.time - expected).abs() < 5e-8);
            if stride < 3840 {
                assert!(cache_hits > 0);
            }
        }
    }
}

// Coasting, controllable civilian tanks, not released debris. The two
// equal-radius counter-orbits have a closed-form first contact as in crossing().
fn controlled_crossing(n: usize, meeting: f64) -> (Flight, f64) {
    let craft = Craft::decode("KSP7 0 Ba").unwrap();
    let (orientation, _, _) = crossing(1, true, Body::Earth, meeting);
    let mut pilot = Flight::formation(&craft, fleet::Site::Orbit).unwrap();
    pilot.set_sas(false);
    pilot.attitude.basis = orientation.attitude.basis;
    pilot.pos = Vec3::Y * R;
    let speed = (EARTH_MU / R).sqrt();
    pilot.vel = Vec3::Z * speed;
    pilot.displace(Vec3::ZERO);
    let seed = pilot.clone();
    for i in 1..=n {
        let mut guest = seed.clone();
        let radius = if i == n { R } else { R + 1750. * i as f64 };
        let phase = if i == n {
            2. * speed / R * meeting
        } else {
            i as f64 * 0.618
        };
        let (s, c) = phase.sin_cos();
        guest.pos = (Vec3::Z * s + Vec3::Y * c) * radius;
        guest.vel = (Vec3::Z * c - Vec3::Y * s)
            * (EARTH_MU / radius).sqrt()
            * if i == n { -1. } else { 1. };
        guest.displace(Vec3::ZERO);
        pilot.companions.push(guest);
    }
    let width = f64::from(Part::Tank.spec().width);
    (pilot, meeting - (width / (2. * R)).asin() * R / speed)
}

#[test]
fn t02_controlled_fleet_schedules_and_path_change() {
    for n in [1, 3, 8] {
        let (original, expected) = controlled_crossing(n, 32.);
        for stride in [1, 20, 3840] {
            let mut f = original.clone();
            for end in (stride..=3840).step_by(stride) {
                f.time_warp_to(end as f64 / 60., 1.);
                assert!(!f.encounters.limited);
                if f.collision_count > 0 {
                    break;
                }
                assert_eq!(f.time, end as f64 / 60.);
            }
            assert_eq!(f.collision_count, 1);
            let hit = f.last_collision.unwrap();
            assert_eq!(hit.bodies, [0, n]);
            assert!(
                (hit.time - expected).abs() < 5e-8,
                "n={n} stride={stride}: {hit:?}, expected {expected:.12}"
            );
            assert!(f.ships().all(|s| s.time == f.time));
        }

        // Cache a clear prefix for a later crossing. Change only the last
        // ship at the committed epoch to an earlier counter-orbit crossing.
        let (mut f, _) = controlled_crossing(n, 96.);
        f.time_warp_to(8., 1.);
        assert_eq!(f.time, 8.);
        assert_eq!(f.collision_count, 0);
        f.time_warp_to(12., 1.);
        assert_eq!(f.time, 12.);
        assert!(
            f.encounters.cache_hits > 0,
            "clearance was not reused for n={n}"
        );
        let (mut changed, expected) = controlled_crossing(n, 24.);
        changed.time_warp_to(12., 1.);
        let other = &changed.companions[n - 1];
        let guest = &mut f.companions[n - 1];
        guest.displace(other.pos - guest.pos);
        guest.vel = other.vel;
        f.time_warp_to(64., 1.);
        assert!(
            f.encounters.invalidations > 0,
            "changed path did not invalidate the warm clearance for n={n}"
        );
        let hit = f
            .last_collision
            .expect("changed path was incorrectly cached clear");
        assert_eq!(hit.bodies, [0, n]);
        assert!(
            (hit.time - expected).abs() < 5e-8,
            "{hit:?}, expected {expected:.12}"
        );
        assert!(!f.encounters.limited && f.ships().all(|s| s.time == f.time));
    }
}

#[test]
fn t02_remote_fleet() {
    let (mut original, expected) = controlled_crossing(2, 32.);
    let mut forward = original.clone();
    forward.companions.clear();
    let reverse = original.companions.pop().unwrap();
    let bystander = original.companions.pop().unwrap();
    // Keep the controlling pilot in a separate circular shell. Only
    // two independently controlled companions can meet.
    let radius = R + 3500.;
    original.pos = Vec3::Y * radius;
    original.vel = Vec3::Z * (EARTH_MU / radius).sqrt();
    original.displace(Vec3::ZERO);
    for (guests, pair) in [
        (
            [forward.clone(), reverse.clone(), bystander.clone()],
            [1, 2],
        ),
        ([bystander, reverse, forward], [2, 3]),
    ] {
        for stride in [1, 20, 3840] {
            let mut f = original.clone();
            f.companions = guests.to_vec();
            for end in (stride..=3840).step_by(stride) {
                f.time_warp_to(end as f64 / 60., 1.);
                assert!(!f.encounters.limited, "pair={pair:?} stride={stride}");
                if f.collision_count > 0 {
                    break;
                }
                assert_eq!(f.time, end as f64 / 60.);
            }
            assert_eq!(f.collision_count, 1, "pair={pair:?} stride={stride}");
            let hit = f.last_collision.unwrap();
            assert_eq!(hit.bodies, pair);
            assert!(
                (hit.time - expected).abs() < 5e-8,
                "pair={pair:?} stride={stride} expected {expected:.12}, {hit:?}"
            );
            assert_eq!(hit.time, f.time);
            assert!(f.ships().all(|s| s.time == f.time));
        }
    }
}

fn formation(n: usize, spacing: f64) -> Flight {
    let mut f = fleet(n, true, true);
    let speed = (EARTH_MU / R).sqrt();
    for (i, b) in f.debris.iter_mut().enumerate() {
        let phase = (i + 1) as f64 * spacing / R;
        let (s, c) = phase.sin_cos();
        b.pos = (Vec3::Y * c + Vec3::Z * s) * R;
        b.vel = (Vec3::Z * c - Vec3::Y * s) * speed;
    }
    f
}

#[test]
fn t02_formation_with_a_shallow_inclined_crossing() {
    // An exact 32 s mid-arc crossing. At both ends the radial Y
    // separation exceeds the diameter, so a bare chord is wrong.
    // The outer orbit is tilted just enough to approach along X and
    // strike on the planar caps while the sides still overlap.
    let (tilt, flat) = 0.035_f64.sin_cos();
    let width = f64::from(Part::Tank.spec().width);
    let caps = 0.5 * (f64::from(Part::Tank.spec().height) + f64::from(Part::Split.spec().height));
    for excess in [-0.0005, 0.0005] {
        let mut f = fleet(1, true, true);
        let circle = |r: f64, side: Vec3, dt: f64| {
            let speed = (EARTH_MU / r).sqrt();
            let (s, c) = (speed / r * dt).sin_cos();
            (
                (Vec3::Y * c + side * s) * r,
                (side * c - Vec3::Y * s) * speed,
            )
        };
        let r = R + width + excess;
        let tangent = Vec3::Z * flat + Vec3::X * tilt;
        (f.pos, f.vel) = circle(R, Vec3::Z, -32.);
        let b = &mut f.debris[0];
        (b.pos, b.vel) = circle(r, tangent, -32.);
        assert!(b.pos.y - f.pos.y > width);
        let entry = -(caps / (r * tilt)).asin() / (EARTH_MU / r.powi(3)).sqrt();
        let delta = circle(r, tangent, entry).0 - circle(R, Vec3::Z, entry).0;
        assert_eq!(delta.y.hypot(delta.z) < width, excess < 0.);
        f.time_warp_to(128., 1000.);
        assert_eq!(f.encounters.long_coasts, 0);
        eprintln!(
            "excess {excess} expected {:.10} time {:.10} {:?}",
            32. + entry,
            f.time,
            f.encounters
        );
        assert!(!f.encounters.limited);
        if excess < 0. {
            let hit = f.last_collision.unwrap();
            assert!((hit.time - 32. - entry).abs() < 1e-6);
            assert!((hit.time - 32. - entry).abs() * hit.closing_speed < 0.001);
        } else {
            // Within the cap interval the Y separation is minimal at
            // the midpoint, where it already exceeds the diameter.
            assert_eq!(f.time, 128.);
            assert_eq!(f.collision_count, 0);
        }
    }
}

/// Warm population timing with a fresh, deterministic clock for each
/// stride. Use the absolute circular solution to check every end state.
#[test]
#[ignore]
fn warp_sustained() {
    const N: usize = 1000;
    println!(
        "scene step calls seconds sim_s/s median_us p99_us max_us batches long direct hits resets intervals gaps casts limited"
    );
    for (scene, source) in [
        ("shells", fleet(N, false, true)),
        ("ring", fleet(N, true, true)),
        ("tight", formation(N, 4.)),
    ] {
        for (h, steps) in [
            (CONTROL_DT, 240),
            (20. * CONTROL_DT, 240),
            (64., 32),
            (1600., 3),
        ] {
            let mut f = source.clone();
            let mut elapsed = Vec::with_capacity(steps);
            let mut total = EncounterStats::default();
            for tick in 1..=steps {
                let end = h * tick as f64;
                let timer = Instant::now();
                if h == CONTROL_DT {
                    f.step_to(end);
                } else {
                    f.time_warp_to(end, if h > 64. { 100_000. } else { 1000. });
                }
                elapsed.push(timer.elapsed().as_secs_f64() * 1e6);
                let s = f.encounters;
                total.batches += s.batches;
                total.long_coasts += s.long_coasts;
                total.direct += s.direct;
                total.cache_hits += s.cache_hits;
                total.invalidations += s.invalidations;
                total.curved_intervals += s.curved_intervals;
                total.hull_gaps += s.hull_gaps;
                total.casts += s.casts;
                assert_eq!(f.collision_count, 0);
                if s.limited {
                    total.limited = true;
                    break;
                }
                assert_eq!(f.time, end);
            }
            elapsed.sort_by(f64::total_cmp);
            let n = elapsed.len();
            println!(
                "{scene} {h:.4} {n} {:.4} {:.1} {:.2} {:.2} {:.2} {} {} {} {} {} {} {} {} {}",
                f.time,
                f.time * 1e6 / elapsed.iter().sum::<f64>(),
                elapsed[n / 2],
                elapsed[(n * 99).div_ceil(100) - 1],
                elapsed[n - 1],
                total.batches,
                total.long_coasts,
                total.direct,
                total.cache_hits,
                total.invalidations,
                total.curved_intervals,
                total.hull_gaps,
                total.casts,
                total.limited
            );
            assert_eq!(f.debris.len(), N);
            assert!(f.debris.iter().all(|b| b.time == f.time));
            for id in 0..=N {
                let a = source.collider(id);
                let b = f.collider(id);
                let omega = (EARTH_MU / a.pos.len().powi(3)).sqrt();
                let (s, c) = (omega * f.time).sin_cos();
                let position = a.pos * c + a.vel * (s / omega);
                let velocity = a.vel * c - a.pos * (s * omega);
                assert!((b.pos - position).len() < 1e-3);
                assert!((b.vel - velocity).len() < 1e-6);
            }
            assert!(!total.limited);
            assert_eq!(total.casts, 0);
            assert!(total.direct >= N * steps);
            if h > HORIZON {
                assert_eq!(total.long_coasts, steps);
                assert_eq!(total.batches, steps);
            }
        }
    }
}

#[test]
fn t02_long_coasts_keep_future_hits_and_patch_changes() {
    for body in [Body::Earth, Body::Moon] {
        let (mut f, expected, closing) = crossing(9, true, body, 900.);
        f.time_warp_to(1600., 1000.);
        eprintln!(
            "{body:?} at {} expected {expected} {:?}",
            f.time, f.encounters
        );
        let hit = f.last_collision.unwrap();
        assert_eq!(hit.bodies, [0, 9]);
        assert_eq!(f.time, hit.time);
        assert!((hit.time - expected).abs() < 5e-8);
        assert!((hit.closing_speed - closing).abs() < 1e-6);
        assert_eq!(f.encounters.long_coasts, 0);
        assert!(!f.encounters.limited);
    }

    // Two nonintersecting orbits around Moon, but the pilot's ellipse
    // extends beyond its sphere of influence. A radial proof must expire
    // early enough to process the escape and recheck both primaries.
    let (mut f, _, _) = crossing(1, true, Body::Moon, 900.);
    let origin = Body::Moon.center(0.);
    let r = MOON_SOI - 30_000.;
    f.pos = origin.r + Vec3::Y * r;
    f.vel = origin.v + Vec3::Z * (MOON_MU / r).sqrt() + Vec3::Y * 50.;
    f.time_warp_to(900., 1000.);
    eprintln!(
        "escape at {:?}, {} {:?}",
        f.coast_epoch(),
        f.time,
        f.encounters
    );
    assert_eq!(f.encounters.long_coasts, 0);
    assert_eq!(f.body, Body::Earth);
    assert_eq!(f.debris[0].body, Body::Moon);
    assert!(f.coast_epoch().unwrap() > 500.);
    assert_eq!(f.time, 900.);
    assert_eq!(f.debris[0].time, 900.);
    assert_eq!(f.collision_count, 0);
}

#[test]
fn t02_mixed_coast_preserves_spin_cooling_and_accepted_time() {
    let mut f = fleet(3, false, true);
    let mut stage = Flight::try_new(&Craft::decode("KSP7 0 BaEa").unwrap()).unwrap();
    stage.orbit_test();
    stage.thermal.seed(
        1,
        PartHeat {
            kelvin: 800.,
            damage: 0.,
        },
    );
    assert!(stage.stage());
    let hot = &mut f.debris[2];
    let (pos, vel) = (hot.pos, hot.vel);
    *hot = stage.debris.pop().unwrap();
    (hot.pos, hot.vel) = (pos, vel);
    assert_eq!(hot.part_heat(0).unwrap().kelvin, 800.);
    let spin = &mut f.debris[1];
    let initial = spin.basis();
    spin.strike(intercraft::Strike {
        slot: 0,
        arm: Vec3::Y,
        impulse: Vec3::Z * 5.,
        joules: 0.,
        work: 0.,
    });
    let mut ordinary = f.clone();
    for end in [0.25, 16., 1600.] {
        assert!(ordinary.unopposed(end, None).is_none());
        f.time_warp_to(end, 1000.);
        eprintln!(
            "mixed {} direct {} batches {} cooling {}",
            f.time,
            f.encounters.direct,
            f.encounters.batches,
            f.debris[2].part_heat(0).unwrap().kelvin
        );
        assert_eq!(f.time, end);
        assert!(!f.encounters.limited);
        assert_eq!(
            f.encounters.direct,
            f.encounters.batches + f.encounters.cache_hits
        );
        for (a, b) in f.debris.iter().zip(&ordinary.debris) {
            assert_eq!(a.time, end);
            assert_eq!(a.pos, b.pos);
            assert_eq!(a.vel, b.vel);
            assert_eq!(a.collider().coast, b.collider().coast);
            assert_eq!(a.angular_momentum(), b.angular_momentum());
            assert_eq!(a.gear(), b.gear());
            assert_eq!(a.part_heat(0), b.part_heat(0));
            for (v, w) in a.basis().into_iter().zip(b.basis()) {
                assert!((v - w).len() < 1e-9);
            }
        }
        assert_ne!(f.debris[1].basis(), initial);
        assert!(f.debris[2].part_heat(0).unwrap().kelvin < 800.);
    }

    // The pilot crosses a rate limit before the requested end. Nothing
    // in the rest of the scene may sample the discarded suffix.
    let mut f = fleet(1, false, true);
    f.pos = Vec3::Y * (EARTH_RADIUS + 600_005.);
    f.vel = Vec3::Z * (EARTH_MU / f.pos.len()).sqrt() - Vec3::Y * 10.;
    let mut control = f.debris[0].clone();
    f.time_warp_to(100., 100_000.);
    eprintln!("early stop {} {:?}", f.time, f.encounters);
    assert!((0.49..0.51).contains(&f.time));
    assert_eq!(f.encounters.direct, 1);
    control.step_to(f.time, &f.terrain);
    assert_eq!(f.debris[0].time, f.time);
    assert_eq!(f.debris[0].pos, control.pos);
    assert_eq!(f.debris[0].vel, control.vel);
}
