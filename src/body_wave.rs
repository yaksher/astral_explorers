//! Axial pressure of a smooth shell and a bounded area-rule estimate.
//! All contour, planform and longitudinal sampling happens at assembly.
//! Flight keeps two steady drag areas and one transonic increment per shell.
use super::{Instance, PI};
use crate::craft::{ChordPoint, Hardware, Wing};
use std::sync::LazyLock;

/// Equal-width sections through the nominal body, ordered nose to tail.
/// The section curves are a design diagnostic, never saved in the flight state.
#[derive(Debug, Clone)]
pub struct AreaRule {
    pub start_m: f64,
    pub step_m: f64,
    pub hull: [f64; STATIONS],
    pub total: [f64; STATIONS],
    /// Additional axial drag area at Mach 1.05 in straight flight, m².
    pub peak_m2: f64,
    weight: f64,
}

const STATIONS: usize = 64;

static THICKNESS_GRID: LazyLock<[ChordPoint; STATIONS]> =
    LazyLock::new(|| std::array::from_fn(|i| ChordPoint::new((i as f64 + 0.5) / STATIONS as f64)));

// A manufactured airframe has explicit wall friction. LF fuselages with
// a calibrated stock polar retain their original cylindrical skin loss.
fn shaped(v: &Instance) -> bool {
    let s = v.part.spec();
    s.skin_cd > 0. || s.liquid_only
}

/// Project the root and tip mid-chords onto the stack at the installed
/// incidence and sweep. Positive depth points aft.
struct Planform {
    wing: Wing,
    root_m: f64,
    tip_m: f64,
    cosine: f64,
}

impl Planform {
    fn new(v: &Instance) -> Option<Self> {
        let wing = v.wing?;
        let pose = v.transform();
        let center = -f64::from(pose.center()[1]);
        let cosine = f64::from(pose.direction([0., 1., 0.])[1]);
        let half = 0.5 * f64::from(pose.direction([0., 0., 1.])[1]) * wing.span();
        Some(Self {
            wing,
            root_m: center + half,
            tip_m: center + cosine * wing.sweep_offset() - half,
            cosine,
        })
    }

    fn bounds(&self) -> (f64, f64) {
        let root = 0.5 * self.cosine.abs() * self.wing.root();
        let tip = 0.5 * self.cosine.abs() * self.wing.tip();
        (
            (self.root_m - root).min(self.tip_m - tip),
            (self.root_m + root).max(self.tip_m + tip),
        )
    }

    fn distribute(&self, rule: &mut AreaRule) {
        let wing = self.wing;
        let root = wing.root();
        let taper = wing.tip() - root;
        let sweep = self.tip_m - self.root_m;
        // Limit travel of either edge between strips to half a bin. This
        // avoids a comb of isolated peaks on long, highly swept tips.
        let travel = sweep.abs() + 0.5 * (self.cosine * taper).abs();
        let strips = ((2. * travel / rule.step_m).ceil() as usize).clamp(16, 2 * STATIONS);

        // Integrate each strip into the bins it actually crosses. Sampling
        // only at bin centres loses narrow chords on long aircraft. Share
        // one cumulative section per wing across all its scaled chords.
        let mut prefix = [0.; STATIONS + 1];
        if let Some(foil) = wing.airfoil {
            let surface = foil.grid_sampler();
            for (i, &point) in THICKNESS_GRID.iter().enumerate() {
                let [top, bottom] = surface(point);
                prefix[i + 1] = prefix[i] + (top - bottom) / STATIONS as f64;
            }
        }
        let ratio = (wing.width() / root.max(wing.tip())).min(0.2);
        let integral = |x: f64| {
            if wing.airfoil.is_some() {
                let u = x * STATIONS as f64;
                let i = (u as usize).min(STATIONS - 1);
                prefix[i] + (u - i as f64) * (prefix[i + 1] - prefix[i])
            } else {
                // Primitive of the preset parabolic thickness 4r x(1-x).
                ratio * x * x * (2. - 4. / 3. * x)
            }
        };
        let area = integral(1.);
        let scale = wing.span() / (strips as f64 * rule.step_m);
        // Integrate chord squared exactly over each linearly tapered strip.
        let variance = (taper / strips as f64).powi(2) / 12.;
        for k in 0..strips {
            let t = (k as f64 + 0.5) / strips as f64;
            let chord = root + t * taper;
            let mid = (self.root_m - rule.start_m + t * sweep) / rule.step_m;
            let length = chord * self.cosine.abs() / rule.step_m;
            let front = mid - 0.5 * length;
            let first = (front as usize).min(STATIONS - 1);
            let last = ((mid + 0.5 * length) as usize).min(STATIONS - 1);
            let weight = (chord * chord + variance) * scale;
            let mut previous = 0.;
            for i in first..last {
                let x = ((i as f64 + 1. - front) / length).clamp(0., 1.);
                let next = if self.cosine < 0. {
                    area - integral(1. - x)
                } else {
                    integral(x)
                };
                rule.total[i] += weight * (next - previous);
                previous = next;
            }
            rule.total[last] += weight * (area - previous);
        }
    }
}

