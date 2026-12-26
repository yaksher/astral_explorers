//! Headless FLEET control and full workload. Keep all distant vehicles
//! in the live ship roster so that their system updates are charged too.
use super::*;
use crate::thread_clock::thread_ns;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

const FRAMES: usize = 120;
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

fn fleet(distant: usize, scene: Scene) -> Flight {
    let mut pilot = Flight::try_new(&design(500)).unwrap();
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
    let mut seed = Flight::formation(&design(50), Site::Orbit).unwrap();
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
        pilot.companions.push(guest);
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
        pilot.companions.push(guest);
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

fn run(scene: Scene, distant: usize) {
    let mut f = fleet(distant, scene);
    for frame in 1..=FRAMES {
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
            starts += f.collision_starts().len();
            trials += f.encounters.trials;
            casts += f.encounters.casts;
        }
        let wall_us = wall.elapsed().as_secs_f64() * 1e6;
        let cpu_us = (thread_ns() - cpu) as f64 / 1000.;
        let separated = scene == Scene::Launch && frame >= SEPARATE;
        let (active, released, digest) = check_frame(&f, distant, separated);
        println!(
            "{scene:?},{distant},{frame},{cpu_us:.3},{wall_us:.3},{active},{released},{starts},{},{trials},{casts},{digest:016x}",
            f.collision_count
        );
    }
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

#[test]
#[ignore]
fn fleet_workload() {
    println!(
        "scene,distant,frame,cpu_us,wall_us,ship_parts,released_parts,starts,hits,trials,casts,digest"
    );
    for distant in [0, 1000] {
        for scene in [Scene::Transfer, Scene::Launch, Scene::Low, Scene::Approach] {
            run(scene, distant);
        }
    }
}
