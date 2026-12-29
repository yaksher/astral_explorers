//! Implicit midpoint integration of a component during a short load.
//! For x' = v, M v' = f - Bᵀ K (Bx - rest + τ Bv), the midpoint
//! acceleration satisfies
//! (M + h/2 (h/2 + τ) Bᵀ K B) a = f - Bᵀ K (B(x + (h/2 + τ)v) - rest).
//! B evaluates both endpoint twists at their common socket. Apply the
//! operator by two endpoint scatters per seam, without a dense 6N matrix.
use super::{
    Deflection, Joint, Loads, Member, Set, Tensor, Vec3,
    frame::{Stiffness, moment, product},
};
use crate::scratch::Scratch;
use std::mem::MaybeUninit;
use std::sync::{Arc, Weak};

#[path = "bridge.rs"]
pub(super) mod bridge;
#[path = "stack_solve.rs"]
mod stack_solve;
#[path = "tree_solve.rs"]
mod tree_solve;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Mass {
    kg: f64,
    inv_kg: f64,
    inertia: Tensor,
    inverse: Tensor,
}

impl Mass {
    pub fn new(m: &Member, propellant: f64) -> Self {
        let kg = m.dry + propellant;
        let mut inertia = Tensor::default();
        inertia.accumulate(m.own, kg);
        Self {
            kg,
            inv_kg: kg.recip(),
            inertia,
            inverse: inertia.inverse(),
        }
    }

    fn apply<const AXIAL: bool>(self, x: Deflection) -> Loads {
        Loads {
            force: x.translation * self.kg,
            torque: product::<AXIAL>(self.inertia, x.rotation),
        }
    }

    fn acceleration<const AXIAL: bool>(self, w: Loads) -> Deflection {
        Deflection {
            translation: w.force * self.inv_kg,
            rotation: product::<AXIAL>(self.inverse, w.torque),
        }
    }

    pub fn energy(self, v: Deflection) -> f64 {
        0.5 * v.work(self.apply::<false>(v))
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Ends {
    pub a: usize,
    pub b: usize,
    pub ra: Vec3,
    pub rb: Vec3,
}

impl Ends {
    pub fn relative(self, x: &[Deflection]) -> Deflection {
        x[self.b].shifted(self.rb) - x[self.a].shifted(self.ra)
    }

    /// Scatter a socket wrench using the transpose of the very same
    /// operator. Equal and opposite forces act at one point in space.
    pub(super) fn scatter(self, out: &mut [Loads], w: Loads, scale: f64) {
        self.distribute::<false>(out, w, scale)
    }
    fn distribute<const AXIAL: bool>(self, out: &mut [Loads], w: Loads, scale: f64) {
        let f = w.force * scale;
        let m = w.torque * scale;
        out[self.a].force = out[self.a].force - f;
        out[self.a].torque = out[self.a].torque - m - moment::<AXIAL>(self.ra, f);
        out[self.b].force = out[self.b].force + f;
        out[self.b].torque = out[self.b].torque + m + moment::<AXIAL>(self.rb, f);
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Spring {
    pub id: usize,
    pub ends: Ends,
    pub k: Stiffness,
    orientation: f64,
}

impl Spring {
    fn axial(&self) -> bool {
        let along_y = |v: Vec3| v.x == 0. && v.z == 0.;
        along_y(self.ends.ra) && along_y(self.ends.rb) && self.k.axial()
    }

    fn displacement<const AXIAL: bool>(&self, p: &[Deflection]) -> Deflection {
        if !AXIAL {
            return self.ends.relative(p);
        }
        let Ends { a, b, ra, rb } = self.ends;
        let u = p[a].translation - moment::<true>(ra, p[a].rotation);
        let v = p[b].translation - moment::<true>(rb, p[b].rotation);
        Deflection {
            translation: v - u,
            rotation: p[b].rotation - p[a].rotation,
        }
    }

    pub fn elastic(&self, x: &[Deflection], history: &[Set]) -> Deflection {
        self.ends.relative(x) - history[self.id].rest() * self.orientation
    }
}

pub(super) fn springs(members: &[Member], joints: &[Joint]) -> Vec<Spring> {
    joints
        .iter()
        .map(|j| Spring {
            id: j.id,
            k: j.flexibility.stiffness(),
            orientation: if j.reversed { -1. } else { 1. },
            ends: Ends {
                a: j.parent,
                b: j.child,
                ra: j.socket - members[j.parent].center,
                rb: j.socket - members[j.child].center,
            },
        })
        .collect()
}

/// Unilateral normal spring between two points. Stiffness in N/m,
/// positive rest gap for clearance, normal from a to b.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Normal {
    pub ends: Ends,
    pub normal: Vec3,
    pub gap: f64,
    pub stiffness: f64,
}

impl Normal {
    pub(super) fn distance(&self, x: &[Deflection]) -> f64 {
        self.normal.dot(self.ends.relative(x).translation)
    }

    /// Work-conjugate average force and the magnitude of its derivative
    /// with respect to the midpoint gap. On a crossing only part of the
    /// chord is compressed. Integrate that triangle exactly. In all four
    /// cases F * (end - start) is the decrease in contact spring energy.
    pub(super) fn mean(&self, start: f64, end: f64) -> (f64, f64) {
        Self::mean_pressure(self.stiffness, start, end)
    }

    fn mean_pressure(k: f64, start: f64, end: f64) -> (f64, f64) {
        if start >= 0. && end >= 0. {
            (0., 0.)
        } else if start <= 0. && end <= 0. {
            (-0.5 * k * (start + end), k)
        } else if start > 0. {
            let fraction = -end / (start - end);
            (-0.5 * k * end * fraction, k * fraction * (2. - fraction))
        } else {
            let fraction = -start / (end - start);
            (-0.5 * k * start * fraction, k * fraction * fraction)
        }
    }

    fn load(&self, force: f64) -> Loads {
        Loads {
            force: self.normal * force,
            torque: Vec3::ZERO,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Substep<'a> {
    h: f64,
    tree: Option<&'a [tree_solve::Block]>,
}

#[cfg(test)]
impl From<f64> for Substep<'_> {
    fn from(h: f64) -> Self {
        Self { h, tree: None }
    }
}

fn axial(springs: &[Spring], masses: &[Mass]) -> bool {
    springs.iter().all(Spring::axial)
        && masses
            .iter()
            .all(|m| m.inertia.axially_symmetric() && m.inverse.axially_symmetric())
}

pub(super) struct Step<'a> {
    pub masses: &'a [Mass],
    pub springs: &'a [Spring],
    pub history: &'a [Set],
    pub damping: f64,
    pub patch: &'a [Normal],
}

// A broken stage often leaves only two or three active parts.
// Initialize just the live entries, even when scratch space stays inline.
#[inline]
fn init_slice<T: Copy>(
    slots: &mut [MaybeUninit<T>],
    mut value: impl FnMut(usize) -> T,
) -> &mut [T] {
    for (i, slot) in slots.iter_mut().enumerate() {
        slot.write(value(i));
    }
    // SAFETY: The loop wrote one valid T to every element of this
    // slice. A panic cannot reach this conversion. The returned borrow
    // is exclusive and covers only those slots, and T has no drop glue.
    unsafe { slots.assume_init_mut() }
}

// Squared residual in the mass-inverse norm.
fn tolerance(norm: f64) -> f64 {
    1e-26_f64.max(norm * 1e-18)
}

impl Step<'_> {
    // Keep the mass and spring product inside the CG iteration. Most
    // released boosters have only two members per product.
    #[inline(always)]
    fn multiply<'o, const AXIAL: bool>(
        &self,
        p: &[Deflection],
        out: &'o mut [MaybeUninit<Loads>],
        half: f64,
        tangent: &[f64],
    ) -> &'o [Loads] {
        let beta = half * (half + self.damping);
        let out = init_slice(out, |i| self.masses[i].apply::<AXIAL>(p[i]));
        for link in self.springs {
            let load = link.k.response::<AXIAL>(link.displacement::<AXIAL>(p));
            link.ends.distribute::<AXIAL>(out, load, beta);
        }
        for (c, &k) in self.patch.iter().zip(tangent) {
            if k > 0. {
                c.ends.scatter(out, c.load(c.distance(p) * k), half * half);
            }
        }
        out
    }

