//! Integrate the drawn section at assembly time. Strip costs are independent
//! of the number of handles and mesh resolution.
use super::{PI, Response, smooth};
use crate::craft::{Airfoil, ChordPoint};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Section {
    bias: f64,
    profile: f64,
    stall: f64,
    wave: f64,
    quarter_moment: f64,
    mid_moment_beta: f64,
}

struct Interval {
    end: ChordPoint,
    dx: f64,
    lift_weight: f64,
    moment_weight: f64,
}

// Every optimizer candidate and installed section uses the same cosine
// grid. Integrate the two thin-airfoil weights once for each secant.
const N: usize = 48;
static GRID: LazyLock<[Interval; N]> = LazyLock::new(|| {
    let (mut x0, mut l0, mut m0) = (0., 0., 0.);
    std::array::from_fn(|i| {
        let theta = PI * (i + 1) as f64 / N as f64;
        let (sin, cos) = theta.sin_cos();
        let x = 0.5 * (1. - cos);
        let l = theta - sin;
        let m = sin * (cos - 1.);
        let interval = Interval {
            end: ChordPoint::new(x),
            dx: x - x0,
            lift_weight: l - l0,
            moment_weight: 0.5 * (m - m0),
        };
        (x0, l0, m0) = (x, l, m);
        interval
    })
});

pub(super) const SUPERSONIC_SQ: f64 = 1.2 * 1.2;

pub(super) fn supersonic_fraction(normal: f64) -> f64 {
    smooth((normal - 0.8) * 2.5)
}

/// Inverse of the swept linearized supersonic lift slope, capped
/// below Mach 1.2 to keep the transonic interpolation finite.
pub(super) fn inverse_supersonic(inv_section: f64, normal_sq: f64) -> (f64, f64) {
    let beta = (normal_sq - 1.).max(0.44).sqrt();
    (inv_section * (PI * 0.5) * beta, beta)
}

impl Section {
    pub(super) fn bake(foil: Airfoil, edge_cos: f64) -> Self {
        // Thin-airfoil zero-lift angle = integral z'(x)(1-cos theta) dtheta / pi.
        // The cosine grid resolves the edges. Integrate the weight exactly
        // for each secant of the mean line, x=(1-cos theta)/2.
        let mut alpha0 = 0.;
        let mut slope_sq = 0.;
        let (mut quarter, mut area) = (0., 0.);
        let (mut upper, mut lower) = (0., 0.);
        let surface = foil.grid_sampler();
        for cell in GRID.iter() {
            let [u, l] = surface(cell.end);
            let dx = cell.dx;
            let du = (u - upper) / dx;
            let dl = (l - lower) / dx;
            let slope = 0.5 * (du + dl);
            alpha0 += slope * cell.lift_weight;
            // Cm at quarter chord = pi/4 (A2 - A1). In supersonic
            // flow, integrating the mean-line slope about mid-chord
            // gives Cm = -4 * signed mean-line area / beta.
            quarter += slope * cell.moment_weight;
            area += 0.25 * ((upper + lower) + (u + l)) * dx;
            // Sum of squared mean-line and half-thickness slopes. Limit
            // steep faces where linear theory breaks down at a blunt nose.
            slope_sq += 0.5 * (du.powi(2).min(1.) + dl.powi(2).min(1.)) * dx;
            (upper, lower) = (u, l);
        }
        let nose = (f64::from(foil.upper[0]) - f64::from(foil.lower[0])) * 0.001;
        Self {
            bias: (-alpha0 / PI).clamp(-0.16, 0.16),
            profile: 0.009 + 0.12 * slope_sq,
            // Gameplay closure for leading-edge separation and profile loss.
            stall: (0.20 + nose - 0.3 * slope_sq).clamp(0.16, 0.32),
            wave: 4. * slope_sq * edge_cos * edge_cos,
            quarter_moment: quarter * edge_cos * edge_cos,
            mid_moment_beta: -4. * area * edge_cos * edge_cos,
        }
    }

