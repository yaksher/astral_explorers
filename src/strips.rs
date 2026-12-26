//! Two spanwise stations on each integral engine fin. Resolve pressure
//! in the chord plane with local incidence, including control and spin.
use super::{Fins, Flow, Loads, Readings, Vec3, wave_drag};

#[derive(Clone, Copy)]
struct Strip {
    radius: f64,
    ahead: f64,
    area: f64,
}
impl Strip {
    /// Follow the mesh trapezoid. The leading edge sweeps aft 0.4 m
    /// across a 0.8 m span. Use 30% chord as an authored pressure center.
    const fn at(span: f64, half: f64) -> Self {
        let scale = crate::craft::Spec::FIN_HEIGHT_SCALE;
        let chord = (1.2 - 0.5 * span) * scale;
        Self {
            radius: crate::craft::Spec::FIN_ROOT + span,
            ahead: (0.7 - 0.5 * span) * scale - 0.3 * chord,
            area: half * chord,
        }
    }
}

// Two-point Gauss integration is exact for cubics in span. Bake all
// invariant distances and weights. No runtime tessellation or allocation.
const fn strips(lost: u8) -> [Strip; 2] {
    let half = 0.5 * crate::flight::PartCrush::control_span(lost);
    let offset = half * 0.5773502691896258;
    [
        Strip::at(half - offset, half),
        Strip::at(half + offset, half),
    ]
}

static STRIPS: [[Strip; 2]; 256] = {
    let mut table = [strips(0); 256];
    let mut i = 1;
    while i < table.len() {
        table[i] = strips(i as u8);
        i += 1;
    }
    table
};
const PROFILE_DRAG: f64 = 0.014;

/// A bounded game polar in sine space. Attached flow reaches a smooth
/// maximum, separates, then tends to plate pressure at broadside. No
/// extrapolation of a subsonic linear lift slope through the sound barrier.
fn polar(sine: f64, mach: f64, wave: f64) -> (f64, f64) {
    let x = sine.abs().min(1.);
    let stall = 0.27564 - 0.16 * (wave - 1.);
    let scale = (2.85 + 0.7 * (wave - 1.)) / (1. + 0.16 * (mach - 1.).clamp(0., 4.));
    if x <= stall {
        // The short fins build lift more slowly near trim. Fit the
        // low-speed slope to the finite-wing comparison in benchmarks/air.
        // At z = 1 the factor is 0.8 and d(Cn)/d(sine) is zero.
        let z = (x / stall).powi(2);
        return (scale * sine * (0.77 + z * (0.46 - 0.43 * z)), 0.);
    }
    let peak = 0.8 * scale * stall;
    let low = peak * 0.63;
    let smooth = |t: f64| t * t * (3. - 2. * t);
    let end = stall + 0.115;
    let separated = smooth(((x - stall) / 0.115).min(1.));
    let cn = if x < end {
        peak + (low - peak) * separated
    } else {
        low + (1.15 - low) * smooth((x - end) / (1. - end))
    };
    (cn.copysign(sine), separated)
}

