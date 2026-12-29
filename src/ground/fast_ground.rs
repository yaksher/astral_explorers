//! Natural-clock controls for benchmarks/encounters/high-speed/ground.
//! Only the separate observer copy traces internal accepted boundaries.
use super::*;
use crate::pilot::Run;
use std::{fs, io::Write, path::PathBuf};

const CASES: [&str; 8] = [
    "ground-normal",
    "ground-oblique",
    "ground-ridge",
    "ground-clear",
    "ground-slow",
    "ground-earth",
    "ground-earth-intact",
    "ground-landing",
];

fn fixture(name: &str) -> (Flight, Vec3) {
    let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
    let mut dry = craft.config(1).unwrap();
    dry.fuel = 0;
    dry.oxidizer = 0;
    craft.set_config(1, dry).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.ignite();
    f.ground.release();
    f.set_throttle(0.);
    f.set_sas(false);
    f.attitude.momentum = Vec3::ZERO;
    let earth = name.starts_with("ground-earth");
    f.body = if earth { Body::Earth } else { Body::Moon };
    let up = if earth {
        Vec3::new(2400., f.body.radius(), -1200.).normalized()
    } else if name == "ground-landing" {
        // First of the 100 m spaced sites at z=2000 m with ||normal-up|| < 0.007.
        Vec3::new(28_500., f.body.radius(), 2_000.).normalized()
    } else {
        Vec3::Y
    };
    let survey = f.terrain.survey(f.body, up, 0.);
    let h = survey.surface.floor(f.body);
    if earth {
        assert!(h > 0. && !f.terrain.paved(up, 0.));
    }
    let n = survey.normal;
    let lateral = n.cross(Vec3::Z).normalized();
    let (speed, side, gap): (f64, f64, f64) = match name {
        "ground-slow" | "ground-landing" => (0.5, 0., 0.001),
        "ground-oblique" => (4800., 6400., 4.8),
        "ground-ridge" => (20., 7999.975, 50.),
        "ground-clear" => (8000., 0., 650.),
        "ground-earth-intact" => (8000., 0., 0.008),
        "ground-normal" | "ground-earth" => (8000., 0., 8.),
        _ => panic!(),
    };
    f.attitude.basis = rotation::Basis {
        right: lateral,
        nose: n,
    };
    let p = up * (f.body.radius() + h);
    f.pos = f.body.position(0.) + p + lateral * (-side * gap / speed).max(-10.);
    if name == "ground-clear" {
        f.pos = f.pos + n * gap;
    } else {
        for _ in 0..4 {
            let props = f.airframe.properties(&f.stages);
            let current = f.sweep(props, Some(Vec3::ZERO)).gap(f.arc(), 0.);
            f.pos = f.pos + n * (gap - current);
        }
    }
    f.vel =
        f.body.velocity(0.) + f.body.surface_velocity(f.pos - f.body.position(0.)) + lateral * side
            - n * speed;

    (f, p)
}

// Cover the complete 50 ms approach with a moving sphere containing the
// whole vehicle. Use the lunar terrain slope envelope, including the change
// of fixed direction during a half-interval. No solver calls are split.
fn clear_bound(f: &Flight) -> Coast {
    let initial = f.arc().local;
    let path = Coast {
        initial,
        epoch: 0.,
        mu: f.body.mu(),
    };
    let span = 3. * CONTROL_DT;
    let r = initial.r.len();
    let speed = initial.v.len() + span * 4. * path.mu / (r * r);
    assert!(speed * span < 0.5 * r);
    let v = f.collider(0);
    let radius = v.hull.radius(v.props.center);
    let dt = span / 500.;
    let reach = radius + 0.5 * speed * dt;
    let mut bound = f64::INFINITY;
    for i in 0..500 {
        let t = (i as f64 + 0.5) * dt;
        let p = path.at(t).unwrap().r;
        let h = f.terrain.height(f.body, p.normalized(), t);
        let arc = (reach / p.len()).asin() + 0.5 * dt * f.body.rotation().spin().len();
        let relief = terrain_slope(f.body) * f.body.radius() * arc;
        bound = bound.min(p.len() - f.body.radius() - h - reach - relief);
    }
    eprintln!("ground-clear enclosing radius {radius} m, swept lower bound {bound} m");
    assert!(bound > 0.);
    path
}

