//! Direct block elimination for straight, ordered stacks. In the
//! longitudinal direction the midpoint operator separates into stretch
//! and twist. The two transverse planes have the same 2 by 2 blocks,
//! acting on (x, rotation.z) and (z, -rotation.x) respectively.
use super::{Deflection, Loads, Mass, MaybeUninit, Scratch, Spring, Step, Vec3};

#[derive(Default, Clone, Copy)]
struct Block {
    xx: f64,
    xq: f64,
    qx: f64,
    qq: f64,
    stretch: f64,
    twist: f64,
}
impl Block {
    fn diagonal(m: Mass) -> Self {
        Self {
            xx: m.kg,
            qq: m.inertia.diag.x,
            stretch: m.kg,
            twist: m.inertia.diag.y,
            ..Self::default()
        }
    }
    fn transpose(self) -> Self {
        Self {
            xq: self.qx,
            qx: self.xq,
            ..self
        }
    }
    fn apply(self, u: Vec3, q: Vec3) -> (Vec3, Vec3) {
        (
            Vec3::new(
                self.xx * u.x + self.xq * q.z,
                self.stretch * u.y,
                self.xx * u.z - self.xq * q.x,
            ),
            Vec3::new(
                self.qq * q.x - self.qx * u.z,
                self.twist * q.y,
                self.qq * q.z + self.qx * u.x,
            ),
        )
    }
    fn times(self, b: Self) -> Self {
        Self {
            xx: self.xx * b.xx + self.xq * b.qx,
            xq: self.xx * b.xq + self.xq * b.qq,
            qx: self.qx * b.xx + self.qq * b.qx,
            qq: self.qx * b.xq + self.qq * b.qq,
            stretch: self.stretch * b.stretch,
            twist: self.twist * b.twist,
        }
    }
    fn plus(self, b: Self) -> Self {
        Self {
            xx: self.xx + b.xx,
            xq: self.xq + b.xq,
            qx: self.qx + b.qx,
            qq: self.qq + b.qq,
            stretch: self.stretch + b.stretch,
            twist: self.twist + b.twist,
        }
    }
    fn reduced(self, b: Self) -> Self {
        // A Schur complement is symmetric. Use one rounding for the
        // mixed term in both planes.
        Self {
            xx: self.xx - b.xx,
            xq: self.xq - b.xq,
            qx: self.xq - b.xq,
            qq: self.qq - b.qq,
            stretch: self.stretch - b.stretch,
            twist: self.twist - b.twist,
        }
    }
    fn inverse(self) -> Option<Self> {
        let det = self.xx * self.qq - self.xq * self.xq;
        if !(det > 0. && self.xx > 0. && self.stretch > 0. && self.twist > 0.) {
            return None;
        }
        let c = det.recip();
        Some(Self {
            xx: self.qq * c,
            qq: self.xx * c,
            xq: -self.xq * c,
            qx: -self.xq * c,
            stretch: self.stretch.recip(),
            twist: self.twist.recip(),
        })
    }
}

// At arm r the rows are (1, -r) for shear and (t, 1-rt) for
// bending, t = shear stiffness times the force/turn coupling.
// Return both diagonal contributions and the negative of the
// upper off-diagonal block.
fn blocks(link: &Spring, beta: f64) -> (Block, Block, Block) {
    let (linear, angular, coupling) = link.k.axial_blocks();
    let t = linear.x * coupling;
    let k = beta * linear.x;
    let s = beta * angular.x;
    let frame = |r: f64, l: f64| {
        let a = 1. - r * t;
        let b = 1. - l * t;
        Block {
            xx: k + s * t * t,
            xq: -k * l + s * t * b,
            qx: -k * r + s * t * a,
            qq: k * r * l + s * a * b,
            stretch: beta * linear.y,
            twist: beta * angular.y,
        }
    };
    let a = link.ends.ra.y;
    let b = link.ends.rb.y;
    (frame(a, a), frame(b, b), frame(a, b))
}

