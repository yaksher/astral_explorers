//! Independent orbit and event checks for the top time-warp band.
use super::*;
use crate::{
    pilot::{Command, MapAction, Run, Warp, WarpMode, WarpStop},
    recording::Session,
};

const FAST: f64 = 1_000_000.;
const DAY: f64 = 86_400.;

fn fast() -> Command {
    Command::Select(WarpMode::Time, 8)
}

// Half an ellipse between the actual orbital radii of Earth and Mars.
// The orbital plane and phase keep both terminal points clear of planets.
fn transfer() -> (Flight, f64) {
    let mut f = fleet(0, false, true);
    let a = (Body::Earth.orbit_radius() + Body::Mars.orbit_radius()) / 2.;
    let r = Body::Earth.orbit_radius();
    let mu = Body::Sun.mu();
    f.body = Body::Sun;
    let origin = f.body.center(0.);
    f.pos = origin.r + Vec3::Z * r;
    f.vel = origin.v + Vec3::X * (mu * (2. / r - 1. / a)).sqrt();
    f.displace(Vec3::ZERO);
    (f, std::f64::consts::PI * (a.powi(3) / mu).sqrt())
}

// Independent eccentric anomaly solution in the Sun's frame. At the
// endpoint the anomaly is pi and the speed follows directly from vis-viva.
fn reference(t: f64) -> State {
    let rp = Body::Earth.orbit_radius();
    let ra = Body::Mars.orbit_radius();
    let a = (rp + ra) / 2.;
    let e = (ra - rp) / (ra + rp);
    let n = (Body::Sun.mu() / a.powi(3)).sqrt();
    let m = n * t;
    let mut anomaly = m;
    for _ in 0..8 {
        anomaly -= (anomaly - e * anomaly.sin() - m) / (1. - e * anomaly.cos());
    }
    let (s, c) = anomaly.sin_cos();
    let b = a * (1. - e * e).sqrt();
    State {
        r: Vec3::Z * (a * (c - e)) + Vec3::X * (b * s),
        v: (Vec3::X * (b * c) - Vec3::Z * (a * s)) * (n / (1. - e * c)),
    }
}

fn check_transfer(f: &Flight) -> (f64, f64) {
    let origin = Body::Sun.center(f.time);
    let expected = reference(f.time);
    let dr = (f.pos - origin.r - expected.r).len();
    let dv = (f.vel - origin.v - expected.v).len();
    assert_eq!(f.body, Body::Sun);
    assert_eq!(f.collision_count, 0);
    assert_eq!(f.coast_epoch(), Some(0.));
    assert!(
        dr < 0.001 + expected.r.len() * 1e-12 && dv < 1e-6,
        "t={} dr={dr} dv={dv}",
        f.time
    );
    (dr, dv)
}

fn round_trip(run: Run) -> Run {
    let mut session = Session::unrecorded(run);
    session.command(Command::Suspend(true));
    let snapshot = session.snapshot().unwrap();
    let mut restored = Session::from_snapshot(&snapshot).unwrap();
    restored.command(Command::Suspend(false));
    restored.run().clone()
}

#[test]
#[ignore = "full Earth to Mars distance transfer at two rates"]
fn million_transfer_schedules() {
    let (initial, end) = transfer();
    let mut direct = initial.clone();
    direct.time_warp_to(end, FAST);
    assert_eq!(direct.time, end);
    let (dr, dv) = check_transfer(&direct);
    let mut split = initial.clone();
    for fraction in [0.183, 0.499_999, 0.501, 0.872, 1.] {
        let at = end * fraction;
        split.time_warp_to(at, FAST);
        assert_eq!(split.time, at);
        check_transfer(&split);
    }
    assert_eq!(split.sample(), direct.sample());
    assert_eq!(split.coast, direct.coast);
    for (name, rate, restore) in [
        ("fast", FAST, false),
        ("restored", FAST, true),
        ("reduced", 100_000., false),
    ] {
        let mut run = Run::new(initial.clone());
        run.command(Command::Select(
            WarpMode::Time,
            if rate == FAST { 8 } else { 7 },
        ));
        assert_eq!(run.warp_rate(), rate);
        let mut ticks = 0;
        let mut worst = (0_f64, 0_f64);
        while run.sim.time < end {
            if ticks == 31 && restore {
                run = round_trip(run);
            }
            let before = run.sim.time;
            if end - before < rate / 60. {
                run.command(Command::Map(MapAction::Warp(end)));
            }
            run.tick();
            assert!(run.sim.time > before && run.sim.time <= end);
            let (p, v) = check_transfer(&run.sim);
            worst = (worst.0.max(p), worst.1.max(v));
            ticks += 1;
            assert!(ticks <= 15_000);
        }
        assert_eq!(run.warp(), Warp::AtNode);
        assert_eq!(ticks, (end * 60. / rate).ceil() as usize);
        assert_eq!(run.sim.mass(), initial.mass());
        assert_eq!(run.sim.pos, direct.pos);
        assert_eq!(run.sim.vel, direct.vel);
        assert_eq!(run.sim.coast, direct.coast);
        println!(
            "schedule {name} ticks={ticks} days={:.9} max_dr_m={:.9} max_dv_mps={:.12} direct_dr_m={dr:.9} direct_dv_mps={dv:.12}",
            end / DAY,
            worst.0,
            worst.1
        );
    }
}