    fn check_solution<const AXIAL: bool>(
        &self,
        half: f64,
        r: &[Loads],
        a: &mut [Deflection],
    ) -> bool {
        let n = r.len();
        // Check the unmodified socket operator at the same mass-weighted
        // tolerance as the iterative path. This also guards ill-conditioned
        // mass ratios and very stiff or very short members.
        let mut tmp = Scratch::new(n, MaybeUninit::uninit());
        let actual = self.multiply::<AXIAL>(&a[..n], &mut tmp, half, &[]);
        let mut norm = 0.;
        let mut residual = 0.;
        for i in 0..n {
            let m = self.masses[i];
            let e = Loads {
                force: r[i].force - actual[i].force,
                torque: r[i].torque - actual[i].torque,
            };
            residual += m.acceleration::<AXIAL>(e).work(e);
            norm += m.acceleration::<AXIAL>(r[i]).work(r[i]);
        }
        let tolerance = tolerance(norm);
        if norm <= tolerance {
            a[..n].fill(Deflection::default());
            return norm.is_finite();
        }
        norm.is_finite() && residual <= tolerance
    }

    /// Try the matching direct solve, then mass-preconditioned conjugate
    /// gradients. Only trial scratch changes until the residual and the
    /// contact active set have passed.
    fn solve(
        &self,
        half: f64,
        tree: Option<&[tree_solve::Block]>,
        tangent: &[f64],
        r: &mut [Loads],
        a: &mut [Deflection],
    ) -> bool {
        // Active wall pressure changes the matrix. A rejected factor or
        // residual leaves the original loads intact for the iterative solve.
        if tangent.is_empty() && tree.is_some_and(|blocks| self.tree(blocks, half, r, a)) {
            return true;
        }
        if axial(self.springs, self.masses) {
            (tangent.is_empty() && self.direct(half, r, a)) || self.cg::<true>(half, tangent, r, a)
        } else {
            self.cg::<false>(half, tangent, r, a)
        }
    }

    fn cg<const AXIAL: bool>(
        &self,
        half: f64,
        tangent: &[f64],
        r: &mut [Loads],
        a: &mut [Deflection],
    ) -> bool {
        let n = r.len();
        let mut p = Scratch::new(n, MaybeUninit::uninit());
        let mut product = Scratch::new(n, MaybeUninit::uninit());
        let mut z = Scratch::new(n, MaybeUninit::uninit());
        let mut norm = 0.;
        let p = init_slice(&mut p, |i| {
            a[i] = Deflection::default();
            let v = self.masses[i].acceleration::<AXIAL>(r[i]);
            norm += v.work(r[i]);
            v
        });
        let tolerance = tolerance(norm);
        if norm <= tolerance {
            return norm.is_finite();
        }
        for _ in 0..64 {
            let product = self.multiply::<AXIAL>(p, &mut product, half, tangent);
            let mut denom = 0.;
            for i in 0..n {
                denom += p[i].work(product[i]);
            }
            if denom <= 0. || !denom.is_finite() {
                return false;
            }
            let amount = norm / denom;
            let mut next = 0.;
            let z = init_slice(&mut z, |i| {
                a[i] = a[i] + p[i] * amount;
                r[i].force = r[i].force - product[i].force * amount;
                r[i].torque = r[i].torque - product[i].torque * amount;
                let v = self.masses[i].acceleration::<AXIAL>(r[i]);
                next += v.work(r[i]);
                v
            });
            if next <= tolerance {
                return next.is_finite();
            }
            let ratio = next / norm;
            for i in 0..n {
                p[i] = z[i] + p[i] * ratio;
            }
            norm = next;
        }
        false
    }

    #[cfg(test)]
    #[must_use]
    pub fn acceleration(
        &self,
        h: f64,
        x: &[Deflection],
        v: &[Deflection],
        f: &[Loads],
        a: &mut [Deflection],
        scratch: &mut [f64],
    ) -> bool {
        self.accelerate(Substep { h, tree: None }, x, v, f, a, scratch)
    }

    /// Solve unilateral and bonded reactions together. Each Newton
    /// correction uses a nonnegative tangent stiffness. The constitutive
    /// residual is checked at the solved end gap, including contact that
    /// starts or ends within this interval. Only scratch is changed if a
    /// trial needs subdivision.
    fn accelerate(
        &self,
        Substep { h, tree }: Substep<'_>,
        x: &[Deflection],
        v: &[Deflection],
        f: &[Loads],
        a: &mut [Deflection],
        scratch: &mut [f64],
    ) -> bool {
        let n = self.masses.len();
        let half = 0.5 * h;
        let mut sample = Scratch::new(n, MaybeUninit::uninit());
        let mut rhs = Scratch::new(n, MaybeUninit::uninit());
        let sample = init_slice(&mut sample, |i| x[i] + v[i] * (half + self.damping));
        let count = self.patch.len();
        let (source, tangent) = scratch[..2 * count].split_at_mut(count);
        for (i, c) in self.patch.iter().enumerate() {
            let start = c.gap + c.distance(x);
            (source[i], tangent[i]) = c.mean(start, start + h * c.distance(v));
        }
        for _ in 0..8 {
            let rhs = rhs.write_copy_of_slice(&f[..n]);
            for link in self.springs {
                let load = link.k.load(link.elastic(sample, self.history));
                link.ends.scatter(rhs, load, -1.);
            }
            for (c, &p) in self.patch.iter().zip(&*source) {
                if p != 0. {
                    c.ends.scatter(rhs, c.load(p), 1.);
                }
            }
            let active = if tangent.iter().any(|&k| k > 0.) {
                &*tangent
            } else {
                &[]
            };
            if !self.solve(half, tree, active, rhs, a) {
                return false;
            }
            let mut matched = true;
            for (i, c) in self.patch.iter().enumerate() {
                let start = c.gap + c.distance(x);
                let delta = half * half * c.distance(a);
                let end = start + h * c.distance(v) + 2. * delta;
                let (force, k) = c.mean(start, end);
                // The affine prediction was source - tangent * delta.
                let predicted = source[i] - tangent[i] * delta;
                matched &= (force - predicted).abs() <= 1e-12 * c.stiffness;
                source[i] = force + k * delta;
                tangent[i] = k;
            }
            if matched {
                return true;
            }
        }
        false
    }

