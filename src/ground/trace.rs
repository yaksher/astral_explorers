//! Front-to-back search of the gap between a moving hull and the surface.
//! Only two scalar endpoints per level are needed, even with a spinning craft.

/// Maximum unobserved depth at a numerical tangent, in metres.
pub(super) const RESOLUTION: f64 = 1e-9;
/// Maximum remaining bracket in seconds for an observed crossing.
const TIME_EPS: f64 = 1e-13;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Reach {
    Clear,
    Touch(f64),
    // A prefix was cleared. Do not commit anything beyond this time.
    Prefix(f64),
}

#[derive(Clone, Copy)]
pub(super) struct Envelope {
    /// Bound on the rate of the nonsmooth part of each site's gap (m/s).
    pub rate: f64,
    /// Bound on the positive curvature of the smooth part (m/s²).
    pub curvature: f64,
}

#[derive(Clone, Copy)]
struct Point {
    t: f64,
    gap: f64,
}

impl Envelope {
    pub fn search<E>(
        self,
        start: (f64, f64),
        end: (f64, f64),
        mut gap: impl FnMut(f64, f64, &mut Self) -> Result<f64, E>,
    ) -> Result<Reach, E> {
        debug_assert!(start.1 > 0. && end.0 > start.0);
        let mut a = Point {
            t: start.0,
            gap: start.1,
        };
        let mut b = Point {
            t: end.0,
            gap: end.1,
        };
        let mut budget = 192;
        if b.gap < 0. && self.rate == 0. {
            // The last two samples give a secant step even when both
            // lie on the same side. A change of lowest site can spoil
            // that estimate, so keep a separate, proven bracket.
            let (mut previous, mut last) = (b, a);
            for _ in 0..8 {
                let dt = b.t - a.t;
                let fall = a.gap - b.gap;
                let e = 0.5 * dt * dt * self.curvature;
                if e >= fall {
                    break;
                }
                // The lower chord is at least b + (1-u)(fall-e).
                // Even the earliest possible strike is within the
                // same time tolerance as the subdivision below.
                if -dt * b.gap <= TIME_EPS * (fall - e) {
                    return Ok(Reach::Touch(b.t));
                }
                let t = last.t + (previous.t - last.t) * (last.gap / (last.gap - previous.gap));
                // Also catches a flat secant and rounding to an endpoint.
                if !(a.t < t && t < b.t) {
                    break;
                }
                budget -= 1;
                let mut local = self;
                let m = Point {
                    t,
                    gap: gap(t, (t - a.t).max(b.t - t), &mut local)?,
                };
                (previous, last) = (last, m);
                if m.gap <= 0. {
                    b = m;
                } else if 0.5 * (t - a.t).powi(2) * self.curvature <= a.gap {
                    // Prefix bound at fraction u is at least
                    // (1-u)(a.gap - u*e_prefix) + u*m.gap.
                    a = m;
                } else {
                    break;
                }
            }
        }
        self.visit(a, b, start.0, &mut budget, &mut gap)
    }

