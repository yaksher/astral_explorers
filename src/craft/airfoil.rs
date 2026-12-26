//! Closed section shared by the editor, tessellator and aerodynamic bake.
//! Each handle stays on its side of the chord. The interpolant is monotone
//! between handles, so even a very thin or reflexed section cannot cross.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Airfoil {
    /// Signed heights in thousandths of the local chord, nose to tail.
    pub upper: [i8; 5],
    pub lower: [i8; 5],
}

impl Airfoil {
    pub const STATIONS: [f64; 5] = [0.08, 0.25, 0.5, 0.75, 0.9];
    pub const MIN: i8 = 3;
    pub const MAX: i8 = 120;
    pub const SYMMETRIC: Self = Self {
        upper: [43, 60, 53, 31, 14],
        lower: [-43, -60, -53, -31, -14],
    };
    pub const CAMBERED: Self = Self {
        upper: [52, 81, 78, 47, 21],
        lower: [-34, -39, -28, -15, -7],
    };
    pub const THIN: Self = Self {
        upper: [5, 15, 30, 15, 6],
        lower: [-5, -15, -30, -15, -6],
    };

    pub fn valid(self) -> bool {
        self.upper
            .iter()
            .all(|v| (Self::MIN..=Self::MAX).contains(v))
            && self
                .lower
                .iter()
                .all(|v| (-Self::MAX..=-Self::MIN).contains(v))
    }

    pub fn flipped(self) -> Self {
        Self {
            upper: self.lower.map(|v| -v),
            lower: self.upper.map(|v| -v),
        }
    }

    pub(super) fn envelope(self) -> f64 {
        let high = self.upper.into_iter().max().unwrap();
        let low = self.lower.into_iter().min().unwrap();
        0.002 * f64::from(high.max(-low))
    }

    /// Upper and lower ordinates as fractions of chord. Shared endpoints
    /// at x=0 and x=1 close the nose and trailing edge without a flat cap.
    pub fn surfaces(self, x: f64) -> [f64; 2] {
        if !(0.0..1.0).contains(&x) || x == 0. {
            return [0.; 2];
        }
        let i = Self::STATIONS.partition_point(|&p| p < x);
        let station = |j: usize| match j {
            0 => 0.,
            6 => 1.,
            _ => Self::STATIONS[j - 1],
        };
        let dx = station(i + 1) - station(i);
        let mut t = (x - station(i)) / dx;
        if i == 0 {
            // A full nose approaches a vertical tangent. The thin wedge
            // keeps a sharp nose. Match the ordinary derivative at x=0.08.
            let thickness = |j: usize| f64::from(self.upper[j]) - f64::from(self.lower[j]);
            let round = (2.5 * (thickness(0) / thickness(1) - 0.36)).clamp(0., 1.);
            t += round * (t.sqrt() - t) * (1. - t);
        }
        [self.upper, self.lower].map(|side| {
            let y = |j: usize| match j {
                0 | 6 => 0.,
                _ => f64::from(side[j - 1]) * 0.001,
            };
            let slope = |j| (y(j + 1) - y(j)) / (station(j + 1) - station(j));
            let tangent = |j| match j {
                0 => slope(0),
                6 => slope(5),
                _ => {
                    let (a, b) = (slope(j - 1), slope(j));
                    if a * b <= 0. {
                        0.
                    } else {
                        2. * a * b / (a + b)
                    }
                }
            };
            // Cubic Hermite with a harmonic mean tangent on each side.
            let s = 1. - t;
            y(i) * s * s * (1. + 2. * t)
                + y(i + 1) * t * t * (1. + 2. * s)
                + dx * s * t * (s * tangent(i) - t * tangent(i + 1))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airfoil_handles_interpolate_without_overshoot_or_crossing() {
        for section in [
            Airfoil::CAMBERED,
            Airfoil::THIN,
            Airfoil::SYMMETRIC,
            Airfoil {
                upper: [120, 3, 120, 3, 120],
                lower: [-3, -120, -3, -120, -3],
            },
        ] {
            assert!(section.valid());
            for x in [0., 1.] {
                assert_eq!(section.surfaces(x), [0.; 2]);
            }
            for (i, x) in Airfoil::STATIONS.into_iter().enumerate() {
                let [u, l] = section.surfaces(x);
                assert!((u - 0.001 * f64::from(section.upper[i])).abs() < 1e-12);
                assert!((l - 0.001 * f64::from(section.lower[i])).abs() < 1e-12);
            }
            for i in 1..1000 {
                let x = f64::from(i) / 1000.;
                let [u, l] = section.surfaces(x);
                assert!(u > 0. && l < 0. && u.max(-l) <= section.envelope() * 0.5 + 1e-12);
                assert_eq!(section.flipped().surfaces(x), [-l, -u]);
            }
        }
    }
}
