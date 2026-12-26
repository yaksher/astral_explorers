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

// Store the three coefficients of the outgoing cubic beside each key.
// A knot occupies the same five f64-sized words as the input enum.
#[derive(Debug)]
struct Knot {
    pressure: f64,
    isp: f64,
    cubic: [f64; 3],
}

#[derive(Debug, Default, Deserialize)]
#[serde(try_from = "Box<[Key]>")]
pub(super) struct Curve(Box<[Knot]>);

impl TryFrom<Box<[Key]>> for Curve {
    type Error = &'static str;

    fn try_from(keys: Box<[Key]>) -> Result<Self, Self::Error> {
        let mut last = -1.;
        for &key in &keys {
            let (p, isp) = key.point();
            if !p.is_finite() || p <= last || !isp.is_finite() || isp <= 0. || last < 0. && p != 0.
            {
                return Err("isp_curve needs increasing pressures from zero and positive Isp");
            }
            if let Key::Tangents([_, _, a, b]) = key
                && (!a.is_finite() || !b.is_finite())
            {
                return Err("isp_curve slopes must be finite");
            }
            last = p;
        }
        let knots = keys
            .iter()
            .enumerate()
            .map(|(i, key)| {
                let (pressure, isp) = key.point();
                let cubic = if let Some(next) = keys.get(i + 1) {
                    let (x, y) = next.point();
                    let span = x - pressure;
                    let m0 = span * slope(&keys, i, true);
                    let m1 = span * slope(&keys, i + 1, false);
                    let delta = y - isp;
                    [m0, 3. * delta - 2. * m0 - m1, m0 + m1 - 2. * delta]
                } else {
                    [0.; 3]
                };
                Knot {
                    pressure,
                    isp,
                    cubic,
                }
            })
            .collect();
        Ok(Self(knots))
    }
}

// For keys without explicit slopes, blend adjacent secants. Endpoints
// use the one available secant, so a two-key curve is a straight line.
fn slope(keys: &[Key], i: usize, outgoing: bool) -> f64 {
    if let Key::Tangents([_, _, left, right]) = keys[i] {
        return if outgoing { right } else { left };
    }
    let secant = |a: usize| {
        let (x, y) = keys[a].point();
        let (u, v) = keys[a + 1].point();
        (v - y) / (u - x)
    };
    if i == 0 {
        secant(i)
    } else if i + 1 == keys.len() {
        secant(i - 1)
    } else {
        0.5 * (secant(i - 1) + secant(i))
    }
}

impl Curve {
    pub fn valid(&self, vacuum: f64) -> bool {
        self.0.first().is_none_or(|k| k.isp == vacuum)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn sample(&self, pressure: f64) -> f64 {
        let i = self.0.partition_point(|k| k.pressure < pressure);
        if i == self.0.len() {
            return self.0[i - 1].isp;
        }
        let right = &self.0[i];
        if i == 0 || pressure == right.pressure {
            return right.isp;
        }
        let left = &self.0[i - 1];
        let t = (pressure - left.pressure) / (right.pressure - left.pressure);
        let [a, b, c] = left.cubic;
        // A steep tangent can overshoot zero between positive keys.
        (left.isp + t * (a + t * (b + t * c))).max(0.001)
    }
}

#[cfg(test)]
mod tests {
    use super::{Curve, Key};

    fn reference_slope(keys: &[Key], i: usize, outgoing: bool) -> f64 {
        if let Key::Tangents([_, _, left, right]) = keys[i] {
            return if outgoing { right } else { left };
        }
        let secant = |a: usize| {
            let (x, y) = keys[a].point();
            let (u, v) = keys[a + 1].point();
            (v - y) / (u - x)
        };
        if i == 0 {
            secant(i)
        } else if i + 1 == keys.len() {
            secant(i - 1)
        } else {
            0.5 * (secant(i - 1) + secant(i))
        }
    }

    /// Keep the arithmetic in the order used by the original per-sample curve.
    fn reference_sample(keys: &[Key], pressure: f64) -> f64 {
        let i = keys.partition_point(|k| k.point().0 < pressure);
        if i == keys.len() {
            return keys[i - 1].point().1;
        }
        let (x1, y1) = keys[i].point();
        if i == 0 || pressure == x1 {
            return y1;
        }
        let (x0, y0) = keys[i - 1].point();
        let span = x1 - x0;
        let t = (pressure - x0) / span;
        let m0 = span * reference_slope(keys, i - 1, true);
        let m1 = span * reference_slope(keys, i, false);
        let delta = y1 - y0;
        (y0 + t * (m0 + t * (3. * delta - 2. * m0 - m1 + t * (m0 + m1 - 2. * delta)))).max(0.001)
    }

    #[test]
    fn loaded_curves_match_reference_bits() {
        let single = [Key::Point([0., 310.25])];
        let two = [Key::Point([0., 310.25]), Key::Point([0.83, 192.375])];
        let mixed = [
            Key::Point([0., 310.25]),
            Key::Tangents([0.13, 282.75, -23.125, -17.75]),
            Key::Point([0.9, 258.125]),
            Key::Point([2.3, 210.375]),
            Key::Tangents([3.125, 90.5, -40.75, -2400.]),
            Key::Tangents([5.75, 70., 1900., -4.]),
            Key::Point([9.125, 69.75]),
        ];
        assert_eq!(
            reference_sample(&mixed, 4.4375).to_bits(),
            0.001_f64.to_bits()
        );

        for keys in [single.as_slice(), two.as_slice(), mixed.as_slice()] {
            let curve = Curve::try_from(Box::<[Key]>::from(keys)).expect("load fixture curve");
            let check = |pressure| {
                assert_eq!(
                    curve.sample(pressure).to_bits(),
                    reference_sample(keys, pressure).to_bits(),
                    "{}-key curve at {pressure:?} atm",
                    keys.len(),
                );
            };
            for pressure in [f64::NEG_INFINITY, -5., -0., 0., 10., f64::INFINITY] {
                check(pressure);
            }
            for &key in keys {
                let (pressure, _) = key.point();
                for at in [pressure.next_down(), pressure, pressure.next_up()] {
                    check(at);
                }
            }
            for pair in keys.windows(2) {
                let (x0, _) = pair[0].point();
                let (x1, _) = pair[1].point();
                for i in 1..32 {
                    check(x0 + (x1 - x0) * (f64::from(i) / 32.));
                }
            }
        }
    }
}
