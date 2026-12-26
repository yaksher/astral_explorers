//! Headless FLEET control and full workload. Keep all distant vehicles
//! in the live ship roster so that their system updates are charged too.
use super::*;
use crate::{pilot::Run, thread_clock::thread_ns};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

#[path = "burst_fixture.rs"]
mod burst_fixture;

const FRAMES: usize = 120;
const FIRST_CONTACT: usize = 114;
const SEPARATE: usize = 110;
const R: f64 = EARTH_RADIUS + 1_200_000.;

// Use the same seven-part stack at both sizes. Fit banks of eight
// independently mounted jets to the upper tank and fill the remaining
// stack slots with batteries. The jets stay off throughout the run.
fn design(n: usize) -> Craft {
    let rows = (n - 7) / 8;
    let cells = (n - 7) % 8;
    let mut craft = Craft::decode(&format!("KSP7 0 Aa{}BaDaEaIaFaHa", "La".repeat(cells))).unwrap();
    for j in 0..rows {
        let degrees = 11 * (j % 4) as u16;
        let offset = (j / 4) as i16 * 10 - 75;
        craft
            .attach(Part::GR1, 1 + cells, degrees, offset, 8)
            .unwrap_or_else(|e| panic!("row {j} cells={cells}: {e}"));
    }
    assert_eq!(craft.count(), n);
    craft
}

fn place(s: &mut Flight, radius: f64, phase: f64) {
    let (sin, cos) = phase.sin_cos();
    s.pos = (Vec3::Y * cos + Vec3::X * sin) * radius;
    s.vel = (Vec3::X * cos - Vec3::Y * sin) * (EARTH_MU / radius).sqrt();
    s.displace(Vec3::ZERO);
    s.set_sas(false);
}

#[derive(Debug, Copy, Clone, PartialEq)]
enum Scene {
    Transfer,
    Launch,
    Low,
    Approach,
}

fn fleet(distant: usize, scene: Scene, parts: [usize; 2]) -> Flight {
    let mut pilot = Flight::try_new(&design(parts[0])).unwrap();
    match scene {
        Scene::Launch => pilot.launch(),
        Scene::Low => {
            pilot.orbit_test();
            pilot.pos = Vec3::Y * (EARTH_RADIUS + 125.);
            pilot.vel = pilot.body.surface_velocity(pilot.pos) + Vec3::X * 25. + Vec3::Y * 8.;
            pilot.displace(Vec3::ZERO);
        }
        _ => {
            pilot.orbit_test();
            place(&mut pilot, R, 0.);
        }
    }
    pilot.set_rcs(false);
    pilot.set_sas(false);
    let mut seed = Flight::formation(&design(parts[1]), Site::Orbit).unwrap();
    seed.set_rcs(false);
    seed.set_sas(false);
    for i in 1..=10 {
        let mut guest = seed.clone();
        if matches!(scene, Scene::Launch | Scene::Low) {
            guest.pos = Vec3::Y * (EARTH_RADIUS + 400.) + Vec3::X * (300. * i as f64);
            guest.vel = guest.body.surface_velocity(guest.pos) + Vec3::Y * 35.;
            guest.displace(Vec3::ZERO);
        } else if scene == Scene::Approach && i == 1 {
            // Opposing noses with a 1.90 m gap closing at 1 m/s.
            let reach = |ship: &Flight| -ship.airframe.properties(&ship.stages).center.y;
            guest.attitude.basis = rotation::Basis {
                nose: Vec3::X * -1.,
                right: Vec3::Y,
            };
            guest.pos = pilot.pos + Vec3::X * (reach(&pilot) + reach(&guest) + 1.90);
            guest.vel = pilot.vel - Vec3::X;
            guest.displace(Vec3::ZERO);
        } else {
            place(&mut guest, R, 400. * i as f64 / R);
        }
        pilot.companions.push(guest.into());
    }
    // Distinct orbital shells keep the moving background clear in every scene.
    let target = Flight::formation(&Craft::decode("KSP7 0 Ba").unwrap(), Site::Orbit).unwrap();
    for i in 1..=distant {
        let mut guest = target.clone();
        place(
            &mut guest,
            R + 1750. * i as f64,
            i as f64 * 0.61803398875 * TAU,
        );
        pilot.companions.push(guest.into());
    }
    pilot
}