    fn visit<E>(
        self,
        a: Point,
        b: Point,
        first: f64,
        budget: &mut u32,
        gap: &mut impl FnMut(f64, f64, &mut Self) -> Result<f64, E>,
    ) -> Result<Reach, E> {
        let dt = b.t - a.t;
        // At fraction u, each site's clearance is bounded below by the
        // chord minus e*u*(1-u). A rate bound follows from weighting
        // the two endpoint cones. The smooth term is Taylor's remainder.
        // A minimum across sites inherits this lower bound even when
        // the two endpoint minima are on different parts.
        let e = dt * (2. * self.rate + 0.5 * dt * self.curvature);
        if b.gap > 0. {
            // The quadratic is positive throughout iff
            // e < (sqrt(a.gap) + sqrt(b.gap))². Avoid sqrt in the common case.
            let d = e - a.gap - b.gap;
            if d <= 0. || d * d < 4. * a.gap * b.gap {
                return Ok(Reach::Clear);
            }
            // A true tangent need never give a negative sample. Reduce
            // the maximum possible miss to 1 nm before counting a touch.
            if e <= 4. * RESOLUTION {
                return Ok(Reach::Touch(if a.gap < b.gap { a.t } else { b.t }));
            }
        } else if (b.gap == 0. && e <= a.gap) || dt <= TIME_EPS {
            return Ok(Reach::Touch(b.t));
        }
        // A long rotation can make the first secant unsafe. After a
        // few subdivisions the curvature error may be small compared
        // with one of 64 equal slices. Use a secant to *choose* that
        // slice. Reconstruct the same six midpoints as ordinary search
        // so the final time bracket retains its original rounding.
        const LEVELS: u32 = 6;
        const BINS: f64 = (1 << LEVELS) as f64;
        if self.rate == 0.
            && b.gap < -RESOLUTION
            && a.gap > RESOLUTION
            && *budget >= LEVELS
            && dt > TIME_EPS * BINS
            && (0.25 * e + RESOLUTION) * BINS < 0.5 * (a.gap - b.gap)
        {
            let guess = a.t + dt * (a.gap / (a.gap - b.gap));
            let (mut left, mut right) = (a, b);
            for _ in 0..LEVELS {
                let mid = left.t + 0.5 * (right.t - left.t);
                if mid <= guess {
                    left.t = mid;
                } else {
                    right.t = mid;
                }
            }
            // A different lowest point can spoil the estimate. Require
            // an actual crossing and a strictly positive lower chord
            // on the entire skipped prefix, even if that point changes.
            let mut local = self;
            if right.t != b.t {
                *budget -= 1;
                right.gap = gap(right.t, dt, &mut local)?;
            }
            if right.gap < -RESOLUTION {
                if left.t != a.t {
                    *budget -= 1;
                    left.gap = gap(left.t, dt, &mut local)?;
                }
                let prefix = 0.5 * (left.t - a.t).powi(2) * self.curvature;
                if left.gap > RESOLUTION
                    && prefix < a.gap
                    && 0. < right.t - left.t
                    && right.t - left.t < dt
                {
                    return self.visit(left, right, first, budget, gap);
                }
            }
        }
        let mid = a.t + 0.5 * dt;
        if mid == a.t || mid == b.t {
            // Adjacent representable epochs. Pick the closest witness.
            return Ok(Reach::Touch(if a.gap < b.gap { a.t } else { b.t }));
        }
        // Finish descending the very first branch even with a tiny
        // budget. Resuming from an empty prefix would retry forever.
        if *budget == 0 {
            if a.t > first {
                // A retry starting within the contact resolution assumes
                // an existing manifold. Report the arrival now or a rim
                // that clears again before the next endpoint can be lost.
                return Ok(if a.gap <= RESOLUTION {
                    Reach::Touch(a.t)
                } else {
                    Reach::Prefix(a.t)
                });
            }
        } else {
            *budget -= 1;
        }
        // The sampled midpoint can certify a tighter bound over
        // both children. A sibling of this interval keeps its own.
        let mut local = self;
        let m = Point {
            t: mid,
            gap: gap(mid, (mid - a.t).max(b.t - mid), &mut local)?,
        };
        match local.visit(a, m, first, budget, gap)? {
            Reach::Clear => local.visit(m, b, first, budget, gap),
            stop => Ok(stop),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t07_steep_approach_keeps_the_first_site() {
        // The larger curvature bound rules out an initial secant
        // step. Subdivision soon isolates a much shorter bracket.
        for curvature in [260., 19_600.] {
            let bounds = Envelope {
                rate: 0.,
                curvature,
            };
            // Gaps in metres. The first site reaches the pad at 0.82 ms.
            // A second site can finish lower or touch even earlier.
            for (crossing, expected) in
                [(0.01_f64, 0.00082_f64), (0.001, 0.00082), (0.0006, 0.0006)]
            {
                let gap = |t: f64| ((0.00082 - t) * (21. - 90. * t)).min((crossing - t) * 36.);
                let mut probes = 0;
                let hit = bounds
                    .search((0., gap(0.)), (0.004, gap(0.004)), |t, _, _| {
                        probes += 1;
                        Ok::<_, ()>(gap(t))
                    })
                    .unwrap();
                assert!(
                    matches!(hit, Reach::Touch(t) if (t - expected).abs() < 1e-12),
                    "{hit:?}"
                );
                if crossing == 0.01 {
                    let cap = if curvature == 260. { 8 } else { 30 };
                    assert!(probes <= cap, "{probes} probes");
                }
            }
        }
    }

    #[test]
    fn t07_ridge_crossings_tangent_and_budget() {
        // 64 m tile traversed at 2 km/s. Also shift the endpoints so
        // neither the crest nor either root lies on a dyadic sample.
        let bounds = Envelope {
            rate: 2000.,
            curvature: 0.,
        };
        let ridge = |t: f64| (2. - (2000. * t - 32.).abs()).max(0.);
        let pass = |lo, hi, z: f64, reverse: bool| {
            let time = |t| if reverse { hi - (t - lo) } else { t };
            let gap = |t| z - ridge(time(t));
            let result = bounds
                .search((lo, gap(lo)), (hi, gap(hi)), |t, _, _| Ok::<_, ()>(gap(t)))
                .unwrap();
            match result {
                Reach::Touch(t) => Some(time(t)),
                Reach::Clear => None,
                Reach::Prefix(t) => panic!("unexpected limit at {t}"),
            }
        };
        for (lo, hi) in [(0., 0.032), (0.001125, 0.03176)] {
            let entry = pass(lo, hi, 1., false).unwrap();
            let exit = pass(lo, hi, 1., true).unwrap();
            let tangent = pass(lo, hi, 2., false).unwrap();
            eprintln!(
                "ridge ms: {:.9}, {:.9}, {:.9}",
                entry * 1e3,
                tangent * 1e3,
                exit * 1e3
            );
            assert!((entry - 0.0155).abs() < 1e-11);
            assert!((exit - 0.0165).abs() < 1e-11);
            assert!((tangent - 0.016).abs() < 1e-11);
            assert_eq!(pass(lo, hi, 2.000001, false), None);
        }
        // A second rise leaves the endpoint below the ground. The first
        // hit is still the thin ridge, even after a forced short return.
        let gap = |t: f64| 1. - ridge(t).max(2000. * t - 62.);
        let mut start = 0.;
        for i in 0..24 {
            match bounds
                .visit(
                    Point {
                        t: start,
                        gap: gap(start),
                    },
                    Point {
                        t: 0.032,
                        gap: gap(0.032),
                    },
                    start,
                    &mut 12,
                    &mut |t, _, _| Ok::<_, ()>(gap(t)),
                )
                .unwrap()
            {
                Reach::Touch(t) => {
                    assert!(i > 0 && (t - 0.0155).abs() < 1e-11);
                    return;
                }
                Reach::Prefix(t) => {
                    assert!(start < t && t < 0.0155);
                    start = t;
                }
                Reach::Clear => panic!("skipped a ridge"),
            }
        }
        panic!("failed to progress");
    }
}
