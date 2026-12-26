//! Velocity constraints for articulations. Store the Jacobian and its
//! inverse-inertia response in one local frame for the entire solve.
use super::{Motion, Vec3};

#[derive(Clone, Copy)]
pub(super) struct Axis {
    pub linear: Vec3,
    pub angular: [Vec3; 2],
}

impl Axis {
    // Both impulses act on the same line through the moving anchor.
    // This includes the rotation of a sliding guide about its own base.
    pub fn line(n: Vec3, arms: [Vec3; 2]) -> Self {
        Self {
            linear: n,
            angular: arms.map(|r| r.cross(n)),
        }
    }
    pub fn couple(n: Vec3) -> Self {
        Self {
            linear: Vec3::ZERO,
            angular: [n; 2],
        }
    }
    pub fn speed(&self, a: &Motion, b: &Motion) -> f64 {
        self.linear.dot(b.vel - a.vel) + self.angular[1].dot(b.spin) - self.angular[0].dot(a.spin)
    }
}

// Classify each row once for all passes of this contact solve.
// An open stop still supplies speeds to the continuous limit test.
enum Projection {
    Locked,
    Spring(f64),
    Limited([f64; 2]),
    Inactive,
}

pub(super) struct Row {
    pair: [usize; 2],
    axis: Axis,
    turn: [Vec3; 2],
    goal: f64,
    effective: f64,
    projection: Projection,
    before: f64,
    pub impulse: f64,
    couple: bool,
}

impl Row {
    pub fn new(pair: [usize; 2], axis: Axis, state: &[Motion], goal: f64, range: [f64; 2]) -> Self {
        let [a, b] = pair.map(|i| &state[i]);
        let [x, y] = axis.angular;
        let turn = [a.inv_i.apply(x), b.inv_i.apply(y)];
        let response = axis.linear.dot(axis.linear) * (a.inv_mass + b.inv_mass)
            + x.dot(turn[0])
            + y.dot(turn[1]);
        debug_assert!(response > 0.);
        Self {
            pair,
            axis,
            turn,
            goal,
            effective: response.recip(),
            projection: if range == super::LOCK {
                Projection::Locked
            } else if range.map(f64::to_bits) == [0; 2] {
                // A motor can request -0. Its signed effort is checkpointed.
                Projection::Inactive
            } else {
                Projection::Limited(range)
            },
            before: axis.speed(a, b),
            impulse: 0.,
            couple: axis.linear == Vec3::ZERO,
        }
    }

    /// Implicit midpoint Kelvin-Voigt suspension. The spring acts on
    /// x + h * mean_rate/2 and the damper acts on mean_rate. Substituting
    /// mean_rate = (start + end)/2 gives one compliant velocity row.
    pub fn suspension(mut self, x: f64, k: f64, damping: f64, h: f64) -> Self {
        let resistance = 0.5 * damping + 0.25 * h * k;
        self.goal = -k * x / resistance - self.before;
        let softness = (h * resistance).recip();
        self.projection = Projection::Spring(softness);
        self.effective = (self.effective.recip() + softness).recip();
        self
    }

    // A joint's rows all act on the same pair in emission order. Borrow
    // the two members once so successive projections can reuse their
    // velocities and spins without looking up either body again.
    pub fn solve_joint(rows: &mut [Self], motion: &mut [Motion]) -> f64 {
        let Some(first) = rows.first() else { return 0. };
        let pair = first.pair;
        let [a, b] = motion
            .get_disjoint_mut(pair)
            .expect("distinct joint members");
        let mut peak = 0_f64;
        for row in rows {
            debug_assert_eq!(row.pair, pair);
            peak = peak.max(row.project(a, b));
        }
        peak
    }

    pub fn solve(&mut self, motion: &mut [Motion]) -> f64 {
        let [a, b] = motion
            .get_disjoint_mut(self.pair)
            .expect("distinct joint members");
        self.project(a, b)
    }

    #[inline(always)]
    fn project(&mut self, a: &mut Motion, b: &mut Motion) -> f64 {
        let speed = if self.couple {
            self.axis.angular[1].dot(b.spin) - self.axis.angular[0].dot(a.spin)
        } else {
            self.axis.speed(a, b)
        };
        let old = self.impulse;
        let error = self.goal - speed;
        self.impulse = match self.projection {
            Projection::Locked => old + error * self.effective,
            Projection::Spring(softness) => old + (error - softness * old) * self.effective,
            Projection::Limited([lo, hi]) => (old + error * self.effective).clamp(lo, hi),
            Projection::Inactive => return 0.,
        };
        let change = self.impulse - old;
        if change == 0. {
            return 0.;
        }
        if !self.couple {
            let linear = self.axis.linear * change;
            a.vel = a.vel - linear * a.inv_mass;
            b.vel = b.vel + linear * b.inv_mass;
        }
        a.spin = a.spin - self.turn[0] * change;
        b.spin = b.spin + self.turn[1] * change;
        change.abs() / self.effective
    }