// Outside the timing window, check the roster and read every body's
// motion. This digest is for comparing runs with the same Rust toolchain.
fn check_frame(f: &Flight, distant: usize, separated: bool) -> (usize, usize, u64) {
    assert_eq!(f.companions.len(), 10 + distant);
    assert_eq!(f.debris.len(), usize::from(separated));
    let mut hash = DefaultHasher::new();
    let mut motion = |pos: Vec3, vel: Vec3, mass: f64| {
        [pos.x, pos.y, pos.z, vel.x, vel.y, vel.z, mass]
            .map(f64::to_bits)
            .hash(&mut hash);
    };
    let mut active = 0;
    for (i, ship) in f.ships().enumerate() {
        assert_eq!(ship.time, f.time);
        let parts = ship.display_group().instances.len();
        let expected = match i {
            0 if separated => 496,
            0 => 500,
            1..=10 => 50,
            _ => 1,
        };
        assert_eq!(parts, expected);
        active += parts;
        motion(ship.pos, ship.vel, ship.mass());
    }
    let mut released = 0;
    for part in &f.debris {
        assert_eq!(part.time, f.time);
        released += part.instances().len();
        motion(part.pos, part.vel, part.mass());
    }
    assert_eq!(active + released, 1000 + distant);
    (active, released, hash.finish())
}

fn run<const TRACE: bool, const PUBLISH: bool>(scene: Scene, distant: usize, first: usize) {
    let mut run = Run::new(fleet(distant, scene, [500, 50]));
    let mut buffers: Option<[Box<Run>; 3]> =
        PUBLISH.then(|| std::array::from_fn(|_| Box::new(run.clone())));
    let mut raw = Vec::new();
    // Replay the whole approach to preserve its evolving contact state.
    // Report absolute frame and tick numbers so both windows can be joined.
    for frame in 1..first + FRAMES {
        let f = &mut run.sim;
        let mut starts = 0;
        let mut trials = 0;
        let mut casts = 0;
        let cpu = thread_ns();
        let wall = Instant::now();
        if scene == Scene::Launch && frame == SEPARATE {
            assert!(f.stage());
        }
        for tick in [2 * frame - 1, 2 * frame] {
            let end = tick as f64 / 120.;
            f.step_to(end);
            assert_eq!(f.time, end);
            assert!(!f.encounters.limited);
            if TRACE && frame >= first {
                // A Flight record omits companions. Include each ship's
                // own systems, controls and evolving structural state.
                // Keep broad-phase work counts in their own CSV columns.
                let stats = f.encounters;
                f.encounters.batches = 0;
                f.encounters.swept_pairs = 0;
                f.encounters.candidates = 0;
                let mut digest = DefaultHasher::new();
                for ship in f.ships() {
                    raw.clear();
                    bincode::serialize_into(&mut raw, ship).unwrap();
                    raw.hash(&mut digest);
                }
                f.encounters = stats;
                println!(
                    "complete,{scene:?},{distant},{tick},{:016x},{},{},{}",
                    digest.finish(),
                    stats.batches,
                    stats.swept_pairs,
                    stats.candidates
                );
            }
            starts += f.collision_starts().len();
            trials += f.encounters.trials;
            casts += f.encounters.casts;
        }
        let published = buffers.as_mut().map(|buffers| {
            let slot = (frame - 1) % buffers.len();
            let view = buffers[slot].as_mut();
            view.clone_from(&run);
            view
        });
        let wall_us = wall.elapsed().as_secs_f64() * 1e6;
        let cpu_us = (thread_ns() - cpu) as f64 / 1000.;
        let f = &run.sim;
        let separated = scene == Scene::Launch && frame >= SEPARATE;
        let state = check_frame(f, distant, separated);
        if let Some(view) = published {
            assert_eq!(view.sim.time, f.time);
            assert_eq!(view.sim.collision_count, f.collision_count);
            assert_eq!(check_frame(&view.sim, distant, separated), state);
        }
        let (active, released, digest) = state;
        if frame < first {
            assert_eq!(f.collision_count, 0);
            continue;
        }
        if first == FIRST_CONTACT && frame == first {
            assert_eq!(starts, 1);
        }
        if !TRACE {
            println!(
                "{scene:?},{distant},{frame},{cpu_us:.3},{wall_us:.3},{active},{released},{starts},{},{trials},{casts},{digest:016x}",
                f.collision_count
            );
        }
    }
    let f = &run.sim;
    match scene {
        Scene::Transfer | Scene::Low => assert_eq!(f.collision_count, 0),
        Scene::Launch => {
            assert!(f.altitude() > 10.);
            assert_eq!(f.last_collision.unwrap().bodies, [0, 11 + distant]);
        }
        Scene::Approach => {
            assert_eq!(f.collision_count, 1);
            let hit = f.last_collision.unwrap();
            assert_eq!(hit.bodies, [0, 1]);
            assert!((hit.time - 1.9).abs() < CONTROL_DT);
        }
    }
}

fn header() {
    println!(
        "scene,distant,frame,cpu_us,wall_us,ship_parts,released_parts,starts,hits,trials,casts,digest"
    );
}

#[test]
#[ignore]
fn fleet_workload() {
    header();
    scenes::<false, false>();
}

#[test]
#[ignore]
fn fleet_publication() {
    header();
    scenes::<false, true>();
}

#[test]
#[ignore]
fn fleet_saved_states() {
    scenes::<true, false>();
}

