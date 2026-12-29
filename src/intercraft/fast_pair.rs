//! Real moving ships on the ordinary flight clock. Export only from the
//! isolated diagnostic test. Normal tests need no output directory.
use super::*;

fn scene(case: &str) -> Flight {
    let (family, shot) = case.split_once('-').unwrap();
    let (pilot, other) = match family {
        "pair" => (Craft::rcs_trainer(), Craft::rcs_target()),
        "tank" => {
            let dry = || {
                let mut c = Craft::decode("KSP7 0 Ba").unwrap();
                c.set_config(
                    0,
                    crate::craft::Config {
                        fuel: 0,
                        oxidizer: 0,
                        ..Default::default()
                    },
                )
                .unwrap();
                c
            };
            (dry(), dry())
        }
        _ => panic!("unknown family"),
    };
    let mut f = Flight::try_new(&pilot).unwrap();
    f.rendezvous_test(&other, Approach::Impact).unwrap();
    if shot == "preset" {
        f.debris[0].pos = Vec3::new(63999.03232497728, 6551008.420919428, 0.);
        f.debris[0].vel = Vec3::new(-199.27424684354014, -0.007002596047271936, 0.);
        return f;
    }
    f.set_rcs(false);
    f.set_sas(false);
    let reach = |n: Vec3| f.collider(0).reach(n) + f.collider(1).reach(n * -1.);
    let transverse = reach(Vec3::Y);
    let axial = reach(Vec3::X);
    let gap = if shot == "slow" { 0.03 } else { 150. };
    let shift = match shot {
        "glance" => 0.76 * transverse,
        "mirror" => -0.76 * transverse,
        "clear" => transverse + 0.005,
        "head" | "warp" | "opposed" | "bulk" | "slow" => 0.,
        _ => panic!("unknown shot"),
    };
    let closing = match shot {
        "opposed" => {
            f.vel = Vec3::X * 8000.;
            16000.
        }
        "bulk" => {
            f.vel = f.vel + Vec3::Z * 7500.;
            8000.
        }
        "slow" => 3.,
        _ => 8000.,
    };
    f.displace(Vec3::ZERO);
    f.debris[0].displace(Vec3::ZERO);
    f.debris[0].pos = f.pos + Vec3::new(axial + gap, shift, 0.);
    f.debris[0].vel = f.vel - Vec3::X * closing;
    f
}

fn request(f: &mut Flight, case: &str, step: usize) -> f64 {
    if case == "pair-warp" && step == 0 {
        let end = f.time + 10. * CONTROL_DT;
        f.time_warp_to(end, 10.);
        end
    } else {
        let end = f.time + CONTROL_DT;
        f.step(CONTROL_DT);
        end
    }
}

#[test]
fn t02_fast_pair_closed_cylinders_and_five_mm_miss() {
    for (case, speed) in [
        ("tank-head", 8000.),
        ("tank-opposed", 16000.),
        ("tank-slow", 3.),
        ("tank-clear", 8000.),
    ] {
        let mut f = scene(case);
        let mass = f.mass() + f.piece(1).mass();
        let time = if speed == 3. { 0.03 } else { 150. } / speed;
        let mut first = None;
        for k in 0..5 {
            let start = f.time;
            request(&mut f, case, k);
            assert!(f.time > start && !f.encounters.limited);
            first = first.or_else(|| f.collision_starts().first().copied());
            assert_eq!(f.body_count(), 2);
            assert!((f.mass() + f.piece(1).mass() - mass).abs() < 1e-6);
            if first.is_some() && f.time >= time + 2. * CONTROL_DT {
                let [a, b] = [0, 1].map(|id| f.collider(id).test_piece(0));
                assert!(encounter::support(a, b, SLOP).is_none_or(|(_, gap)| gap >= -SLOP));
                break;
            }
        }
        if case == "tank-clear" {
            assert!(first.is_none() && f.debris[0].pos.x < f.pos.x);
        } else {
            let hit = first.unwrap();
            assert!((hit.time - time).abs() * speed < 1e-5, "{case}: {hit:?}");
            assert!((hit.closing_speed - speed).abs() < 1e-4);
            assert!(f.time >= time + 2. * CONTROL_DT);
        }
    }
}

#[test]
fn t02_fast_pair_stock_first_contact_and_warp_frontier() {
    let mut f = scene("pair-head");
    let mut warp = f.clone();
    let end = request(&mut warp, "pair-warp", 0);
    assert!(warp.time < end && !warp.encounters.limited);
    let event = warp.collision_starts().first().unwrap();
    assert_eq!(warp.time, event.time);
    let mut first = None;
    for step in 0..5 {
        let start = f.time;
        request(&mut f, "pair-head", step);
        assert!(f.time > start && !f.encounters.limited);
        first = first.or_else(|| f.collision_starts().first().copied());
    }
    let hit = first.unwrap();
    assert!((hit.time - 150. / 8000.).abs() * 8000. < 1e-5 && (hit.time - warp.time).abs() < 1e-9);
    assert!(hit.impulse.len() > 0. && f.body_count() > 2 && f.collision_count > 1);
    assert!(f.time > hit.time + 2. * CONTROL_DT);
}

