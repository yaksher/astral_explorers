//! Unequal circular faces in the same orbit. Change the initial
//! transverse offset and keep both velocities and all hardware fixed.
use super::*;
use crate::thread_clock::thread_ns;

const OFFSETS_MM: [u32; 7] = [0, 20, 80, 100, 120, 200, 400];

fn approach(offset_mm: u32) -> Flight {
    let ship = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let tank = Craft::decode("KSP7 0 Ba").unwrap();
    let mut f = Flight::try_new(&ship).unwrap();
    f.rendezvous_test(&tank, Approach::Closing).unwrap();
    f.set_sas(false);
    let span = f.collider(0).reach(Vec3::X) + f.collider(1).reach(Vec3::X * -1.);
    f.debris[0].pos = f.pos + Vec3::X * (span + 0.001) + Vec3::Y * (f64::from(offset_mm) * 0.001);
    f.debris[0].vel = f.vel - Vec3::X * 1.9 + Vec3::Z * 0.8;
    f.time_warp_to(1., 1.);
    assert!(f.compression_active());
    f
}

// Evaluate both kinetic energies in the pair's mass frame. This target
// has no internal degrees of freedom. The pilot still carries vibration.
fn energy(f: &Flight) -> f64 {
    let d = &f.debris[0];
    let reduced = (f.mass().recip() + d.mass().recip()).recip();
    let v = d.vel - f.vel;
    let spin =
        f.collider(0).spin.dot(f.angular_momentum()) + f.collider(1).spin.dot(d.angular_momentum());
    0.5 * (reduced * v.dot(v) + spin)
        + f.stress.elastic_energy
        + f.stress.vibration_energy
        + f.compression.map_or(0., |pulse| pulse.stored)
        + f.last_collision.unwrap().dissipated
}

#[test]
fn t04_tilted_caps_under_pressure() {
    for offset in OFFSETS_MM {
        let start = approach(offset);
        // Stop while the disk is still carrying pressure even at 400 mm.
        let end = start.time + 0.004;
        let mut free = start.clone();
        free.compression = None;
        assert!(free.unopposed(end, None).is_none());
        let reference = energy(&free);
        let run = |steps| {
            let mut f = start.clone();
            let mut peak = 0_f64;
            let mut n = 0;
            for i in 1..=steps {
                f.step_to(if i == steps {
                    end
                } else {
                    start.time + 0.004 * i as f64 / steps as f64
                });
                assert!(f.compression_active() && !f.encounters.limited);
                peak = peak.max(f.encounters.coupled_peak_force);
                n += f.encounters.coupled_steps;
            }
            assert_eq!(f.time, end);
            assert_eq!(f.collision_count, 1);
            let hit = f.last_collision.unwrap();
            (
                n,
                peak,
                hit.impulse,
                hit.dissipated,
                (energy(&f) - reference) / reference,
            )
        };
        let (n, peak, impulse, loss, error) = run(1);
        let (nf, force, total, dissipation, residual) = run(160);
        let impulse_error = (impulse - total).len() / total.len();
        let force_error = (peak - force).abs() / force;
        let loss_error = (loss - dissipation).abs() / dissipation;
        eprintln!(
            "held: {offset} mm {n}/{nf} steps, energy {error:.9}/{residual:.9}, impulse {impulse_error:.8}, peak {force_error:.8}, loss {loss_error:.8}"
        );
        assert!(error.abs() < 0.001 && residual.abs() < 0.001);
        assert!(force_error < 0.02 && impulse_error < 0.02 && loss_error < 0.02);
    }
}

