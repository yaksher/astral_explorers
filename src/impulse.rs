//! Contact velocity rows in a single working frame. Terrain uses vehicle
//! axes. Encounters rotate each body's inverse tensor into the shared
//! contact axes once, outside the repeated impulse projections.
use super::{Stress, Structure, Vec3};
use crate::inertia::Tensor;

/// At impact, all contact sites on one component share one generalized
/// coordinate along the current internal velocity field. The subsequent
/// finite pulse still drives the full frame. This approximation couples
/// the moving surface without a full frame solve per impulse iteration.
#[derive(Clone, Copy, Default)]
pub(super) struct Field<'a> {
    source: Option<(&'a Structure, usize)>,
    energy: f64,
}

impl<'a> Field<'a> {
    pub fn new(s: &'a Structure, row: usize, stress: &Stress) -> Self {
        if s.vibrating() && stress.vibration_energy > 1e-9 {
            Self {
                source: Some((s, row)),
                energy: stress.vibration_energy,
            }
        } else {
            Self::default()
        }
    }
    pub fn at(self, slot: usize, point: Vec3) -> Vec3 {
        self.source
            .map_or(Vec3::ZERO, |(s, row)| s.rate_at(row, slot, point))
    }
    pub fn angular_rate(self, slot: usize) -> Vec3 {
        self.source
            .map_or(Vec3::ZERO, |(s, row)| s.angular_rate(row, slot))
    }
    pub fn mode(self) -> Mode {
        Mode::new(self.energy)
    }
}

/// Mass-normalize the field, so the initial kinetic energy is q²/2.
/// Only extract energy, never reverse the old vibration or amplify it
/// with a new blow. Keep the unconstrained sum through the iterations
/// so backing out a trial impulse restores the exact original state.
#[derive(Clone, Copy, Default)]
pub(super) struct Mode {
    start: f64,
    raw: f64,
}

impl Mode {
    pub fn new(energy: f64) -> Self {
        let start = (2. * energy).sqrt();
        Self { start, raw: start }
    }
    pub fn active(&self) -> bool {
        self.start > 0.
    }
    pub fn axis(&self, velocity: Vec3) -> Vec3 {
        if self.active() {
            velocity * self.start.recip()
        } else {
            Vec3::ZERO
        }
    }
    pub fn value(self) -> f64 {
        self.raw.clamp(0., self.start)
    }
    /// A rigid projection is exact while this velocity stays at a
    /// limit. Test the full update before changing either contact.
    pub fn unchanged(self, delta: f64) -> bool {
        !self.active() || self.value() == (self.raw + delta).clamp(0., self.start)
    }
    /// Local slope of the clipped velocity coordinate.
    pub fn responds(self) -> bool {
        self.raw > 0. && self.raw < self.start
    }
    pub fn factor(self) -> f64 {
        if self.raw >= self.start {
            1.
        } else {
            self.raw.max(0.) / self.start
        }
    }
    /// Effective endpoint for the midpoint work rule. Choose w so
    /// (raw-start)(w+start)/2 = (value²-start²)/2 even at saturation.
    fn work_end(self) -> f64 {
        if self.raw < 0. {
            self.start * (self.raw / (self.start - self.raw))
        } else if self.raw > self.start {
            -self.start
        } else {
            self.raw
        }
    }
}

