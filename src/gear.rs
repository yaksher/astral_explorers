//! The four feet sweep arcs about fixed hinges. A parallelogram
//! keeps each sole parallel to the mounting ring. The renderer and
//! the two collision paths consume the same linkage coordinates.

use super::{PartPose, Vec3};
#[path = "wheel_fold.rs"]
pub(crate) mod wheel;
pub use wheel::{FOLD_ANGLE, WheelLink};

#[path = "flight/gear_groups.rs"]
mod groups;
pub(crate) use groups::GearGroups;
pub use groups::GearView;

#[path = "gear_sweep.rs"]
mod sweep;
pub use sweep::{Clearance, GearFootprint, Travel};

pub(super) fn clear_phase(hull: &super::contact::Hull) -> f64 {
    sweep::trace(hull).until() / SECONDS
}

/// Physical position, including a stalled actuator between end stops.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Gear {
    Missing,
    Stowed,
    Deployed,
    Travel(Stroke),
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Stroke {
    phase: f64,
    drive: Drive,
    // Last accepted speed as a fraction of unloaded speed. The brake
    // can hold a stopped leg while the motor still requests motion.
    speed: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
enum Drive {
    /// First allowed stop, in elapsed fractions of a free stroke.
    Extend(f64),
    Retract(f64),
    Blocked {
        extending: bool,
    },
    Jammed,
}

/// Dimensions are relative to the top face of a gear ring. Depth
/// increases down the stack. The hinge depth makes both endpoints
/// equidistant from the bearing. The pins and feet keep the same
/// stroke relative to the 1.25 m ring from stowed to deployed.
pub const HINGE_RADIUS: f64 = 0.735;
pub const HINGE_DEPTH: f64 = 0.10363756613756622;
pub const FOLDED_RADIUS: f64 = HINGE_RADIUS + 0.05;
pub const FOLDED_DEPTH: f64 = -1.41;
pub const DEPLOYED_RADIUS: f64 = HINGE_RADIUS + 0.74;
pub const DEPLOYED_DEPTH: f64 = 1.425;
/// Half extents along the leg radius, stack axis and tangent.
pub(super) const SOLE_RADIUS: f64 = 0.115;
pub(super) const SOLE_HEIGHT: f64 = 0.03;
pub(super) const SOLE_WIDTH: f64 = 0.14;
pub(super) const SOLE_DROP: f64 = 0.04;
pub const FOOT_DEPTH: f64 = DEPLOYED_DEPTH + SOLE_DROP + SOLE_HEIGHT;
pub(super) const ARC: f64 = 2.5980619943843464;
/// Unloaded travel time in either direction.
pub const SECONDS: f64 = 2.4;

// The 1.515 m pin path and the strut corners fit inside 1.55 m.
// Peak angular speed is 1.625 rad/s and acceleration is 2.71 rad/s².
// The parallelogram translates the sole without turning it.
pub(super) const LINK_SPEED: f64 = 2.55;
pub(super) const LINK_ACCELERATION: f64 = 8.5;
/// Bounds the complete linkage about the ring centre at any angle.
/// Ring centre to bearing 0.739 m, link 1.515 m, sole corner 0.195 m.
pub const SWING_RADIUS: f64 = 2.46;
// Total driving torque of a four-foot ring. A loaded brake can hold
// more than this, and impact damage can still crush the hardware.
pub(super) const TORQUE: f64 = 220_000.;

/// One common actuator angle, with a separate reach and pad size for
/// each landing assembly. The two large footprints are from catalogue
/// records 37 and 38. Hinge position and the stowed geometry are estimates.
#[derive(Clone, Copy, Debug)]
pub struct Linkage {
    pub hinge: f64,
    pub scale: f64,
    pub sole_radius: f64,
    pub sole_width: f64,
    pub swing_radius: f64,
}

impl Linkage {
    pub fn for_part(part: crate::craft::Part) -> Self {
        use crate::craft::Part;
        if part.retractable_wheel() {
            let spec = part.spec();
            let wheel = WheelLink::new(spec);
            // Enclose the entire sweep about the module centre. Both the
            // peak rate and angular acceleration are below the leg's. Scale
            // its point-motion bounds by the farthest corner from the pin.
            let reach = (wheel.depth + wheel.inset).hypot(0.5 * f64::from(spec.width));
            return Self {
                scale: (reach / 1.515).max(1.),
                swing_radius: wheel.offset() + reach,
                ..Self::for_part(Part::Gear)
            };
        }
        let (hinge, radius, sole) = match part {
            Part::SurveyorLandingGear => (0.765, 1.98, 0.15),
            Part::EagleLandingGear => (2.515, 4.2563, 0.4572),
            _ => {
                return Self {
                    hinge: HINGE_RADIUS,
                    scale: 1.,
                    sole_radius: SOLE_RADIUS,
                    sole_width: SOLE_WIDTH,
                    swing_radius: SWING_RADIUS,
                };
            }
        };
        let scale = (radius - hinge) / (DEPLOYED_RADIUS - HINGE_RADIUS);
        // The sweep encloses the ring centre, the hinge plane offset,
        // the full ankle arc and the most distant shoe corner.
        let swing_radius =
            hinge + 0.08 + 1.515 * scale + (2. * sole * sole + 0.07_f64.powi(2)).sqrt();
        Self {
            hinge,
            scale,
            sole_radius: sole,
            sole_width: sole,
            swing_radius,
        }
    }

    pub fn place(self, pose: LegPose) -> LegPose {
        if self.scale == 1. {
            return pose;
        }
        LegPose {
            radius: self.hinge + (pose.radius - HINGE_RADIUS) * self.scale,
            depth: HINGE_DEPTH + (pose.depth - HINGE_DEPTH) * self.scale,
            radial_speed: pose.radial_speed * self.scale,
            descent: pose.descent * self.scale,
            ..pose
        }
    }

    /// Approximate Cd × projected area of four exposed struts and pads.
    /// Preserve the measured-in-game reference for the trainer.
    pub(crate) fn drag_area(self) -> f64 {
        if self.scale == 1. {
            return 1.25;
        }
        // Projected link width is fixed. Round pads grow in both axes.
        self.scale + 4. * std::f64::consts::PI * self.sole_radius.powi(2)
    }

    pub fn foot_depth(self) -> f64 {
        self.place(Gear::Deployed.pose()).depth + SOLE_DROP + SOLE_HEIGHT
    }

    pub(super) fn inward_extent(self) -> f64 {
        // The outer strut has a 4 cm half thickness. Clearance pruning
        // must cover it as well as the stowed inner edge of the shoe.
        (self.hinge - 0.04).min(self.place(Gear::Stowed.pose()).radius - self.sole_radius)
    }
}

/// Axial and radial motion of the ankle pin. All four feet on a ring
/// have the same position and speed in their own hinge plane.
#[derive(Clone, Copy, Debug)]
pub struct LegPose {
    pub radius: f64,
    pub depth: f64,
    pub sin: f64,
    pub cos: f64,
    pub(super) radial_speed: f64,
    pub(super) descent: f64,
    pub(super) rate: f64,
    pub(super) wheel_angle: f64,
    pub(super) wheel_rate: f64,
}

impl Gear {
    /// For a uniform stroke the rest layout has a cached deployment limit.
    pub(super) fn fit(self, hull: &super::contact::Hull, rig: &[super::PartPose]) -> Self {
        self.fit_to(|phase, extending| {
            if !rig.is_empty() {
                sweep::stop(hull, rig, phase, extending, None)
            } else if extending {
                hull.gear_stop()
            } else {
                0.
            }
        })
    }

    pub(super) fn fit_group(
        self,
        hull: &super::contact::Hull,
        rig: &[super::PartPose],
        slots: &[usize],
        gears: GearView<'_>,
    ) -> Self {
        self.fit_to(|phase, extending| {
            sweep::stop(hull, rig, phase, extending, Some((slots, gears)))
        })
    }

    // A split may free the feet on either new body while the motor is
    // still switched on. Never move backwards to a closer stop.
    fn fit_to(self, limit: impl FnOnce(f64, bool) -> f64) -> Self {
        let Self::Travel(mut s) = self else {
            return self;
        };
        if s.drive == Drive::Jammed {
            return self;
        }
        let extending = self.extending();
        let stop = limit(s.phase, extending);
        if (extending && stop <= s.phase) || (!extending && stop >= s.phase) {
            s.drive = Drive::Blocked { extending };
            s.speed = 0.;
        } else {
            if self.blocked() {
                s.speed = 1.;
            }
            s.drive = if extending {
                Drive::Extend(stop)
            } else {
                Drive::Retract(stop)
            };
        }
        Self::Travel(s)
    }

    /// A hard obstruction can stop nonzero motion inside an accepted
    /// interval. The normal end stops already ease to zero speed.
    pub(super) fn obstruction_time(self) -> f64 {
        if let Self::Travel(Stroke {
            phase,
            drive: Drive::Extend(stop) | Drive::Retract(stop),
            speed,
        }) = self
            && stop > 0.
            && stop < 1.
            && speed > 0.
        {
            (stop - phase).abs() * SECONDS / speed
        } else {
            f64::INFINITY
        }
    }

    pub fn blocked(self) -> bool {
        matches!(self, Self::Travel(s) if matches!(s.drive, Drive::Blocked { .. }))
    }

    pub(super) fn jammed(self) -> bool {
        matches!(self, Self::Travel(s) if s.drive == Drive::Jammed)
    }

    pub(super) fn requested(self) -> bool {
        matches!(self, Self::Travel(s) if matches!(s.drive, Drive::Extend(_) | Drive::Retract(_)))
    }

    pub fn moving(self) -> bool {
        self.requested() && matches!(self, Self::Travel(s) if s.speed > 0.)
    }

    pub fn stalled(self) -> bool {
        self.requested() && matches!(self, Self::Travel(s) if s.speed == 0.)
    }

    pub(super) fn with_speed(self, speed: f64) -> Self {
        debug_assert!((0.0..=1.0).contains(&speed));
        if let Self::Travel(s) = self
            && self.requested()
        {
            Self::Travel(Stroke { speed, ..s })
        } else {
            self
        }
    }

    /// Limit downward acceleration to a fraction of local gravity.
    /// A foot cannot pull on the ground to start lowering the ship
    /// or to stop it at full extension. The last few microns engage
    /// the stop inside the contact skin.
    pub(super) fn loaded(self, gravity: f64, scale: f64) -> Self {
        if !self.moving() {
            return self;
        }
        let p = self.pose();
        let travel = (DEPLOYED_DEPTH - p.depth).max(0.) * scale;
        let limit = if self.extending() {
            1.25_f64.min((1.2 * gravity * travel).sqrt())
        } else {
            0.75_f64.min((gravity * travel).sqrt())
        };
        self.with_speed((limit / (p.descent.abs() * scale).max(1e-12)).clamp(0.01, 1.))
    }

    pub(super) fn under_load(self) -> bool {
        self.requested() && matches!(self, Self::Travel(s) if s.speed < 1.)
    }

    pub(super) fn reduced(self, fraction: f64) -> Self {
        if let Self::Travel(s) = self {
            self.with_speed(s.speed * fraction)
        } else {
            self
        }
    }

    pub fn extending(self) -> bool {
        matches!(
            self,
            Self::Deployed
                | Self::Travel(Stroke {
                    drive: Drive::Extend(_) | Drive::Blocked { extending: true },
                    ..
                })
        )
    }

    pub fn fraction(self) -> f64 {
        match self {
            Self::Missing | Self::Stowed => 0.,
            Self::Deployed => 1.,
            Self::Travel(s) => s.phase * s.phase * (3. - 2. * s.phase),
        }
    }

    pub(super) fn reverse(self) -> Self {
        let (phase, drive) = match self {
            Self::Missing => return self,
            Self::Stowed => (0., Drive::Extend(1.)),
            Self::Deployed => (1., Drive::Retract(0.)),
            Self::Travel(s) => match s.drive {
                Drive::Extend(_) | Drive::Blocked { extending: true } => {
                    (s.phase, Drive::Retract(0.))
                }
                Drive::Retract(_) | Drive::Blocked { extending: false } => {
                    (s.phase, Drive::Extend(1.))
                }
                Drive::Jammed => return self,
            },
        };
        Self::Travel(Stroke {
            phase,
            drive,
            speed: 1.,
        })
        .after(0.)
    }

    pub(super) fn jam(&mut self) {
        if let Self::Travel(s) = self {
            s.drive = Drive::Jammed;
        }
    }

    pub(super) fn after(self, dt: f64) -> Self {
        let Self::Travel(mut s) = self else {
            return self;
        };
        match s.drive {
            Drive::Extend(stop) => {
                s.phase += s.speed * dt / SECONDS;
                if stop < 1. && s.phase >= stop {
                    s.phase = stop;
                    s.drive = Drive::Blocked { extending: true };
                    s.speed = 0.;
                } else if stop == 1. && s.phase >= 1. - 1e-12 {
                    return Self::Deployed;
                }
            }
            Drive::Retract(stop) => {
                s.phase -= s.speed * dt / SECONDS;
                if stop > 0. && s.phase <= stop {
                    s.phase = stop;
                    s.drive = Drive::Blocked { extending: false };
                    s.speed = 0.;
                } else if stop == 0. && s.phase <= 1e-12 {
                    return Self::Stowed;
                }
            }
            Drive::Jammed | Drive::Blocked { .. } => {}
        }
        Self::Travel(s)
    }

    /// Interpolate the accepted stroke in phase, before applying the
    /// eased hinge angle. Keep free motion through either end stop.
    /// A ground-limited stroke must never extrapolate past that load.
    pub(super) fn through(self, end: Self, dt: f64) -> Self {
        let Self::Travel(start) = self else {
            return self;
        };
        let phase = match end {
            Self::Missing => return self,
            Self::Stowed => 0.,
            Self::Deployed => 1.,
            Self::Travel(s) => s.phase,
        };
        if self.after(dt).fraction() == end.fraction() {
            return self;
        }
        // A joint can free a blocked foot or move its stop during the
        // trial. Replaying the previous drive would clamp to a stale stop.
        let mut speed = ((phase - start.phase).abs() * SECONDS / dt).min(1.);
        let drive = if phase != start.phase
            && (end.blocked() || matches!(end, Self::Deployed | Self::Stowed))
        {
            // Keep the original speed up to the new stop. A released
            // actuator restarts at free speed, just as it does in fit.
            speed = if self.blocked() {
                1.
            } else {
                speed.max(start.speed)
            };
            if end.extending() {
                Drive::Extend(phase)
            } else {
                Drive::Retract(phase)
            }
        } else if let Self::Travel(s) = end
            && end.requested()
        {
            s.drive
        } else {
            start.drive
        };
        Self::Travel(Stroke {
            speed,
            drive,
            ..start
        })
    }

    pub fn pose(self) -> LegPose {
        let (sin, cos, rate) = match self {
            Self::Missing | Self::Stowed => (0., 1., 0.),
            Self::Deployed => (0.5171610579212764, -0.8558881002617961, 0.),
            Self::Travel(s) => {
                let (sn, cs) = (self.fraction() * ARC).sin_cos();
                let speed = 6. * s.phase * (1. - s.phase) * s.speed * ARC / SECONDS;
                let rate = match s.drive {
                    Drive::Extend(_) => speed,
                    Drive::Retract(_) => -speed,
                    Drive::Jammed | Drive::Blocked { .. } => 0.,
                };
                (sn, cs, rate)
            }
        };
        let x = FOLDED_RADIUS - HINGE_RADIUS;
        let y = HINGE_DEPTH - FOLDED_DEPTH;
        let radial = x * cos + y * sin;
        let up = y * cos - x * sin;
        LegPose {
            radius: HINGE_RADIUS + radial,
            depth: HINGE_DEPTH - up,
            radial_speed: rate * up,
            descent: rate * radial,
            wheel_angle: self.wheel_angle(),
            wheel_rate: -rate * (FOLD_ANGLE / ARC),
            rate,
            sin,
            cos,
        }
    }
}

/// Find the fastest sustainable stroke. At a fixed linkage pose the
/// angular impulse limit times requested rate is the work budget.
/// Each sample returns the response and excess at the requested rate.
/// The last sample always belongs to the accepted motor setting.
pub(super) fn limit<T>(
    full: f64,
    budget: f64,
    release: Option<f64>,
    mut sample: impl FnMut(f64) -> (T, f64),
) -> (T, f64) {
    debug_assert!(full > budget && budget >= 0.);
    let (stopped, mut a) = sample(0.);
    if a >= 0. {
        // Passive support can carry more than the driving torque.
        return (stopped, 0.);
    }
    let (mut lo, mut hi) = (0., 1.);
    let mut b = full - budget;
    let mut next = release.map_or(0.5, |s| s + (1. - s) * budget / full);
    for _ in 0..10 {
        // Below the speed of the rising chassis the feet can be clear
        // and the resistance identically zero. Use a loaded secant or
        // bisect this plateau instead of iterating inside it.
        let (motion, error) = sample(next);
        if error.abs() <= 1e-6 * budget {
            return (motion, next);
        }
        let mut guess = None;
        if error > 0. {
            if b > error {
                guess = Some(next - error * (hi - next) / (b - error));
            }
            hi = next;
            b = error;
        } else {
            lo = next;
            a = error;
        }
        next = guess
            .filter(|s| *s > lo + (hi - lo) * 1e-9 && *s < hi)
            .unwrap_or_else(|| {
                if a <= -budget
                    && let Some(s) = release
                    && s < hi
                {
                    let estimate = s + (hi - s) * budget / (budget + b);
                    if estimate > lo + (hi - lo) * 1e-9 {
                        return estimate;
                    }
                }
                let ratio = if a <= -budget {
                    0.5
                } else {
                    (-a / (b - a)).clamp(0.01, 0.99)
                };
                lo + (hi - lo) * ratio
            });
    }
    (sample(lo).0, lo)
}

#[test]
fn gear_interpolation_uses_the_new_stop_in_either_direction() {
    for extending in [true, false] {
        let at = |t| if extending { 0.5 + t } else { 0.5 - t };
        let toward = |t| {
            if extending {
                Drive::Extend(at(t))
            } else {
                Drive::Retract(at(t))
            }
        };
        let start = |drive, speed| {
            Gear::Travel(Stroke {
                phase: 0.5,
                drive,
                speed,
            })
        };
        // Release five thousandths of a stroke from the latch. The
        // mechanism should stop at 12 ms even on a 16.67 ms trial.
        let held = Gear::Travel(Stroke {
            phase: at(0.495),
            drive: Drive::Blocked { extending },
            speed: 0.,
        });
        let latch = if extending {
            Gear::Deployed
        } else {
            Gear::Stowed
        };
        let path = held.through(latch, 1. / 60.);
        assert_eq!(path.after(0.012), latch);
        assert_ne!(path.after(0.011), latch);

        let dt = SECONDS * 0.1;
        for old in [
            start(toward(0.01), 1.),
            start(toward(0.4), 1.),
            start(Drive::Blocked { extending }, 0.),
        ] {
            for range in [0.04, 0.15] {
                let actual = start(toward(range), 1.);
                let path = old.through(actual.after(dt), dt);
                for t in [0., 0.2 * dt, 0.6 * dt, dt] {
                    assert!((path.after(t).fraction() - actual.after(t).fraction()).abs() < 1e-14);
                }
                assert!(
                    (path.obstruction_time().min(dt) - (SECONDS * range).min(dt)).abs() < 1e-14
                );
            }
        }
    }
}
