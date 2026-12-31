//! Exercise the desktop key bindings and the recorded flight with the
//! same design that the hangar placement test rebuilds.
use super::*;
use astral_explorers::{
    craft::{Craft, Part, WingControl},
    flight::{ControlSurface, PartPose},
    recording::Recording,
};

fn pair(f: &Flight) -> [ControlSurface; 2] {
    let parts = &f.display_group().instances;
    let mut panels = f.control_surfaces().filter(|c| {
        let w = parts[c.slot].wing.unwrap();
        assert_ne!(w.control, WingControl::Aileron);
        w.preset == Part::Aileron
    });
    let pair = [panels.next().unwrap(), panels.next().unwrap()];
    assert!(panels.next().is_none());
    assert!(pair.iter().all(|p| !p.aileron && !p.locked));
    assert!(parts[pair[0].slot].center()[0] > 0. && parts[pair[1].slot].center()[0] < 0.);
    pair
}

fn tick(s: &mut Session) {
    assert!(s.run().running());
    s.tick();
    let f = &s.run().sim;
    assert_eq!(f.status, Status::Flying);
    assert!(!f.sas() && f.parts_lost == 0 && f.stress.damage == 0.);
}

// Sum just the two independent parts. The stabilators can make the
// complete aircraft turn correctly even with an unpowered or reversed pair.
fn loads(f: &Flight) -> ([f64; 2], Vec3) {
    let air: Vec<_> = f.aerodynamic_loads().collect();
    let center = f.center_and_spin().0;
    let mut moment = Vec3::ZERO;
    let vertical = pair(f).map(|p| {
        let load = air[p.slot];
        let force = load.drag + load.lift;
        moment = moment + (load.center - center).cross(force) + load.couple;
        force.z
    });
    (vertical, moment)
}

fn hold(s: &mut Session, keys: &[u8], ticks: usize) -> [f64; 2] {
    let mut m = Mission::from_session(s);
    let mut input = platform::test_input();
    for &key in keys {
        input.keys[key as usize] = 1;
    }
    m.keys(&Canvas::new(&mut platform::Frame::default(), &input));
    s.command(Command::Sticks(m.sticks));
    for _ in 0..ticks {
        let before = pair(&s.run().sim);
        m.advance(1. / 60.);
        tick(s);
        let f = &s.run().sim;
        assert!(f.altitude() > 5.);
        assert_eq!(m.run.sim.angular_velocity(), f.angular_velocity());
        assert_eq!(pair(&m.run.sim), pair(f));
        for (initial, p) in before.into_iter().zip(pair(f)) {
            let target = f.panel_target(p.slot).unwrap().to_degrees();
            let angle = p.angle.to_degrees();
            assert!(target.abs() <= 15.000001 && angle.abs() <= 15.000001);
            let start = initial.angle.to_degrees();
            assert!((angle - start).abs() <= 6.000001);
        }
    }
    pair(&s.run().sim).map(|p| p.angle.to_degrees())
}

