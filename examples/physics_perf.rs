//! cargo run --release --example physics_perf
//! Median CPU costs for fixed live ticks and reusable presentation buffers.
use astral_explorers::{
    craft::{Craft, Part},
    encounter::{
        self, Path, Piece, Sweep,
        displacement::{Cell, Plane},
    },
    flight::{
        Flight, Vec3,
        mechanism::{Drive, JointKind, Mechanism, Rigid, RunningGear},
        road,
    },
};
use std::{hint::black_box, time::Instant};

fn measure(name: &str, n: usize, mut sample: impl FnMut()) {
    let mut times = [0.; 9];
    for time in &mut times {
        let start = Instant::now();
        for _ in 0..n {
            sample();
        }
        *time = start.elapsed().as_secs_f64() * 1e6 / n as f64;
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{name}   median {:.3} µs   range {:.3}–{:.3} µs",
        times[4], times[0], times[8]
    );
}

fn scenario(label: &str, source: &Flight) {
    let mut buffer = source.clone();
    measure(&format!("{label} snapshot"), 3000, || {
        buffer.clone_from(black_box(source));
        black_box(&buffer);
    });
}

fn main() {
    let cell = Cell::new(Piece::tapered(Vec3::ZERO, Vec3::Y, 3.45, 1.325, 1.325)).unwrap();
    let sea = Plane::new(Vec3::new(0.2, 1., 0.4).normalized(), 0.1);
    let bed = Plane::new(Vec3::new(0.36, 1., 0.4).normalized(), 0.);
    for (name, top, bottom) in [
        ("Tank above sea", Plane::new(Vec3::Y, -3.), None),
        ("Tank crossing sea", sea, None),
        ("Tank crossing shore", sea, Some(bed)),
    ] {
        measure(name, 10_000, || {
            black_box(cell.submerged(black_box(top), black_box(bottom)));
        });
    }
    let mut slider = Path {
        piece: Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.05, 0.03, 0.10)),
        center: Vec3::Z * -0.5,
        velocity: Vec3::Z * 0.2,
        spin: Vec3::ZERO,
    };
    let rail = Path {
        piece: Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.01, 0.05, 0.5)),
        center: Vec3::X * 0.062,
        velocity: Vec3::ZERO,
        spin: Vec3::ZERO,
    };
    measure("Straight slider (2 mm clearance)", 20_000, || {
        assert!(matches!(
            encounter::sweep(black_box(slider), black_box(rail), 5.),
            Sweep::Clear
        ));
    });
    slider.velocity.x = 0.001;
    measure("Straight slider (side contact)", 20_000, || {
        black_box(encounter::sweep(black_box(slider), black_box(rail), 5.));
    });
    let mut rig = Mechanism::default();
    let a = rig.insert(Rigid::block(Vec3::ZERO, Vec3::new(0.6, 0.3, 0.3), 8.));
    let b = rig.insert(Rigid::block(Vec3::Y * 0.3, Vec3::new(0.5, 0.3, 0.4), 3.));
    let motor = rig.connect([a, b], JointKind::Hinge, Vec3::Y * 0.15, Vec3::Y, 5.);
    rig.command(motor, Drive::Rate(3.));
    let mut dual = rig.clone();
    measure("Motor hinge (one 60 Hz tick)", 1_000, || {
        dual.clone_from(&rig);
        dual.step(1. / 60., Vec3::ZERO).unwrap();
        black_box(&dual);
    });
    let mut road = Mechanism::default();
    let gear = RunningGear::install(&mut road, Vec3::ZERO, 1., 9.81);
    let slab = road.insert(Rigid::fixed(Vec3::Y * -0.5));
    let tile = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(5., 0.5, 4.));
    for wheel in gear.wheels {
        road.collide([slab, wheel.disk], [tile, RunningGear::tread()], 0.95);
        road.command(wheel.drive, Drive::Rate(-4.));
    }
    measure("Four driven wheels (one 60 Hz tick)", 100, || {
        dual.clone_from(&road);
        dual.step(1. / 60., Vec3::Y * -9.81).unwrap();
        black_box(&dual);
    });
    let mut track = road::Road::default();
    let crawl = road::Input {
        pedal: road::Pedal::Crawl,
        steering: 0,
    };
    measure(
        "Full test course (one 60 Hz tick + instruments)",
        90,
        || {
            track.tick(crawl).unwrap();
            black_box(track.view());
        },
    );
    let mut pilot = Flight::try_new(&Craft::default()).unwrap();
    pilot.set_autopilot(true);
    pilot.launch();
    pilot.step(12.);
    scenario("Kestrel ascent", &pilot);
    let mut f = pilot.clone();
    measure("Kestrel ascent (per 60 ticks)", 40, || {
        f.clone_from(&pilot);
        for _ in 0..60 {
            f.step(1. / 60.);
        }
        black_box(&f);
    });
    pilot.stage();
    scenario("Kestrel after staging", &pilot);
    let sample = Craft::decode(include_str!("weld-yard.craft")).unwrap();
    let sides = sample
        .weld_sites()
        .into_iter()
        .filter(|s| !s.blocked)
        .map(|s| s.slots)
        .collect();
    let welded = sample.with_welds(sides).unwrap();
    assert_eq!(welded.welds().len(), 4);
    // The loaded yard's vacuum engines cannot lift it off the pad.
    // Compare the same two frames under thrust in orbit.
    for (name, craft) in [("Mounts only", &sample), ("Four welds", &welded)] {
        let mut loaded = Flight::try_new(craft).unwrap();
        loaded.orbit_test();
        loaded.set_sas(false);
        loaded.set_throttle(1.);
        let start_mass = loaded.mass();
        loaded.step(4.);
        assert!(loaded.mass() < start_mass && loaded.parts_lost == 0);
        measure(
            &format!("{name} in powered orbit (per 60 ticks)"),
            40,
            || {
                f.clone_from(&loaded);
                for _ in 0..60 {
                    f.step(1. / 60.);
                }
                black_box(&f);
            },
        );
    }

    let mut descent = Flight::try_new(&welded).unwrap();
    descent.launch();
    descent.set_throttle(0.);
    descent.pos = descent.pos + Vec3::Y * 0.001;
    descent.vel = descent.body.surface_velocity(descent.pos) - Vec3::Y * 3.;
    measure("Four welds (first contact tick)", 20, || {
        f.clone_from(&descent);
        f.step(1. / 60.);
        black_box(&f);
    });
    assert!(f.touchdown_speed >= 3. && f.stress.damping_loss > 0.);
    let mut pair = Craft::empty();
    for p in [Part::Tank, Part::Split, Part::Tank] {
        pair.insert(p, pair.stack_len()).unwrap();
    }
    let mut orbit = Flight::try_new(&pair).unwrap();
    orbit.launch();
    orbit.set_throttle(0.);
    let mut support = orbit.clone();
    assert!(support.stage());
    measure("Two stacked bodies (first six ticks)", 12, || {
        f.clone_from(&support);
        for _ in 0..6 {
            f.step(1. / 60.);
        }
        black_box(&f);
    });
    assert_eq!(f.debris().len(), 1);
    assert!(!f.encounters.limited && f.time >= 0.09999);
    println!("stacked {:?}", f.encounters);
    let mut fixed = Flight::try_new(&pair).unwrap();
    fixed.orbit_test();
    fixed.set_sas(false);
    for (name, mut orbit) in [("No spin", fixed), ("Pad spin", orbit)] {
        println!("{name} at {:.8} rad/s", orbit.angular_velocity().len());
        let radius = orbit.body.radius() + 665_000.;
        orbit.pos = Vec3::Y * radius;
        orbit.vel = Vec3::X * (orbit.body.mu() / radius).sqrt();
        assert!(orbit.stage());
        // Separate laterally before establishing the two reference conics.
        orbit.pos.z = 2_000.;
        measure(
            &format!("{name}, two coasters (1 s, rolling warp windows)"),
            200,
            || {
                let end = orbit.time + 1.;
                orbit.time_warp_to(end, 1000.);
                assert_eq!(orbit.time, end);
                black_box(&orbit);
            },
        );
        println!("rolling window {:?}", orbit.encounters);
        measure(&format!("{name}, two coasters (1,000 s)"), 4, || {
            let end = orbit.time + 1000.;
            orbit.time_warp_to(end, 100_000.);
            assert_eq!(orbit.time, end);
            black_box(&orbit);
        });
        println!("long window {:?}", orbit.encounters);
    }

    let mut column = Craft::empty();
    for i in 0..64 {
        column
            .insert(if i % 2 == 0 { Part::Tank } else { Part::Split }, i)
            .unwrap();
    }
    let stack = Flight::try_new(&column).unwrap();
    println!(
        "{} parts, {} baked stages",
        column.count(),
        stack.stages().len()
    );
    scenario("Tall stack", &stack);
}