#[test]
fn fast_ground() {
    let selected = std::env::var("GROUND_CASE").ok();
    let output = std::env::var_os("GROUND_OUT").map(PathBuf::from);
    let mut count = 0;
    for name in CASES {
        if selected.as_deref().is_some_and(|s| s != name) {
            continue;
        }
        count += 1;
        let (f, site) = fixture(name);
        let clear = (name == "ground-clear").then(|| clear_bound(&f));
        let mut run = Run::new(f);
        let mass = run.sim.mass();
        let path = output.as_ref().map(|p| p.join(name));
        let mut log = path.as_ref().map(|p| {
            fs::create_dir_all(p).unwrap();
            let mut file = fs::File::create(p.join("ticks.csv")).unwrap();
            writeln!(file, "case,tick,start_s,requested_s,end_s,interrupt,status,revision,debris,mass_kg,batches,trials,casts,refinements,candidates,limited").unwrap();
            file
        });
        let steps = if name == "ground-landing" {
            120
        } else if name == "ground-clear" {
            3
        } else {
            4
        };
        eprintln!("{name} site={site:?}");
        for tick in 1..=steps {
            let start = run.sim.time;
            let stopped = run.tick();
            let f = &run.sim;
            let end = f.time;
            let total = f.mass() + f.debris.iter().map(Debris::mass).sum::<f64>();
            let stats = f.encounters;
            if let (Some(log), Some(path)) = (&mut log, &path) {
                writeln!(
                    log,
                    "{name},{tick},{start},{},{end},{stopped},{:?},{},{},{total},{},{},{},{},{},{}",
                    start + CONTROL_DT,
                    f.status,
                    f.terrain.revision(),
                    f.debris.len(),
                    stats.batches,
                    stats.trials,
                    stats.casts,
                    stats.refinements,
                    stats.candidates,
                    stats.limited
                )
                .unwrap();
                fs::write(
                    path.join(format!("tick-{tick}.bin")),
                    bincode::serialize(f).unwrap(),
                )
                .unwrap();
            }
            if tick <= 4 || tick == steps {
                eprintln!(
                    "{name} t={end}, {:?}, edits={}, pieces={}, mass={}, touchdown={}, gap={}",
                    f.status,
                    f.terrain.revision(),
                    f.debris.len(),
                    total,
                    f.touchdown_speed,
                    f.altitude()
                );
            }
            assert!(end > start && !stats.limited, "{name}: stalled at {end}");
            assert!(f.debris.iter().all(|d| d.time == end));
            assert!((total - mass).abs() < 1e-6);
            if matches!(name, "ground-clear" | "ground-slow" | "ground-landing") {
                assert_eq!((f.debris.len(), f.terrain.revision()), (0, 0));
                if let Some(free) = clear {
                    assert_eq!(f.status, Status::Flying);
                    assert_eq!(f.touchdown_speed, 0.);
                    assert_eq!(f.coast, Some(free));
                    assert!((f.arc().local.r - free.at(end).unwrap().r).len() < 1e-6);
                } else {
                    let props = f.airframe.properties(&f.stages);
                    let gap = f.sweep(props, Some(Vec3::ZERO)).gap(f.arc(), 0.);
                    assert!(gap >= -contact::SKIN, "{name} gap {gap}");
                }
            }
        }
        let f = &run.sim;
        if name == "ground-landing" {
            assert_eq!(f.status, Status::Landed);
        }
        if matches!(name, "ground-slow" | "ground-landing") {
            assert!(f.touchdown_speed > 0. && f.touchdown_speed < 1.);
        } else if name == "ground-earth-intact" {
            assert!(f.terrain.revision() > 0 && f.touchdown_speed > 7900.);
        } else if name != "ground-clear" {
            assert!(f.terrain.revision() > 0 && !f.debris.is_empty());
            if name == "ground-earth" {
                assert!(f.debris[0].born_at() < f.time);
            } else {
                assert!((f.touchdown_speed - 8000.).abs() < 1.);
            }
        }
    }
    assert!(count > 0);
}

#[test]
fn torn_shell_hits_the_edited_wall_after_restore() {
    let mut run = Run::new(fixture("ground-normal").0);
    assert!(run.tick());
    assert_eq!(run.sim.terrain.revision(), 2);
    let mut restored: Run = bincode::deserialize(&bincode::serialize(&run).unwrap()).unwrap();
    assert!(!run.tick());
    assert!(!restored.tick());
    // The tank lip intersects the wall while the centre tangent still
    // reads 19 cm clear. Waiting for that plane puts the hit past 6.3 ms.
    assert!(
        (0.00625..0.00627).contains(&run.sim.ground.last_touch),
        "{}",
        run.sim.ground.last_touch
    );
    assert_eq!(run.sim.terrain.revision(), 4);
    assert_eq!(run.sim.debris.len(), 1);
    assert_eq!(
        bincode::serialize(&run).unwrap(),
        bincode::serialize(&restored).unwrap()
    );
}
