//! BURST mixes a dense orbital formation and two launches on Earth.
//! Every ship stays on the live roster during the loaded separation.
use super::*;
use crate::pilot::Run;
use crate::recording::{Edit, Session};

const LAUNCH: usize = 6;
const DROP: usize = 95;
const ORBITERS: usize = 29;

fn burst() -> Session {
    let mut run = Run::new(Flight::try_new(&design(500)).unwrap());
    run.suspended = true;
    let mut session = Session::unrecorded(run);
    let small = design(50);
    for i in 0..=ORBITERS {
        session
            .edit(Edit::Launch {
                name: format!("Guest {}", i + 1),
                craft: Box::new(small.clone()),
                orbit: (i < ORBITERS).then_some(Body::Earth),
                boarding: false,
            })
            .unwrap();
        session.edit(Edit::Pilot(i + 1)).unwrap();
    }
    let mut run = session.run().clone();
    // Parallel hulls at 7 m pitch. Their enclosing spheres overlap
    // heavily but the hardware has room to turn without a false hit.
    for (i, ship) in run.sim.companions[..ORBITERS].iter_mut().enumerate() {
        place(ship, R, 0.);
        ship.displace((Vec3::Y * (i / 6) as f64 + Vec3::Z * (i % 6) as f64) * 7.);
    }
    session.preview(run)
}

#[derive(Debug, PartialEq)]
struct Work {
    commands: usize,
    stage: usize,
    starts: usize,
    trials: usize,
    candidates: usize,
}

fn advance(world: &mut Flight, frame: usize) -> Work {
    let mut commands = 0;
    if frame == LAUNCH {
        world.launch();
        commands += 1;
    }
    for (i, ship) in world.companions[..ORBITERS].iter_mut().enumerate() {
        let sign = if (frame / 8 + i).is_multiple_of(2) {
            1.
        } else {
            -1.
        };
        ship.steer(sign * 0.05, 0., 0.);
        assert_ne!(ship.attitude.axes, Vec3::ZERO);
        commands += 1;
    }
    let stage = usize::from(frame == DROP);
    if frame == DROP {
        assert!(world.thrust() > 0. && world.load_g > 0. && !world.grounded());
        assert!(world.stress.utilization > 0.);
        world.companions[ORBITERS].launch();
        assert!(world.stage());
        commands += 2;
    }
    let (mut starts, mut trials, mut candidates) = (0, 0, 0);
    for tick in [2 * frame - 1, 2 * frame] {
        let end = tick as f64 / 120.;
        world.step_to(end);
        assert_eq!(world.time, end);
        assert!(!world.encounters.limited);
        for event in world.collision_starts() {
            assert_eq!(event.bodies, [0, ORBITERS + 2]);
            assert!(event.time > end - 1. / 120. - 1e-9 && event.time <= end);
        }
        starts += world.collision_starts().len();
        trials += world.encounters.trials;
        candidates += world.encounters.candidates;
    }
    assert!(candidates >= 300);
    Work {
        commands,
        stage,
        starts,
        trials,
        candidates,
    }
}