impl AreaRule {
    pub(crate) fn bake(parts: &[Instance]) -> Option<Self> {
        if !parts.iter().any(shaped) {
            return None;
        }
        let (mut nose, mut tail) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut weight = 0.;
        // Exclude landing gear and other radial accessories. Their frontal
        // blockage is already accounted for by the face and gear laws.
        let body = || parts.iter().filter(|v| v.part.axial() && v.wing.is_none());
        for v in body() {
            let pose = v.transform();
            let half =
                0.5 * f64::from(v.height()) * f64::from(pose.direction([0., 1., 0.])[1]).abs();
            let depth = -f64::from(pose.center()[1]);
            nose = nose.min(depth - half);
            tail = tail.max(depth + half);
            if shaped(v) {
                weight += f64::from(v.width()) * f64::from(v.height());
            }
        }
        if tail - nose < 1e-4 || weight == 0. {
            return None;
        }
        let panels = || parts.iter().filter_map(Planform::new);
        for panel in panels() {
            let (front, back) = panel.bounds();
            nose = nose.min(front);
            tail = tail.max(back);
        }
        let step = (tail - nose) / STATIONS as f64;
        let mut hull = [0.; STATIONS];
        for v in body() {
            let spec = v.hardware();
            let pose = v.transform();
            let cos = f64::from(pose.direction([0., 1., 0.])[1]);
            if cos.abs() < 0.5 {
                continue;
            }
            let depth = -f64::from(pose.center()[1]);
            let h = f64::from(v.height());
            let mut scratch = [[0.; 2]; 9];
            let contour = spec.contour(&mut scratch);
            let a = 0.5 * f64::from(spec.top_width);
            let b = 0.5 * f64::from(spec.bottom_width);
            for (i, section) in hull.iter_mut().enumerate() {
                let x = nose + (i as f64 + 0.5) * step;
                let t = (x - depth) / (cos * h) + 0.5;
                if !(0. ..1.).contains(&t) {
                    continue;
                }
                let r = if contour.is_empty() {
                    a + t * (b - a)
                } else {
                    let d = (t * h) as f32;
                    let j = contour
                        .partition_point(|p| p[0] <= d)
                        .clamp(1, contour.len() - 1);
                    let [y, r] = contour[j - 1];
                    let [z, s] = contour[j];
                    f64::from(r + (s - r) * ((d - y) / (z - y)).clamp(0., 1.))
                };
                *section += PI * r * r / cos.abs();
            }
        }
        let mut data = Self {
            start_m: nose,
            step_m: step,
            hull,
            total: hull,
            peak_m2: 0.,
            weight,
        };
        for panel in panels() {
            panel.distribute(&mut data);
        }
        // Extend the end areas only in the gradient estimate. A wing
        // overhanging the fuselage must not turn the existing nose or
        // base pressure into a second drag penalty at an open end.
        let first = hull.iter().position(|&a| a > 0.)?;
        let last = hull.iter().rposition(|&a| a > 0.)?;
        let section = |i: usize| {
            data.total[i]
                + if i < first {
                    hull[first]
                } else if i > last {
                    hull[last]
                } else {
                    0.
                }
        };
        let smooth = |i: usize| {
            (section(i.saturating_sub(1)) + 2. * section(i) + section((i + 1).min(STATIONS - 1)))
                * 0.25
        };
        let mut previous = smooth(0);
        let mut sum = 0.;
        for i in 1..STATIONS {
            let area = smooth(i);
            sum += (area - previous).powi(2);
            previous = area;
        }
        let largest = hull.into_iter().fold(0., f64::max);
        let diameter = 2. * (largest / PI).sqrt();
        if diameter > 0. {
            // Square gradient integral / beam has dimensions of area.
            // This is an empirical transonic penalty, not a shock solver.
            data.peak_m2 = (0.055 * sum / (step * diameter)).min(0.35 * largest);
        }
        Some(data)
    }

