//! Closed-loop pilot for ascent, injection, and landing. Acts only on vehicle controls.
use super::*;

/// At this epoch the first launch window is about 12 minutes into the parking orbit.
pub(super) const PHASE: f64 = 3.37;
const PARK: f64 = EARTH_RADIUS + 185_000.;
const APOAPSIS: f64 = MOON_ORBIT + 20_000_000.;

#[derive(Default, Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Guidance {
    phase: Phase,
}

#[derive(Default, Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
enum Phase {
    #[default]
    Ascent,
    Parking,
    Injection,
    Transfer,
    Target,
    Approach,
    Descent,
    Final(Vec3), // touchdown direction in rotating lunar axes
}

impl Flight {
    pub(super) fn guided_label(&self) -> &'static str {
        match self.guide.phase {
            Phase::Ascent => "Ascent",
            Phase::Parking => "Parking orbit",
            Phase::Injection => "Transfer burn",
            Phase::Transfer => "Transfer coast",
            Phase::Target => "Targeting Moon",
            Phase::Approach => "Lunar approach",
            Phase::Descent => "Braking",
            Phase::Final(_) => "Final descent",
        }
    }

    /// Start sampling at control cadence before the transfer window. At
    /// maximum warp a single display interval could hide most of the burn.
    pub(super) fn near_burn(&self) -> bool {
        match self.guide.phase {
            Phase::Parking => (2.0..2.18).contains(&self.lunar_lead()),
            Phase::Transfer => {
                self.body == Body::Moon
                || self.arc().gap(Shell::Sphere(Body::Moon)) < 20_000.
                // Keep resolving the separation until the lander and its
                // carrier clear one another's swept bounding volumes.
                || self.debris.iter().any(|d| {
                    let gap = d.pos - self.pos;
                    gap.dot(gap) < (d.radius() + f64::from(self.display_group().size.height())).powi(2)
                })
            }
            Phase::Approach => self.altitude() < 1_200_000.,
            _ => true,
        }
    }
    fn lunar_lead(&self) -> f64 {
        let moon = moon_pos(self.time);
        moon.dot(self.pos.clockwise()).atan2(moon.dot(self.pos))
    }

    pub(super) fn guide(&mut self) {
        // On the pad an empty event waits for the next manual activation.
        // Preserve launch throttle so the first powered row can lift off.
        if self.stages.last().unwrap().available_thrust() == 0. && self.grounded() {
            self.autopilot = false;
            return;
        }
        self.throttle = 0.;
        // Additional ignition or empty rows can share a spent supply.
        while self.stages.last().unwrap().fuel <= 0.
            || self.layout.routing.spent(self.stages.len() - 1)
        {
            if !self.separate() {
                self.autopilot = false;
                return;
            }
        }
        let mass = self.mass();
        let stage = self.stages.last().unwrap();
        let available = stage.available_thrust() * stage.axis.y / mass;
        if available <= 0. {
            self.autopilot = false;
            return;
        }
        let solid = stage.solid_vertical / mass;
        let limit = available.min(46.); // Leave headroom under the structural load limit.
        let acceleration = match self.body {
            Body::Earth => self.departure(mass, limit),
            Body::Moon => self.landing(),
            _ => {
                self.autopilot = false;
                return;
            }
        };
        let demand = acceleration.len();
        if demand > 0. {
            let ascending = matches!(self.guide.phase, Phase::Ascent);
            let nose = self.direction();
            let swivel = nose.cross(acceleration);
            let max_error = 0.005;
            if ascending
                && swivel.len() > 1e-10
                && nose.dot(acceleration) < demand * f64::cos(max_error)
            {
                self.point_to(nose.rotated(swivel.normalized(), max_error));
            } else {
                self.point_to(acceleration);
            }
            // Let the vehicle slew before using a precision burn. Atmospheric
            // ascent keeps thrust while pitching over against air loads.
            let alignment = self.direction().dot(acceleration) / demand;
            if ascending || alignment > 0.998 {
                // Lit solids cannot be throttled. Command only the portion
                // of the requested acceleration left for liquid motors.
                if available > solid {
                    self.throttle =
                        ((demand.min(limit) - solid) / (available - solid)).clamp(0., 1.);
                }
            }
        }
    }

    fn departure(&mut self, mass: f64, limit: f64) -> Vec3 {
        use Phase::*;
        if matches!(self.guide.phase, Transfer) {
            return Vec3::ZERO;
        }
        let r = self.pos.len();
        let up = self.pos * (1. / r);
        let east = up.cross(Vec3::Z).normalized();
        let vr = self.vel.dot(up);
        let ve = self.vel.dot(east);
        if matches!(self.guide.phase, Parking) {
            // Lead includes the Moon's motion during the coast and the
            // finite duration of the S-IVB burn from low Earth orbit.
            let lead = self.lunar_lead();
            if (2.1..2.18).contains(&lead) {
                self.point_to(east);
            }
            if (2.0..=2.1).contains(&lead) {
                self.guide.phase = Injection;
            }
        }
        match self.guide.phase {
            Ascent => {
                // A little residual climb is harmless in the parking orbit.
                // Once prograde speed is met, waiting for a simultaneous
                // radial zero can demand an impossible instant reversal.
                // At 185 km these tolerances keep periapsis above 180 km.
                let error = ve - (EARTH_MU / r).sqrt();
                if (r - PARK).abs() < 100. && vr.abs() < 3. && (-0.5..=5.).contains(&error) {
                    self.guide.phase = Parking;
                    return Vec3::ZERO;
                }
                let aero = self.attitude.aero_force * (1. / mass);
                let (radial, forward) = ascent(r, vr, ve, aero.dot(up), aero.dot(east), limit);
                let cross_track = self.vel - up * vr - east * ve;
                up * radial + east * forward - cross_track * 0.2
            }
            Injection => {
                // Match specific energy at the current point and at apoapsis.
                // Conservation of angular momentum gives v_apo = v_t * r / r_apo.
                let target_sq = (2. * EARTH_MU * (1. / r - 1. / APOAPSIS) - vr * vr)
                    / (1. - (r / APOAPSIS).powi(2));
                let delta_v = target_sq.max(0.).sqrt() - ve;
                if delta_v < 0.04 {
                    self.guide.phase = Transfer;
                    if self.stages.len() > 1 {
                        self.separate();
                    }
                    return Vec3::ZERO;
                }
                east * (2. * delta_v)
            }
            _ => Vec3::ZERO,
        }
    }

    fn landing(&mut self) -> Vec3 {
        use Phase::*;
        let local = self.arc().local;
        let r = local.r.len();
        let h = self.altitude();
        let up = local.r * (1. / r);
        let vr = local.v.dot(up);
        let lateral = local.v - up * vr;
        if h < 1500. && self.gear == Gear::Stowed {
            self.toggle_gear();
        }

        // Cancel the miss distance at SOI entry while the correction is cheap.
        // If control resumes close to the ground go straight to final braking.
        if !matches!(self.guide.phase, Approach | Descent | Final(_)) {
            if h > 100_000. && (lateral.len() > 0.25 || vr > -389.) {
                self.guide.phase = Target;
                return (up * (-390. - vr).min(0.) - lateral) * 0.4;
            }
            self.guide.phase = Approach;
        }

        // Integrate the desired net braking acceleration over remaining distance.
        // A 50 m/s buffer covers the last unpowered step before braking.
        let speed =
            (0.35_f64.powi(2) + 2. * (0.9 * h.min(4000.) + 3.5 * (h - 4000.).max(0.))).sqrt();
        if matches!(self.guide.phase, Approach) && vr > -speed + 50. {
            if h < 1_200_000. {
                self.point_to(up);
            }
            return Vec3::ZERO;
        }
        if !matches!(self.guide.phase, Final(_)) {
            self.guide.phase = if h > 10_000. {
                Descent
            } else {
                Final(self.landing_site(up))
            };
        }
        let braking = if h > 4000. { 3.5 } else { 0.9 };
        let radial = MOON_MU / (r * r)
            - lateral.dot(lateral) / r
            - braking * vr / speed
            - 0.45 * (speed + vr);
        let surface = Body::Moon.surface_velocity(local.r);
        let (drift, gain) = match self.guide.phase {
            Final(site) => {
                let target = Body::Moon.rotation().carry(site, self.time);
                let offset = (target - up * target.dot(up)) * r;
                // Approach the rotating target over the last ~90 seconds.
                // Settle vertically before contact, even after a late takeover.
                let gain = (13. / offset.len().max(1.)).min(0.06) * (h / 20.).min(1.);
                (offset * gain, 0.2)
            }
            _ => (Vec3::ZERO, 0.5),
        };
        let correction = (surface + drift - lateral) * gain + (surface + lateral) * (vr / r);
        up * radial.max(0.) + correction
    }

    /// Survey a spiral of reachable landing sites. Score the height range
    /// under the feet, including the centre to reject small crater rims.
    fn landing_site(&self, up: Vec3) -> Vec3 {
        let body = Body::Moon;
        let fixed = body.rotation().carry(up, -self.time);
        let north = if fixed.z.abs() > 0.9 {
            Vec3::Y
        } else {
            Vec3::Z
        };
        let x = fixed.cross(north).normalized();
        let y = fixed.cross(x);
        let direction = |angle: f64| x * angle.cos() + y * angle.sin();
        let reach = self
            .display_group()
            .instances
            .iter()
            .filter(|v| v.part.gear())
            .map(|v| {
                let gear = gear::Linkage::for_part(v.part);
                f64::from(v.x.hypot(v.z))
                    + gear.place(Gear::Deployed.pose()).radius
                    + gear.sole_radius
            })
            .fold(2., f64::max);
        let mut best = (f64::INFINITY, fixed);
        for i in 0..160 {
            let distance = 4. * f64::from(i);
            let offset = direction(f64::from(i) * 2.399_963_229_728_653) * distance;
            let center = fixed * body.radius() + offset;
            let unit = center.normalized();
            let height = |p| self.terrain.fixed_levels(body, p).height;
            let mut low = height(unit);
            let mut high = low;
            for j in 0..8 {
                let p = center + direction(f64::from(j) * std::f64::consts::FRAC_PI_4) * reach;
                let h = height(p.normalized());
                low = low.min(h);
                high = high.max(h);
            }
            let cost = high - low + distance * 0.000028;
            if cost < best.0 {
                best = (cost, unit);
            }
        }
        best.1
    }
}

