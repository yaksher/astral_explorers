//! Closed section shared by the editor, tessellator and aerodynamic bake.
//! Each handle stays on its side of the chord. The interpolant is monotone
//! between handles, so even a very thin or reflexed section cannot cross.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Airfoil {
    /// Signed heights in thousandths of the local chord, nose to tail.
    pub upper: [i8; 5],
    pub lower: [i8; 5],
}

/// Location on the fixed handle grid. The polar and the area rule
/// sample the same chord coordinates for every candidate section.
#[derive(Clone, Copy)]
pub(crate) struct ChordPoint {
    index: usize,
    t: f64,
}

impl ChordPoint {
    fn station(i: usize) -> f64 {
        match i {
            0 => 0.,
            6 => 1.,
            _ => Airfoil::STATIONS[i - 1],
        }
    }

    fn step(i: usize) -> f64 {
        Self::station(i + 1) - Self::station(i)
    }

    pub(crate) fn new(x: f64) -> Self {
        if !(0.0..1.0).contains(&x) || x == 0. {
            // The closing knot represents either endpoint.
            return Self { index: 6, t: 0. };
        }
        let index = Airfoil::STATIONS.partition_point(|&p| p < x);
        Self {
            index,
            t: (x - Self::station(index)) / Self::step(index),
        }
    }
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
        self.interpolator()(x)
    }

    /// Prepare both Hermite curves once for a whole sampling grid. Adjacent
    /// intervals share the harmonic mean tangent at each interior knot.
    pub fn interpolator(self) -> impl Fn(f64) -> [f64; 2] {
        let sample = self.grid_sampler();
        move |x| sample(ChordPoint::new(x))
    }

    pub(crate) fn grid_sampler(self) -> impl Fn(ChordPoint) -> [f64; 2] {
        let dx: [_; 6] = std::array::from_fn(ChordPoint::step);
        let curves = [self.upper, self.lower].map(|side| {
            let mut y = [0.; 7];
            for (knot, height) in y[1..6].iter_mut().zip(side) {
                *knot = f64::from(height) * 0.001;
            }
            let slope: [_; 6] = std::array::from_fn(|i| (y[i + 1] - y[i]) / dx[i]);
            let mut tangent = [0.; 7];
            tangent[0] = slope[0];
            tangent[6] = slope[5];
            for i in 1..6 {
                let (a, b) = (slope[i - 1], slope[i]);
                if a * b > 0. {
                    tangent[i] = 2. * a * b / (a + b);
                }
            }
            (y, tangent)
        });
        let thickness = |j: usize| f64::from(self.upper[j]) - f64::from(self.lower[j]);
        let round = (2.5 * (thickness(0) / thickness(1) - 0.36)).clamp(0., 1.);
        move |ChordPoint { index: i, mut t }| {
            if i >= 6 {
                return [0.; 2];
            }
            if i == 0 {
                // Approach a vertical tangent on a full nose while keeping
                // a thin wedge sharp. Match the derivative at 8% chord.
                t += round * (t.sqrt() - t) * (1. - t);
            }
            let s = 1. - t;
            curves.each_ref().map(|(y, tangent)| {
                y[i] * s * s * (1. + 2. * t)
                    + y[i + 1] * t * t * (1. + 2. * s)
                    + dx[i] * s * t * (s * tangent[i] - t * tangent[i + 1])
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airfoil_grid_brackets_both_sides_of_each_handle() {
        for (i, x) in Airfoil::STATIONS.into_iter().enumerate() {
            let at = ChordPoint::new(x);
            assert_eq!((at.index, at.t), (i, 1.));
            let before = ChordPoint::new(x.next_down());
            let after = ChordPoint::new(x.next_up());
            assert_eq!((before.index, after.index), (i, i + 1));
            assert!(before.t > 1. - 1e-14 && after.t < 1e-14);
        }
        let sample = Airfoil::CAMBERED.grid_sampler();
        for x in [-1., 0., 1., 2., f64::NAN] {
            assert_eq!(sample(ChordPoint::new(x)), [0.; 2]);
        }
    }

    #[test]
    fn airfoil_tangents_agree_on_both_sides_of_each_handle() {
        for section in [Airfoil::CAMBERED, Airfoil::THIN, Airfoil::SYMMETRIC] {
            let surface = section.interpolator();
            let h = 1e-8;
            for (i, x) in Airfoil::STATIONS.into_iter().enumerate() {
                let left = if i == 0 { 0. } else { Airfoil::STATIONS[i - 1] };
                let right = Airfoil::STATIONS.get(i + 1).copied().unwrap_or(1.);
                for k in 0..2 {
                    let y = surface(x)[k];
                    let a = (y - surface(left)[k]) / (x - left);
                    let b = (surface(right)[k] - y) / (right - x);
                    let expected = if a * b <= 0. {
                        0.
                    } else {
                        2. * a * b / (a + b)
                    };
                    for step in [-h, h] {
                        let slope = (surface(x + step)[k] - y) / step;
                        assert!((slope - expected).abs() < 1e-6);
                    }
                }
            }
        }
    }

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
            let surface = section.interpolator();
            let flipped = section.flipped().interpolator();
            for x in [0., 1.] {
                assert_eq!(surface(x), [0.; 2]);
            }
            for (i, x) in Airfoil::STATIONS.into_iter().enumerate() {
                let [u, l] = surface(x);
                assert!((u - 0.001 * f64::from(section.upper[i])).abs() < 1e-12);
                assert!((l - 0.001 * f64::from(section.lower[i])).abs() < 1e-12);
            }
            for i in 1..1000 {
                let x = f64::from(i) / 1000.;
                let [u, l] = surface(x);
                assert!(u > 0. && l < 0. && u.max(-l) <= section.envelope() * 0.5 + 1e-12);
                assert_eq!(flipped(x), [-l, -u]);
            }
        }
    }
}