    /// The response to pulse strength is affine only while every
    /// spring stays on the same side of its rest gap. The two extreme
    /// trials bound all intermediate strengths in that case.
    fn same_branch(
        &self,
        h: f64,
        x: &[Deflection],
        v: &[Deflection],
        free: &[Deflection],
        full: &[Deflection],
    ) -> bool {
        self.patch.iter().all(|c| {
            let start = c.gap + c.distance(x);
            let end = start + h * c.distance(v);
            let a = end + 0.5 * h * h * c.distance(free);
            let b = end + 0.5 * h * h * c.distance(full);
            (start >= 0. && a >= 0. && b >= 0.) || (start <= 0. && a <= 0. && b <= 0.)
        })
    }

    /// Commit once, returning the energy dissipated by viscous strain
    /// rates. The undamped midpoint scheme preserves quadratic energy.
    pub fn commit(
        &self,
        h: f64,
        x: &mut [Deflection],
        v: &mut [Deflection],
        a: &[Deflection],
    ) -> f64 {
        let mut loss = 0.;
        let mut midpoint = Scratch::new(self.masses.len(), MaybeUninit::uninit());
        let midpoint = init_slice(&mut midpoint, |i| {
            let mid = v[i] + a[i] * (0.5 * h);
            x[i] = x[i] + mid * h;
            v[i] = v[i] + a[i] * h;
            mid
        });
        if self.damping > 0. {
            for link in self.springs {
                let rate = link.ends.relative(midpoint);
                loss += rate.work(link.k.load(rate));
            }
        }
        loss * (h * self.damping)
    }
}

use super::{Impact, Material, PULSE_TIME, Relief, Stack, Stage, Stress, Structure};
const DAMPING: f64 = 0.0015;

// This limits only internal vibration. The collision already delivered
// the full bulk impulse and torque. Sum magnitudes so opposing loads
// cannot hide a large drive. Count each couple at a one-metre arm.
fn light_pulse(masses: &[Mass], loads: &[Loads], tail: &[Impact], energy: f64) -> bool {
    let mass = masses.iter().map(|m| m.kg).sum::<f64>();
    let magnitude = |f: Vec3, t: Vec3| f.len() + t.len();
    // At most 0.5 m/s worth of energy, 1 m/s of pending impulse
    // per unit mass and 1 m/s² of external loading.
    energy <= 0.125 * mass
        && tail
            .iter()
            .map(|p| magnitude(p.force, p.torque))
            .sum::<f64>()
            <= mass
        && loads
            .iter()
            .map(|p| magnitude(p.force, p.torque))
            .sum::<f64>()
            <= mass
}

/// Retain one immutable operator for an encounter side or vibrating frame.
/// Loads, port locations and plastic offsets change only the right hand side.
#[derive(Clone, Default, Debug)]
pub(crate) struct PressureFactor(Option<Arc<PreparedTree>>);

#[derive(Debug)]
struct PreparedTree {
    // A weak handle prevents address reuse. Arc::make_mut also dissociates
    // it on a mass or geometry edit even if there is just one strong owner.
    stacks: Weak<Vec<Stack>>,
    row: usize,
    fuel: Box<[f64]>,
    h: f64,
    blocks: Box<[tree_solve::Block]>,
}

impl PressureFactor {
    fn get(
        &self,
        stacks: &Arc<Vec<Stack>>,
        row: usize,
        fuel: &[f64],
        h: f64,
    ) -> Option<&[tree_solve::Block]> {
        let saved = self.0.as_ref()?;
        (saved.stacks.as_ptr() == Arc::as_ptr(stacks)
            && saved.row == row
            && saved.h == h
            && saved.fuel.len() == fuel.len()
            && saved
                .fuel
                .iter()
                .zip(fuel)
                .all(|(a, b)| a.to_bits() == b.to_bits()))
        .then_some(&saved.blocks)
    }

    fn prepare(
        &mut self,
        stacks: &Arc<Vec<Stack>>,
        row: usize,
        fuel: &[f64],
        h: f64,
        masses: &[Mass],
    ) -> Option<&[tree_solve::Block]> {
        if self.get(stacks, row, fuel, h).is_none() {
            let springs = &stacks[row].springs;
            let mut storage = tree_solve::storage(masses, springs);
            let blocks = tree_solve::prepare(masses, springs, 0.5 * h, DAMPING, &mut storage)?;
            self.0 = Some(Arc::new(PreparedTree {
                stacks: Arc::downgrade(stacks),
                row,
                fuel: fuel.into(),
                h,
                blocks: blocks.into(),
            }));
        }
        Some(&self.0.as_ref()?.blocks)
    }
}

fn projected_work(
    tail: &[Impact],
    v: &[Deflection],
    a: &[Deflection],
    h: f64,
    fraction: f64,
) -> f64 {
    let mut work = 0.;
    for (i, p) in tail.iter().enumerate() {
        let midpoint = v[i] + a[i] * (0.5 * h);
        work += midpoint.translation.dot(p.force) + midpoint.rotation.dot(p.torque);
    }
    fraction * work
}

/// At fixed state the implicit midpoint acceleration is affine in
/// forcing, so internal work at a partial load s has the form
/// s*unforced+s²*(full-unforced). Solve for its positive root only
/// when the original trial would overdraw the contact's kinetic loss.
fn admissible_fraction(unforced: f64, full: f64, available: f64) -> f64 {
    debug_assert!(full > available && available >= 0.);
    let slope = (full - unforced).max(0.);
    let root = (unforced * unforced + 4. * slope * available).sqrt();
    if unforced < 0. {
        (root - unforced) / (2. * slope)
    } else if available == 0. {
        0.
    } else {
        2. * available / (root + unforced)
    }
}

/// Remove the six free modes in the current mass metric. Local solver
/// roundoff, staging and consumption must never impart bulk momentum.
fn bulk(stack: &Stack, masses: &[Mass], relief: &Relief, poses: &[Deflection]) -> Deflection {
    let mut linear = Vec3::ZERO;
    let mut angular = Vec3::ZERO;
    for (i, p) in stack.members.iter().enumerate() {
        let w = masses[i].apply::<false>(poses[i]);
        linear = linear + w.force;
        angular = angular + w.torque + (p.center - relief.center).cross(w.force);
    }
    Deflection {
        translation: linear * relief.mass.recip(),
        rotation: relief.inverse.apply(angular),
    }
}

