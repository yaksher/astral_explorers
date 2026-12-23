//! Extra precision for near-zero binding energy and whole-turn reduction.
//! Retain the rounding residual of each operation through the final time
//! subtraction. Even rounding the period once can shift a late periapsis
//! by metres. Ordinary short arcs stay on the single f64 path.
use super::{State, TAU, Vec3};
use crate::epoch::Epoch;

#[derive(Clone, Copy)]
pub(super) struct Pair(pub(super) f64, f64);

const TURN: Pair = Pair(TAU, 2.449_293_598_294_706_4e-16);

impl Pair {
    pub(super) fn from_nanos(nanos: i128) -> Self {
        // An Epoch difference fits in 94 bits. Keep the integer residual
        // before dividing, including when the leading term rounds up.
        let hi = nanos as f64;
        Self(hi, (nanos - hi as i128) as f64).over(Self(1e9, 0.))
    }

    pub(super) fn since(self, start: f64) -> Self {
        self.plus(Self(-start, 0.))
    }

    // Error-free sum of two leading components, even under cancellation.
    pub(super) fn sum(a: f64, b: f64) -> Self {
        let s = a + b;
        let v = s - a;
        Self(s, (a - (s - v)) + (b - v))
    }

    fn plus(self, b: Self) -> Self {
        let Self(s, e) = Self::sum(self.0, b.0);
        Self::sum(s, e + (self.1 + b.1))
    }

    fn times(self, b: Self) -> Self {
        let p = self.0 * b.0;
        let e = self.0.mul_add(b.0, -p);
        Self::sum(p, e + self.0 * b.1 + self.1 * b.0)
    }

    fn over(self, b: Self) -> Self {
        let q = self.0 / b.0;
        let e = (-q).mul_add(b.0, self.0);
        Self::sum(q, (e + self.1 - q * b.1) / b.0)
    }

    fn sqrt(self) -> Self {
        let x = self.0.sqrt();
        Self::sum(x, ((-x).mul_add(x, self.0) + self.1) / (2. * x))
    }

    fn squared_norm(v: Vec3) -> Self {
        let square = |x: f64| Self(x * x, x.mul_add(x, -(x * x)));
        square(v.x).plus(square(v.y)).plus(square(v.z))
    }

    fn reduced(self, period: Self) -> Option<f64> {
        let turns = (self.0 / period.0).round();
        // Above this count even a half turn need not be representable.
        if !turns.is_finite() || turns.abs() >= (1_u64 << 52) as f64 {
            return None;
        }
        Some((-turns).mul_add(period.0, self.0) + (self.1 - turns * period.1))
    }
}

pub(super) fn orbit_angle(epoch: Epoch, radius: f64, mu: f64, phase: f64) -> Option<f64> {
    // Rounding the rate before multiplication costs centimetres at 10¹² s.
    let r = Pair(radius, 0.);
    let rate = Pair(mu, 0.).over(r.times(r).times(r)).sqrt();
    Pair::from_nanos(epoch.nanos_since(Epoch::ZERO))
        .times(rate)
        .plus(Pair(phase, 0.))
        .reduced(TURN)
}

impl State {
    pub(super) fn refined_phase(self, mu: f64, span: Pair) -> Option<(f64, f64)> {
        // b = μ/a, computed from the original vectors before cancellation.
        let radius = Pair::squared_norm(self.r).sqrt();
        let speed2 = Pair::squared_norm(self.v);
        let b = Pair(2. * mu, 0.)
            .over(radius)
            .plus(Pair(-speed2.0, -speed2.1));
        let alpha = b.0 / mu;
        if alpha <= 0. {
            return Some((alpha, span.0));
        }
        // T = 2πμ / b^(3/2). Keep the tail of 2π as well.
        let period = TURN.times(Pair(mu, 0.)).over(b.times(b.sqrt()));
        Some((alpha, span.reduced(period)?))
    }
}
