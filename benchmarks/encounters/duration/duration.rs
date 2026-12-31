//! Offline overload test. The slow mode changes the time profile of the
//! internal drive. Never send this impulse to the rigid integrator.
use super::{Impact, pulse_fraction};
use std::sync::OnceLock;

pub(crate) fn overload(tail: &[Impact]) -> f64 {
    // Restrict to large groups. Reevaluate after every topology change
    // using active slots, never pad capacity. Pilot includes the trainer.
    static MIN: OnceLock<usize> = OnceLock::new();
    let min = *MIN.get_or_init(|| {
        if std::env::var_os("DURATION_PILOT").is_some() {
            16
        } else {
            20
        }
    });
    if tail.len() < min {
        return 0.;
    }
    static K: OnceLock<f64> = OnceLock::new();
    let k = *K.get_or_init(|| match std::env::var("DURATION").as_deref() {
        Ok("slow") => 1e6,
        Ok("mild") => 8e6,
        Ok("stock") | Err(_) => f64::INFINITY,
        _ => panic!("unknown arm"),
    });
    if k.is_infinite() {
        return 0.;
    }
    let peak = tail.iter().map(|p| p.force.dot(p.force)).fold(0., f64::max);
    if peak > k * k { peak.sqrt() / k } else { 0. }
}

// j = max |member impulse| / K. Above one, the excess drains at
// half the usual rate. All wrench components scale together. The
// unchanged regime below threshold has time constant tau = 25 ms.
pub(crate) fn fraction(j: f64, dt: f64) -> f64 {
    if j <= 1. {
        return pulse_fraction(dt);
    }
    let spent = (1. + j) * pulse_fraction(0.5 * dt);
    if spent <= j - 1. {
        return spent / j;
    }
    // Crossed one. The half-rate exponential at crossing is 2/(1+j).
    // Reconstruct the remaining full-rate decay without a logarithm.
    // In a long one-shot query, 1 - d can lose nearly all significant
    // bits before multiplication by j. Square the quarter-step retention
    // twice instead. This branch cannot occur at h <= 1/60 s.
    if j > 2. {
        let quarter = 1. - pulse_fraction(0.25 * dt);
        let root = 0.5 * (1. + j) * quarter * quarter;
        return 1. - root * root / j;
    }
    let d = pulse_fraction(dt);
    let excess = 0.25 * (j - 1.) * (j - 1.) / j;
    d - (1. - d) * excess
}

#[test]
fn duration_residual_composes_through_transition_and_restart() {
    use crate::flight::Vec3;
    let dt = 1. / 60.;
    for j in [0., 0.25, 1., 1.000000001, 1.4, 5., 240.] {
        let mut remaining = 1.;
        for i in 1..=24 {
            let q = fraction(j * remaining, dt);
            assert!((0. ..=pulse_fraction(dt)).contains(&q));
            remaining *= 1. - q;
            let t = f64::from(i) * dt;
            let reference = if j <= 1. {
                (-t / 0.025).exp()
            } else {
                let change = 0.05 * ((j + 1.) * 0.5).ln();
                if t <= change {
                    ((j + 1.) * (-t / 0.05).exp() - 1.) / j
                } else {
                    (-(t - change) / 0.025).exp() / j
                }
            };
            assert!((remaining - reference).abs() < 2e-15);
            assert!((remaining + fraction(j, t) - 1.).abs() < 2e-15);
        }
    }
    let mut tail = vec![Impact::default(); 20];
    tail[3] = Impact {
        force: Vec3::Y * 32e6,
        torque: Vec3::X * 1e8,
        joules: 0.3e9,
    };
    assert_eq!(crate::craft::Craft::rcs_trainer().count(), 19);
    assert_eq!(crate::craft::Craft::lunar().count(), 21);
    assert_eq!(overload(&tail[..19]), 0.);
    let restored: Vec<Impact> = bincode::deserialize(&bincode::serialize(&tail).unwrap()).unwrap();
    assert_eq!(overload(&tail), overload(&restored));
    let q = fraction(overload(&restored), dt);
    assert_eq!(
        overload(&restored),
        match std::env::var("DURATION").as_deref() {
            Ok("slow") => 32.,
            Ok("mild") => 4.,
            _ => 0.,
        }
    );
    assert!((0. ..1.).contains(&q));
}

use std::sync::atomic::AtomicUsize;
pub(crate) static ADVANCES: AtomicUsize = AtomicUsize::new(0);
pub(crate) static LOADED: AtomicUsize = AtomicUsize::new(0);
pub(crate) static SOLVES: AtomicUsize = AtomicUsize::new(0);
pub(crate) static WIDTH: AtomicUsize = AtomicUsize::new(0);