fn project(
    stack: &Stack,
    masses: &[Mass],
    relief: &Relief,
    poses: &mut [Deflection],
    origin: Deflection,
) {
    let drift = bulk(stack, masses, relief, poses) - origin.shifted(relief.center);
    for (i, p) in stack.members.iter().enumerate() {
        poses[i] = poses[i] - drift.shifted(p.center - relief.center);
    }
}

impl Structure {
    /// Capture mean displacement in this component's *new* mass metric.
    /// Positions must stay continuous. Mean velocity, on the other hand,
    /// is now carried by the parent rigid body and must be subtracted.
    pub(crate) fn rebase(&mut self, stages: &[Stage]) {
        let row = stages.len() - 1;
        let stack = &self.stacks[row];
        let fuel = &stages[row].loads;
        let relief = stack.balance(fuel, Vec3::ZERO, &mut []);
        let n = stack.members.len();
        let mut masses = Scratch::new(n, Mass::default());
        let mut x = Scratch::new(n, Deflection::default());
        for (i, p) in stack.members.iter().enumerate() {
            masses[i] = Mass::new(p, fuel[i]);
            x[i] = self.pose[p.id];
        }
        self.reference = bulk(stack, &masses, &relief, &x).shifted(relief.center * -1.);
        if !self.rates.is_empty() {
            for (i, p) in stack.members.iter().enumerate() {
                x[i] = self.rates[p.id];
            }
            project(stack, &masses, &relief, &mut x, Deflection::default());
            for (i, p) in stack.members.iter().enumerate() {
                self.rates[p.id] = x[i];
            }
        }
    }

    /// Work of J exp(-t/T)/T on a resting linear frame, excluding rigid
    /// translation and rotation. In Laplace space the input at s=1/T is
    /// J/2. Contract its velocity response there with J/T to get
    /// W = Jᵀ [M + T(T + damping) K]⁻¹ J / 2. The midpoint operator
    /// already has this form. Use the current wall tangent as an estimate.
    /// Only the split of a finite work allowance depends on this estimate.
    /// The live solve still follows each gap, rate, yield and fracture.
    #[inline(never)]
    pub fn pulse_work(&mut self, row: usize, fuel: &[f64], source: &mut [Loads]) -> Option<f64> {
        let stack = &self.stacks[row];
        let n = stack.members.len();
        if n <= 1 {
            return Some(0.);
        }
        let source = &mut source[..n];
        stack.balance(fuel, Vec3::ZERO, source);
        let mut masses = Scratch::new(n, Mass::default());
        let mut dv = Scratch::new(n, Deflection::default());
        let mut rhs = Scratch::new(n, Loads::default());
        for (i, m) in stack.members.iter().enumerate() {
            masses[i] = Mass::new(m, fuel[i]);
        }
        let step = Step {
            masses: &masses,
            springs: &stack.springs,
            history: &self.history,
            damping: DAMPING,
            patch: &stack.walls.rows,
        };
        let tangent = &mut self.scratch[..step.patch.len()];
        if !tangent.is_empty() {
            for (i, m) in stack.members.iter().enumerate() {
                dv[i] = self.pose[m.id];
            }
            for (k, c) in tangent.iter_mut().zip(step.patch) {
                *k = if c.gap + c.distance(&dv) < 0. {
                    c.stiffness
                } else {
                    0.
                };
            }
        }
        rhs.copy_from_slice(source);
        if !step.solve(PULSE_TIME, None, tangent, &mut rhs, &mut dv) {
            return None;
        }
        let work = 0.5 * dv.iter().zip(source).map(|(v, j)| v.work(*j)).sum::<f64>();
        work.is_finite().then_some(work.max(0.))
    }

    pub fn vibrating(&self) -> bool {
        !self.rates.is_empty()
    }

    /// The contact solver already owns the bulk impulse. Drive internal
    /// degrees of freedom with its finite-time, inertially relieved history.
    /// Return early at a fracture so the caller can split this same interval.
    pub fn respond(
        &mut self,
        stages: &[Stage],
        omega: Vec3,
        loads: &[Loads],
        tail: &mut [Impact],
        interval: super::ResponseInterval<'_>,
        cabin: impl FnMut(f64, f64),
    ) -> (Stress, f64) {
        let row = stages.len() - 1;
        self.respond_row(
            (row, &stages[row].loads),
            omega,
            loads,
            tail,
            interval,
            cabin,
        )
    }

