//! Bounds for the five sample paths used by the ground contact solver.
use super::{Body, Profile, Terrain, Vec3, smooth};

impl Terrain {
    // The grid reserves space for future trough extensions. Its steepest
    // cut need not intersect any of the five paths used for clearance.
    // Travel is measured on the reference sphere in the rotating frame.
    pub(crate) fn sweep_slope(&self, body: Body, fixed: Vec3, travel: f64) -> f64 {
        if self.0.is_none() {
            return 0.;
        }
        let radius = body.radius();
        let p = fixed * radius;
        let reach = travel + 2.;
        // At a pole the tangent basis can switch. Keep the enclosing
        // ball there. Even on Deimos a projected 1 m offset is < 2 m.
        let stencil = (fixed.z.abs() + travel / radius < 0.89).then(|| {
            let east = fixed.clockwise().normalized();
            let north = fixed.cross(east);
            let (low, high) = body.terrain_bounds();
            // The real offsets start at the local floor. Bound the
            // change in projected length over its entire height range.
            // Away from the pole the tangent axes turn by at most
            // 4 radians per radian of surface travel.
            let margin = (-low).max(high) / (radius + low);
            let span = travel * (1. + 8. / radius) + margin + 1e-6;
            let offsets =
                [p + east, p - east, p + north, p - north].map(|q| q.normalized() * radius);
            (offsets, span)
        });
        self.grid_slope(body, fixed, reach, |bucket, cuts| {
            let mut sum = 0.;
            let mut trough = 0_f64;
            for id in bucket.candidates(p, reach) {
                let cut = cuts[id as usize];
                if !cut.may_reach(p, reach) {
                    continue;
                }
                let extent = cut.extent();
                let d2 = cut.distance2(p);
                if d2 > (extent + reach).powi(2) {
                    continue;
                }
                if let Some((offsets, span)) = &stencil
                    && d2 > (extent + travel + 1e-6).powi(2)
                    && offsets
                        .iter()
                        .all(|&q| cut.distance2(q) > (extent + span).powi(2))
                {
                    continue;
                }
                if matches!(cut.profile, Profile::Trough(_)) {
                    trough = trough.max(cut.slope());
                    if trough == bucket.trough_slope && sum == bucket.slope {
                        return sum + trough;
                    }
                } else {
                    sum += cut.slope();
                }
            }
            sum + trough
        })
    }

    // Once a search interval is short, smooth relief admits a quadratic
    // chord bound even *inside* a cut. Keep the original rate across
    // possible switches of the normal basis, floor clamp or waterline.
    pub(crate) fn sweep_bend(
        &self,
        body: Body,
        fixed: Vec3,
        travel: f64,
        grade: f64,
        solid: bool,
    ) -> Option<f64> {
        if travel > 0.5 || fixed.z.abs() > 0.89 {
            return None;
        }
        let r = body.radius();
        let p = fixed * r;
        let (low, high) = body.terrain_bounds();
        let levels = self.fixed_levels(body, fixed);
        let h = levels.floor;
        // The natural floor and the edited result are clamped separately.
        let base = Terrain::default().fixed_levels(body, fixed).floor;
        let margin = grade * (travel + 2.);
        if h.min(base) - low <= margin || high - h.max(base) <= margin {
            return None;
        }
        let water_margin = grade * travel + 1e-6;
        if !solid && levels.height > h && h < -water_margin {
            // Water entry uses the level surface throughout this chord.
            return Some(0.);
        }
        let water = !solid && body.has_ocean() && h.abs() <= water_margin;
        let apron = body == Body::Earth && (p - Vec3::Y * r).len() + travel < super::APRON;
        if water && !apron {
            return None;
        }
        let east = fixed.clockwise().normalized();
        let north = fixed.cross(east);
        let floor = fixed * (r + h);
        let probes = [
            floor,
            floor + east,
            floor - east,
            floor + north,
            floor - north,
        ]
        .map(|q| q.normalized() * r);
        // In addition to basis transport, the variation of h changes
        // the projected offsets by at most R |dh| / (R + low)^2.
        let span = travel * (1. + 8. / r + r * grade / (r + low).powi(2)) + 1e-6;
        let bend = self.grid_slope(body, fixed, travel + 2., |bucket, cuts| {
            let mut bed = [Maximum::default(); 5];
            let mut lip = [Maximum::default(); 5];
            let mut sum = 0.;
            let mut trough = 0_f64;
            // Cover the offset probes and their projected travel.
            for id in bucket.candidates(p, span + 2.) {
                let cut = cuts[id as usize];
                if !cut.may_reach(p, travel + 2.) {
                    continue;
                }
                let width = cut.radius;
                let k = cut.depth / width.powi(2);
                for (i, &probe) in probes.iter().enumerate() {
                    let d2 = cut.distance2(probe);
                    if d2 > (cut.extent() + span).powi(2) {
                        continue;
                    }
                    if i == 0 && water && cut.flooded {
                        // On the apron the unedited floor is exactly zero.
                        // An outer bank or rim can only raise it. Retain
                        // the rate bound if any depression can reach it.
                        let bed = match cut.profile {
                            Profile::Manual | Profile::Impact => width,
                            Profile::Trough(_) => 0.75 * width,
                        };
                        if d2 <= (bed + span).powi(2) {
                            return f64::INFINITY;
                        }
                    }
                    // Bounds on the radial and tangential second derivatives.
                    // For cubic smoothstep |s''| <= 6. Manual cuts use
                    // squared distance, the rim's narrowest band is 0.32R.
                    match cut.profile {
                        Profile::Manual => {
                            sum += 48. * k;
                            break;
                        }
                        Profile::Impact => {
                            sum += 25. * k;
                            break;
                        }
                        Profile::Trough(_) => {
                            let d = d2.sqrt();
                            let close = (d - span).max(0.) / width;
                            let far = (d + span) / width;
                            // Both profiles decrease with distance. Maxima
                            // are taken separately for the bed and the lip.
                            bed[i].add(close, far, cut.depth, 0., 0.75);
                            lip[i].add(close, far, cut.depth, 0.6, 1.);
                            trough = trough.max(16. * k);
                        }
                    }
                }
            }
            if bed.iter().chain(&lip).all(Maximum::stable) {
                sum + trough
            } else {
                f64::INFINITY
            }
        });
        bend.is_finite().then_some(bend)
    }
}

// The maximum of two smooth strokes may have a corner. One stroke
// must dominate every competitor throughout the sample's whole path.
#[derive(Default, Clone, Copy)]
struct Maximum {
    lower: f64,
    upper: f64,
    runner_up: f64,
}

impl Maximum {
    fn add(&mut self, close: f64, far: f64, depth: f64, from: f64, to: f64) {
        let upper = depth * (1. - smooth(from, to, close));
        if upper > self.upper {
            self.runner_up = self.upper;
            self.upper = upper;
            self.lower = depth * (1. - smooth(from, to, far));
        } else {
            self.runner_up = self.runner_up.max(upper);
        }
    }

    fn stable(&self) -> bool {
        self.lower >= self.runner_up
    }
}