    #[inline(always)]
    pub(super) fn response(self, normal_sq: f64, inv_section: f64, induced: f64) -> Response {
        // Finite-span lift slope = 1 / (1/a_2d + 1/(pi e AR)).
        // Blend on Mach normal to the leading edge. Bound both singular
        // limits before entering the 0.8..1.2 transonic band.
        if normal_sq <= 0.65 * 0.65 {
            return Response {
                slope: 1. / (inv_section * (1. - normal_sq).sqrt() + induced),
                bias: self.bias,
                profile: self.profile,
                wave_drag: 0.,
                induced,
                stall: self.stall,
                shock: 0.,
                moment: self.quarter_moment,
            };
        }
        let (shock, supersonic, mut slope) = if normal_sq >= SUPERSONIC_SQ {
            // No subsonic component or interpolation above the blend.
            (1., 1., 0.)
        } else {
            let normal = normal_sq.sqrt();
            let supersonic = supersonic_fraction(normal);
            let shock = smooth((normal - 0.65) * 2.5);
            // Compressible thin-airfoil slope 2 pi / sqrt(1 - M²).
            let beta = (1. - normal_sq).max(0.36).sqrt();
            let subsonic = (1. - supersonic) / (inv_section * beta + induced);
            (shock, supersonic, subsonic)
        };
        // A closed section has no net camber lift in this limit.
        let (inv_supersonic, beta) = inverse_supersonic(inv_section, normal_sq);
        slope += supersonic / (inv_supersonic + induced);
        let wave = shock / beta;
        let lift_drag = induced + supersonic * inv_supersonic;
        Response {
            slope,
            bias: self.bias * (1. - supersonic),
            profile: self.profile,
            wave_drag: self.wave * wave,
            induced: lift_drag,
            stall: self.stall - 0.038 * wave,
            shock,
            moment: (1. - supersonic) * self.quarter_moment
                + supersonic * self.mid_moment_beta / beta,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{MAX_COEFFICIENT, Polar};
    use super::*;
    use crate::{
        craft::{Craft, Part, Wing},
        flight::wind::{Tunnel, Wind},
    };

    fn rectangle(foil: Airfoil) -> Wing {
        Wing {
            airfoil: Some(foil),
            root_cm: 200,
            tip_cm: 200,
            span_cm: 600,
            sweep_deg: 0,
            ..Wing::for_preset(Part::Wing).unwrap()
        }
    }

    #[test]
    fn airfoil_lift_slopes_and_wave_drag_follow_both_linear_limits() {
        let thin = Polar::new(rectangle(Airfoil::THIN));
        let round = Polar::new(rectangle(Airfoil::SYMMETRIC));
        let cambered = Polar::new(rectangle(Airfoil::CAMBERED));
        let k = 1. / (PI * 6. * 0.8 * (1. - 0.35 * 0.2f64.powi(2)));
        for mach in [0.3_f64, 0.8, 1.2, 2., 5.] {
            let slope = thin.sample(1e-6, mach).0 / 1e-6;
            let a = if mach < 1. {
                2. * PI / (1. - mach * mach).sqrt()
            } else {
                4. / (mach * mach - 1.).sqrt()
            };
            assert!((slope - a / (1. + a * k)).abs() < 1e-7);
        }
        let (lift, drag, _) = cambered.sample(0., 0.3);
        assert!(lift > 0.15 && drag > round.sample(0., 0.3).1);
        assert_eq!(cambered.sample(0., 2.).0, 0.);
        assert!(round.sample(0., 2.).1 > 2. * thin.sample(0., 2.).1);
        assert!(thin.sample(0., 1.05).1 > thin.sample(0., 2.).1);
        assert!(thin.sample(13_f64.to_radians(), 0.3).2);
        assert!(!round.sample(13_f64.to_radians(), 0.3).2);
        eprintln!(
            "M0.3 cambered CL0={lift:.4} CD0={drag:.4}, M2 thin/round CD0={:.4}/{:.4}",
            thin.sample(0., 2.).1,
            round.sample(0., 2.).1
        );
    }

    #[test]
    fn airfoil_camber_moments_match_resolved_surface_integrals() {
        let foil = Airfoil::CAMBERED;
        let polar = Polar::new(rectangle(foil));
        // Independent fine grid. Sum the Fourier coefficients for
        // subsonic flow and the local pressure couple for Mach 2.
        let mean = |x| {
            let [u, l] = foil.surfaces(x);
            0.5 * (u + l)
        };
        let n = 8192;
        let (mut a1, mut a2, mut mid) = (0., 0., 0.);
        for i in 0..n {
            let theta = PI * (i as f64 + 0.5) / n as f64;
            let x = 0.5 * (1. - theta.cos());
            let h = 0.25 * x.min(1. - x).min(1e-6);
            let slope = (mean(x + h) - mean(x - h)) / (2. * h);
            a1 += 2. * slope * theta.cos() / n as f64;
            a2 += 2. * slope * (2. * theta).cos() / n as f64;
            let pressure = -4. * slope / 3f64.sqrt();
            mid += pressure * (0.5 - x) * 0.5 * theta.sin() * PI / n as f64;
        }
        let quarter = PI * (a2 - a1) / 4.;
        let slow = polar.sample_with_moment(0., 0.3);
        let fast = polar.sample_with_moment(0., 2.);
        eprintln!(
            "subsonic Cm {:.6} vs {quarter:.6}, Mach 2 Cm {:.6} vs {mid:.6}",
            slow.2, fast.2
        );
        assert!(slow.0 > 0. && slow.2 < 0. && (slow.2 - quarter).abs() < 0.0003);
        assert!(fast.0 == 0. && fast.2 < 0. && (fast.2 - mid).abs() < 0.0001);
        for mach in [0.3, 0.8, 1., 1.2, 2., 5.] {
            for foil in [Airfoil::THIN, Airfoil::SYMMETRIC] {
                assert_eq!(
                    Polar::new(rectangle(foil)).sample_with_moment(0.1, mach).2,
                    0.
                );
            }
            for a in [PI * 0.5, -PI * 0.5, PI] {
                assert_eq!(polar.sample_with_moment(a, mach).2, 0.);
            }
        }
    }

    #[test]
    fn airfoil_extremes_and_inversion_stay_bounded_across_stall_and_mach() {
        for foil in [
            Airfoil::CAMBERED,
            Airfoil::THIN,
            Airfoil {
                upper: [120, 3, 120, 3, 120],
                lower: [-3, -120, -3, -120, -3],
            },
        ] {
            let p = Polar::new(rectangle(foil));
            let flipped = Polar::new(rectangle(foil.flipped()));
            for deg in -180..=180 {
                let a = f64::from(deg).to_radians();
                for mach in [0., 0.3, 0.65, 0.8, 1., 1.05, 1.2, 2., 5., 100.] {
                    let (l, d, cm, stalled) = p.sample_with_moment(a, mach);
                    assert!(d > 0. && l.hypot(d) <= MAX_COEFFICIENT + 1e-12);
                    let (ll, dd, mm, ss) = flipped.sample_with_moment(-a, mach);
                    assert!(cm.abs() <= 0.25 && (mm + cm).abs() < 1e-10);
                    assert!((l + ll).abs() + (d - dd).abs() < 1e-10 && stalled == ss);
                    let (l1, d1, m1, _) = p.sample_with_moment(a, mach + 1e-7);
                    assert!((l1 - l).abs() + (d1 - d).abs() + (m1 - cm).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn airfoil_mirror_pair_matches_editor_and_adds_lift_without_roll() {
        for degrees in [90, 270] {
            let mut craft = Craft::decode(&format!(
                "KSP10 0 AaBaBaDa 1,{degrees},0,m2,0,0,wa[w:500:240:160:0:false]"
            ))
            .unwrap();
            let mut config = craft.config(4).unwrap();
            config.wing.as_mut().unwrap().airfoil = Some(Airfoil::CAMBERED);
            craft.set_config(4, config).unwrap();
            let wing = config.wing.unwrap();
            let polar = Polar::new(wing);
            let report = craft.check();
            let mut tunnel = Tunnel::new(&report).unwrap();
            for mach in [0.3, 0.8, 1., 1.2, 2., 5.] {
                let wind = Wind {
                    mach,
                    roll: 0.5 * PI,
                    ..Wind::default()
                };
                let r = tunnel.sample(0, wind).unwrap();
                let (cl, _, cm, _) = polar.sample_with_moment(0., mach);
                let expected = cl * r.pressure * wing.area();
                let (a, b) = (wing.root(), wing.tip());
                let mac = 2. * (a * a + a * b + b * b) / (3. * (a + b));
                let lever = 0.25 * (1. - polar.supersonic_fraction(0., mach));
                let pitch = (cm + cl * lever) * mac * r.pressure * wing.area();
                for site in tunnel.sites().skip(4) {
                    assert!((site.force.z - expected).abs() < 1e-6 * r.pressure);
                    assert!(site.force.y < 0.);
                    assert!((site.couple.dot(wind.axes()[2]) - pitch).abs() < 1e-6 * r.pressure);
                }
                assert!(r.moment.y.abs() < 1e-6 * r.pressure);
            }
        }
    }
}