    #[inline(never)]
    pub(crate) fn respond_row(
        &mut self,
        (row, fuel): (usize, &[f64]),
        omega: Vec3,
        loads: &[Loads],
        tail: &mut [Impact],
        interval: super::ResponseInterval<'_>,
        mut cabin: impl FnMut(f64, f64),
    ) -> (Stress, f64) {
        let super::ResponseInterval {
            dt,
            excursion,
            coupled,
            rebound,
        } = interval;
        let mut bounds = [0_f64; 2];
        let stack = &self.stacks[row];
        let n = stack.members.len();
        let tail = &mut tail[..n];
        let initial = tail.iter().map(|p| p.joules).sum::<f64>();
        let mut remaining = initial;
        let mut masses = Scratch::new(n, MaybeUninit::uninit());
        let mut x = Scratch::new(n, MaybeUninit::uninit());
        let mut v = Scratch::new(n, MaybeUninit::uninit());
        let mut a = Scratch::new(n, MaybeUninit::uninit());
        let mut force = Scratch::new(n, MaybeUninit::uninit());
        self.rates.resize(self.pose.len(), Deflection::default());
        let masses = init_slice(&mut masses, |i| Mass::new(&stack.members[i], fuel[i]));
        let x = init_slice(&mut x, |i| self.pose[stack.members[i].id]);
        let v = init_slice(&mut v, |i| self.rates[stack.members[i].id]);
        let a = init_slice(&mut a, |_| Deflection::default());
        let force = init_slice(&mut force, |_| Loads::default());
        let (increments, wall) = self.scratch.split_at_mut(self.damage.len());
        let mut state = Material {
            history: &mut self.history,
            damage: &mut self.damage,
            jammed: &mut self.jammed,
            increments,
        };
        let mut stress = Stress::default();
        let mut elapsed = 0.;
        // Use the same midpoint interval as the pressure solver on
        // both sides of a coupled impact. During free rebound a large
        // frame can take longer unloaded steps. The sweep still bounds
        // every quadratic segment.
        let mut step_size = if coupled.is_some() {
            dt
        } else if rebound
            && excursion.is_some()
            && n >= super::LARGE_FRAME
            && initial == 0.
            && stack.walls.rows.is_empty()
            && tail
                .iter()
                .all(|p| p.force == Vec3::ZERO && p.torque == Vec3::ZERO)
            && loads[..n]
                .iter()
                .all(|p| p.force == Vec3::ZERO && p.torque == Vec3::ZERO)
        {
            super::LARGE_FRAME_STEP
        } else {
            super::RESPONSE_STEP
        };
        let count = dt / step_size;
        let nominal = count.ceil().max(1.);
        // On an intact branch, a light pulse can use two factored
        // operators on the regular material grid. Leave shortened event
        // intervals, swept trials and coupled pressure on their own clocks.
        // Use the same roundoff allowance as the end-of-step check below.
        let light = n >= super::LARGE_FRAME
            && coupled.is_none()
            && !rebound
            && excursion.is_none()
            && initial > 0.
            && count >= 5.
            && (count - count.round()).abs() <= 1e-12 * count
            && stack.walls.rows.is_empty()
            && omega.dot(omega) < 0.01
            && stack.joints.iter().all(|j| state.damage[j.id] == 0.)
            && tree_solve::branching(masses, &stack.springs)
            && light_pulse(masses, &loads[..n], tail, initial);
        if !light {
            step_size = dt / nominal;
        }
        let prepared_h = step_size;
        // Contact pressure already factors both sides. An uncertain
        // sweep after rebound may advance only one material step. On a
        // large branch a fresh factor can still beat a full iterative solve.
        // Choose the same operator on cold and warm steps.
        let mut storage;
        let tree = if let Some(blocks) =
            coupled.and_then(|factor| factor.get(&self.stacks, row, fuel, prepared_h))
        {
            Some(blocks)
        } else if n >= super::LARGE_FRAME {
            self.response_factor
                .prepare(&self.stacks, row, fuel, prepared_h, masses)
        } else if nominal >= 2. || coupled.is_some() {
            storage = tree_solve::storage(masses, &stack.springs);
            tree_solve::prepare(
                masses,
                &stack.springs,
                0.5 * prepared_h,
                DAMPING,
                &mut storage,
            )
        } else {
            None
        };
        let long_h = 3. * prepared_h;
        let mut long_tree = if light && tree.is_some() {
            self.pulse_factor
                .prepare(&self.stacks, row, fuel, long_h, masses)
        } else {
            None
        };
        let full_decay = super::pulse_fraction(prepared_h);
        let mut unspent = 1.;
        // Keep the shared pressure grid. On a torn assembly an accepted
        // fold moves the rupture reference of a re-seated socket. Splitting
        // even a different collar's step could let it keep folding past
        // rupture. Only refine an impact with fixed rupture references.
        let refine = coupled.is_none() && initial > 0. && !stack.joints.iter().any(|j| j.reseated);
        'substeps: while elapsed < dt {
            // Resolve the first quarter at 960 Hz. Combine complete
            // triples only while every joint stays below a quarter of
            // yield. Keep the ordinary work limit and mass residual.
            let long = long_tree.is_some()
                && step_size == prepared_h
                && elapsed + dt * 1e-12 >= 0.25 * dt
                && dt - elapsed + dt * 1e-12 >= long_h
                && stress.damage == 0.
                && stress.utilization < 0.25;
            let h = if long { long_h } else { step_size }.min(dt - elapsed);
            // Rounding can shorten the final substep by a few ulps.
            // Check the exact operator at h even on that last solve.
            let sub = Substep {
                h,
                tree: if long {
                    long_tree
                } else if step_size == prepared_h {
                    tree
                } else {
                    None
                },
            };
            let mut retry = || {
                if long {
                    long_tree = None;
                } else {
                    step_size = h * 0.5;
                }
            };
            let decay = if h == prepared_h {
                full_decay
            } else {
                super::pulse_fraction(h)
            };
            let fraction = unspent * decay;
            let rate = fraction / h;
            let drive = |force: &mut [Loads], scale: f64| {
                let rate = scale * rate;
                for i in 0..n {
                    force[i] = Loads {
                        force: loads[i].force + tail[i].force * rate,
                        torque: loads[i].torque + tail[i].torque * rate,
                    };
                }
                stack.balance(fuel, omega, force)
            };
            let relief = drive(force, 1.);
            if elapsed == 0. {
                project(stack, masses, &relief, x, self.reference);
                project(stack, masses, &relief, v, Deflection::default());
            }
            let step = Step {
                masses,
                springs: &stack.springs,
                history: state.history,
                damping: DAMPING,
                patch: &stack.walls.rows,
            };
            if !step.accelerate(sub, x, v, force, a, wall) {
                assert!(h > 1e-9, "non-finite or invalid transient response");
                retry();
                continue;
            }
            let mut work = projected_work(tail, v, a, h, fraction);
            if work > remaining {
                // Solve again without this pulse. Only internal motion
                // is limited by the work budget. Bulk velocity
                // and its integrated proper acceleration keep the full
                // impulse that actually stopped the component.
                force.copy_from_slice(&loads[..n]);
                stack.balance(fuel, omega, force);
                let mut base = Scratch::new(n, Deflection::default());
                if !step.accelerate(sub, x, v, force, &mut base, wall) {
                    assert!(h > 1e-9, "invalid unforced frame response");
                    retry();
                    continue;
                }
                let off = projected_work(tail, v, &base, h, fraction);
                let mut scale = admissible_fraction(off, work, remaining).min(1.);
                if step.same_branch(h, x, v, &base, a) {
                    for i in 0..n {
                        a[i] = base[i] + (a[i] - base[i]) * scale;
                    }
                    work = remaining;
                } else {
                    // A partial pulse may not reach the same walls.
                    // With positive tangent stiffness its projected
                    // velocity increases with pulse strength. Bracket
                    // the strength, using the last two velocity samples
                    // to predict the next quadratic work curve. Keep
                    // the best admissible state if the iteration stalls.
                    let mut interval = (0., 1.);
                    let mut prior = (0., off);
                    let mut accepted = 0.;
                    for _ in 0..8 {
                        if scale == 0. {
                            break;
                        }
                        drive(force, scale);
                        if !step.accelerate(sub, x, v, force, a, wall) {
                            assert!(h > 1e-9, "invalid partial contact response");
                            retry();
                            continue 'substeps;
                        }
                        let unit = projected_work(tail, v, a, h, fraction);
                        work = scale * unit;
                        if (work - remaining).abs() <= 1e-12 * remaining.max(1.) {
                            work = work.min(remaining);
                            break;
                        }
                        if work <= remaining {
                            interval.0 = scale;
                            accepted = work;
                            base.copy_from_slice(a);
                        } else {
                            interval.1 = scale;
                        }
                        let slope = (unit - prior.1) / (scale - prior.0);
                        let offset = unit - scale * slope;
                        prior = (scale, unit);
                        let next = if slope > 0. && offset + slope > remaining {
                            admissible_fraction(offset, offset + slope, remaining)
                        } else {
                            0.
                        };
                        scale = if interval.0 < next && next < interval.1 {
                            next
                        } else {
                            (interval.0 + interval.1) * 0.5
                        };
                    }
                    if work > remaining {
                        a.copy_from_slice(&base);
                        work = accepted;
                    }
                }
            }
            // A direct shock can drive a continuous collar well past its
            // native rupture travel in one material step. Evaluate the
            // proposed midpoint endpoint before spending work or changing
            // damage. The real material update still decides every break.
            if refine && h > super::RESPONSE_STEP / 128. {
                for (j, spring) in stack.joints.iter().zip(&stack.springs) {
                    if !j.continuous {
                        continue;
                    }
                    let ends = spring.ends;
                    let at = ends.relative(x);
                    let next = at + (ends.relative(v) + ends.relative(a) * (0.5 * h)) * h;
                    let state = &state.history[j.id];
                    // fold_travel counts half the compression along the
                    // normal. Allow one native fracture length of numerical
                    // overshoot. Use accumulated socket travel, not the
                    // increment in the proposed interval.
                    let closing = -spring.orientation * next.translation.dot(j.normal);
                    let limit = 2. * (j.limits.fracture + j.mount_crush);
                    if closing > limit + j.limits.fracture && !j.opened(at, state) {
                        retry();
                        continue 'substeps;
                    }
                }
            }
            stress.pulse_work += work;
            // Lost energy not coupled into this interval decays with
            // the associated impulse. Never store returned work for a
            // later, unrelated impact.
            remaining = (remaining - work.max(0.)) * (1. - decay);
            // Retried substeps above must leave the pulse intact.
            unspent -= fraction;
            // Each midpoint segment is a quadratic Bezier curve.
            // Its endpoints and its initial tangent control point
            // bound the entire motion, including interior reversals.
            if excursion.is_some() {
                for i in 0..n {
                    let delta = x[i] - self.pose[stack.members[i].id];
                    let mid = delta + v[i] * (0.5 * h);
                    let last = delta + (v[i] + a[i] * (0.5 * h)) * h;
                    for p in [delta, mid, last] {
                        bounds[0] = bounds[0].max(p.translation.dot(p.translation));
                        bounds[1] = bounds[1].max(p.rotation.dot(p.rotation));
                    }
                }
            }
            stress.damping_loss += step.commit(h, x, v, a);
            let mut g = 0_f64;
            for (i, p) in stack.members.iter().enumerate() {
                if p.pod {
                    let arm = p.center - relief.center;
                    let bulk = relief.acceleration
                        + relief.alpha.cross(arm)
                        + omega.cross(omega.cross(arm));
                    g = g.max((bulk + a[i].translation).len() / crate::flight::G0);
                }
            }
            stress.cabin_g = stress.cabin_g.max(g);
            cabin(g, h);
            state.advance(stack, &mut stress, h, |i, history| {
                let link = &stack.springs[i];
                let travel = link.ends.relative(x);
                let elastic = travel - history[link.id].rest() * link.orientation;
                (link.k.load(elastic), Some(travel))
            });
            elapsed += h;
            if dt - elapsed <= dt * 1e-12 {
                elapsed = dt;
            }
            if stress.damage >= 1. || !stress.seized.is_empty() || elapsed == dt {
                project(stack, masses, &relief, x, self.reference);
                project(stack, masses, &relief, v, Deflection::default());
                break;
            }
        }
        if let Some(out) = excursion {
            out[0] += bounds[0].sqrt();
            out[1] += bounds[1].sqrt();
        }
        stress.pulse_loss = (initial - remaining - stress.pulse_work).max(0.);
        if initial > 0. {
            let fraction = remaining / initial;
            for p in tail {
                p.joules *= fraction;
            }
        }
        for (slot, p) in stack.members.iter().enumerate() {
            self.pose[p.id] = x[slot];
            self.rates[p.id] = v[slot];
            stress.flex = stress
                .flex
                .max((x[slot].translation - self.reference.at(p.center)).len());
            stress.vibration_energy += masses[slot].energy(v[slot]);
        }
        for (link, j) in stack.springs.iter().zip(&stack.joints) {
            let strain = link.elastic(x, state.history);
            let set = &mut state.history[link.id];
            set.elastic = 0.5 * strain.work(link.k.load(strain));
            stress.elastic_energy += set.elastic;
            stress.plastic_energy += set.dissipated;
            stress.permanent = stress.permanent.max(j.limits.travel(set.rest()));
        }
        stack.wall_energy(&self.pose, &mut stress);
        // Require a quiet interval, so a single oscillator turning point
        // cannot put the structure to sleep. Reuse storage on the next hit.
        if stress.vibration_energy + stress.damping_loss < 1e-6 {
            self.quiet += elapsed;
            if self.quiet >= 0.05 {
                self.rates.clear();
                self.pulse_factor = PressureFactor::default();
            }
        } else {
            self.quiet = 0.;
        }
        (stress, elapsed)
    }
}