#[test]
#[ignore = "combined maximum warp hazards and resumed state"]
fn million_interior_hazards() {
    // Reflect a highly eccentric analytic orbit about its periapsis.
    // Both ends of a maximum-rate tick are well outside the million band.
    let rp = EARTH_RADIUS + ATMOSPHERE - 5.;
    let e = 0.55;
    let a = rp / (1. - e);
    let n = (EARTH_MU / a.powi(3)).sqrt();
    let half = FAST / 120.;
    let mut anomaly = -n * half;
    for _ in 0..10 {
        anomaly -= (anomaly - e * anomaly.sin() + n * half) / (1. - e * anomaly.cos());
    }
    let (s, c) = anomaly.sin_cos();
    let beta = (1. - e * e).sqrt();
    let mut f = fleet(0, false, true);
    f.pos = (Vec3::Y * (c - e) + Vec3::Z * (beta * s)) * a;
    f.vel = (Vec3::Z * (beta * c) - Vec3::Y * s) * (a * n / (1. - e * c));
    f.displace(Vec3::ZERO);
    let initial = f.pos.len() - EARTH_RADIUS;
    let floor = EARTH_RADIUS + 1_200_000.;
    let entry = ((1. - floor / a) / e).acos();
    let expected = half - (entry - e * entry.sin()) / n;
    let mut run = Run::new(f);
    run.command(fast());
    assert_eq!(run.warp_rate(), FAST);
    run.tick();
    assert!(
        (run.sim.time - expected).abs() < 1e-5,
        "first={} reference={expected}",
        run.sim.time
    );
    assert_eq!(run.sim.coast_epoch(), Some(0.));
    assert!(initial > 1_200_000. && run.warp_rate() < FAST);
    let boundary = run.sim.time;
    let mut restored = round_trip(run.clone());
    let mut ticks = 0;
    while run.warp_stop() != Some(WarpStop::Atmosphere) {
        let before = run.sim.time;
        run.tick();
        restored.tick();
        assert_eq!(run.sim.time, restored.sim.time);
        assert_eq!(run.sim.pos, restored.sim.pos);
        assert!(
            run.sim.time > before && run.sim.time <= half + 1.,
            "{} {:?}",
            run.sim.time,
            run.warp_stop()
        );
        ticks += 1;
        assert!(ticks < 50_000);
    }
    assert_eq!(restored.warp_stop(), run.warp_stop());
    println!(
        "interior endpoints_alt_m={initial:.3} floor_s={boundary:.9} reference_s={expected:.9} air_stop_s={:.9} peri_s={half:.9} ticks_after_save={ticks}",
        run.sim.time
    );

    // Same ample nominal request, small real search allowance. Rotate a
    // close pair out of its static separating-plane proof.
    let mut f = fleet(1, false, true);
    f.pos = Vec3::Y * 20_000_000.;
    f.vel = Vec3::X * 10_000.;
    f.debris[0].pos = f.pos + Vec3::Z * 2.;
    f.debris[0].vel = f.vel;
    f.time_warp_to(0.1, FAST);
    f.attitude.momentum = Vec3::X;
    let mut run = Run::new(f);
    run.command(fast());
    assert_eq!(run.warp_rate(), FAST);
    assert!(run.tick());
    assert_eq!(run.warp_stop(), Some(WarpStop::EncounterLimit));
    assert!(run.sim.encounters.limited && run.sim.collision_count == 0);
    let stop = run.sim.time;
    assert!((0.1..0.1 + FAST / 60.).contains(&stop), "{stop}");
    let mut copy = round_trip(run.clone());
    for trial in [&mut run, &mut copy] {
        trial.tick();
        assert_eq!(trial.sim.time, stop + CONTROL_DT);
        assert_eq!(trial.sim.coast_epoch(), Some(0.));
    }
    println!(
        "unresolved frontier_s={stop:.9} restored_retry_s={:.9}",
        copy.sim.time
    );
}