fn scenes<const TRACE: bool, const PUBLISH: bool>() {
    for distant in [0, 1000] {
        for scene in [Scene::Transfer, Scene::Launch, Scene::Low, Scene::Approach] {
            run::<TRACE, PUBLISH>(scene, distant, 1);
        }
    }
}

#[test]
#[ignore]
fn fleet_recovery_workload() {
    header();
    recovery::<false, false>();
}

#[test]
#[ignore]
fn fleet_recovery_publication() {
    header();
    recovery::<false, true>();
}

#[test]
#[ignore]
fn fleet_recovery_saved_states() {
    recovery::<true, false>();
}

fn recovery<const TRACE: bool, const PUBLISH: bool>() {
    for distant in [0, 1000] {
        run::<TRACE, PUBLISH>(Scene::Approach, distant, FIRST_CONTACT);
    }
}

// Exercise the game clock as well. A real-time session can submit the
// whole 60 Hz interval at once, giving different integration boundaries
// from the two nominal steps in the fixed-epoch workload.
#[test]
#[ignore]
fn fleet_writer_recovery() {
    header();
    for distant in [0, 1000] {
        let run = Run::new(fleet(distant, Scene::Approach, [500, 50]));
        let mut views: [Box<Run>; 3] = std::array::from_fn(|_| Box::new(run.clone()));
        let mut session = crate::recording::Session::unrecorded(run);
        for frame in 1..FIRST_CONTACT + FRAMES {
            let view = &mut views[(frame - 1) % 3];
            let cpu = thread_ns();
            let wall = Instant::now();
            session.tick();
            session.account_step(wall.elapsed());
            view.as_mut().clone_from(session.run());
            let wall_us = wall.elapsed().as_secs_f64() * 1e6;
            let cpu_us = (thread_ns() - cpu) as f64 / 1000.;
            let f = &view.sim;
            assert!((f.time - frame as f64 / 60.).abs() < 1e-10);
            assert!(!f.encounters.limited);
            assert_eq!(f.collision_count, u64::from(frame >= FIRST_CONTACT));
            let state = check_frame(f, distant, false);
            assert_eq!(state, check_frame(&session.run().sim, distant, false));
            if frame >= FIRST_CONTACT {
                let (active, released, digest) = state;
                println!(
                    "Approach,{distant},{frame},{cpu_us:.3},{wall_us:.3},{active},{released},{},{},{},{},{digest:016x}",
                    session.run().sim.collision_starts().len(),
                    f.collision_count,
                    f.encounters.trials,
                    f.encounters.casts,
                );
            }
        }
        let f = &session.run().sim;
        assert_eq!(f.last_collision.unwrap().bodies, [0, 1]);
        assert!(!f.compression_active() && f.debris.is_empty());
    }
}

#[test]
fn t07_large_hull_drag_keeps_trial_prefixes_and_opposes_a_reversed_wind() {
    for count in [31, 32, 50, 500] {
        let mut f = fleet(0, Scene::Low, [count, 50]);
        let body = f.body;
        let s = f.arc().local;
        let props = f.airframe.properties(&f.stages);
        let air = f.attitude.air(&f.airframe, props, f.gear);
        let full = Burn {
            air,
            fluid: FluidForce::Initial(air.force(body, s)),
            direction: Vec3::X,
            force: 0.,
            mass: f.mass(),
            flow: 0.,
        };
        let mut fit = full;
        fit.prepare_drag(body, s, CONTROL_DT);
        assert_eq!(matches!(fit.fluid, FluidForce::Linear(..)), count >= 32);
        for dt in [CONTROL_DT / 8., CONTROL_DT / 2., CONTROL_DT] {
            let mut shorter = full;
            shorter.prepare_drag(body, s, dt);
            let end = fit.integrate(body, s, dt);
            let retry = shorter.integrate(body, s, dt);
            assert_eq!(end.r, retry.r);
            assert_eq!(end.v, retry.v);
            let reference = full.integrate(body, s, dt);
            assert!((end.r - reference.r).len() < 1e-6);
            assert!((end.v - reference.v).len() < 1e-5);
        }
        let wind = s.v - body.surface_velocity(s.r);
        let reversed = State {
            v: s.v - wind * 2.,
            ..s
        };
        let direct = full.proper(body, reversed, CONTROL_DT);
        assert!(direct.dot(wind) > 0.);
        assert_eq!(fit.proper(body, reversed, CONTROL_DT), direct);
        let still = State {
            v: body.surface_velocity(s.r),
            ..s
        };
        assert_eq!(
            fit.proper(body, still, CONTROL_DT),
            full.proper(body, still, CONTROL_DT)
        );

        let top = Vec3::Y * (body.radius() + body.atmosphere() - 5.);
        f.attitude.momentum = f
            .attitude
            .basis
            .world(props.inertia.body.apply(Vec3::X * 0.3));
        let spinning = f.attitude.air(&f.airframe, props, f.gear);
        for (mut trial, state, dt) in [
            (full, s, 2. * CONTROL_DT),
            (full, still, CONTROL_DT),
            (
                Burn {
                    air: spinning,
                    ..full
                },
                s,
                CONTROL_DT,
            ),
            (
                full,
                State {
                    r: top,
                    v: body.surface_velocity(top) + wind,
                },
                CONTROL_DT,
            ),
            (
                full,
                State {
                    v: s.v + wind * 3.,
                    ..s
                },
                CONTROL_DT,
            ),
            (
                Burn {
                    force: 100. * full.mass,
                    ..full
                },
                s,
                CONTROL_DT,
            ),
            (
                Burn {
                    flow: full.mass,
                    ..full
                },
                s,
                CONTROL_DT,
            ),
        ] {
            trial.fluid = FluidForce::Initial(trial.air.force(body, state));
            trial.prepare_drag(body, state, dt);
            assert!(matches!(trial.fluid, FluidForce::Initial(..)));
        }
    }
}

