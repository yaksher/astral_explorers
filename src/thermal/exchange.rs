//! Per-store heat exchange shared with the development restart comparison.

// Gameplay coefficients. The common equilibrium includes background
// illumination in vacuum. Convection vanishes with atmospheric density.
pub(super) const EQUILIBRIUM: f64 = 288.;
pub(super) const EMISSIVITY_SIGMA: f64 = 0.8 * 5.670_374_419e-8;

/// Integral of exp(-x t) over t in [0,1]. A series covers ordinary
/// frame intervals (truncation < 1e-16) without calling libm per seam.
#[inline]
pub(super) fn relaxation(x: f64) -> f64 {
    if x < 0.002 {
        1. - x * (0.5 - x * (1. / 6. - x * (1. / 24. - x / 120.)))
    } else {
        -(-x).exp_m1() / x
    }
}

/// Constant external power, convection and net fourth-power radiation.
/// With h in seconds divided by capacity, q = h F(T) and s = -F',
/// the exact third-order term includes -h s' q² / 6. Sampling the
/// slope at T + q/3 supplies that term in q * relaxation(h s). A pure
/// linear sink stays exact. The two conduction sweeps remain second order.
#[inline]
pub(super) fn exchange(mut t: f64, source: f64, area: f64, convection: f64, mut h: f64) -> f64 {
    loop {
        let radiation = EMISSIVITY_SIGMA * (t + EQUILIBRIUM) * (t * t + EQUILIBRIUM * EQUILIBRIUM);
        let net = source - area * (radiation + convection) * (t - EQUILIBRIUM);
        let q = net * h;
        // Split only this store on very hot coasts or concentrated
        // pulses. A 4% relative change bounds curvature and keeps
        // the slope sample positive even on a long cooling step.
        let limit = t * 0.04;
        let partial = q.abs() > limit;
        let (dt, change) = if partial {
            (limit / net.abs(), limit.copysign(q))
        } else {
            (h, q)
        };
        let at = t + change * (1. / 3.);
        let slope = area * (convection + 4. * EMISSIVITY_SIGMA * at * at * at);
        let next = t + change * relaxation(slope * dt);
        // Stiff exchange can reach floating-point equilibrium while the
        // nominal 4% step still calls for subdivision. Finish before the
        // loop repeats the same temperature or alternates between neighbors.
        if !partial || (next - t).abs() <= f64::EPSILON * t.abs() {
            return next;
        }
        t = next;
        h -= dt;
    }
}