/// Exact scalar normal projection. Each moving surface adds compliance
/// only between the two limits of its internal velocity. Walk up to
/// two breakpoints per mode, with no allocation or iteration cap
/// depending on the ratio of the contacted member to total vehicle mass.
pub(super) fn normal_step<const N: usize>(
    error: f64,
    rigid_mass: f64,
    terms: [(Mode, f64); N],
) -> f64 {
    if terms.iter().all(|(m, _)| !m.active()) {
        return error * rigid_mass;
    }
    let sign = error.signum();
    let mut left = error.abs();
    let mut at = 0.;
    let intervals = terms.map(|(m, d)| {
        let slope = d * sign;
        if slope == 0. || !m.active() {
            return (0., 0., 0.);
        }
        let lo = -m.raw / slope;
        let hi = (m.start - m.raw) / slope;
        (lo.min(hi), lo.max(hi), d * d)
    });
    loop {
        let mut next = f64::INFINITY;
        let mut compliance = rigid_mass.recip();
        for (lo, hi, c) in intervals {
            if lo > at {
                next = next.min(lo);
            } else if hi > at {
                next = next.min(hi);
                compliance += c;
            }
        }
        let step = left / compliance;
        if !next.is_finite() || step <= next - at {
            return sign * (at + step);
        }
        left = (left - compliance * (next - at)).max(0.);
        at = next;
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Motion {
    pub mode: Mode,
    pub vel: Vec3,
    pub spin: Vec3,
    pub inv_mass: f64,
    pub inv_i: Tensor,
}

/// Bound the speed correction of one projection in m/s. Require every
/// normal and tangent row in a full pass to meet it before stopping.
#[inline]
pub(super) fn settled(push: f64, slide: Vec3, normal_mass: f64, tangent_mass: f64) -> bool {
    const EPS: f64 = 1e-10;
    push.abs() <= EPS * normal_mass && slide.dot(slide) <= (EPS * tangent_mass).powi(2)
}

impl Motion {
    #[inline]
    pub fn at(&self, arm: Vec3, axis: Vec3) -> Vec3 {
        self.vel + self.spin.cross(arm) + axis * self.mode.value()
    }

    pub fn work_end(&self, arm: Vec3, axis: Vec3) -> Vec3 {
        self.vel + self.spin.cross(arm) + axis * self.mode.work_end()
    }

    #[inline]
    pub fn apply(&mut self, arm: Vec3, axis: Vec3, impulse: Vec3) {
        self.mode.raw += axis.dot(impulse);
        self.apply_rigid(arm, impulse);
    }

    #[inline]
    pub fn apply_rigid(&mut self, arm: Vec3, impulse: Vec3) {
        self.vel = self.vel + impulse * self.inv_mass;
        self.spin = self.spin + self.inv_i.apply(arm.cross(impulse));
    }

    /// Exact inverse mass along the contact normal. Bound both
    /// eigenvalues of the rotation term on the tangent plane by their
    /// sum so a friction step remains dissipative on asymmetric hulls.
    pub fn compliance(&self, arm: Vec3, normal: Vec3, field: Vec3) -> (f64, f64) {
        let axis = arm.cross(normal);
        let turn = axis.dot(self.inv_i.apply(axis));
        let trace = arm.dot(arm) * self.inv_i.trace() - arm.dot(self.inv_i.apply(arm));
        // Normal response to vibration goes through normal_step. Bound
        // its tangential effect by the projected squared field magnitude.
        let slip = field - normal * field.dot(normal);
        (
            self.inv_mass + turn,
            self.inv_mass + (trace - turn).max(0.) + slip.dot(slip),
        )
    }
}

/// Project the accumulated tangent impulse onto the Coulomb disk.
/// Reuse this for pairs and for the one-sided terrain constraint.
#[inline]
pub(super) fn friction(
    previous: Vec3,
    velocity: Vec3,
    normal: Vec3,
    mass: f64,
    limit: f64,
) -> Vec3 {
    let slip = velocity - normal * velocity.dot(normal);
    let next = previous - slip * mass;
    let squared = next.dot(next);
    if squared > limit * limit {
        next * (limit / squared.sqrt())
    } else {
        next
    }
}

/// All simultaneous contacts sharing moving bodies have one finite work
/// budget. A row can return energy along another contact. Clipping that
/// negative term before summing would let the group spend too much.
#[derive(Default, Clone, Copy)]
pub(super) struct Loss {
    net: f64,
    removed: f64,
}

impl Loss {
    pub fn add(&mut self, signed: f64) {
        self.net += signed;
        self.removed += signed.max(0.);
    }

    pub fn scale(self) -> f64 {
        if self.net >= self.removed {
            1.
        } else {
            self.net.max(0.) / self.removed
        }
    }
}