#[test]
fn t07_large_hull_drag_across_a_change_of_wake_direction() {
    let mut f = fleet(0, Scene::Low, [500, 50]);
    f.attitude.basis = rotation::Basis {
        nose: Vec3::X,
        right: Vec3::Y,
    };
    let body = f.body;
    let props = f.airframe.properties(&f.stages);
    let sweep = f.sweep(props, None);
    let air = f.attitude.air(&f.airframe, props, f.gear);
    let r = f.arc().local.r;
    for along in [-35., 35.] {
        // Gravity takes the transverse wind past the axis inside the tick.
        // Offset the crossing to graze different columns near the jets.
        for lateral in [0., 0.02, -0.1, 1., -5., 25.] {
            let v = body.surface_velocity(r) + Vec3::new(along, 0.08, lateral);
            let start = Arc::new(body, 0., r, v, None);
            let initial = air.force(body, start.local);
            let mut burn = Burn {
                air,
                fluid: FluidForce::Initial(initial),
                direction: Vec3::ZERO,
                force: 0.,
                mass: f.mass(),
                flow: 0.,
            };
            let mut fit = burn;
            fit.prepare_drag(body, start.local, CONTROL_DT);
            assert!(matches!(fit.fluid, FluidForce::Linear(..)));
            let mut trial = start;
            let mut full = start;
            assert!(
                trial
                    .advance_to(CONTROL_DT, fit, CONTROL_DT, &sweep, None)
                    .unwrap()
                    .is_none()
            );
            burn.fluid = FluidForce::Sample;
            assert!(
                full.advance_to(CONTROL_DT, burn, CONTROL_DT, &sweep, None)
                    .unwrap()
                    .is_none()
            );
            let end = full.local;
            assert!((end.v - body.surface_velocity(end.r)).y < 0.);
            assert!((trial.local.r - end.r).len() < 1e-6);
            let error = (trial.local.v - end.v).len();
            assert!(error < 1e-5, "{along} {lateral} {error}");
        }
    }
}

// Compare the eleven atmospheric ships numerically across models.
// Keep the live writer and the two fixed integration schedules separate.
#[test]
#[ignore]
fn fleet_air_motion() {
    println!(concat!(
        "sample,steps,scene,frame,ship,hits,debris,x,y,z,vx,vy,vz,nx,ny,nz,",
        "lx,ly,lz,damage,stress,mass_kg,contact_s,jx,jy,jz,loss_j"
    ));
    for steps in [1, 2, 4] {
        for scene in [Scene::Launch, Scene::Low] {
            let mut fixed = fleet(0, scene, [500, 50]);
            let mut session = crate::recording::Session::unrecorded(Run::new(fixed.clone()));
            for frame in 1..=FRAMES {
                let stage = scene == Scene::Launch && frame == SEPARATE;
                let f = if steps == 1 {
                    if stage {
                        session.command(crate::pilot::Command::Stage);
                    }
                    session.tick();
                    &session.run().sim
                } else {
                    if stage {
                        assert!(fixed.stage());
                    }
                    for tick in (frame - 1) * steps + 1..=frame * steps {
                        fixed.step_to(tick as f64 / (60 * steps) as f64);
                    }
                    &fixed
                };
                assert!(!f.encounters.limited);
                check_frame(f, 0, scene == Scene::Launch && frame >= SEPARATE);
                let hit = f.last_collision;
                let j = hit.map_or(Vec3::ZERO, |h| h.impulse);
                for (i, s) in f.ships().enumerate() {
                    let n = s.attitude.basis.nose;
                    let l = s.angular_momentum();
                    let data = [
                        s.pos.x,
                        s.pos.y,
                        s.pos.z,
                        s.vel.x,
                        s.vel.y,
                        s.vel.z,
                        n.x,
                        n.y,
                        n.z,
                        l.x,
                        l.y,
                        l.z,
                        s.stress.damage,
                        s.stress.utilization,
                        s.mass(),
                        hit.map_or(0., |h| h.time),
                        j.x,
                        j.y,
                        j.z,
                        hit.map_or(0., |h| h.dissipated),
                    ];
                    println!(
                        "air,{steps},{scene:?},{frame},{i},{},{},{}",
                        f.collision_count,
                        f.debris.len(),
                        data.map(|v| v.to_string()).join(",")
                    );
                }
            }
        }
    }
}