impl Step<'_> {
    /// Eliminate from the free end to the root and substitute toward
    /// the tip. Retain r so a failed pivot or residual can use CG.
    pub(super) fn direct(&self, half: f64, r: &[Loads], a: &mut [Deflection]) -> bool {
        let n = r.len();
        // A pair is already inexpensive with the iterative solve.
        if n < 3 || self.springs.len() + 1 != n {
            return false;
        }
        let beta = half * (half + self.damping);
        let mut scratch = Scratch::new(n, MaybeUninit::uninit());
        let gain = super::init_slice(&mut scratch, |_| Block::default());
        let mut diag = Block::diagonal(self.masses[n - 1]);
        let mut rhs = r[n - 1];
        // For each parent p and child i, eliminate
        // D[i] a[i] - B^T a[p] = rhs[i]. Store the offset in a[i]
        // and gain D[i]^-1 B^T until the forward substitution.
        for (link, i) in self.springs.iter().zip((1..n).rev()) {
            if link.ends.b != i || link.ends.a != i - 1 {
                return false;
            }
            let (left, right, between) = blocks(link, beta);
            let Some(inv) = diag.plus(right).inverse() else {
                return false;
            };
            let (translation, rotation) = inv.apply(rhs.force, rhs.torque);
            a[i] = Deflection {
                translation,
                rotation,
            };
            gain[i] = inv.times(between.transpose());
            let (f, m) = between.apply(translation, rotation);
            rhs = Loads {
                force: r[i - 1].force + f,
                torque: r[i - 1].torque + m,
            };
            diag = Block::diagonal(self.masses[i - 1])
                .plus(left)
                .reduced(between.times(gain[i]));
        }
        let Some(inv) = diag.inverse() else {
            return false;
        };
        let (translation, rotation) = inv.apply(rhs.force, rhs.torque);
        a[0] = Deflection {
            translation,
            rotation,
        };
        for i in 1..n {
            let prev = a[i - 1];
            let (translation, rotation) = gain[i].apply(prev.translation, prev.rotation);
            a[i] = a[i]
                + Deflection {
                    translation,
                    rotation,
                };
        }
        // Check the unmodified socket operator at the same mass-weighted
        // tolerance as the iterative path. This also guards ill-conditioned
        // mass ratios and very stiff or very short members.
        let mut tmp = Scratch::new(n, MaybeUninit::uninit());
        let actual = self.multiply::<true>(&a[..n], &mut tmp, half, &[]);
        let mut norm = 0.;
        let mut residual = 0.;
        for i in 0..n {
            let m = self.masses[i];
            let e = Loads {
                force: r[i].force - actual[i].force,
                torque: r[i].torque - actual[i].torque,
            };
            residual += m.acceleration::<true>(e).work(e);
            norm += m.acceleration::<true>(r[i]).work(r[i]);
        }
        let tolerance = super::tolerance(norm);
        if norm <= tolerance {
            a[..n].fill(Deflection::default());
            return norm.is_finite();
        }
        norm.is_finite() && residual <= tolerance
    }
}

#[cfg(test)]
#[test]
fn t04_recover_all_motion_on_straight_stacks() {
    use super::{DAMPING, Scratch, Structure};
    use crate::craft::Craft;
    for n in [3, 8, 64, 257] {
        let craft = Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(n - 2))).unwrap();
        let frame = Structure::new(&craft, &craft.check());
        let stack = &frame.stacks[0];
        let masses: Vec<_> = stack
            .members
            .iter()
            .enumerate()
            .map(|(i, m)| {
                Mass::new(
                    m,
                    if i > 0 && i + 1 < n {
                        ((i * 491) % 2200) as f64
                    } else {
                        0.
                    },
                )
            })
            .collect();
        let step = Step {
            masses: &masses,
            springs: &stack.springs,
            history: &[],
            patch: &[],
            damping: DAMPING,
        };
        // Manufacture the load with the full, uncondensed socket operator.
        // Off-center joints couple the two lateral motions to opposite turns.
        let solution: Vec<_> = (0..n)
            .map(|i| {
                let (u, v) = (0.71 * i as f64).sin_cos();
                Deflection {
                    translation: Vec3::new(u, v, u - v),
                    rotation: Vec3::new(v - u, u + v, v),
                }
            })
            .collect();
        let mut product = Scratch::new(n, MaybeUninit::uninit());
        let mut solved = vec![Deflection::default(); n];
        for half in [5e-6, 0.5 / 960., 0.5 / 60.] {
            let load = step.multiply::<false>(&solution, &mut product, half, &[]);
            assert!(step.direct(half, load, &mut solved));
            for (&actual, &expected) in solved.iter().zip(&solution) {
                let error = actual - expected;
                assert!(error.translation.len() < 1e-8 && error.rotation.len() < 1e-8);
            }
        }
    }
}
