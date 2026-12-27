//! Personal canopy controls in the pilot's horizontal frame. The scenario
//! chute on a spacecraft stays a passive drag device.
use super::*;
use crate::airframe::CanopyTrim;

#[derive(Debug, Default, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Canopy {
    /// Forward along the local horizon, in inertial axes.
    pub heading: Vec3,
    /// Positive pulls the right toggle. Positive pitch releases both.
    pub turn: f64,
    pub pitch: f64,
    pub flare: f64,
    // A rapid re-pull cannot keep the flare going indefinitely.
    spent: f64,
}

impl Canopy {
    pub fn flare_ready(&self) -> bool {
        self.pitch >= 0. && self.spent < 0.25
    }

    /// Pilot's left and right brake-line travel, from released to fully down.
    pub fn pulls(self) -> [f64; 2] {
        let common = 0.25 - 0.25 * self.pitch + 0.5 * (-self.pitch).max(0.);
        let pull = |side: f64| {
            let t = self.turn * side;
            (common + t * if t > 0. { 0.78 } else { 0.21 }).clamp(0., 1.)
        };
        [pull(-1.), pull(1.)]
    }

    /// Move the hands at a finite rate. Only the downstroke with a loaded
    /// canopy produces a flare. Holding the brakes eventually stalls the glide.
    fn advance(&mut self, suit: &Flight, input: Vec3, dt: f64) {
        let up = suit.up();
        let forward = self.heading - up * self.heading.dot(up);
        let forward = if forward.len() < 1e-6 {
            up.cross(suit.east())
        } else {
            forward.normalized()
        };
        let approach =
            |x: f64, target: f64| x + (target.clamp(-1., 1.) - x).clamp(-5. * dt, 5. * dt);
        let brake = (-self.pitch).max(0.);
        self.pitch = approach(self.pitch, input.z);
        self.turn = approach(self.turn, input.x);
        let area = suit.chute_opening(0).powi(2);
        let stroke = ((-self.pitch).max(0.) - brake).max(0.);
        let pull = (area * stroke).min(1. - self.spent);
        if self.pitch >= 0. {
            self.spent = (self.spent - dt * 0.42).max(0.);
        } else {
            self.spent += pull;
        }
        self.flare = ((self.flare - dt * 0.67).max(0.) + pull).min(1.);
        let [left, right] = self.pulls();
        let yaw = (left - right) * 1.45 * area * dt;
        self.heading = forward.rotated(up, yaw);
    }

    /// Model a vented round canopy. Opening the rear vents trades drag for
    /// drive. Differential line travel banks the lift vector into the turn.
    fn trim(self, up: Vec3, opening: f64) -> CanopyTrim {
        let [left, right] = self.pulls();
        let turn = right - left;
        let drive = self.pitch.max(0.);
        let brake = (-self.pitch).max(0.);
        let right = self.heading.cross(up);
        let glide = 0.36 + 0.13 * drive - 0.33 * brake + 0.18 * self.flare;
        CanopyTrim {
            drag: 1. + opening * (-0.04 - 0.56 * drive + 0.12 * brake + 2.65 * self.flare),
            lift_axis: (right * glide - self.heading * (0.33 * turn)) * opening,
        }
    }
}

impl Flight {
    pub fn under_canopy(&self) -> bool {
        self.eva()
            .is_some_and(|e| matches!(e.motion, Motion::Jetpack | Motion::Falling))
            && self.personal_chute().is_some_and(|p| p.opening > 0.)
    }
}

impl Eva {
    /// The free suit uses the full airframe solver. A fall from the launch
    /// site uses the same coefficients in the surface frame.
    pub(super) fn steer_canopy(&mut self, suit: &mut Flight, input: Vec3, dt: f64) -> CanopyTrim {
        self.thrust = Vec3::ZERO;
        self.braking = false;
        self.canopy.advance(suit, input, dt);
        self.canopy.trim(suit.up(), suit.chute_opening(0))
    }
}