#[test]
fn t05_only_repeated_light_pushes_keep_realtime_catch_up() {
    use crate::pilot::{Command, Warp, WarpMode, WarpStop};

    let mut run = Run::new(fleet(0, Scene::Launch, [500, 50]));
    for _ in 1..SEPARATE {
        run.tick();
    }
    run.command(Command::Stage);
    assert!(run.tick());
    let prior = run.sim.last_collision.unwrap();
    let impacts = run.sim.collision_count;
    assert_eq!(prior.time, run.sim.time);

    // Cloning clears the event batch. The retained contact is enough.
    let mut repeated = run.clone();
    assert!(!repeated.tick());
    let next = repeated.sim.last_collision.unwrap();
    assert_eq!(repeated.sim.collision_count, impacts + 1);
    assert_eq!((next.bodies, next.parts), (prior.bodies, prior.parts));

    let mut stale = prior;
    stale.time -= 1.;
    let mut fast = prior;
    fast.closing_speed = 1.;
    let mut other_ship = prior;
    other_ship.bodies[0] += 1;
    let mut other_part = prior;
    other_part.parts[0] = Part::Capsule;
    assert_ne!(prior.parts, other_part.parts);
    let mut weaker = prior;
    weaker.impulse = prior.impulse * 0.8;
    let mut reversed = prior;
    reversed.impulse = prior.impulse * -1.;
    for history in [
        None,
        Some(stale),
        Some(fast),
        Some(other_ship),
        Some(other_part),
        Some(weaker),
        Some(reversed),
    ] {
        let mut changed = run.clone();
        changed.sim.last_collision = history;
        assert!(changed.tick(), "{history:?}");
        assert_eq!(changed.sim.collision_count, impacts + 1);
        assert_eq!(changed.sim.last_collision, Some(next));
    }

    // A time selection remains a stop even when atmosphere limits it to 1×.
    let mut selected =
        Run::new(Flight::formation(&Craft::decode("KSP7 0 Ba").unwrap(), Site::Orbit).unwrap());
    selected.command(Command::Select(WarpMode::Time, 1));
    selected.sim = run.sim;
    assert_eq!(selected.warp(), Warp::Manual(Some((WarpMode::Time, 1))));
    assert_eq!(selected.warp_rate(), 1.);
    assert!(selected.tick());
    assert_eq!(selected.warp_stop(), Some(WarpStop::Contact));
    assert_eq!(selected.sim.last_collision, Some(next));
}

// The discarded engine can keep pushing the piloted stack. A transfer
// slower than the impact log threshold must still conserve momentum.
#[test]
fn t05_fleet_staging_momentum() {
    compare_staging::<false>(FRAMES);
}

#[test]
#[ignore]
fn fleet_staging_publication() {
    println!(
        "steps,frame,cpu_us,wall_us,hits,pushes,impulse_ns,peak_spin_nms,peak_linear_ns,peak_angular_nms"
    );
    compare_staging::<true>(360);
}

fn compare_staging<const PUBLISH: bool>(frames: usize) {
    // Splitting the same sustained push into smaller impulses can change
    // how many events cross the log threshold. Check the actual transfer.
    let [live, fixed, fine] = [1, 2, 4].map(|steps| staged_launch::<PUBLISH>(steps, frames));
    for impulse in [live, fixed] {
        assert!(
            (impulse / fine - 1.).abs() < 0.001,
            "{impulse} vs {fine} N s"
        );
    }
}