    /// Signed kinetic work. Use the final projected velocities including
    /// contributions from every other constraint, never intermediate passes.
    pub fn work(&self, motion: &[Motion]) -> f64 {
        self.impulse * self.mean(motion)
    }

    pub fn mean(&self, motion: &[Motion]) -> f64 {
        0.5 * (self.before + self.speed(motion))
    }
    pub fn speed(&self, motion: &[Motion]) -> f64 {
        let [a, b] = self.pair;
        self.axis.speed(&motion[a], &motion[b])
    }
    pub fn add_to(&self, r: &mut super::Transmitted) {
        let j = self.impulse;
        if j != 0. {
            r.push = r.push + self.axis.linear * j;
            r.angular[0] = r.angular[0] - self.axis.angular[0] * j;
            r.angular[1] = r.angular[1] + self.axis.angular[1] * j;
        }
    }
    pub fn initial(&self) -> f64 {
        self.before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inertia::Tensor;

    #[test]
    fn joint_rows_match_scalar_impulses() {
        let mass: [f64; 2] = [2., 4.];
        let inertia: [f64; 2] = [3., 5.];
        let centers = [Vec3::Y * -2., Vec3::Y];
        let velocities = [Vec3::new(1., 0.2, -0.1), Vec3::new(-0.5, 0.4, 0.3)];
        let spins = [Vec3::new(0.1, 0.2, 0.3), Vec3::new(-0.2, 0.1, -0.4)];
        let start: [Motion; 2] = std::array::from_fn(|i| Motion {
            vel: velocities[i],
            spin: spins[i],
            inv_mass: mass[i].recip(),
            inv_i: Tensor::symmetric(|v| v * inertia[i].recip()),
            ..Motion::default()
        });
        let momentum = |state: &[Motion; 2]| {
            let pa = state[0].vel * mass[0];
            let pb = state[1].vel * mass[1];
            let angular = centers[0].cross(pa)
                + centers[1].cross(pb)
                + state[0].spin * inertia[0]
                + state[1].spin * inertia[1];
            (pa + pb, angular)
        };
        let (linear_before, angular_before) = momentum(&start);
        let lock = super::super::LOCK;
        let line = Axis::line(Vec3::X, centers.map(|r| Vec3::ZERO - r));
        let couple = Axis::couple(Vec3::Z);
        let spring = [0.3, 12., 1.5, 0.1];
        for (name, pure_couple, goal, range, suspension) in [
            ("couple", true, 0., lock, None),
            ("line lock", false, 0., lock, None),
            ("positive drive", false, 0.7, [0., 0.2], None),
            ("negative drive", false, -2., [-0.1, 0.], None),
            ("within drive limits", false, 0.25, [-1., 1.], None),
            ("signed effort", true, -1., [-0.; 2], None),
            ("open stop", false, 1., [0., 0.], None),
            ("suspension", false, 0., lock, Some(spring)),
        ] {
            // The line passes through the origin. Its +X impulse has
            // signed Z lever arms -2 and +1 about the two mass centers.
            let (axis, linear, [ra, rb]): (_, f64, [f64; 2]) = if pure_couple {
                (couple, 0., [1., 1.])
            } else {
                (line, 1., [-2., 1.])
            };
            let before =
                linear * (velocities[1].x - velocities[0].x) + rb * spins[1].z - ra * spins[0].z;
            let response = linear * (mass[0].recip() + mass[1].recip())
                + ra * ra / inertia[0]
                + rb * rb / inertia[1];
            let mut row = Row::new([0, 1], axis, &start, goal, range);
            let impulse = if let Some([x, stiffness, damping, dt]) = suspension {
                row = row.suspension(x, stiffness, damping, dt);
                // J = -dt * (k*x + (c + k*dt/2) * (before + response*J/2)).
                let rate = damping + stiffness * dt / 2.;
                -dt * (stiffness * x + rate * before) / (1. + dt * rate * response / 2.)
            } else {
                ((goal - before) / response).clamp(range[0], range[1])
            };
            let mut state = start;
            Row::solve_joint(std::slice::from_mut(&mut row), &mut state);
            assert!((row.impulse - impulse).abs() < 1e-12, "{name}");
            if impulse == 0. {
                assert_eq!(row.impulse.to_bits(), impulse.to_bits(), "{name}");
            }
            assert!(row.solve(&mut state) < 1e-12, "{name}: repeated solve");
            for (i, signed_impulse, lever) in [(0, -impulse, ra), (1, impulse, rb)] {
                let vel = velocities[i] + Vec3::X * (linear * signed_impulse / mass[i]);
                let spin = spins[i] + Vec3::Z * (lever * signed_impulse / inertia[i]);
                assert!((state[i].vel - vel).len() < 1e-12, "{name}, body {i}");
                assert!((state[i].spin - spin).len() < 1e-12, "{name}, body {i}");
            }
            assert!(
                (row.speed(&state) - (before + response * impulse)).abs() < 1e-12,
                "{name}"
            );
            let (linear_after, angular_after) = momentum(&state);
            assert!((linear_after - linear_before).len() < 1e-12, "{name}");
            assert!((angular_after - angular_before).len() < 1e-12, "{name}");
        }
    }
}