impl Fins {
    #[inline(always)]
    pub(super) fn resolve(
        &self,
        flow: Flow,
        center: Vec3,
        member: Vec3,
        total: &mut Loads,
        mut parts: Option<&mut Readings<'_>>,
    ) -> u8 {
        let mut stalled = 0;
        let hinge = self.center - center;
        for (i, r) in self.radial.into_iter().enumerate() {
            let (s, c) = self.deflection(i, flow.fins).sin_cos();
            let tangent = r.cross(self.axis);
            let chord = self.axis * c + tangent * s;
            let normal = tangent * c - self.axis * s;
            for strip in &STRIPS[self.lost[i] as usize] {
                let arm = hinge + r * strip.radius + chord * strip.ahead;
                let v = flow.velocity + flow.omega.cross(arm);
                let along = v.dot(chord);
                let across = v.dot(normal);
                let speed2 = along * along + across * across;
                if speed2 < 1e-16 {
                    continue;
                }
                let speed = speed2.sqrt();
                let mach = speed * flow.inverse_sound;
                let wave = wave_drag(mach);
                let (cn, separated) = polar(across / speed, mach, wave);
                let q = -0.5 * flow.density * strip.area;
                // Pressure drag follows directly from the normal load.
                // Add skin/profile drag along the chord only once.
                let cd = PROFILE_DRAG * wave + 0.16 * separated;
                let force = normal * (q * speed2 * cn) + chord * (q * cd * along * speed);
                total.apply(arm, force);
                if let Some(out) = &mut parts {
                    // The leading edge has a smaller effective radius than
                    // the motor case. Use the actual rotating strip velocity.
                    out.absorb(self.site, speed2, -force.dot(v), 0.046, || {
                        // Each integral fin belongs to one radial quadrant
                        // of its motor. Use its local chord to select the end.
                        let mut share = [0.; 8];
                        share[[5, 1, 0, 4][i] + 2 * usize::from(along > 0.)] = 1.;
                        share
                    });
                    out.sites[self.site].apply(arm - member, force);
                }
                if separated > 0. {
                    stalled |= 1 << i;
                }
            }
        }
        if let Some(out) = parts {
            *out.stalled |= stalled;
        }
        stalled
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{airframe::Airframe, craft::Craft, flight::Gear};

    #[test]
    fn t07_short_fin_lift_near_trim() {
        // NACA RM L52G18, pp. 3–4, Fig. 2. Bracket the exposed
        // aspect ratio with rectangular wings at Re = 3 million.
        // This constrains only the low-speed attached lift scale.
        for mach in [0.08, 0.11] {
            let lift = |degrees: f64| {
                let (s, c) = degrees.to_radians().sin_cos();
                let wave = wave_drag(mach);
                let (cn, separated) = polar(s, mach, wave);
                assert_eq!(separated, 0.);
                (cn - PROFILE_DRAG * wave * s) * c
            };
            let slope = (lift(0.05) - lift(-0.05)) / 0.1;
            let target = 0.029 + 0.6 * (0.044 - 0.029);
            assert!((slope - target).abs() < 0.001);
            assert!((0.11..0.19).contains(&lift(4.)) && (0.22..0.40).contains(&lift(8.)));
            eprintln!(
                "Mach {mach} dCL/deg {slope:.5}, CL at 4° {:.4}, 8° {:.4}",
                lift(4.),
                lift(8.)
            );
        }
    }

    #[test]
    fn t07_mirrored_fins_peak_and_recover_through_stall() {
        let mut craft = Craft::direct_boosters().removed(7).unwrap();
        craft
            .insert(crate::craft::Part::TestFinnedEngine, 7)
            .unwrap();
        let report = craft.check();
        let frame = Airframe::new(&report);
        let props = frame.properties(&report.stages().unwrap());
        let stack = &frame.stacks[props.stack];
        let fins = stack.fins.unwrap();
        let r = fins.radial[0];
        let tangent = r.cross(fins.axis);
        let area = 0.8 * crate::craft::Spec::FIN_HEIGHT_SCALE;
        assert!((STRIPS[0].iter().map(|s| s.area).sum::<f64>() - area).abs() < 1e-12);
        for mach in [0.3, 0.8, 1., 1.2, 2., 5.] {
            let mut peak = 0.;
            let mut angle = 0;
            let mut last = 0.;
            let mut d = 0.;
            let mut peak_drag = 0.;
            let speed = mach * 340.;
            let q = 0.5 * 1.225 * speed * speed;
            for deg in (0..=20).step_by(2) {
                let mut samples = [(0., 0., 0., 0., 0); 2];
                for (i, sign) in [-1., 1.].into_iter().enumerate() {
                    let (s, c) = (sign * (deg as f64).to_radians()).sin_cos();
                    let velocity = (fins.axis * c + tangent * s) * speed;
                    let flow = Flow {
                        density: 1.225,
                        inverse_sound: 1. / 340.,
                        velocity,
                        omega: Vec3::ZERO,
                        fins: Default::default(),
                    };
                    let mut parts = vec![Loads::default(); stack.sites.len()];
                    let mut watts = vec![0.; stack.sites.len()];
                    let mut stalled = 0;
                    let mut w = Loads::default();
                    let member = stack.sites[fins.site].center - props.center;
                    fins.resolve(
                        flow,
                        props.center,
                        member,
                        &mut w,
                        Some(&mut Readings {
                            entry: None,
                            sites: &mut parts,
                            watts: &mut watts,
                            stalled: &mut stalled,
                        }),
                    );
                    let p = parts[fins.site];
                    let moment = p.torque + member.cross(p.force);
                    assert!((moment - w.torque).len() < 1e-10 * q && w.force == p.force);
                    assert!(
                        watts[fins.site] > 0.
                            && (watts[fins.site] + w.force.dot(velocity)).abs() < 1e-11 * q * speed
                    );
                    let normal = -w.force.dot(tangent) / (2. * area * q);
                    let drag = -w.force.dot(velocity) / (2. * area * q * speed);
                    let restoring = w.torque.dot(r) / (2. * area * q);
                    let whole = frame.loads(props, Gear::Stowed, flow, None);
                    if deg > 0 {
                        assert!(normal * sign > 0. && restoring * sign > 0.);
                        // Near trim the whole stack restores. At stall the nose
                        // can overpower the fins even as they keep restoring.
                        if deg < 20 {
                            assert!(whole.torque.dot(r) * sign > 0.);
                        }
                        if deg == 20 {
                            assert!(whole.torque.dot(r) * sign < w.torque.dot(r) * sign);
                        }
                    }
                    samples[i] = (normal, drag, restoring, whole.torque.dot(r) / q, stalled);
                }
                let [(a, b, c, m, mask), (x, y, z, n, opposite)] = samples;
                assert!(
                    (a + x).abs() + (b - y).abs() + (c + z).abs() + (m + n).abs() < 1e-8,
                    "Mach {mach}, {deg}° {samples:?} {:?}",
                    props.center
                );
                assert_eq!(mask, opposite);
                if deg == 0 {
                    assert_eq!(mask, 0);
                }
                if deg == 20 {
                    assert_eq!(mask, 0b0101);
                }
                if x > peak {
                    peak = x;
                    peak_drag = y;
                    angle = deg;
                }
                last = x;
                d = y;
            }
            assert!((12..=16).contains(&angle) && last < 0.95 * peak && d > peak_drag);
            eprintln!(
                "Mach {mach:3.1} Re/m {:.3e} peak Cn {peak:.3} at {angle}°, Cn(20°) {last:.3} CD {d:.3}",
                1.225 * speed / 1.79e-5
            );
        }
    }
}