fn staged_launch<const PUBLISH: bool>(steps: usize, frames: usize) -> f64 {
    let mut run = Run::new(fleet(1000, Scene::Launch, [500, 50]));
    let mut views: Option<[Box<Run>; 3]> =
        PUBLISH.then(|| std::array::from_fn(|_| Box::new(run.clone())));
    for frame in 1..=frames {
        let start = PUBLISH.then(|| (thread_ns(), Instant::now()));
        if frame == SEPARATE {
            if steps == 1 {
                run.command(crate::pilot::Command::Stage);
            } else {
                assert!(run.sim.stage());
            }
            run.sim.contacts.stage_balance = Some(Box::default());
        }
        if steps == 1 {
            let stop = run.tick();
            if frame >= SEPARATE {
                assert_eq!(stop, frame == SEPARATE, "frame {frame}");
            }
        } else {
            for tick in (frame - 1) * steps + 1..=frame * steps {
                run.sim.step_to(tick as f64 / (60 * steps) as f64);
                assert!(!run.sim.encounters.limited);
            }
        }
        let f = &run.sim;
        if let (Some(views), Some((cpu, wall))) = (views.as_mut(), start) {
            let view = views[(frame - 1) % 3].as_mut();
            view.clone_from(&run);
            let wall_us = wall.elapsed().as_secs_f64() * 1e6;
            let cpu_us = (thread_ns() - cpu) as f64 / 1000.;
            let state = |s: &Flight| check_frame(s, 1000, frame >= SEPARATE);
            assert_eq!(view.sim.time, f.time);
            assert_eq!(view.sim.collision_count, f.collision_count);
            assert_eq!(state(&view.sim), state(f));
            if let Some(a) = &f.contacts.stage_balance {
                println!(
                    "{steps},{frame},{cpu_us:.3},{wall_us:.3},{},{},{},{},{},{}",
                    f.collision_count, a.pushes, a.impulse, a.peak_spin, a.linear, a.angular
                );
            }
        }
        assert!((f.time - frame as f64 / 60.).abs() < 1e-10 && !f.encounters.limited);
    }
    let f = &run.sim;
    check_frame(f, 1000, true);
    let a = f.contacts.stage_balance.as_ref().unwrap();
    assert!(a.pushes >= steps * (frames + 1 - SEPARATE));
    assert!(a.impulse > 1e4 && a.peak_spin > 1.);
    if steps == 4 {
        assert_eq!(f.collision_count, 0);
    } else {
        assert_eq!(f.last_collision.unwrap().bodies, [0, 1011]);
    }
    println!(
        "{steps} steps/frame, {} impacts, {} transfers, {} N s, peak residuals {:e} N s, {:e} N m s",
        f.collision_count, a.pushes, a.impulse, a.linear, a.angular
    );
    a.impulse
}

fn closing_pair(parts: [usize; 2], speed: f64) -> Flight {
    let mut f = fleet(0, Scene::Approach, parts);
    f.companions.truncate(1);
    let other = &mut f.companions[0];
    other.vel = f.vel - Vec3::X * speed;
    other.displace(Vec3::ZERO);
    f
}

fn first_touch(parts: [usize; 2], speed: f64) -> Flight {
    let mut f = closing_pair(parts, speed);
    f.time_warp_to(10., 10.);
    let hit = f.last_collision.unwrap();
    assert_eq!(hit.bodies, [0, 1]);
    assert_eq!(hit.time, f.time);
    assert_eq!(hit.impulse, Vec3::ZERO);
    assert!(f.compression_active());
    f
}

// Start every refinement from the same first touch. A failed linear
// response used to end the pressure solve while the noses still closed.
fn rebound(mut f: Flight, hz: usize) -> [f64; 4] {
    let start = f.time;
    let mut force = 0_f64;
    let mut ratio = 0_f64;
    let mut steps = 0;
    for i in 1..=hz {
        let end = start + i as f64 / hz as f64;
        f.step_to(end);
        let other = &f.companions[0];
        assert_eq!(f.time, end);
        assert_eq!(other.time, end);
        assert_eq!(f.collision_count, 1);
        assert!(f.debris.is_empty() && !f.encounters.limited);
        steps += f.encounters.coupled_steps;
        force = force.max(f.encounters.coupled_peak_force);
        ratio = ratio.max(f.encounters.coupled_peak_ratio);
        if !f.compression_active() {
            let hit = f.last_collision.unwrap();
            assert_eq!(hit.time, start);
            let opening = (other.vel - f.vel).dot((other.pos - f.pos).normalized());
            assert!(
                opening > 0.,
                "lost pressure while closing at {} m/s",
                -opening
            );
            let impulse = hit.impulse.len();
            let loss = hit.dissipated;
            println!("{hz},{steps},{force},{ratio},{impulse},{loss},{opening}");
            return [force, ratio, impulse, loss];
        }
    }
    panic!("still under pressure after one second");
}

fn compare(live: [f64; 4], reference: [f64; 4], tolerance: f64) {
    for (value, expected) in live.into_iter().zip(reference) {
        assert!(
            expected > 0. && (value / expected - 1.).abs() < tolerance,
            "{value} vs {expected}"
        );
    }
}

#[test]
fn t04_branching_frames_keep_pressure_through_rebound() {
    for (parts, speed) in [([22, 22], 0.5), ([500, 50], 1.)] {
        let start = first_touch(parts, speed);
        compare(rebound(start.clone(), 120), rebound(start, 3840), 0.02);
    }
}