    fn share(&self, spec: &Hardware) -> f32 {
        // The shared wave multiplier peaks at 1.36. Flight evaluates
        // (base + rise * (wave - 1)) * wave at the local moving surface.
        (self.peak_m2 * f64::from(spec.width) * f64::from(spec.height)
            / (self.weight * 0.36 * 1.36)) as f32
    }
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct ProfileDrag {
    pub fore: f32,
    pub aft: f32,
    pub rise: f32,
    // Portion of the drag area on the half farther from the wind,
    // for travel nose first then tail first. End discs are separate.
    pub far: [f32; 2],
}

impl ProfileDrag {
    pub fn new(v: &Instance, spec: &Hardware, rule: Option<&AreaRule>) -> Self {
        if !shaped(v) {
            return Self::default();
        }
        let mut shape = Self {
            rise: rule.map_or(0., |r| r.share(spec)),
            ..Self::default()
        };
        shape.resize(
            spec,
            spec.top_width * 0.5,
            spec.bottom_width * 0.5,
            spec.height,
        );
        shape
    }

    pub fn resize(&mut self, spec: &Hardware, tip: f32, base: f32, h: f32) {
        if spec.skin_cd == 0. && !spec.liquid_only {
            return;
        }
        let mut fore = 0.;
        let mut aft = 0.;
        let mut far = [0.; 2];
        let mut depth = 0.;
        let mut band = |a: f32, b: f32, length: f32| {
            let start = depth;
            depth += length;
            let dr = f64::from(b - a);
            let slant2 = f64::from(length).powi(2) + dr * dr;
            if slant2 <= 0. {
                return;
            }
            let circumference = PI * f64::from(a + b);
            let skin = spec.skin_cd * circumference * slant2.sqrt();
            let annulus = circumference * dr.abs();
            let sin2 = dr * dr / slant2;
            // Compression approaches the blunt-disc limit at a steep step.
            // A receding wall has a smaller, saturating separation loss.
            let compression = annulus * (0.012 + 0.808 * sin2);
            let recovery = annulus * (0.006 + 0.4 * sin2 / (0.12 + sin2));
            let front = skin + if dr >= 0. { compression } else { recovery };
            let back = skin + if dr <= 0. { compression } else { recovery };
            fore += front;
            aft += back;
            // Both skin area and projected annulus are proportional
            // to the integral of radius over the band.
            let mid = h * 0.5;
            let share = if start >= mid {
                0.
            } else if depth <= mid || a + b == 0. {
                1.
            } else {
                let t = f64::from((mid - start) / length);
                t * (2. * f64::from(a) + dr * t) / (f64::from(a) + f64::from(b))
            };
            far[0] += front * (1. - share);
            far[1] += back * share;
        };
        if let Some(curve) = spec.nose_curve {
            let rings = Hardware::needle_shell(h, tip, base, curve);
            for pair in rings.windows(2) {
                band(pair[0][1], pair[1][1], pair[1][0] - pair[0][0]);
            }
        } else {
            band(tip, base, h);
        }
        self.fore = fore as f32;
        self.aft = aft as f32;
        self.far = far.map(|a| a as f32);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Airframe, Flow, Loads, Readings, Vec3};
    use crate::craft::Craft;
    use crate::flight::{
        Gear,
        wind::{Tunnel, Wind},
    };

