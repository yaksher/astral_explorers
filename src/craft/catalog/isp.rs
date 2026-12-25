//! Pressure keys use atmospheres, seconds, and slopes in seconds per atmosphere.
//! Player-designed engines instead use the gas model in craft::engine.
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum Key {
    Point([f64; 2]),
    Tangents([f64; 4]),
}

impl Key {
    fn point(self) -> (f64, f64) {
        match self {
            Self::Point([p, i]) | Self::Tangents([p, i, ..]) => (p, i),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(transparent)]
pub(super) struct Curve(Box<[Key]>);

impl Curve {
    pub fn valid(&self, vacuum: f64) -> bool {
        let mut last = -1.;
        for &key in &self.0 {
            let (p, isp) = key.point();
            if !p.is_finite()
                || p <= last
                || !isp.is_finite()
                || isp <= 0.
                || last < 0. && (p != 0. || isp != vacuum)
            {
                return false;
            }
            if let Key::Tangents([_, _, a, b]) = key
                && (!a.is_finite() || !b.is_finite())
            {
                return false;
            }
            last = p;
        }
        true
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    // For keys without explicit slopes, blend adjacent secants. Endpoints
    // use the one available secant, so a two-key curve is a straight line.
    fn slope(&self, i: usize, outgoing: bool) -> f64 {
        if let Key::Tangents([_, _, left, right]) = self.0[i] {
            return if outgoing { right } else { left };
        }
        let secant = |a: usize| {
            let (x, y) = self.0[a].point();
            let (u, v) = self.0[a + 1].point();
            (v - y) / (u - x)
        };
        if i == 0 {
            secant(i)
        } else if i + 1 == self.0.len() {
            secant(i - 1)
        } else {
            0.5 * (secant(i - 1) + secant(i))
        }
    }

    pub fn sample(&self, pressure: f64) -> f64 {
        let i = self.0.partition_point(|k| k.point().0 < pressure);
        if i == self.0.len() {
            return self.0[i - 1].point().1;
        }
        let (x1, y1) = self.0[i].point();
        if i == 0 || pressure == x1 {
            return y1;
        }
        let (x0, y0) = self.0[i - 1].point();
        let span = x1 - x0;
        let t = (pressure - x0) / span;
        let m0 = span * self.slope(i - 1, true);
        let m1 = span * self.slope(i, false);
        // Cubic Hermite interpolation. A steep tangent can overshoot zero
        // between positive keys. Keep exhaust velocity strictly positive.
        let delta = y1 - y0;
        (y0 + t * (m0 + t * (3. * delta - 2. * m0 - m1 + t * (m0 + m1 - 2. * delta)))).max(0.001)
    }
}
