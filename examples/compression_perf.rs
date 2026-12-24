//! Optional compression convergence and scaling run.
//! cargo run --locked --release --example compression_perf -- --cpu
//! Omit --cpu for elapsed timing. Details in benchmarks/encounters.
#[path = "common/thread_clock.rs"]
mod thread_clock;
use astral_explorers::{
    craft::Craft,
    flight::{Approach, Flight},
};
use std::time::Instant;

#[derive(Default, Clone, Copy)]
struct Run {
    steps: usize,
    force: f64,
    ratio: f64,
    impulse: f64,
    loss: f64,
    worst: u64,
}

impl Run {
    fn first_difference(&self, other: &Self) -> Option<&'static str> {
        if self.steps != other.steps {
            return Some("steps");
        }
        [
            ("force", self.force, other.force),
            ("ratio", self.ratio, other.ratio),
            ("impulse", self.impulse, other.impulse),
            ("loss", self.loss, other.loss),
        ]
        .into_iter()
        .find_map(|(field, a, b)| (a != b || !a.is_finite() || !b.is_finite()).then_some(field))
    }
}

#[cfg(test)]
#[test]
fn repeat_check_ignores_clock_but_reports_first_physical_difference() {
    let a = Run {
        steps: 5,
        force: 2.,
        ratio: 3.,
        impulse: 4.,
        loss: 5.,
        worst: 1,
    };
    let mut b = Run { worst: 999, ..a };
    assert_eq!(a.first_difference(&b), None);
    b.loss += 1.;
    assert_eq!(a.first_difference(&b), Some("loss"));
    b.impulse += 1.;
    assert_eq!(a.first_difference(&b), Some("impulse"));
    b.ratio += 1.;
    assert_eq!(a.first_difference(&b), Some("ratio"));
    b.force += 1.;
    assert_eq!(a.first_difference(&b), Some("force"));
    b.steps += 1;
    assert_eq!(a.first_difference(&b), Some("steps"));
}

fn replay(f: &mut Flight, samples: usize, now: impl Fn() -> u64) -> Run {
    let mut result = Run::default();
    let touch = f.time;
    let dt = 1. / (60 * samples) as f64;
    for i in 1..=60 * samples {
        let end = touch + i as f64 * dt;
        let before = now();
        f.step_to(end);
        result.worst = result.worst.max(now() - before);
        let work = f.encounters;
        assert!(f.time == end && !work.limited);
        assert_eq!(f.collision_count, 1);
        assert_eq!(f.debris().len(), 1);
        assert_eq!(f.debris()[0].time, end);
        result.steps += work.coupled_steps;
        result.force = result.force.max(work.coupled_peak_force);
        result.ratio = result.ratio.max(work.coupled_peak_ratio);
        if !f.compression_active() {
            let hit = f.last_collision.unwrap();
            assert_eq!(hit.time, touch);
            assert!(result.steps > 0 && f.relative_motion().unwrap().closing < 0.);
            result.impulse = hit.impulse.len();
            result.loss = hit.dissipated;
            return result;
        }
    }
    panic!("caps still loaded after a second");
}

fn stack(n: usize) -> Craft {
    Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(n - 2))).unwrap()
}

#[test]
fn replay_waits_for_rebound_during_physics_warp() {
    let craft = stack(3);
    let mut f = Flight::try_new(&craft).unwrap();
    f.rendezvous_test(&craft, Approach::Closing).unwrap();
    f.pos.x += 23.;
    f.time_warp_to(100., 10.);
    assert!(f.compression_active());
    let run = replay(&mut f, 512, || 0);
    assert!(!f.compression_active());
    assert!(run.steps > 1 && run.impulse > 0.);
}

fn main() -> Result<(), &'static str> {
    let mut args = std::env::args().skip(1);
    let cpu = match args.next().as_deref() {
        None => false,
        Some("--cpu") if cfg!(target_os = "macos") => true,
        Some("--cpu") => return Err("--cpu needs macOS"),
        _ => return Err("Use [--cpu]"),
    };
    if args.next().is_some() {
        return Err("Use [--cpu]");
    }
    let epoch = Instant::now();
    let now = || {
        if cpu {
            thread_clock::thread_ns()
        } else {
            epoch.elapsed().as_nanos() as u64
        }
    };
    let lab = stack(3);
    let jets = Craft::decode(include_str!("vernier.craft")).unwrap();
    let medium = stack(16);
    let large = stack(64);
    println!(
        "pilot,target,speed,steps,peak_n,peak_ratio,impulse_ns,lost_j,force_err_pct,ratio_err_pct,impulse_err_pct,loss_err_pct,median_worst_ms,max_ms"
    );
    let mut failed = 0;
    for (pilot, target) in [
        (&lab, &lab),
        (&jets, &lab),
        (&jets, &jets),
        (&medium, &medium),
        (&large, &lab),
        (&large, &large),
    ] {
        for speed in [0.5, 1., 1.8] {
            let case = std::panic::catch_unwind(|| {
                let mut scene = Flight::try_new(pilot).unwrap();
                scene.rendezvous_test(target, Approach::Closing).unwrap();
                // Remove most of the 24 m practice standoff so orbital
                // drift does not turn the low-speed case into an edge hit.
                scene.pos.x += 23.;
                scene.vel.x += speed - 1.;
                scene.time_warp_to(100., 10.);
                let hit = scene.last_collision.expect("expected a rendezvous");
                assert!(
                    hit.impulse.len() == 0.,
                    "no coupled touch {} {} {speed} {hit:?}",
                    pilot.count(),
                    target.count()
                );
                assert!(scene.compression_active());
                let mut f = scene.clone();
                let reference = replay(&mut f, 512, || 0);
                f.clone_from(&scene);
                let live = replay(&mut f, 1, now);
                let mut peaks = [0_u64; 15];
                for (i, time) in peaks.iter_mut().enumerate() {
                    f.clone_from(&scene);
                    let repeat = replay(&mut f, 1, now);
                    if let Some(field) = live.first_difference(&repeat) {
                        panic!(
                            "compression mismatch pilot={} target={} speed={speed} repeat={} field={field}",
                            pilot.count(),
                            target.count(),
                            i + 1
                        );
                    }
                    *time = repeat.worst;
                }
                peaks.sort_unstable();
                let error = |a: f64, b: f64| 100. * (a / b - 1.);
                println!(
                    "{},{},{:.4},{},{:.1},{:.6},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4}",
                    pilot.count(),
                    target.count(),
                    hit.closing_speed,
                    live.steps,
                    live.force,
                    live.ratio,
                    live.impulse,
                    live.loss,
                    error(live.force, reference.force),
                    error(live.ratio, reference.ratio),
                    error(live.impulse, reference.impulse),
                    error(live.loss, reference.loss),
                    peaks[7] as f64 * 1e-6,
                    peaks[14] as f64 * 1e-6
                );
            });
            if case.is_err() {
                failed += 1;
                eprintln!(
                    "failed compression case pilot={} target={} speed={speed}",
                    pilot.count(),
                    target.count()
                );
            }
        }
    }
    if failed > 0 {
        Err("One or more compression cases failed")
    } else {
        Ok(())
    }
}