#[test]
#[ignore = "lunar sphere entry on accepted maximum-rate and restored trajectories"]
fn million_lunar_entry() {
    let mut f = fleet(0, false, false);
    let r = EARTH_RADIUS + 180_000.;
    f.pos = Vec3::Y * r;
    f.vel = Vec3::X * (EARTH_MU / r).sqrt();
    f.displace(Vec3::ZERO);
    let mut forecast = Forecast::default();
    f.forecast_into(
        &mut forecast,
        &[Maneuver {
            time: 900.,
            prograde: 3150.,
            ..Default::default()
        }],
    );
    let patch = forecast
        .patches
        .iter()
        .position(|p| forecast.samples[p.samples.start].body == Body::Moon)
        .unwrap();
    let start = forecast.samples[forecast.patches[patch - 1].samples.start];
    let predicted = forecast.samples[forecast.patches[patch].samples.start];
    // Bisect the physical sphere radius independently of the live event search.
    let mut lo = predicted.time - 2.;
    let mut hi = predicted.time + 2.;
    let gap =
        |t: f64| (start.coast_at(t).unwrap().pos - Body::Moon.center(t).r).len() - Body::Moon.soi();
    assert!(gap(lo) > 0. && gap(hi) < 0.);
    for _ in 0..48 {
        let m = (lo + hi) * 0.5;
        if gap(m) > 0. { lo = m } else { hi = m }
    }
    assert!((hi - predicted.time).abs() < 1e-5);
    f.time = start.time;
    f.pos = start.pos;
    f.vel = start.vel;
    f.displace(Vec3::ZERO);
    let target = hi + 1.;
    let mut baseline = None;
    for (name, rate, save) in [
        ("maximum", FAST, false),
        ("restored", FAST, true),
        ("lower", 100_000., false),
    ] {
        let mut run = Run::new(f.clone());
        let mut observed = 0;
        let mut ticks = 0;
        while run.sim.time < target {
            let old = run.sim.body;
            let before = run.sim.time;
            run.command(Command::Select(
                WarpMode::Time,
                if rate == FAST { 8 } else { 7 },
            ));
            let endpoint = (before + run.warp_rate() / 60.).min(target);
            if endpoint == target {
                run.command(Command::Map(MapAction::Warp(target)));
            }
            run.tick();
            assert!(run.sim.time > before);
            if old != run.sim.body {
                assert_eq!((old, run.sim.body), (Body::Earth, Body::Moon));
                observed += 1;
            }
            if run.sim.time < hi - 1e-6 {
                assert_eq!(run.sim.body, Body::Earth);
            }
            if run.sim.time > hi + 1e-6 {
                assert_eq!(run.sim.body, Body::Moon);
            }
            ticks += 1;
            if ticks == 5 && save {
                run = round_trip(run);
            }
            assert!(ticks < 100_000);
        }
        assert_eq!(observed, 1);
        assert_eq!(run.sim.time, target);
        let epoch = run.sim.coast_epoch().unwrap();
        assert!((epoch - hi).abs() < 1e-5, "{epoch} {hi}");
        let expected = predicted.coast_at(target).unwrap();
        let dr = (run.sim.pos - expected.pos).len();
        let dv = (run.sim.vel - expected.vel).len();
        assert!(dr < 0.001 && dv < 1e-6, "{dr} {dv}");
        if name == "restored" {
            assert_eq!(Some((run.sim.pos, run.sim.vel)), baseline);
        }
        if name == "maximum" {
            baseline = Some((run.sim.pos, run.sim.vel));
        }
        println!(
            "moon {name} ticks={ticks} sphere_s={epoch:.9} oracle_s={hi:.9} end_s={target:.9} dr_m={dr:.9} dv_mps={dv:.12}"
        );
    }
}

#[test]
fn million_node_yields_to_contact_between_clear_endpoints() {
    let meeting = 8000.;
    let (f, expected, speed) = crossing(1, true, Body::Moon, meeting);
    let w = (Body::Moon.mu() / R.powi(3)).sqrt();
    for endpoint in [0., FAST / 60.] {
        assert!(2. * R * (w * (meeting - endpoint)).sin().abs() > 1e6);
    }
    let mut run = Run::new(f);
    run.command(Command::Map(MapAction::Warp(20_000.123)));
    assert_eq!(run.warp_rate(), FAST);
    assert!(run.tick());
    let f = &run.sim;
    assert_eq!(run.warp_stop(), Some(WarpStop::Crashed));
    assert_eq!(run.warp(), Warp::REALTIME);
    assert!(!f.encounters.limited);
    let hit = f.last_collision.unwrap();
    assert_eq!(hit.bodies, [0, 1]);
    assert!((hit.time - expected).abs() < 5e-8, "{hit:?}");
    assert!((hit.closing_speed - speed).abs() < 1e-6);
    assert_eq!(f.time, hit.time);
    assert_eq!(f.collision_count, 1);
    assert!(f.time < FAST / 60.);
    assert!(f.debris.iter().all(|b| b.time == f.time));
    println!(
        "node interrupted at {:.9} s, impact {:.9} s at {:.6} m/s, {} contacts, {} pieces",
        f.time,
        hit.time,
        hit.closing_speed,
        f.collision_count,
        f.debris.len()
    );
}

