//! Closed-loop pilot for ascent, injection, and landing. Acts only on vehicle controls.
use super::*;

/// At this epoch the first launch window is about 12 minutes into the parking orbit.
pub(super) const PHASE: f64 = 5.2;
const PARK: f64 = EARTH_RADIUS + 90_000.;
const APOAPSIS: f64 = MOON_ORBIT + 400_000.;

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
            Phase::Descent if self.altitude() > 4000. => "Braking",
            Phase::Descent => "Final descent",
        }
    }

    /// Start sampling at control cadence before the transfer window. At
    /// maximum warp a single display interval could hide most of the burn.
    pub(super) fn near_burn(&self) -> bool {
        match self.guide.phase {
            Phase::Parking => (2.0..2.18).contains(&self.lunar_lead()),
            Phase::Transfer => {
                self.body == Body::Moon || self.arc().gap(Shell::Sphere(Body::Moon)) < 20_000.
            }
            Phase::Approach => self.altitude() < 130_000.,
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
            self.point_to(acceleration);
            // Let the vehicle slew before using a precision burn. Atmospheric
            // ascent keeps thrust while pitching over against air loads.
            let alignment = self.direction().dot(acceleration) / demand;
            if matches!(self.guide.phase, Phase::Ascent) || alignment > 0.998 {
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
            // At the intersection with Moon's orbital radius, true anomaly is
            // 3.053 rad and Moon will have moved 0.985 rad. Start the finite
            // burn another 0.032 rad early to center it on that window.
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
                if (r - PARK).abs() < 10.
                    && vr.abs() < 0.5
                    && (ve - (EARTH_MU / r).sqrt()).abs() < 0.5
                {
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
        if !matches!(self.guide.phase, Approach | Descent) {
            if h > 100_000. && (lateral.len() > 0.25 || vr > -389.) {
                self.guide.phase = Target;
                return (up * (-390. - vr).min(0.) - lateral) * 0.4;
            }
            self.guide.phase = Approach;
        }

        // Integrate the desired net braking acceleration over remaining distance.
        // A 50 m/s buffer covers the last unpowered step before braking.
        let speed = (1.5_f64.powi(2) + 2. * (0.9 * h.min(4000.) + 8. * (h - 4000.).max(0.))).sqrt();
        if matches!(self.guide.phase, Approach) && vr > -speed + 50. {
            if h < 130_000. {
                self.point_to(up);
            }
            return Vec3::ZERO;
        }
        self.guide.phase = Descent;
        let braking = if h > 4000. { 8. } else { 0.9 };
        let radial = MOON_MU / (r * r)
            - lateral.dot(lateral) / r
            - braking * vr / speed
            - 0.45 * (speed + vr);
        let surface = Body::Moon.surface_velocity(local.r);
        let correction = (surface - lateral) * 0.5 + (surface + lateral) * (vr / r);
        up * radial.max(0.) + correction
    }
}

/// Accelerate outward, then gradually trade radial speed for orbital speed.
/// The last 20 km ease the desired deceleration to zero as the orbit circularizes.
fn ascent(r: f64, vr: f64, ve: f64, air_radial: f64, air_forward: f64, limit: f64) -> (f64, f64) {
    const BRAKE: f64 = 5.;
    const TAPER: f64 = 20_000.;
    const CLIMB: f64 = 715.;
    let h = (r - EARTH_RADIUS).max(0.);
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
    let radial =
        (g - ve * ve / r - air_radial - slope * vr + 0.25 * (climb - vr)).clamp(-limit, limit);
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