impl Structure {
    /// Normal acceleration of just the struck member per newton at
    /// first touch, before its neighbours have had time to react.
    pub(crate) fn surface_inverse_mass(&self, row: usize, fuel: f64, port: bridge::Port) -> f64 {
        let mass = Mass::new(&self.stacks[row].members[port.slot], fuel);
        let unit = port.load(1.);
        mass.acceleration::<false>(unit).work(unit)
    }

    /// Compliance seen from a moving surface, including rigid
    /// translation and angular motion. Input v holds only vibration.
    /// The caller adds the relative drift of the two moving frames.
    #[inline(never)]
    pub(crate) fn surface_response<const N: usize>(
        &self,
        row: usize,
        fuel: &[f64],
        ports: [bridge::Port; N],
        h: f64,
        wheel: Vec3,
        factor: &mut PressureFactor,
    ) -> Option<bridge::Mobility<N>> {
        let stack = &self.stacks[row];
        if !stack.walls.rows.is_empty() {
            return None;
        }
        let n = stack.members.len();
        let mut masses = Scratch::new(n, Mass::default());
        let mut x = Scratch::new(n, Deflection::default());
        let mut v = Scratch::new(n, Deflection::default());
        for (slot, p) in stack.members.iter().enumerate() {
            masses[slot] = Mass::new(p, fuel[slot]);
            x[slot] = self.pose[p.id];
            if !self.rates.is_empty() {
                v[slot] = self.rates[p.id];
            }
        }
        let step = Step {
            masses: &masses,
            springs: &stack.springs,
            history: &self.history,
            damping: DAMPING,
            patch: &stack.walls.rows,
        };
        let mut loads = Scratch::new(n, Loads::default());
        loads[0].torque = wheel;
        let tree = factor.prepare(&self.stacks, row, fuel, h, &masses);
        step.mobility(Substep { h, tree }, ports, &x, &v, &loads)
    }
}