    fn tunnel(text: &str) -> Tunnel {
        Tunnel::new(&Craft::decode(text).unwrap().check()).unwrap()
    }

    fn drag_area(t: &mut Tunnel, mach: f64, incidence: f64) -> f64 {
        let w = Wind {
            mach,
            incidence,
            ..Wind::default()
        };
        let r = t.sample(0, w).unwrap();
        assert!(r.watts >= 0. && r.drag > 0.);
        r.drag / r.pressure
    }

    #[test]
    fn t07_streamlined_nose_and_taper_have_a_bounded_drag_rise() {
        let mut blunt = tunnel("KSP19 0 0 ~0301a");
        let mut short = tunnel("KSP19 0 0 ~0300a[0.04:1.9:1:M:100:0]~0301a");
        let mut long = tunnel("KSP19 0 0 ~0300a[0.04:1.9:5:M:100:0]~0301a");
        let mut full = tunnel("KSP19 0 0 ~0300a[0.04:1.9:5:M:100:100]~0301a");
        for mach in [0.3, 0.65, 0.9, 1., 1.05, 1.2, 2., 5.] {
            let areas =
                [&mut blunt, &mut short, &mut long, &mut full].map(|t| drag_area(t, mach, 0.));
            eprintln!("M{mach:.2} blunt/short/long/full {areas:.4?}");
            assert!(areas[2] < 0.5 * areas[1] && areas[1] < areas[0]);
            assert!((areas[3] - areas[2]).abs() > 0.001);
        }
        let rule = long.area_rule(0).unwrap();
        let low = drag_area(&mut long, 0.3, 0.);
        let peak = drag_area(&mut long, 1.05, 0.);
        assert!((peak - (1.36 * low + rule.peak_m2)).abs() < 1e-7);
        assert!(low < drag_area(&mut long, 2., 0.) && drag_area(&mut long, 2., 0.) < peak);
        for m in [0.65, 1., 1.05, 2., 5.] {
            let a = drag_area(&mut long, m - 1e-7, 0.);
            let b = drag_area(&mut long, m + 1e-7, 0.);
            assert!((a - b).abs() < 1e-6);
        }
    }

    fn waisted(diameter: f64, sweep: i16) -> String {
        format!(
            "KSP19 0 0 ~0300a~0301a~0301a[1.9:{diameter}:1.5:F:100:0]~0301a[{diameter}:{diameter}:1:F:100:0]~0301a[{diameter}:1.9:1.5:F:100:0]~0301a 3,90,0,m2,0,0,wa[~02D3:450:400:225:{sweep}:false:28.46.48.29.12:-28.-46.-48.-29.-12]"
        )
    }

    #[test]
    fn t07_area_rule_keeps_narrow_and_overhanging_wings() {
        // Two 12 m wings. Parabolic section area = 2/3 thickness × chord.
        // On the long body the 20 cm chord falls between station centres.
        // On the short one almost the entire swept panel is past an end.
        for sweep in [-60, 0, 60] {
            let body = if sweep == 0 {
                "~0301a".repeat(12)
            } else {
                "~0301a".into()
            };
            let design =
                format!("KSP19 0 0 {body} 0,90,0,m2,0,0,wa[~02D3:1200:20:20:{sweep}:false]");
            let rule = tunnel(&design).area_rule(0).unwrap();
            let mut volume = 0.;
            let mut outside = 0.;
            for (hull, total) in rule.hull.into_iter().zip(rule.total) {
                assert!(total >= hull);
                volume += (total - hull) * rule.step_m;
                if hull == 0. {
                    outside += total * rule.step_m;
                }
            }
            let expected = 2. * 12. * (2. / 3.) * 0.2 * 0.2 * 0.2;
            eprintln!(
                "Sweep {sweep} deg volume {volume:.6} outside {outside:.6} penalty {:.6}",
                rule.peak_m2
            );
            assert!((volume - expected).abs() < 1e-8);
            if sweep != 0 {
                assert!(outside > 0.85 * expected);
                // A small volume crossing the blunt body end must not
                // create a second full-disk drag jump there.
                assert!(rule.peak_m2 > 0. && rule.peak_m2 < 0.0001);
            }
        }
    }