#[test]
fn separate_panels_in_flight() {
    let c = Craft::decode(include_str!(
        "../../benchmarks/spaceplane/panels/wren-panels.craft"
    ))
    .unwrap();
    let mut s = Session::recorded(c, Start::Runway).unwrap();
    s.command(Command::Throttle(1.));
    for _ in 0..1200 {
        tick(&mut s);
    }
    let f = &s.run().sim;
    assert!(f.altitude() > 5.);
    let air = f.air_data().unwrap();
    assert!(f.vertical_speed() > 0. && !f.panels_stalled());
    for (p, host) in pair(f).into_iter().zip([4, 5]) {
        let link = f
            .attachment_loads()
            .find(|l| l.slots.contains(&p.slot) && l.slots.contains(&host))
            .unwrap();
        let [x, y, z] = f.display_group().instances[p.slot]
            .wall_seat()
            .map(f64::from);
        println!(
            "mount {:?} F {:.2} N, seat error {:.8} m",
            link.slots,
            link.force.len(),
            (link.socket - Vec3::new(x, y, z)).len()
        );
        assert!((link.socket - Vec3::new(x, y, z)).len() < 2e-5);
        assert!(!link.weld && link.strut.is_none() && link.damage == 0. && link.force.len() > 1.);
    }
    println!(
        "After 20 s, {:.2} m clear at {:.2} m/s, Mach {:.4}, incidence {:.2}°",
        f.altitude(),
        air.speed,
        air.mach,
        air.incidence.to_degrees()
    );
    let mut neutral = s.clone();
    hold(&mut neutral, b"", 3);
    let (trim, m0) = loads(&neutral.run().sim);
    for (keys, pitch, roll) in [
        (b"S", 1., 0.),
        (b"W", -1., 0.),
        (b"E", 0., 1.),
        (b"Q", 0., -1.),
    ] {
        let mut branch = s.clone();
        let angles = hold(&mut branch, keys, 3);
        let f = &branch.run().sim;
        let (force, moment) = loads(f);
        let dz = [force[0] - trim[0], force[1] - trim[1]];
        let dm = moment - m0;
        let rate = f.angular_velocity() - neutral.run().sim.angular_velocity();
        println!(
            "{} angles {angles:.2?} deg, ΔFz {dz:.1?} N, ΔMx {:.1} ΔMy {:.1} N m, Δrates {:.4} {:.4} rad/s, stall flag {}",
            keys[0] as char,
            dm.x,
            dm.y,
            rate.x,
            rate.y,
            f.panels_stalled()
        );
        assert!(dm.x * pitch + dm.y * roll > 1.);
        assert!(rate.x * pitch + rate.y * roll > 0.);
        for (i, side) in [1., -1.].into_iter().enumerate() {
            // Positive pitch raises both trailing edges. Positive roll
            // raises the starboard edge and lowers the port edge.
            let p = pair(f)[i];
            let part = f.display_group().instances[p.slot];
            let [x, y, z] = part.point([0., -part.height(), 0.]).map(f64::from);
            let point = Vec3::new(x, y, z);
            let mount = f
                .part_poses()
                .get(p.slot)
                .copied()
                .unwrap_or(PartPose::IDENTITY);
            let travel = p.pose(mount).point(point) - mount.point(point);
            assert!(travel.z * (pitch + side * roll) > 0.01);
            assert!(dz[i] * (pitch + side * roll) < -1.);
            assert!(angles[i] * (pitch * side + roll) < -1.);
            assert!((angles[i].abs() - if pitch != 0. { 4. } else { 14. }).abs() < 1.);
        }
    }

    // Pause mid-throw, reverse through neutral, and compare the complete
    // suspended sessions after the surface has settled on each side.
    let first = hold(&mut s, b"SE", 1);
    assert!(first.iter().all(|a| (*a + 6.).abs() < 1e-6));
    s.command(Command::Suspend(true));
    let snapshot = s.snapshot().unwrap();
    let mut checkpoints = vec![(s.recording().unwrap().ticks(), pair(&s.run().sim))];
    let mut restored = Session::from_snapshot(&snapshot).unwrap();
    assert!(restored.snapshot().unwrap() == snapshot);
    for (keys, ticks) in [(b"SE".as_slice(), 3), (b"WQ", 6), (b"", 3)] {
        for branch in [&mut s, &mut restored] {
            branch.command(Command::Suspend(false));
            let angles = hold(branch, keys, ticks);
            println!("keys {keys:?} angles {angles:.3?}");
            if !keys.is_empty() {
                let sign = if keys == b"SE" { -1. } else { 1. };
                assert!((angles[0] * sign - 15.).abs() < 1e-6);
                assert!((9. ..11.).contains(&(angles[1] * sign)));
            }
            branch.command(Command::Suspend(true));
        }
        checkpoints.push((s.recording().unwrap().ticks(), pair(&s.run().sim)));
        assert!(restored.snapshot().unwrap() == s.snapshot().unwrap());
    }
    assert_eq!(pair(&s.run().sim).map(|p| p.angle), [0.; 2]);
    let tape = s.recording().unwrap().encode().unwrap();
    println!(
        "KMR footprint {} bytes, KSS {} bytes",
        tape.len(),
        snapshot.len()
    );
    if let Some(dir) = std::env::var_os("ASTRAL_TEST_PANEL_EXPORT") {
        let dir = std::path::Path::new(&dir);
        std::fs::write(dir.join("wren-panels.kmr"), &tape).unwrap();
        std::fs::write(dir.join("wren-panels.kss"), &snapshot).unwrap();
    }
    let recording = Recording::decode(&tape).unwrap();
    let mut playback = recording.playback().unwrap();
    for (tick, surfaces) in checkpoints {
        while playback.tick() < tick {
            assert!(playback.advance().unwrap());
        }
        assert_eq!(pair(&playback.run().sim), surfaces);
    }
    assert!(playback.branch().snapshot().unwrap() == s.snapshot().unwrap());
}
