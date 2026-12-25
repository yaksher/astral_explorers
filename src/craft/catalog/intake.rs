//! Approximate installed airbreathing engine maps. Static thrust and
//! fuel flow are in the manifest. Off-design performance is estimated.
use super::Spec;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Turbine {
    Turbojet,
    LowBypass,
    LightFan,
    GearedFan,
    Turboprop,
}

impl Turbine {
    // Mach number, net thrust and fuel flow relative to takeoff.
    // A final zero knot is the edge of the modeled flight envelope.
    fn map(self) -> [[f64; 3]; 5] {
        match self {
            Self::Turbojet => [
                [0., 1., 1.],
                [0.4, 0.91, 1.01],
                [0.75, 0.90, 1.07],
                [1.0, 0.70, 1.12],
                [1.35, 0., 0.],
            ],
            Self::LowBypass => [
                [0., 1., 1.],
                [0.4, 0.82, 1.01],
                [0.8, 0.72, 1.04],
                [1., 0.46, 0.95],
                [1.25, 0., 0.],
            ],
            Self::LightFan => [
                [0., 1., 1.],
                [0.3, 0.76, 0.99],
                [0.7, 0.53, 0.99],
                [0.88, 0.36, 0.91],
                [1.05, 0., 0.],
            ],
            // Approximate installed propeller thrust. The source catalogue
            // gives shaft power. The thrust knots are gameplay estimates.
            Self::Turboprop => [
                [0., 1., 1.],
                [0.15, 0.77, 1.],
                [0.3, 0.48, 0.96],
                [0.45, 0.24, 0.85],
                [0.62, 0., 0.],
            ],
            Self::GearedFan => [
                [0., 1., 1.],
                [0.3, 0.76, 0.985],
                [0.78, 0.48, 0.994],
                [0.9, 0.34, 0.93],
                [1.08, 0., 0.],
            ],
        }
    }

    fn sample(self, mach: f64) -> (f64, f64) {
        for pair in self.map().windows(2) {
            let [[m, thrust, fuel], [end, t1, f1]] = [pair[0], pair[1]];
            if mach < end {
                let q = ((end - mach) / (end - m)).min(1.);
                return (q * thrust + (1. - q) * t1, q * fuel + (1. - q) * f1);
            }
        }
        (0., 0.)
    }
}

impl Spec {
    /// Relative fuel flow and specific impulse. None means no oxygen.
    /// Inlet area sharing happens separately on each connected circuit.
    pub(crate) fn air_performance(&self, atm: f64, mach: Option<f64>) -> (f64, f64) {
        if !self.airbreathing {
            return (self.intake_fraction(atm), 1.);
        }
        let Some(mach) = mach else { return (0., 0.) };
        let (thrust, fuel) = self.turbine.map_or((1., 1.), |t| t.sample(mach));
        if fuel == 0. || atm <= 0. {
            return (0., 0.);
        }
        (self.intake_fraction(atm) * fuel, thrust / fuel)
    }
}
