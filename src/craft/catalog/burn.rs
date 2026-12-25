//! A solid charge has no throttle valve. Convert a time/thrust trace into
//! remaining-mass boundaries at catalogue load. Each band integrates exactly
//! the area under its segment of the trace. The scheduler can use the same
//! constant-rate pulses for continuous burns, forecasting and released stages.
use serde::Deserialize;

#[derive(Debug)]
struct Band {
    /// Remaining fraction of the initial charge at the end of this band.
    end: f64,
    power: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(try_from = "Vec<[f64;2]>")]
pub(super) struct BurnCurve {
    pub knots: Box<[[f64; 2]]>,
    bands: Box<[Band]>,
    pub average: f64,
}

impl TryFrom<Vec<[f64; 2]>> for BurnCurve {
    type Error = &'static str;
    fn try_from(knots: Vec<[f64; 2]>) -> Result<Self, Self::Error> {
        if !(2..=64).contains(&knots.len())
            || knots[0][0] != 0.
            || knots.last().unwrap()[0] != 1.
            || knots
                .iter()
                .any(|&[t, p]| !t.is_finite() || !(0.0..=1.).contains(&p))
            || knots
                .windows(2)
                .any(|pair| pair[1][0] - pair[0][0] < 1e-5 || pair[0][1] + pair[1][1] < 1e-5)
        {
            return Err(
                "burn_curve needs ascending 0..1 time, 0..1 power and positive segment area",
            );
        }
        let mut bands = Vec::new();
        let mut area = 0.;
        for pair in knots.windows(2) {
            let [[t0, p0], [t1, p1]] = [pair[0], pair[1]];
            // Subdivide by both elapsed time and variation, retaining even
            // a short ignition spike. Midpoints are exact for linear keys.
            let n = ((t1 - t0) * 64.).max((p1 - p0).abs() * 16.).ceil() as u32;
            let dt = (t1 - t0) / f64::from(n);
            for i in 0..n {
                let power = p0 + (p1 - p0) * ((f64::from(i) + 0.5) / f64::from(n));
                area += dt * power;
                bands.push(Band { end: area, power });
            }
        }
        for band in &mut bands {
            band.end = 1. - band.end / area;
        }
        Ok(Self {
            knots: knots.into(),
            bands: bands.into(),
            average: area,
        })
    }
}

impl BurnCurve {
    /// Power fraction and remaining kg at the next rate change. At a knot,
    /// step over roundoff left by subtracting a draw at an absolute epoch.
    pub fn band(&self, kg: f64, initial: f64) -> (f64, f64) {
        if self.bands.is_empty() {
            return (1., 0.);
        }
        let margin = (initial * 16. * f64::EPSILON).max(1e-10);
        let i = self
            .bands
            .partition_point(|b| b.end * initial >= kg - margin);
        let band = &self.bands[i.min(self.bands.len() - 1)];
        (band.power, band.end * initial)
    }
}

#[test]
fn reject_invalid_solid_traces() {
    for trace in [
        vec![],
        vec![[0., 1.]],
        vec![[0., 0.], [1., 0.]],
        vec![[0., 1.], [1., 1.01]],
        vec![[0., 1.], [0.5, 0.], [0.5, 1.], [1., 0.]],
        vec![[0., 1.], [0.9, 0.]],
    ] {
        assert!(BurnCurve::try_from(trace).is_err());
    }
}