    #[test]
    fn t07_area_rule_uses_the_combined_wing_and_fuselage_distribution() {
        let mut plain = tunnel(&waisted(1.9, 0));
        let mut waist = tunnel(&waisted(1.45, 0));
        let base = plain.area_rule(0).unwrap();
        let fit = waist.area_rule(0).unwrap();
        let swept = tunnel(&waisted(1.9, 42)).area_rule(0).unwrap();
        assert_eq!(
            base.hull,
            tunnel(&waisted(1.9, 30)).area_rule(0).unwrap().hull
        );
        assert_ne!(base.total, swept.total);
        assert!(
            fit.total
                .iter()
                .zip(fit.hull)
                .all(|(&total, body)| total >= body)
        );
        let increment = |t: &mut Tunnel| drag_area(t, 1.05, 0.) - 1.36 * drag_area(t, 0.3, 0.);
        let a = increment(&mut plain);
        let b = increment(&mut waist);
        eprintln!(
            "Peak wave m² straight {:.4} waisted {:.4} swept {:.4} / increments {a:.4} {b:.4}",
            base.peak_m2, fit.peak_m2, swept.peak_m2
        );
        assert!(fit.peak_m2 < 0.8 * base.peak_m2);
        assert!((a - b - (base.peak_m2 - fit.peak_m2)).abs() < 1e-6);
        let straight = [0.3, 1.05, 2.].map(|m| drag_area(&mut plain, m, 0.));
        let pinched = [0.3, 1.05, 2.].map(|m| drag_area(&mut waist, m, 0.));
        eprintln!("D/q at M0.3, 1.05 and 2: straight {straight:.4?}, waist {pinched:.4?}");
        assert!(pinched[0] > straight[0] && pinched[1] < straight[1]);
        assert!(tunnel("KSP7 0 Ba").area_rule(0).is_none());
    }

    #[test]
    fn t07_profile_pressure_is_passive_and_flex_opens_only_the_socket() {
        let craft =
            Craft::decode("KSP19 0 0 ~0300a~0301a[1.9:1.25:4:F:155:0]~0301a[1.25:1.9:3:F:85:0]")
                .unwrap();
        let report = craft.check();
        let mut frame = Airframe::new(&report);
        let props = frame.moments(0, [0.; 3].into_iter());
        let sealed = frame.stacks[0].sites[2];
        assert!((sealed.fore - f64::from(sealed.profile.fore)).abs() < 1e-8);
        for dx in [0., 0.4, 0.] {
            frame.reposition(0, 2, sealed.center + Vec3::X * dx, Vec3::Y, Vec3::X);
            frame.refresh_exposure(0);
            let stack = &frame.stacks[0];
            assert_eq!(!stack.shoulders.is_empty(), dx > 0.);
            assert!((stack.sites[2].fore - sealed.fore).abs() < 1e-8);
            for omega in [Vec3::ZERO, Vec3::new(1.5, -2., 3.)] {
                for u in [-1500., -315., 0., 180., 300., 315., 540., 1500.] {
                    let velocity = Vec3::new(20., u, -3.);
                    let flow = Flow {
                        density: 1.225,
                        inverse_sound: 1. / 300.,
                        velocity,
                        omega,
                        fins: Vec3::ZERO.into(),
                    };
                    let mut sites = [Loads::default(); 3];
                    let mut watts = [0.; 3];
                    let loads = frame.loads(
                        props,
                        Gear::Stowed,
                        flow,
                        Some(Readings {
                            sites: &mut sites,
                            watts: &mut watts,
                            stalled: &mut 0,
                            entry: None,
                        }),
                    );
                    let power = -loads.force.dot(velocity) - loads.torque.dot(omega);
                    assert!(watts.iter().all(|&w| w >= 0.));
                    assert!((power - watts.iter().sum::<f64>()).abs() < 1e-9 * power.max(1.));
                    let speed = velocity.len() + omega.len() * 15.;
                    assert!(loads.force.len() <= frame.pressure_bound(props) * speed * speed);
                }
            }
        }
    }
}