/// Accelerate outward, then gradually trade radial speed for orbital speed.
/// The last 45 km ease the desired deceleration to zero as the orbit circularizes.
fn ascent(r: f64, vr: f64, ve: f64, air_radial: f64, air_forward: f64, limit: f64) -> (f64, f64) {
    const BRAKE: f64 = 4.2;
    const TAPER: f64 = 45_000.;
    const CLIMB: f64 = 1050.;
    let h = (r - EARTH_RADIUS).max(0.);
    if h < 75_000. {
        let pitch = ((h - 500.).max(0.) / 18900.).atan();
        return (limit * pitch.cos(), limit * pitch.sin());
    }
    let g = EARTH_MU / (r * r);
    let d = PARK - r;
    let brake = BRAKE * (d / TAPER).clamp(0., 1.).sqrt();
    let speed_sq = if d > TAPER {
        2. * BRAKE * (d - TAPER / 3.)
    } else {
        4. / 3. * brake * d.max(0.)
    };
    let target = speed_sq.sqrt().min(CLIMB);
    let (climb, slope) = if target >= 0.35 * d {
        (0.35 * d, 0.35)
    } else if target == CLIMB {
        (CLIMB, 0.)
    } else {
        (target, brake / target)
    };
    // The long upper stage can only slew at about a degree per second.
    // Allow time for that turn before commanding a second climb correction.
    // Recover tight radial tracking as thrust authority rises near orbit.
    let gain = 0.025 + 0.225 * (1. - d / 20_000.).clamp(0., 1.);
    let radial =
        (g - ve * ve / r - air_radial - slope * vr + gain * (climb - vr)).clamp(-limit, limit);
    // Target angular momentum at the start of the taper. During the taper
    // solve g - v²/r = brake and differentiate to get the required thrust.
    let (speed, feed_forward) = if d > TAPER {
        let edge = PARK - TAPER;
        (((EARTH_MU / edge - BRAKE * edge).sqrt() * edge / r), 0.)
    } else {
        let speed = ((g - brake) * r).sqrt();
        let gradient = (r * brake / (2. * d.max(0.01)) - g - brake) / (2. * speed);
        (speed, (gradient + speed / r) * vr)
    };
    let forward = 0.2 * (speed - ve) + feed_forward - air_forward;
    let budget = (limit * limit - radial * radial).max(0.).sqrt();
    (radial, forward.min(h / 400.).clamp(-budget, budget))
}

#[cfg(test)]
#[test]
#[ignore = "24 full-scale guided lunar flights"]
fn fractional_cutoffs_reach_the_moon() {
    let craft = Craft::lunar();
    for i in 0..24 {
        let mut f = Flight::try_new(&craft).unwrap();
        f.set_autopilot(true);
        f.launch();
        // Split the last minute of ascent between control ticks. The
        // navigation loop must tolerate fractional render-frame advances.
        for t in [
            45.25,
            540.375,
            554.125 + f64::from(i) * 0.00321,
            720.,
            1900.,
        ] {
            f.step_to(t);
        }
        assert_eq!(f.guidance(), "Transfer coast", "run {i}");
        f.step_to(525000.);
        assert_eq!((f.body, f.status), (Body::Moon, Status::Landed), "run {i}");
        assert!(f.touchdown_speed < 2. && f.fuel_fraction() > 0., "run {i}");
    }
}
