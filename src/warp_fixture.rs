//! Reproducible coast workloads using real Flight advancement with
//! released parts or live ships. No rendering or trajectory polling.
use super::*;
use std::time::Instant;

#[path = "warp_million.rs"]
mod million;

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

fn million_warp_scenes() -> ([(&'static str, Flight); 3], f64, f64) {
    let mut clear = fleet(0, false, true);
    let radius = R + 4_000_000.;
    clear.pos = Vec3::Y * radius;
    clear.vel = Vec3::Z * (EARTH_MU / radius).sqrt();
    let (crossing, expected, speed) = crossing(1, true, Body::Moon, 8000.);
    let parked = Flight::try_new(&Craft::decode("KSP7 0 AaBaDa").unwrap()).unwrap();
    (
        [("coast", clear), ("crossing", crossing), ("pad", parked)],
        expected,
        speed,
    )
}

#[test]
fn million_warp_matches_partitioned_coasts_contact_and_rotating_clamp() {
    use crate::pilot::{Command, Run, WarpMode, WarpStop};

    let (scenes, expected, speed) = million_warp_scenes();
    for (scene, flight) in scenes {
        let mut run = Run::new(flight);
        run.command(Command::Select(WarpMode::Time, 8));
        assert_eq!(run.warp_rate(), 1_000_000.);
        let mut split = run.clone();
        split.command(Command::Select(WarpMode::Time, 7));
        for _ in 0..10 {
            if split.tick() {
                break;
            }
        }
        let stopped = run.tick();
        let f = &run.sim;
        assert!(!f.encounters.limited);
        if scene == "crossing" {
            assert!(stopped);
            // This head-on strike destroys the pilot. Vehicle loss
            // takes precedence over the ordinary contact notice.
            assert_eq!(run.warp_stop(), Some(WarpStop::Crashed));
            assert_eq!(run.warp_stop(), split.warp_stop());
            let hit = f.last_collision.unwrap();
            assert_eq!(hit.bodies, [0, 1]);
            assert!((hit.time - expected).abs() < 5e-8, "{hit:?}");
            assert!((hit.closing_speed - speed).abs() < 1e-6);
        } else {
            assert!(!stopped);
            assert_eq!(f.time, 1_000_000. / 60.);
            assert_eq!(f.coast_epoch(), (scene == "coast").then_some(0.));
        }
        assert_eq!(f.status, split.sim.status);
        assert_eq!(f.debris.len(), split.sim.debris.len());
        assert!(f.debris.iter().all(|d| d.time == f.time));
        assert_eq!(f.mass(), split.sim.mass());
        for (debris, reference) in f.debris.iter().zip(&split.sim.debris) {
            assert_eq!(debris.mass(), reference.mass());
        }
        assert_eq!(f.collision_count, split.sim.collision_count);
        assert!((f.time - split.sim.time).abs() < 5e-8);
        assert!((f.pos - split.sim.pos).len() < 1e-3);
        assert!((f.vel - split.sim.vel).len() < 1e-6);
    }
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

// A velocity reversal at four seconds turns a certified clear coast into
// a collision between control ticks. All other radii differ by >= 1,750 m.
const TURN_TICK: usize = 240;
const END_TICK: usize = 3840;

fn reversing_target(n: usize) -> Flight {
    let (mut f, _, _) = crossing(n, true, Body::Earth, 28.007);
    let target = f.debris.last_mut().unwrap();
    target.vel = target.vel * -1.;
    f
}

// Sample the two circular tracks directly from their initial positions and
// velocities, independently of the conic propagator and collision search.
// Reversing the tangent makes the target retrace its circular arc.
fn sampled_reversal(turn_tick: usize) -> (f64, f64) {
    let f = reversing_target(1);
    let a = f.collider(0);
    let b = f.collider(1);
    let speed = (EARTH_MU / R).sqrt();
    let w = speed / R;
    let width = f64::from(Part::Tank.spec().width);
    let turn = turn_tick as f64 * CONTROL_DT;
    let state = |r: Vec3, v: Vec3, t: f64| {
        let (s, c) = (w * t).sin_cos();
        (r * c + v * (s / w), v * c - r * (w * s))
    };
    let relative = |t: f64| {
        let (p, u) = state(a.pos, a.vel, t);
        let (q, v) = state(b.pos, b.vel, 2. * turn - t);
        (q - p, u + v)
    };
    // At most half a diameter of relative travel between samples. The
    // head-on crossing cannot enter and exit between two samples.
    let mut lo = turn;
    let mut hi = turn;
    while relative(hi).0.len() > width {
        lo = hi;
        hi += width / (4. * speed);
        assert!(hi < END_TICK as f64 * CONTROL_DT);
    }
    while hi - lo > 1e-10 {
        let mid = (lo + hi) * 0.5;
        if relative(mid).0.len() > width {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (r, v) = relative(hi);
    (hi, v.dot(r.normalized()))
}

// Change only the type of the moving background. Preserve the pilot,
// orbital phases, tangent velocities and physical IDs of the debris
// trace. Each guest has the same diameter as the released part.
fn live_background(f: &mut Flight) {
    populate_background(f, false);
}

fn populate_background(f: &mut Flight, assemblies: bool) {
    let craft = Craft::decode("KSP7 0 Ba").unwrap();
    let mut seed = Flight::formation(&craft, fleet::Site::Orbit).unwrap();
    seed.set_sas(false);
    seed.attitude.basis = f.attitude.basis;
    // Keep the pilot and the last ship identical in both populations
    // so the same independent first-contact reference still applies.
    let stack = assemblies.then(|| {
        let craft = Craft::decode("KSP7 0 AaLaBaDaEaIaFaHa").unwrap();
        let mut ship = Flight::formation(&craft, fleet::Site::Orbit).unwrap();
        ship.set_sas(false);
        ship.set_rcs(false);
        ship.attitude.basis = f.attitude.basis;
        ship
    });
    let count = f.debris.len();
    f.companions.reserve(f.debris.len());
    for (i, part) in std::mem::take(&mut f.debris).into_iter().enumerate() {
        let mut ship = if i + 1 == count {
            seed.clone()
        } else {
            stack.as_ref().unwrap_or(&seed).clone()
        };
        ship.pos = part.pos;
        ship.vel = part.vel;
        ship.displace(Vec3::ZERO);
        f.companions.push(ship.into());
    }
}

fn reverse_last(f: &mut Flight) {
    // A central impulse replaces just the target conic. Leave the
    // fleet clearance intact for the search to validate.
    let strike = |v: Vec3, mass: f64| intercraft::Strike {
        slot: 0,
        arm: Vec3::ZERO,
        impulse: v * (-2. * mass),
        joules: 0.,
        work: 0.,
    };
    if let Some(target) = f.companions.last_mut() {
        assert!(target.coast.is_some());
        let hit = strike(target.vel, target.mass());
        target.strike(hit);
        assert!(target.coast.is_none());
    } else {
        let target = f.debris.last_mut().unwrap();
        assert!(target.coast_epoch().is_some());
        target.strike(strike(target.vel, target.mass()));
        assert_eq!(target.coast_epoch(), None);
    }
}

#[test]
fn t02_reversed_companion_can_lead_one_clear_warp() {
    let mut f = reversing_target(9);
    live_background(&mut f);
    for tick in 1..=3 {
        f.time_warp_to(tick as f64 / 3., 1.);
    }
    reverse_last(&mut f);
    let end = f.time + 1. / 3.;
    let mut index = Index::default();
    let mut stats = EncounterStats::default();
    let mut budget = usize::MAX;
    assert!(matches!(
        index.screen(&f, end, &mut stats, &mut budget),
        Screen::ClearTo(t) if t == end
    ));
    let mut reference = f.clone();
    for ship in &mut reference.companions {
        ship.advance_vehicle(end, Some(0));
    }
    reference.advance_vehicle(end, Some(0));
    reference.finish_pieces();
    // Two ships that need a full solve must leave the published fleet
    // untouched, regardless of the order of the checks.
    let mut two = f.clone();
    two.companions[0].attitude.momentum = Vec3::Z;
    let before = bincode::serialize(&two).unwrap();
    assert!(!two.coast_fleet(end, 0));
    assert!(before == bincode::serialize(&two).unwrap());
    assert!(index.advance_clear(&mut f, end, Some(0), &mut stats));
    assert!(f.ships().all(|s| s.time == end));
    assert!(bincode::serialize(&reference).unwrap() == bincode::serialize(&f).unwrap());
}

fn warp_trace(n: usize, stride: usize, reference: Option<(f64, f64)>, live: bool) {
    let mut f = if reference.is_some() {
        reversing_target(n)
    } else {
        fleet(n, false, true)
    };
    if live {
        live_background(&mut f);
    }
    let mut calls = 0;
    let mut elapsed = 0.;
    let mut total = EncounterStats::default();
    let mut tick = 0;
    while tick < END_TICK {
        let mut next = (tick + stride).min(END_TICK);
        if reference.is_some() {
            if tick < TURN_TICK {
                next = next.min(TURN_TICK);
            } else if tick == TURN_TICK {
                reverse_last(&mut f);
            }
        }
        let end = next as f64 * CONTROL_DT;
        let start = Instant::now();
        if stride == 1 {
            f.step_to(end);
        } else {
            // Twenty ticks per request is a cadence, not a new UI warp rate.
            f.time_warp_to(end, if stride == END_TICK { 1000. } else { 1. });
        }
        elapsed += start.elapsed().as_secs_f64();
        assert!(!f.encounters.limited);
        assert_eq!(f.companions.len(), if live { n } else { 0 });
        assert!(f.ships().all(|ship| ship.time == f.time));
        assert!(f.debris.iter().all(|b| b.time == f.time));
        calls += 1;
        total.batches += f.encounters.batches;
        total.cache_hits += f.encounters.cache_hits;
        total.invalidations += f.encounters.invalidations;
        total.swept_pairs += f.encounters.swept_pairs;
        total.casts += f.encounters.casts;
        if f.collision_count > 0 {
            break;
        }
        assert_eq!(f.time, end);
        tick = next;
    }
    let scene = if let Some((time, closing)) = reference {
        let hit = f.last_collision.unwrap();
        assert_eq!(f.collision_count, 1);
        assert_eq!(hit.bodies, [0, n]);
        assert!((hit.time - time).abs() < 5e-8, "{hit:?} {time}");
        assert!((hit.closing_speed - closing).abs() < 1e-6);
        if stride > 1 {
            assert_eq!(hit.time, f.time);
        }
        assert_eq!(total.invalidations, 1);
        assert_eq!(total.casts, 1);
        "reverse"
    } else {
        assert_eq!(f.collision_count, 0);
        assert_eq!(total.invalidations, 0);
        assert_eq!(total.casts, 0);
        "shells"
    };
    if stride < END_TICK {
        assert!(total.cache_hits > 0);
    }
    // One primitive per body. Count savings against one exact test per
    // unordered pair on every request, even for the longest stride.
    let pairs = calls * (n + 1) * n / 2;
    assert!(total.swept_pairs < pairs);
    println!(
        "{scene} {n} {stride} {calls} {:.9} {:.1} {} {} {} {} {} {}",
        f.time,
        f.time / elapsed,
        total.batches,
        total.cache_hits,
        total.invalidations,
        total.swept_pairs,
        total.casts,
        pairs - total.casts
    );
}

#[test]
fn t02_reversal_matches_sampled_tracks() {
    let reference = sampled_reversal(TURN_TICK);
    for stride in [1, 20, END_TICK] {
        warp_trace(9, stride, Some(reference), false);
    }
}

#[test]
fn t02_live_ships_match_sampled_tracks() {
    let reference = sampled_reversal(TURN_TICK);
    for stride in [1, 20, END_TICK] {
        warp_trace(9, stride, None, true);
        warp_trace(9, stride, Some(reference), true);
    }
}

#[test]
#[ignore]
fn warp_population_trace() {
    population_trace(false);
}

#[test]
#[ignore = "1,000 independent vehicles over 64 seconds"]
fn warp_ship_trace() {
    population_trace(true);
}

fn population_trace(live: bool) {
    let reference = sampled_reversal(TURN_TICK);
    println!(
        "scene distant stride calls seconds sim_s/s batches cached resets swept casts avoided"
    );
    for scene in [None, Some(reference)] {
        for stride in [1, 20, END_TICK] {
            warp_trace(1000, stride, scene, live);
        }
    }
}

#[test]
#[ignore = "paired live fleet timings for benchmarks/encounters/fleet_compare.py --warp"]
fn warp_ship_workload() {
    ship_workload::<false>(false);
}

#[test]
#[ignore = "check every ship's complete saved state outside the timing runs"]
fn warp_ship_saved_states() {
    ship_workload::<true>(false);
}

#[test]
#[ignore = "paired multi-part timings for benchmarks/encounters/fleet_compare.py --assembly-warp"]
fn warp_assembly_workload() {
    ship_workload::<false>(true);
}

#[test]
#[ignore = "save every ship after each request with multi-part bystanders"]
fn warp_assembly_saved_states() {
    ship_workload::<true>(true);
}

fn ship_workload<const TRACE: bool>(assemblies: bool) {
    use crate::thread_clock::thread_ns;
    use std::hash::{DefaultHasher, Hash, Hasher};

    // Turn after 35 requests so the collision interrupts the final one.
    const TURN: usize = 35;
    const CRUISE: usize = 20;
    if !TRACE {
        println!(
            "scene,distant,frame,cpu_us,wall_us,ship_parts,released_parts,starts,hits,trials,casts,digest"
        );
    }
    let prefix = if assemblies { "Stack" } else { "" };
    let parts = if assemblies { 8 } else { 1 };
    let (time, closing) = sampled_reversal(TURN * CRUISE);
    let mut raw = Vec::new();
    for n in [9, 500, 1000] {
        for (scene, stride) in [
            ("Step", 1),
            ("Cruise", CRUISE),
            ("Reverse", CRUISE),
            ("Seek", END_TICK),
        ] {
            let reverse = scene == "Reverse";
            let mut f = if reverse {
                reversing_target(n)
            } else {
                fleet(n, false, true)
            };
            populate_background(&mut f, assemblies);
            for frame in 1..=120 {
                let turn = reverse && frame == TURN + 1;
                if turn {
                    reverse_last(&mut f);
                }
                let end = (frame * stride) as f64 * CONTROL_DT;
                let cpu = thread_ns();
                let wall = Instant::now();
                if stride == 1 {
                    f.step_to(end);
                } else {
                    f.time_warp_to(end, if stride == END_TICK { 1000. } else { 1. });
                }
                let wall_us = wall.elapsed().as_secs_f64() * 1e6;
                let cpu_us = (thread_ns() - cpu) as f64 / 1000.;
                let stats = f.encounters;
                let starts = f.collision_starts().len();
                let contact = reverse && frame == 120;
                assert!(!stats.limited);
                assert_eq!(stats.invalidations, usize::from(turn));
                assert_eq!(stats.casts, usize::from(contact));
                assert_eq!(starts, usize::from(contact));
                assert_eq!(f.collision_count, u64::from(contact));
                if contact {
                    let hit = f.last_collision.unwrap();
                    assert_eq!(hit.bodies, [0, n]);
                    assert_eq!(hit.time, f.time);
                    assert!((hit.time - time).abs() < 5e-8);
                    assert!((hit.closing_speed - closing).abs() < 1e-6);
                } else {
                    assert_eq!(f.time, end);
                }
                assert_eq!(f.companions.len(), n);
                assert!(f.debris.is_empty());
                let mut digest = DefaultHasher::new();
                [
                    stats.batches,
                    stats.swept_pairs,
                    stats.candidates,
                    stats.cache_hits,
                    stats.invalidations,
                    stats.curved_intervals,
                ]
                .hash(&mut digest);
                for (id, ship) in f.ships().enumerate() {
                    assert_eq!(ship.time, f.time);
                    let expected = if id == 0 || id == n { 1 } else { parts };
                    assert_eq!(ship.display_group().instances.len(), expected);
                    if TRACE {
                        raw.clear();
                        bincode::serialize_into(&mut raw, ship).unwrap();
                        raw.hash(&mut digest);
                    } else {
                        let (p, v) = (ship.pos, ship.vel);
                        [ship.time, p.x, p.y, p.z, v.x, v.y, v.z, ship.mass()]
                            .map(f64::to_bits)
                            .hash(&mut digest);
                    }
                }
                let hash = digest.finish();
                if TRACE {
                    println!("complete,{prefix}{scene},{n},{frame},{hash:016x}");
                } else {
                    println!(
                        "{prefix}{scene},{n},{frame},{cpu_us:.3},{wall_us:.3},{},0,{starts},{},{},{},{hash:016x}",
                        2 + (n - 1) * parts,
                        f.collision_count,
                        stats.trials,
                        stats.casts
                    );
                }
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
        pilot.companions.push(guest.into());
    }
    let width = f64::from(Part::Tank.spec().width);
    (pilot, meeting - (width / (2. * R)).asin() * R / speed)
}

fn check_controlled_crossing(original: &Flight, expected: f64, pair: [usize; 2]) {
    for stride in [1, 20, 3840] {
        let mut f = original.clone();
        for end in (stride..=3840).step_by(stride) {
            f.time_warp_to(end as f64 / 60., 1.);
            assert!(!f.encounters.limited, "pair={pair:?} stride={stride}");
            assert!(f.ships().all(|s| s.time == f.time));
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
            "pair={pair:?} stride={stride}: {hit:?}, expected {expected:.12}"
        );
        assert_eq!(hit.time, f.time);
    }
}

#[test]
fn t02_controlled_fleet_schedules_and_path_change() {
    for n in [1, 3, 8, 16, 64] {
        let (original, expected) = controlled_crossing(n, 32.);
        check_controlled_crossing(&original, expected, [0, n]);

        // Cache a clear prefix for a later crossing. Change only the last
        // ship at the committed epoch to an earlier counter-orbit crossing.
        let (mut f, _) = controlled_crossing(n, 96.);
        f.time_warp_to(8., 1.);
        assert_eq!(f.time, 8.);
        assert_eq!(f.collision_count, 0);
        f.time_warp_to(12., 1.);
        assert_eq!(f.time, 12.);
        assert_eq!(f.collision_count, 0);
        assert!(
            f.encounters.cache_hits > 0,
            "clearance was not reused for n={n}"
        );
        let (mut changed, expected) = controlled_crossing(n, 24.);
        changed.time_warp_to(12., 1.);
        let other = &changed.companions[n - 1];
        let guest = &mut *f.companions[n - 1];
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
        assert_eq!(f.collision_count, 1);
        assert_eq!(hit.bodies, [0, n]);
        assert_eq!(hit.time, f.time);
        assert!(
            (hit.time - expected).abs() < 5e-8,
            "{hit:?}, expected {expected:.12}"
        );
        assert!(!f.encounters.limited && f.ships().all(|s| s.time == f.time));
    }
}

#[test]
fn t02_remote_fleet() {
    // Keep the pilot in a separate shell. With 64 bystanders
    // both crossing IDs can lie beyond the first word of a slot set.
    for bystanders in [1, 64] {
        let (mut original, expected) = controlled_crossing(bystanders + 1, 32.);
        let mut guests = std::mem::take(&mut original.companions);
        let reverse = guests.pop().unwrap();
        guests.extend([reverse, original.clone().into()]);
        original.companions = guests;
        let radius = R + 1750. * (bystanders + 1) as f64;
        original.pos = Vec3::Y * radius;
        original.vel = Vec3::Z * (EARTH_MU / radius).sqrt();
        original.displace(Vec3::ZERO);
        let last = bystanders + 2;
        check_controlled_crossing(&original, expected, [last - 1, last]);
        original.companions.swap(0, last - 1);
        check_controlled_crossing(&original, expected, [1, last - 1]);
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
    stage.thermal.seed(1, PartHeat::uniform(800., 0.));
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