#[test]
fn million_terrain_approach() {
    let body = Body::Vesta;
    let mut f = fleet(0, false, true);
    f.body = body;
    let initial = body.time_warp_altitudes().last().unwrap() + 100.;
    let center = body.center(0.);
    f.pos = center.r + Vec3::Y * (body.radius() + initial);
    f.vel = center.v - Vec3::Y * 1000.;
    f.displace(Vec3::ZERO);
    let mut r = Run::new(f);
    r.command(fast());
    assert_eq!(r.warp_rate(), FAST);
    let mut ticks = 0;
    let mut last = FAST;
    let mut reductions = Vec::new();
    while r.sim.time_warp_limit().1 != "Terrain proximity" {
        let before = r.sim.time;
        r.tick();
        ticks += 1;
        assert!(
            r.sim.time > before && ticks < 30_000,
            "t={} {:?}",
            r.sim.time,
            r.sim.time_warp_limit()
        );
        let rate = r.warp_rate();
        if rate < last {
            reductions.push((r.sim.time, rate));
        }
        last = rate;
    }
    assert_eq!(r.warp_rate(), 1.);
    assert_eq!(r.sim.status, Status::Flying);
    println!(
        "terrain Vesta start_alt_m={initial:.1} ticks={ticks} proximity_s={:.9} reductions={reductions:?}",
        r.sim.time
    );
}

#[test]
fn million_remote_contact_preempts_the_pilots_node() {
    // The pilot is on the outer orbit. The other two ships fly in
    // opposite directions in the inner shell, far from the pilot.
    let (mut f, expected) = controlled_crossing(2, 32.);
    let mut guests = std::mem::take(&mut f.companions);
    let reverse = guests.pop().unwrap();
    let mut pilot = guests.pop().unwrap().into_ship();
    pilot.companions = vec![f.into(), reverse];
    // At the exact altitude floor a roundoff-sized descent can
    // interrupt the tick before contact. Also check a higher pair whose
    // first tick must reach the event directly. Kepler time scales as r^1.5.
    for scale in [1_f64, 1.05] {
        let mut trial = pilot.clone();
        let shift = |ship: &mut Flight| {
            ship.pos = ship.pos * scale;
            ship.vel = ship.vel * (1. / scale.sqrt());
            ship.displace(Vec3::ZERO);
        };
        shift(&mut trial);
        for ship in &mut trial.companions {
            shift(ship);
        }
        let r = R * scale;
        let w = (EARTH_MU / r.powi(3)).sqrt();
        let time =
            32. * scale.powf(1.5) - (f64::from(Part::Tank.spec().width) / (2. * r)).asin() / w;
        if scale == 1. {
            assert!((expected - time).abs() < 1e-12);
        }
        let mut run = Run::new(trial);
        run.command(Command::Map(MapAction::Warp(500.)));
        assert_eq!(run.warp_rate(), FAST);
        let mut ticks = 1;
        while !run.tick() {
            assert_eq!(scale, 1.);
            assert!(
                ticks < 4 && run.sim.time > 0. && run.sim.time < time,
                "early advance {} at {:?}",
                run.sim.time,
                run.warp_stop()
            );
            assert_eq!(run.warp(), Warp::ToNode(500.));
            ticks += 1;
        }
        assert_eq!(run.warp_stop(), Some(WarpStop::Contact));
        assert_eq!(run.sim.collision_count, 1);
        let hit = run.sim.last_collision.unwrap();
        assert_eq!(hit.bodies, [1, 2]);
        assert!((hit.time - time).abs() < 5e-8, "{hit:?}");
        assert_eq!(run.sim.time, hit.time);
        assert!(run.sim.ships().all(|s| s.time == hit.time));
        println!(
            "remote pair {:?} at {:.9} s, reference {time:.9} s, ticks={ticks}",
            hit.bodies, hit.time
        );
        assert!(!run.sim.encounters.limited);
    }
}