#[test]
fn t02_fast_pair_collar_travel_and_recovery_across_tick_boundaries() {
    for (case, gap, first_bodies) in [
        // Just above/below the retry threshold, then the physical break
        // threshold. The last shot must keep both collars until tick 2.
        ("pair-head", 126.57, 3),
        ("pair-head", 126.58, 4),
        ("pair-head", 127.07, 4),
        ("pair-head", 127.08, 2),
        ("pair-opposed", 150., 3),
        ("pair-opposed", 259., 2),
    ] {
        let mut f = scene(case);
        let reach = f.collider(0).reach(Vec3::X) + f.collider(1).reach(Vec3::X * -1.);
        f.debris[0].pos.x = f.pos.x + (reach + gap);
        let speed = if case == "pair-head" { 8000. } else { 16000. };
        let touch = gap / speed;
        for k in 0..3 {
            let before = f.time;
            request(&mut f, case, k);
            assert!(!f.encounters.limited && f.time > before);
            if k == 0 {
                let hit = f.collision_starts().first().unwrap();
                assert!((hit.time - touch).abs() * speed < 1e-5);
                assert!((hit.closing_speed - speed).abs() < 1e-4);
                assert_eq!(f.body_count(), first_bodies, "{case} {gap}");
            }
            // These are publication checks. The independent trace covers
            // pre-cut socket travel, cuts, and same-epoch transfers.
            let limit = if f.time >= touch + CONTROL_DT {
                SLOP
            } else {
                0.175
            };
            for i in 0..f.body_count() {
                let a = f.collider(i);
                for j in i + 1..f.body_count() {
                    let b = f.collider(j);
                    for x in 0..a.hull.solids().len() {
                        for y in 0..b.hull.solids().len() {
                            let support =
                                encounter::support(a.test_piece(x), b.test_piece(y), SLOP);
                            assert!(
                                support.is_none_or(|(_, d)| d >= -limit),
                                "{case} {gap} {k} {i}/{x} {j}/{y}"
                            );
                        }
                    }
                }
            }
        }
        assert!(f.time >= touch + 2. * CONTROL_DT && f.collision_count >= 3);
        assert_eq!(f.body_count(), 4);
        // Both tanks empty through the normal burst path. A genuine
        // separation keeps the tank hardware and both banks of jets.
        let kg = f.mass() + f.debris.iter().map(|d| d.mass()).sum::<f64>();
        assert!((kg - 3046.026).abs() < 0.001, "{case} {gap} {kg}");
    }
}

#[test]
#[ignore = "use the externally bounded fast-pair driver"]
fn export_fast_pair() {
    use std::hash::Hasher;
    use std::io::Write;
    let case = std::env::var("FAST_PAIR").unwrap();
    let out = std::path::PathBuf::from(std::env::var_os("FAST_OUT").unwrap());
    let mut f = scene(&case);
    let timed = std::env::var_os("FAST_TIME").is_some();
    let steps = if case == "pair-preset" { 490 } else { 10 };
    let mut file = std::fs::File::create(out.join("steps.csv")).unwrap();
    writeln!(file,"case,step,start_s,requested_s,end_s,status,limited,bodies,starts,total,trials,casts,refinements,candidates,coupled,digest,wall_ns").unwrap();
    // Observer starts here in a disposable test export only.
    for step in 0..steps {
        let start = f.time;
        let clock = timed.then(std::time::Instant::now);
        let target = request(&mut f, &case, step);
        let elapsed = clock
            .map(|x| x.elapsed().as_nanos().to_string())
            .unwrap_or_default();
        // Hash the published flight outside the step's timing boundary.
        let mut digest = std::collections::hash_map::DefaultHasher::new();
        digest.write(&bincode::serialize(&f).unwrap());
        let s = f.encounters;
        writeln!(
            file,
            "{case},{step},{start},{target},{},{:?},{},{},{},{},{},{},{},{},{},{:016x},{elapsed}",
            f.time,
            f.status,
            s.limited,
            f.body_count(),
            f.collision_starts().len(),
            f.collision_count,
            s.trials,
            s.casts,
            s.refinements,
            s.candidates,
            s.coupled_steps,
            digest.finish()
        )
        .unwrap();
        // Observer publishes here.
        if f.time <= start || s.limited {
            break;
        }
    }
    // Observer flushes here.
}