#[test]
fn t04_rebound_sweep_retries_a_second_strike() {
    let mut f = first_touch([50, 50], 1.);
    for _ in 0..24 {
        f.step_to(f.time + 0.5 * CONTROL_DT);
        if !f.compression_active() {
            break;
        }
    }
    assert!(!f.compression_active());
    // Put the noses back on a collision course while the two airframes
    // are still vibrating. Establish both free arcs before the test.
    let span = f.collider(0).reach(Vec3::X) + f.collider(1).reach(Vec3::X * -1.);
    let target = &mut *f.companions[0];
    target.vel = f.vel - Vec3::X;
    target.displace(f.pos + Vec3::X * (span + 0.003) - target.pos);
    f.step_to(f.time + 0.0001);
    assert!(f.ships().all(|s| s.coast.is_some()));
    assert!(f.ships().any(|s| s.stress.vibration_energy > 1e-9));
    assert_eq!(f.collision_count, 1);
    let start = f.time;
    let mut fine = f.clone();
    for i in 1..=8 {
        fine.step_to(start + f64::from(i) * crate::craft::structure::RESPONSE_STEP);
    }
    f.step_to(start + 0.5 * CONTROL_DT);
    assert!(!f.encounters.limited && f.encounters.refinements > 0);
    assert_eq!(f.collision_count, 2);
    assert_eq!(fine.collision_count, 2);
    let hit = f.last_collision.unwrap();
    let other = fine.last_collision.unwrap();
    assert!(start < hit.time && hit.time < f.time);
    assert!((hit.time - other.time).abs() < 1e-6);
    assert!(hit.impulse.len() > 0.);
}

#[test]
#[ignore]
fn t04_fleet_pressure_convergence() {
    for speed in [0.5, 1., 1.8] {
        println!("closing speed {speed} m/s");
        println!("hz,steps,peak_n,peak_ratio,impulse_ns,loss_j,opening_m_s");
        let start = first_touch([500, 50], speed);
        let live = rebound(start.clone(), 120);
        let fine = rebound(start.clone(), 122_880);
        let finer = rebound(start, 245_760);
        compare(fine, finer, 0.001);
        compare(live, finer, 0.02);
    }
}

// Two nose-to-nose ships without bystanders. Measure the shape search both
// on approach and as supports unload, with the same geometry at each size.
#[test]
#[ignore]
fn close_pair_workload() {
    let mut bytes = Vec::new();
    println!("pilot,target,tick,cpu_us,trials,casts,hits,digest");
    for parts @ [pilot, target] in [[50, 50], [500, 50], [500, 500]] {
        let mut f = fleet(0, Scene::Approach, parts);
        f.companions.truncate(1);
        for tick in 1..=360 {
            let end = tick as f64 / 120.;
            let start = thread_ns();
            f.step_to(end);
            let cpu = (thread_ns() - start) as f64 / 1000.;
            assert_eq!(f.time, end);
            assert_eq!(f.companions[0].time, end);
            assert!(!f.encounters.limited);
            let mut digest = DefaultHasher::new();
            for ship in f.ships() {
                bytes.clear();
                bincode::serialize_into(&mut bytes, ship).unwrap();
                bytes.hash(&mut digest);
            }
            println!(
                "{pilot},{target},{tick},{cpu:.3},{},{},{},{:016x}",
                f.encounters.trials,
                f.encounters.casts,
                f.collision_count,
                digest.finish()
            );
        }
        assert_eq!(f.collision_count, 1);
        assert!(f.last_collision.unwrap().impulse.len() > 0.);
        assert!(!f.compression_active());
    }
}

// Compare rigid motion and the complete contact separately from the
// elastic response. A different material subdivision can change the latter.
#[test]
#[ignore]
fn close_pair_rebound() {
    println!(
        "pilot,target,speed,tick,side,motion,flex_m,vibration_j,elastic_j,damping_j,load_ratio"
    );
    record_rebound::<false>();
}

// Compare trajectories across integrator changes, when the motion hashes
// are expected to differ. Impulse and loss are totals for the pair.
#[test]
#[ignore]
fn close_pair_motion() {
    println!(concat!(
        "pilot,target,speed,tick,side,touch_s,mass_kg,x_m,y_m,z_m,vx_m_s,vy_m_s,vz_m_s,",
        "jx_ns,jy_ns,jz_ns,lx_nms,ly_nms,lz_nms,loss_j,damage,plastic_j"
    ));
    record_rebound::<true>();
}

fn record_rebound<const MOTION: bool>() {
    for parts @ [pilot, target] in [[50, 50], [64, 64], [100, 100], [500, 50], [500, 500]] {
        for speed in [0.5, 1., 1.8] {
            let mut f = closing_pair(parts, speed);
            let ticks = ((1.9 / speed + 1.1) * 120.).ceil() as usize;
            for tick in 1..=ticks {
                let end = tick as f64 / 120.;
                f.step_to(end);
                assert!(f.time == end && !f.encounters.limited && f.debris.is_empty());
                let Some(hit) = f.last_collision else {
                    continue;
                };
                for (side, s) in f.ships().enumerate() {
                    let r = &s.stress;
                    if MOTION {
                        let j = hit.impulse;
                        let l = s.angular_momentum();
                        let values = [
                            hit.time,
                            s.mass(),
                            s.pos.x,
                            s.pos.y,
                            s.pos.z,
                            s.vel.x,
                            s.vel.y,
                            s.vel.z,
                            j.x,
                            j.y,
                            j.z,
                            l.x,
                            l.y,
                            l.z,
                            hit.dissipated,
                            r.damage,
                            r.plastic_energy,
                        ];
                        println!(
                            "{pilot},{target},{speed},{tick},{side},{}",
                            values.map(|v| v.to_string()).join(",")
                        );
                        continue;
                    }
                    let state = (
                        hit,
                        s.pos,
                        s.vel,
                        s.angular_momentum(),
                        s.mass(),
                        r.damage,
                        r.plastic_energy,
                    );
                    let mut hash = DefaultHasher::new();
                    bincode::serialize(&state).unwrap().hash(&mut hash);
                    println!(
                        "{pilot},{target},{speed},{tick},{side},{:016x},{},{},{},{},{}",
                        hash.finish(),
                        r.flex,
                        r.vibration_energy,
                        r.elastic_energy,
                        r.damping_loss,
                        r.utilization
                    );
                }
            }
            assert_eq!(f.collision_count, 1);
            assert!(f.last_collision.unwrap().impulse.len() > 0. && !f.compression_active());
        }
    }
}