#[cfg(test)]
#[test]
fn t04_unloaded_branch_vibration_preserves_momentum() {
    use super::{RESPONSE_STEP, Slots};
    use crate::craft::{Craft, Part};

    // Same radial jet banks as the fleet pressure fixture.
    let mut craft = Craft::decode("KSP7 0 AaBaDaEaIaFaHa").unwrap();
    for bank in 0..8 {
        craft
            .attach(
                Part::GR1,
                1,
                11 * (bank % 4) as u16,
                (bank / 4) as i16 * 10 - 75,
                8,
            )
            .unwrap();
    }
    let report = craft.check();
    let stages = report.stages().unwrap();
    let row = stages.len() - 1;
    let fuel = &stages[row].loads;
    let mut frame = Structure::new(&craft, &report);
    let stack = &frame.stacks[row];
    let n = stack.members.len();
    assert_eq!(n, 71);
    assert_eq!(stack.springs.len(), n - 1);
    assert!(stack.walls.rows.is_empty());

    // Start at the turning point of a local bend left by a contact.
    let mut x = vec![Deflection::default(); n];
    x[n - 1] = Deflection {
        translation: Vec3::new(2e-5, -1e-5, 3e-5),
        rotation: Vec3::new(1e-5, 2e-5, -1e-5),
    };
    frame.pose[stack.members[n - 1].id] = x[n - 1];
    let masses: Vec<_> = stack
        .members
        .iter()
        .zip(fuel)
        .map(|(member, &fuel)| Mass::new(member, fuel))
        .collect();
    let mut storage = tree_solve::storage(&masses, &stack.springs);
    let half = 0.5 * RESPONSE_STEP;
    let blocks = tree_solve::prepare(&masses, &stack.springs, half, DAMPING, &mut storage).unwrap();
    let step = Step {
        masses: &masses,
        springs: &stack.springs,
        history: &frame.history,
        damping: DAMPING,
        patch: &[],
    };
    let mut internal = vec![Loads::default(); n];
    let relief = stack.balance(fuel, Vec3::ZERO, &mut internal);
    project(stack, &masses, &relief, &mut x, frame.reference);
    for link in step.springs {
        link.ends.scatter(
            &mut internal,
            link.k.load(link.elastic(&x, step.history)),
            -1.,
        );
    }
    let mut acceleration = vec![Deflection::default(); n];
    assert!(step.tree(blocks, half, &internal, &mut acceleration));
    // Check the factor's result before the solver can remove the rigid modes.
    let origin = Vec3::new(0.5, -2., 1.);
    let (mut linear, mut angular) = (Vec3::ZERO, Vec3::ZERO);
    for ((member, mass), acceleration) in stack.members.iter().zip(&masses).zip(&acceleration) {
        let p = acceleration.translation * (mass.kg * RESPONSE_STEP);
        linear = linear + p;
        angular = angular
            + (member.center - origin).cross(p)
            + mass.inertia.apply(acceleration.rotation) * RESPONSE_STEP;
    }
    assert!(
        linear.len() < 1e-8 && angular.len() < 1e-8,
        "{linear:?} {angular:?}"
    );

    // Compare the actual step against the direct result, so silently
    // falling back to the iterative solver cannot pass by conserving momentum.
    let mut rates: Vec<_> = acceleration
        .into_iter()
        .map(|a| a * RESPONSE_STEP)
        .collect();
    project(stack, &masses, &relief, &mut rates, Deflection::default());
    let advance = |frame: &mut Structure| {
        let mut substeps = 0;
        let (stress, elapsed) = frame.respond(
            &stages,
            Vec3::ZERO,
            &vec![Loads::default(); n],
            &mut vec![Impact::default(); n],
            RESPONSE_STEP.into(),
            |_, _| substeps += 1,
        );
        assert_eq!(elapsed, RESPONSE_STEP);
        assert_eq!(substeps, 1);
        assert!(
            stress.damage < 1. && stress.vibration_energy > 1e-9,
            "{stress:?}"
        );
    };
    advance(&mut frame);
    for (member, rate) in frame.stacks[row].members.iter().zip(rates) {
        assert_eq!(frame.rates[member.id], rate);
    }
    let vibration = frame.carried(row, fuel, origin, &Slots::all(n), None);
    assert!(vibration.linear.len() < 1e-9, "{vibration:?}");
    assert!(vibration.angular.len() < 1e-6, "{vibration:?}");

    // A checkpoint contains the motion but no factor. Rebuilding from it
    // must agree exactly with reusing the previous step's operator.
    let saved = frame.response_factor.0.clone().unwrap();
    let bytes = bincode::serialize(&frame).unwrap();
    let mut restored: Structure = bincode::deserialize(&bytes).unwrap();
    assert!(restored.response_factor.0.is_none());
    advance(&mut frame);
    advance(&mut restored);
    assert!(Arc::ptr_eq(
        &saved,
        frame.response_factor.0.as_ref().unwrap()
    ));
    assert_eq!(
        bincode::serialize(&frame).unwrap(),
        bincode::serialize(&restored).unwrap()
    );
}