#[test]
fn t04_report_follows_the_loaded_rim_across_updates() {
    for mm in [200, 250, 300, 400, 550] {
        let start = approach(mm);
        let first = start.last_collision.unwrap();
        let end = start.time + 0.05;
        let mut free = start.clone();
        free.compression = None;
        assert!(free.unopposed(end, None).is_none());
        let initial = energy(&free);
        for n in [1, 3, 50, 500, 2000] {
            let mut f = start.clone();
            let mut after = 0.;
            let mut plastic = 0.;
            for i in 1..=n {
                if f.compression_active() {
                    plastic = f.stress.plastic_energy;
                }
                f.step_to(if i == n {
                    end
                } else {
                    start.time + 0.05 * i as f64 / n as f64
                });
                if !f.compression_active() {
                    // During compression the collision already includes
                    // damping. After handoff it includes the budget for
                    // new pulses, some of which can return to vibration.
                    after += f.stress.damping_loss - f.stress.pulse_work;
                }
            }
            assert_eq!(f.time, end);
            assert!(!f.compression_active() && !f.encounters.limited);
            assert_eq!(f.collision_count, 1);
            let hit = f.last_collision.unwrap();
            assert_eq!(hit.time, first.time);
            let a = (free.vel - f.vel) * f.mass();
            let b = (f.debris[0].vel - free.debris[0].vel) * f.debris[0].mass();
            let error = (a - hit.impulse).len().max((b - hit.impulse).len());
            assert!((a - b).len() < 1e-6);
            assert!(error < 1e-4, "{mm} mm, {n} advances, missing {error} N·s");
            // Stress exposes the most recent frame interval. Sample
            // fast enough to see the free frame damp after release.
            if n >= 500 {
                let residual =
                    (initial - energy(&f) - after - (f.stress.plastic_energy - plastic)) / initial;
                eprintln!("{mm} mm, {n} advances: impulse error {error:.9}, energy {residual:.8}");
                assert!(residual.abs() < 0.001);
            }
        }
    }
}

impl Flight {
    // Share the same pressure handoff between solo and LAN checkpoints.
    pub(crate) fn unloading_rim_fixture() -> Self {
        let mut f = approach(250);
        let start = f.time;
        for i in 1..2000 {
            f.step_to(start + 0.05 * i as f64 / 2000.);
            if !f.compression_active() {
                assert!(f.manifold.handoff.is_some());
                return f;
            }
        }
        panic!("rim never left the pressure solver");
    }
}

#[test]
fn t04_restore_a_rim_between_position_correction_and_impulse() {
    use crate::pilot::{Command, Run};
    use crate::recording::Session;

    let f = Flight::unloading_rim_fixture();
    let before = f.last_collision.unwrap();
    let mut live = Run::new(f);
    live.command(Command::Suspend(true));
    let bytes = Session::unrecorded(live.clone()).snapshot().unwrap();
    let loaded = Session::from_snapshot(&bytes).unwrap();
    assert!(loaded.snapshot().unwrap() == bytes);
    let mut restored = loaded.run().clone();
    for pilot in [&mut live, &mut restored] {
        pilot.command(Command::Suspend(false));
        let run = &mut pilot.sim;
        run.step_to(before.time + 0.05);
        let complete = run.last_collision.unwrap();
        assert_eq!(complete.time, before.time);
        assert_eq!(run.collision_count, 1);
        assert!((complete.impulse - before.impulse).len() > 30.);
        assert!(complete.dissipated > before.dissipated);
        assert!(run.manifold.handoff.is_none());
    }
    let mut f = live.sim;
    assert!(bincode::serialize(&f).unwrap() == bincode::serialize(&restored.sim).unwrap());

    // Return the same loose piece to the same face after a clear gap.
    let d = &mut f.debris[0];
    d.strike(Strike {
        slot: 0,
        arm: Vec3::ZERO,
        impulse: (f.vel - d.vel - Vec3::X * 1.9) * d.mass(),
        joules: 0.,
        work: 0.,
    });
    let clear = f.time;
    f.step_to(clear + 0.1);
    assert_eq!(f.collision_count, 2);
    assert!(f.last_collision.unwrap().time > clear);
}

#[test]
#[ignore = "release CPU timing for a full 50 ms encounter"]
fn tilted_caps_timing() {
    for offset in OFFSETS_MM {
        let start = approach(offset);
        let end = start.time + 3. * CONTROL_DT;
        let run = || {
            let mut f = start.clone();
            let before = thread_ns();
            f.step_to(end);
            let elapsed = thread_ns() - before;
            assert_eq!(f.time, end);
            assert!(!f.compression_active() && !f.encounters.limited);
            assert_eq!(f.collision_count, 1);
            let c = f.last_collision.unwrap();
            (
                (
                    f.encounters.coupled_steps,
                    f.encounters.coupled_peak_force,
                    c.impulse,
                    c.dissipated,
                ),
                elapsed,
            )
        };
        let (expected, _) = run();
        let times: [u64; 101] = std::array::from_fn(|_| {
            let (observed, ns) = run();
            assert_eq!(observed, expected);
            ns
        });
        let (steps, peak, impulse, loss) = expected;
        let times = times.map(|t| t.to_string()).join(" ");
        eprintln!(
            "cap,{offset},{steps},{peak},{},{},{loss},{times}",
            impulse.x, impulse.z
        );
    }
}