#[test]
fn t04_fleet_rebound_momentum() {
    // Exercise the two fixed epochs in the benchmark and the live
    // writer's successive 60 Hz commands. Their endpoints can round
    // differently near the instant a pressure pulse releases.
    check_rebound(2);
    check_rebound(1);
}

fn check_rebound(substeps: usize) {
    let mut f = fleet(1000, Scene::Approach, [500, 50]);
    let start = substeps * (FIRST_CONTACT - 1);
    let next = |time, tick| match substeps {
        1 => time + CONTROL_DT,
        _ => tick as f64 / 120.,
    };
    for tick in 1..=start {
        f.step_to(next(f.time, tick));
    }
    assert_eq!(f.collision_count, 0);
    let masses = [f.mass(), f.companions[0].mass()];
    let reduced = masses[0] * masses[1] / (masses[0] + masses[1]);
    let boost = f.vel;
    let sample = |a: &Flight| {
        let b = &a.companions[0];
        assert_eq!(a.companions.len(), 1010);
        assert_eq!([a.mass(), b.mass()], masses);
        assert_eq!([a.body, b.body], [Body::Earth; 2]);
        assert_eq!(a.time, b.time);
        assert!(a.debris.is_empty() && b.debris.is_empty());
        // Subtract a constant orbital velocity for precision. Measure angular
        // momentum about the moving pair barycentre, including both spins.
        let r = b.pos - a.pos;
        let p = (a.vel - boost) * masses[0] + (b.vel - boost) * masses[1];
        let l = a.angular_momentum() + b.angular_momentum() + r.cross(b.vel - a.vel) * reduced;
        let [ga, gb] = [a.pos, b.pos].map(|x| x * (-EARTH_MU / x.len().powi(3)));
        let force = ga * masses[0] + gb * masses[1];
        let torque = r.cross(gb - ga) * reduced;
        (p, l, force, torque)
    };
    let (mut expected_p, mut expected_l, mut force, mut torque) = sample(&f);
    let (mut peak_p, mut peak_l) = (0_f64, 0_f64);
    let (mut steps, mut trials, mut peak_trials) = (0, 0, 0);
    for tick in start + 1..=start + substeps * FRAMES {
        let end = next(f.time, tick);
        let half = 0.5 * (end - f.time);
        f.step_to(end);
        assert!(f.time == end && !f.encounters.limited);
        steps += f.encounters.coupled_steps;
        trials += f.encounters.trials;
        peak_trials = peak_trials.max(f.encounters.trials);
        let (p, l, new_force, new_torque) = sample(&f);
        // Only the external gravitational impulse and tidal torque should
        // change the pair totals. Integrate both independently of the solver.
        expected_p = expected_p + (force + new_force) * half;
        expected_l = expected_l + (torque + new_torque) * half;
        (force, torque) = (new_force, new_torque);
        let dp = (p - expected_p).len();
        let dl = (l - expected_l).len();
        assert!(
            dp < 1e-4 && dl < 1e-3,
            "tick {tick}: {dp:e} N s, {dl:e} N m s"
        );
        peak_p = peak_p.max(dp);
        peak_l = peak_l.max(dl);
    }
    assert_eq!(f.collision_count, 1);
    let hit = f.last_collision.unwrap();
    assert_eq!(hit.bodies, [0, 1]);
    assert!(hit.impulse.len() > 0. && !f.compression_active());
    // Bound work on the fixture independently of the speed of the host.
    assert!((1..=48).contains(&steps), "{steps} pressure steps");
    assert!(
        peak_trials <= 8 && trials <= 260,
        "{peak_trials} of {trials} trials"
    );
    let other = &f.companions[0];
    assert!((other.vel - f.vel).dot(other.pos - f.pos) > 0.);
    println!(
        "{substeps} steps/frame, {steps} pressure steps, {trials} trials (peak {peak_trials}), peak residuals {peak_p:e} N s, {peak_l:e} N m s"
    );
}