// Read and validate the whole roster outside the timing window.
fn measure(world: &Flight, frame: usize) -> (usize, usize, usize, u64) {
    let mut hash = DefaultHasher::new();
    let mut record = |vectors: [Vec3; 5], mass: f64, utilization: f64| {
        assert!(mass > 0.);
        for x in vectors
            .into_iter()
            .flat_map(|v| [v.x, v.y, v.z])
            .chain([mass, utilization])
        {
            assert!(x.is_finite());
            x.to_bits().hash(&mut hash);
        }
    };
    let mut ship_parts = 0;
    let mut supported = 0;
    assert_eq!(world.companions.len(), ORBITERS + 1);
    for (id, ship) in world.ships().enumerate() {
        assert_eq!(ship.time, world.time);
        let parts = ship.display_group().instances.len();
        assert_eq!(
            parts,
            if id == 0 {
                500 - 4 * usize::from(frame >= DROP)
            } else {
                50
            }
        );
        ship_parts += parts;
        supported += usize::from(ship.grounded());
        let axes = ship.attitude.basis;
        let momentum = ship.angular_momentum();
        if (1..=ORBITERS).contains(&id) && (frame == 1 || frame == DROP) {
            assert_ne!(momentum, Vec3::ZERO);
        }
        record(
            [ship.pos, ship.vel, axes.right, axes.nose, momentum],
            ship.mass(),
            ship.stress.utilization,
        );
    }
    let mut released = 0;
    for piece in &world.debris {
        assert_eq!(piece.time, world.time);
        released += piece.instances().len();
        let [right, nose, _] = piece.basis();
        record(
            [piece.pos, piece.vel, right, nose, piece.angular_momentum()],
            piece.mass(),
            piece.stress().map_or(0., |s| s.utilization),
        );
    }
    assert_eq!(world.debris.len(), usize::from(frame >= DROP));
    if frame >= DROP {
        assert!(world.cut_energy.is_finite() && world.cut_energy > 0.);
    } else {
        assert_eq!(world.cut_energy, 0.);
    }
    assert_eq!(
        supported,
        usize::from(frame < LAUNCH) + usize::from(frame < DROP)
    );
    assert_eq!(ship_parts + released, 2_000);
    (ship_parts, released, supported, hash.finish())
}

#[test]
#[ignore]
fn burst_workload() {
    let mut world = burst().run().sim.clone();
    println!(
        "frame,tick,cpu_us,wall_us,ship_parts,released_parts,starts,hits,trials,candidates,commands,supported,stage,digest"
    );
    for frame in 1..=FRAMES {
        let cpu = thread_ns();
        let wall = Instant::now();
        let Work {
            commands,
            stage,
            starts,
            trials,
            candidates,
        } = advance(&mut world, frame);
        let wall_us = wall.elapsed().as_secs_f64() * 1e6;
        let cpu_us = (thread_ns() - cpu) as f64 / 1000.;
        let (ship_parts, released, supported, hash) = measure(&world, frame);
        let tick = 2 * frame;
        let hits = world.collision_count;
        println!(
            "{frame},{tick},{cpu_us:.3},{wall_us:.3},{ship_parts},{released},{starts},{hits},{trials},{candidates},{commands},{supported},{stage},{hash:016x}"
        );
    }
    assert!(world.collision_count > 0);
}

#[test]
fn burst_restores_launch_separation_and_contact() {
    let session = burst();
    let mut original = session.run().clone();
    let mut replay = original.clone();
    let mut first = None;
    for frame in 1..=FRAMES {
        // Count physical pushes independently of the 0.25 m/s logging
        // threshold. Only the original needs the test-only balance probe.
        if frame == DROP {
            original.sim.contacts.stage_balance = Some(Box::default());
        }
        let event = advance(&mut original.sim, frame);
        let resumed = advance(&mut replay.sim, frame);
        assert_eq!(measure(&original.sim, frame), measure(&replay.sim, frame));
        assert_eq!(event, resumed);
        if frame >= DROP {
            let a = original.sim.contacts.stage_balance.as_ref().unwrap();
            assert_eq!(a.pushes, 2 * (frame - DROP + 1));
        }
        if frame == DROP {
            eprintln!(
                "Loaded separation released {:.6} J",
                original.sim.cut_energy
            );
        }
        if event.starts > 0 {
            first.get_or_insert(frame);
        }
        if [LAUNCH - 1, DROP - 1, DROP, FRAMES].contains(&frame) || first == Some(frame) {
            let save = session.preview(original.clone()).snapshot().unwrap();
            assert!(
                save == session.preview(replay).snapshot().unwrap(),
                "frame {frame}"
            );
            replay = Session::from_snapshot(&save).unwrap().run().clone();
            assert!(save == session.preview(replay.clone()).snapshot().unwrap());
        }
    }
    assert!(first.is_some_and(|frame| frame > DROP && frame < FRAMES));
    let a = original.sim.contacts.stage_balance.as_ref().unwrap();
    assert!((38_000.0..39_000.0).contains(&a.impulse) && a.peak_spin > 1.);
    eprintln!(
        "{} pushes, {} impacts, {:.6} N s total, peak residuals {:e} N s and {:e} N m s",
        a.pushes, original.sim.collision_count, a.impulse, a.linear, a.angular
    );
}
