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
