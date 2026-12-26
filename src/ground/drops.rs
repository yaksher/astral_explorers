//! Off by default. Run with `cargo test --frozen --lib drop_survey -- --ignored --nocapture`.
//! The launch recipe would ignite the solids. Start in free flight instead.
use super::*;

#[test]
#[ignore = "one second of unpowered impact and settling for each of 594 drops"]
fn drop_survey() {
    println!("drop,layout,nose_deg,speed_m_s,bodies,wall_tears,axial_m,up_m_s,release_j,peak_ms");
    for (layout, plan) in [
        ("tiny", "KSP7 0 AaBaDa"),
        ("stack", "KSP7 0 AaBaCaDaEaIaFaHa"),
        ("long", "KSP7 0 AaBaBaBaDa"),
        ("dense", "KSP7 0 AaBaBaBaBaBaBaBaDa"),
        ("big", "KSP7 0 AaBaIaFaFaHa"),
        ("twins", "KSP7 0 AaBaCaDaEaIaFaHa 6,90,115,2,0,0,Ga"),
    ] {
        let craft = Craft::decode(plan).unwrap();
        // Zero points the capsule at the ground. 90 is broadside.
        for angle in [0., 3., 10., 25., 45., 70., 90., 155., 180.] {
            for speed in [3., 8., 12., 16., 20., 25., 32., 40., 60., 90., 150.] {
                measure_drop(layout, &craft, angle, speed);
            }
        }
    }
}

fn measure_drop(layout: &str, craft: &Craft, angle: f64, speed: f64) {
    let mut ship = Flight::try_new(craft).unwrap();
    ship.status = Status::Flying;
    ship.ground.release();
    ship.set_throttle(0.);
    ship.set_sas(false);
    ship.attitude.basis = ship
        .attitude
        .basis
        .turn(Vec3::Z * (180. - angle).to_radians());
    ship.attitude.momentum = Vec3::ZERO;
    let props = ship.airframe.properties(&ship.stages);
    let initial_mass = ship.mass();
    let gap = ship.sweep(props, Some(Vec3::ZERO)).gap(ship.arc(), 0.);
    ship.pos = ship.pos + Vec3::Y * (0.001 - gap);
    ship.vel = ship.body.surface_velocity(ship.pos) - Vec3::Y * speed;
    let start = ship.time;
    let mut up = 0.0f64;
    let mut axial = 0.0f32;
    let mut released = 0.;
    let mut peak = std::time::Duration::ZERO;
    for tick in 1..=60 {
        let end = start + f64::from(tick) / 60.;
        let clock = std::time::Instant::now();
        for _ in 0..16 {
            let before = ship.time;
            ship.step_to(end);
            let energy = ship.encounters.release;
            assert!(
                energy.sink() >= -1e-6,
                "{layout}, {angle}°, {speed} m/s overspent at tick {tick}: {energy:?}"
            );
            released += energy.released;
            if ship.time >= end || ship.time <= before || ship.encounters.limited {
                break;
            }
        }
        peak = peak.max(clock.elapsed());
        assert!(
            ship.time >= end - 1e-4 && !ship.encounters.limited,
            "{layout}, {angle}°, {speed} m/s stalled at tick {tick}"
        );
        // A small pod can spring away from the pile. Measure the
        // velocity of all remaining hardware, excluding vented gas.
        let mut mass = ship.mass();
        let mut momentum = ship.vel * mass;
        for body in ship.debris() {
            mass += body.mass();
            momentum = momentum + body.vel * body.mass();
        }
        // These unpowered fixtures carry no explosive charges. Even an
        // instantaneous rupture cannot spend a tank twice after a split.
        let lost = initial_mass - mass;
        assert!(
            released <= lost * blast::BURST_J_PER_KG + 1e-5,
            "{layout}, {angle}°, {speed} m/s at tick {tick}: {released} J from {lost} kg"
        );
        let velocity = momentum * (1. / mass) - ship.body.center(ship.time).v;
        let vertical = velocity.dot(ship.up());
        assert!(vertical.is_finite() && released.is_finite());
        up = up.max(vertical);
        axial = axial.max(parts(&ship).map(|p| p.axial).sum());
    }
    let fore = parts(&ship)
        .filter(|p| p.section == ShellSection::Fore)
        .count();
    let aft = parts(&ship)
        .filter(|p| p.section == ShellSection::Aft)
        .count();
    assert_eq!(fore, aft, "a torn section went missing");
    let bodies = 1 + ship.debris().len();
    let ms = peak.as_secs_f64() * 1000.;
    println!(
        "drop,{layout},{angle},{speed},{bodies},{fore},{axial:.4},{up:.4},{released:.1},{ms:.3}"
    );
}

fn parts(ship: &Flight) -> impl Iterator<Item = &PartCrush> {
    ship.part_crush()
        .iter()
        .chain(ship.debris().iter().flat_map(|body| body.part_crush()))
}
