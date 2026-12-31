//! The engine follows the physical pad ordinal. Sampling a future thrust
//! interval must not turn a shaft, change a valve or debit a tank.
use super::{Site, Spec};

/// None in the scheduler means an equilibrium estimate for the design
/// report. A zero-length window is a live reading at the current epoch.
#[derive(Clone, Copy)]
pub(super) struct Window {
    pub now: f64,
    pub dt: f64,
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Rotor {
    epoch: f64,
    turns: f64,
    hz: f64,
    // Fraction of available full-power fuel flow or propeller shaft power.
    // For a duct without a compressor this is the combustor response.
    drive: f64,
}

/// For an exponential approach, return both the endpoint and the mean
/// progress. The latter keeps a split constant-command fuel integral
/// additive. Avoid subtracting almost equal numbers on a short retry.
fn progress(dt: f64, tau: f64) -> (f64, f64) {
    let x = dt / tau;
    let end = -(-x).exp_m1();
    let mean = if x < 1e-4 {
        x * (0.5 + x * (-1. / 6. + x * (1. / 24. - x / 120.)))
    } else {
        1. - end / x
    };
    (end, mean)
}

impl Rotor {
    fn tau(self, spec: &Spec, target: f64) -> f64 {
        let (rise, fall) = spec.air_response().expect("airbreathing installation");
        if target > self.drive { rise } else { fall }
    }

    fn advance(&mut self, spec: &Spec, dt: f64, target: f64) {
        let (end, mean) = progress(dt, self.tau(spec, target));
        // A fixed-pitch disk at similar advance ratio needs power roughly
        // proportional to speed cubed. The governor and delivered power
        // approach their respective set points over the same interval.
        if let Some(prop) = spec.prop_installation() {
            let delta = prop.rpm / 60. * target.cbrt() - self.hz;
            self.turns = (self.turns + dt * (self.hz + delta * mean)).rem_euclid(1.);
            self.hz += delta * end;
        }
        self.drive += (target - self.drive) * end;
    }

    // An unpowered coast needs no clock ticks, even in warp. Keep the
    // finite stopping angle accurate after a very long gap.
    fn coast(mut self, spec: &Spec, now: f64) -> Self {
        if now > self.epoch && (self.drive > 0. || self.hz > 0.) {
            let tau = self.tau(spec, 0.);
            let decay = (-(now - self.epoch) / tau).exp();
            self.turns = (self.turns + self.hz * tau * (1. - decay)).rem_euclid(1.);
            self.hz *= decay;
            self.drive *= decay;
        }
        self.epoch = now;
        self
    }
}

impl Site {
    fn state(&self, t: f64) -> Option<Rotor> {
        Some(self.rotor.as_deref()?.coast(self.spec, t))
    }

    pub(super) fn response(&self, t: f64) -> Option<f64> {
        Some(self.state(t)?.drive)
    }

    pub(super) fn rotor_angle(&self, t: f64) -> Option<f64> {
        self.spec.prop_installation()?;
        Some(self.state(t)?.turns * std::f64::consts::TAU)
    }

    pub(super) fn rotor_hz(&self, t: f64) -> Option<f64> {
        self.spec.prop_installation()?;
        Some(self.state(t)?.hz)
    }

    pub(super) fn drive_rotor(&mut self, start: f64, dt: f64, target: f64) {
        if let Some(rotor) = &mut self.rotor {
            **rotor = rotor.coast(self.spec, start);
            rotor.advance(self.spec, dt, target);
            rotor.epoch = start + dt;
        }
    }

    /// Budget even the previous load while a hot engine throttles down.
    /// Zero command closes the fuel valve and releases its air immediately.
    pub(super) fn air_demand(&self, request: f64, window: Option<Window>) -> f64 {
        if request <= 0. {
            return 0.;
        }
        let previous = window.and_then(|w| self.response(w.now)).unwrap_or(0.);
        request.max(previous).min(1. - 0.01 * f64::from(self.loss))
    }

    /// The target is also carried by the pulse to the accepted interval.
    /// Cap delivery immediately if a duct or a damaged installation can
    /// no longer supply even the current drive.
    pub(super) fn drive(&self, request: f64, fraction: f64, window: Option<Window>) -> (f64, f64) {
        let Some(w) = window else {
            return (request * fraction, request * fraction);
        };
        let state = self.state(w.now).expect("airbreathing installation");
        let capacity = self.air_demand(request, window) * fraction;
        let target = request.min(capacity);
        let mean = progress(w.dt, state.tau(self.spec, target)).1;
        let drive = state.drive + (target - state.drive) * mean;
        (drive.min(capacity), target)
    }
}