#[cfg(test)]
#[test]
fn t04_light_centered_pulse_groups_substeps_and_preserves_momentum() {
    use super::{PartCrush, RESPONSE_STEP, ResponseInterval, ShellSection, Slots};
    use crate::craft::{Craft, Part};

    let mut craft = Craft::decode("KSP7 0 Ba").unwrap();
    for offset in [-30, -10, 10, 30] {
        craft.attach(Part::GR1, 0, 0, offset, 8).unwrap();
    }
    let report = craft.check();
    let stages = report.stages().unwrap();
    let row = stages.len() - 1;
    let fuel = &stages[row].loads;
    let initial = Structure::new(&craft, &report);
    let stack = &initial.stacks[row];
    let n = stack.members.len();
    assert_eq!(n, 33);
    assert_eq!(stack.springs.len(), n - 1);
    assert!(stack.walls.rows.is_empty());
    let mass = stack.balance(fuel, Vec3::ZERO, &mut []).mass;
    let loads = vec![Loads::default(); n];
    let origin = Vec3::new(0.5, -2., 1.);
    let all = Slots::all(n);

    let dt = 1. / 120.;
    let pulse = |joules| {
        let mut pending = vec![Impact::default(); n];
        pending[0] = Impact {
            force: Vec3::new(0.4, 1.1, -0.2),
            torque: Vec3::ZERO,
            joules,
        };
        pending
    };
    let advance =
        |frame: &mut Structure, pending: &mut [Impact], excursion: Option<&mut [f64; 2]>| {
            let mut steps = Vec::new();
            let (stress, elapsed) = frame.respond(
                &stages,
                Vec3::ZERO,
                &loads,
                pending,
                ResponseInterval {
                    excursion,
                    ..dt.into()
                },
                |_, h| steps.push(h),
            );
            assert_eq!(elapsed, dt);
            assert!(
                stress.damage < 1.
                    && stress.utilization < 1.
                    && stress.pulse_work.is_finite()
                    && stress.vibration_energy > 0.,
                "{stress:?}"
            );
            let vibration = frame.carried(row, fuel, origin, &all, None);
            assert!(vibration.linear.len() < 1e-9, "{vibration:?}");
            assert!(vibration.angular.len() < 1e-6, "{vibration:?}");
            steps
        };
    let check_steps = |steps: &[f64], expected: &[f64]| {
        assert_eq!(steps.len(), expected.len(), "{steps:?}");
        for (&actual, &expected) in steps.iter().zip(expected) {
            assert!(
                (actual - expected * RESPONSE_STEP).abs() < 1e-15,
                "{steps:?}"
            );
        }
    };

    let light = 0.01 * mass;
    let mut frame = initial.clone();
    let mut pending = pulse(light);
    let steps = advance(&mut frame, &mut pending, None);
    check_steps(&steps, &[1., 1., 3., 3.]);

    // Restore only the accepted material state. A resumed solve with
    // rebuilt factors must reproduce the cached continuation exactly.
    let compare = |frame: &mut Structure, pending: &mut Vec<Impact>| {
        let mut restored: Structure =
            bincode::deserialize(&bincode::serialize(&frame).unwrap()).unwrap();
        assert!(restored.pulse_factor.0.is_none());
        let mut restored_pending = pending.clone();
        let warm = advance(frame, pending, None);
        check_steps(&warm, &[1., 1., 3., 3.]);
        assert_eq!(warm, advance(&mut restored, &mut restored_pending, None));
        assert_eq!(
            bincode::serialize(&(frame, pending)).unwrap(),
            bincode::serialize(&(&restored, &restored_pending)).unwrap()
        );
    };
    let cached = frame.pulse_factor.0.clone().unwrap();
    compare(&mut frame, &mut pending);
    assert!(Arc::ptr_eq(&cached, frame.pulse_factor.0.as_ref().unwrap()));

    // A change in shell geometry alone invalidates both operators.
    let factors = |frame: &Structure| {
        [
            (&frame.response_factor, RESPONSE_STEP),
            (&frame.pulse_factor, 3. * RESPONSE_STEP),
        ]
        .map(|(factor, h)| factor.get(&frame.stacks, row, fuel, h).is_some())
    };
    assert_eq!(factors(&frame), [true, true]);
    let mut folds = vec![PartCrush::default(); n];
    folds[0].section = ShellSection::Fore;
    frame.fit_torn_sections(row, row, &report.groups[row].instances, &folds);
    assert_eq!(factors(&frame), [false, false]);
    compare(&mut frame, &mut pulse(light));

    let steps = advance(&mut initial.clone(), &mut pulse(0.25 * mass), None);
    check_steps(&steps, &[1.; 8]);
    let steps = advance(&mut initial.clone(), &mut pulse(light), Some(&mut [0.; 2]));
    check_steps(&steps, &[1.; 8]);

    let mut damaged = initial;
    damaged.damage[damaged.stacks[row].joints[0].id] = 0.1;
    let steps = advance(&mut damaged, &mut pulse(light), None);
    check_steps(&steps, &[1.; 8]);
}

#[cfg(test)]
#[test]
fn t04_fast_pair_fixed_and_reseated_collar_keep_their_rupture_laws() {
    use super::RESPONSE_STEP;
    use crate::craft::Craft;

    let craft = Craft::decode("KSP7 0 AaBa").unwrap();
    let report = craft.check();
    let stages = report.stages().unwrap();
    for reversed in [false, true] {
        for reseated in [false, true] {
            let mut frame = Structure::new(&craft, &report);
            let stack = &mut Arc::make_mut(&mut frame.stacks)[0];
            assert_eq!(stack.joints.len(), 1);
            let j = &mut stack.joints[0];
            assert!(j.continuous);
            let normal = j.normal;
            if reversed {
                // Keep the two physical endpoints fixed and reverse
                // which traversal was the installed one.
                j.reversed = true;
                j.normal = normal * -1.;
            }
            j.reseated = reseated;
            let j = *j;
            stack.springs = springs(&stack.members, &stack.joints);
            let sign = stack.springs[0].orientation;
            let ends = stack.springs[0].ends;
            let start = if reseated { 0.08 } else { 0. };
            let child = stack.members[j.child].id;
            frame.pose[child].translation = normal * -start;
            frame.history[j.id].seam = frame.pose[child] * sign;
            frame.rates.resize(frame.pose.len(), Deflection::default());
            frame.rates[child].translation = normal * -800.;
            // A live pulse with negligible work. Kinetic energy is
            // already in the moving collar before this interval.
            let mut pending = [Impact::default(); 2];
            pending[0].joules = 1.;
            let mut spent = 0.;
            let (s, h) = frame.respond(
                &stages,
                Vec3::ZERO,
                &[Loads::default(); 2],
                &mut pending,
                RESPONSE_STEP.into(),
                |_, t| spent += t,
            );
            let limit = 2. * (j.mount_crush + j.limits.fracture);
            let d = -ends.relative(&frame.pose).translation.dot(normal) - start;
            assert_eq!(s.damage, 1.);
            assert!(
                d >= limit && (reseated || d <= limit + j.limits.fracture),
                "{reversed} {reseated} {d} vs {limit}"
            );
            assert!(h > 0. && h == spent);
            assert_eq!(h == RESPONSE_STEP, reseated);
            assert!((s.pulse_work + s.pulse_loss + pending[0].joules - 1.).abs() < 1e-12);
        }
    }
}

#[cfg(test)]
#[test]
fn t04_fast_pair_one_reseated_collar_preserves_the_whole_material_grid() {
    use super::RESPONSE_STEP;
    use crate::craft::Craft;

    let craft = Craft::decode("KSP7 0 AaBaBa").unwrap();
    let report = craft.check();
    let stages = report.stages().unwrap();
    // An ordinary A/B collar closes rapidly. A previous tear on B/C
    // makes that second socket's reference plastic. Exercise both a
    // real pending budget and the unchanged zero-pulse material clock.
    let run = |budget| {
        let mut frame = Structure::new(&craft, &report);
        let stack = &mut Arc::make_mut(&mut frame.stacks)[0];
        assert_eq!(stack.joints.len(), 2);
        for j in &mut stack.joints {
            assert!(j.continuous);
            j.reseated = j.child == 2;
        }
        let link = stack.joints.iter().find(|j| j.child == 1).unwrap();
        frame.rates.resize(3, Deflection::default());
        frame.rates[0].translation = link.normal * 800.;
        let mut pending = [Impact::default(); 3];
        pending[0].joules = budget;
        let mut times = Vec::new();
        let (s, _) = frame.respond(
            &stages,
            Vec3::ZERO,
            &[Loads::default(); 3],
            &mut pending,
            RESPONSE_STEP.into(),
            |_, h| times.push(h),
        );
        assert_eq!(s.damage, 1.);
        assert_eq!(times, [RESPONSE_STEP]);
        assert!((pending[0].joules + s.pulse_loss + s.pulse_work - budget).abs() < 1e-12);
        bincode::serialize(&frame).unwrap()
    };
    assert_eq!(run(0.), run(1.));
}
