//! Eliminate a tree of bonded members from the leaves toward slot zero.
//! The midpoint matrix depends on mass, sockets, damping and step length.
//! Within one response the pulse, plastic offsets and current state change
//! only the right hand side. Factor once for all equal-length substeps.
use super::{Deflection, Loads, Mass, MaybeUninit, Scratch, Spring, Step, Vec3, init_slice};

type Row = [f64; 6];

// Even one material step can exhaust the CG budget on a branching
// frame. Axial chains have their own smaller solve. Extra bonds create
// loops, so they must stay on the full operator.
pub(super) fn branching(masses: &[Mass], springs: &[Spring]) -> bool {
    masses.len() >= 3 && springs.len() + 1 == masses.len() && !super::axial(springs, masses)
}

pub(super) fn storage(masses: &[Mass], springs: &[Spring]) -> Scratch<MaybeUninit<Block>> {
    let n = if branching(masses, springs) {
        masses.len()
    } else {
        0
    };
    Scratch::new(n, MaybeUninit::uninit())
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Block {
    // Diagonal block, then Cholesky factor with reciprocals on its diagonal.
    lower: [Row; 6],
    // Positive child-parent coupling B, then L^-1 B.
    gain: [Row; 6],
}

fn unit(i: usize) -> Deflection {
    let mut s = [0.; 6];
    s[i] = 1.;
    twist(s)
}

fn twist(s: Row) -> Deflection {
    Deflection {
        translation: Vec3::new(s[0], s[1], s[2]),
        rotation: Vec3::new(s[3], s[4], s[5]),
    }
}

fn components(v: Deflection) -> Row {
    let t = v.translation;
    let r = v.rotation;
    [t.x, t.y, t.z, r.x, r.y, r.z]
}

fn wrench(w: Loads, arm: Vec3) -> Row {
    let f = w.force;
    let m = w.torque + arm.cross(f);
    [f.x, f.y, f.z, m.x, m.y, m.z]
}

fn add(x: &mut Row, y: Row, s: f64) {
    for j in 0..6 {
        x[j] += y[j] * s;
    }
}

fn dot(x: Row, y: Row) -> f64 {
    let mut d = 0.;
    for j in 0..6 {
        d += x[j] * y[j]
    }
    d
}

impl Block {
    // With a load only on slot zero all child right-hand sides vanish.
    // Its diagonal block already includes every eliminated branch.
    pub(super) fn root_response(&self, load: Loads) -> Deflection {
        let mut rhs = wrench(load, Vec3::ZERO);
        self.forward(&mut rhs);
        self.backward(&mut rhs);
        twist(rhs)
    }

    fn mass(m: Mass) -> Self {
        let lower = std::array::from_fn(|i| wrench(m.apply::<false>(unit(i)), Vec3::ZERO));
        Self {
            lower,
            gain: [[0.; 6]; 6],
        }
    }

    // A fixed row number lets the compiler evaluate the bounds of
    // both inner loops in this six-by-six Cholesky factorization.
    fn factor(&mut self) -> bool {
        self.factor_row::<0>()
            && self.factor_row::<1>()
            && self.factor_row::<2>()
            && self.factor_row::<3>()
            && self.factor_row::<4>()
            && self.factor_row::<5>()
    }

    #[inline(always)]
    fn factor_row<const I: usize>(&mut self) -> bool {
        let mut row = self.lower[I];
        for j in 0..I {
            let other = self.lower[j];
            let mut value = row[j];
            for k in 0..j {
                value -= row[k] * other[k];
            }
            row[j] = value * other[j];
            row[I] -= row[j] * row[j];
        }
        if row[I] <= 0. || !row[I].is_finite() {
            return false;
        }
        row[I] = row[I].sqrt().recip();
        self.lower[I] = row;
        true
    }

    fn forward(&self, r: &mut Row) {
        for i in 0..6 {
            for j in 0..i {
                r[i] -= self.lower[i][j] * r[j];
            }
            r[i] *= self.lower[i][i];
        }
    }

    fn backward(&self, r: &mut Row) {
        for i in (0..6).rev() {
            r[i] *= self.lower[i][i];
            for j in 0..i {
                r[j] -= self.lower[i][j] * r[i];
            }
        }
    }
}

pub(super) fn prepare<'a>(
    masses: &[Mass],
    springs: &[Spring],
    half: f64,
    damping: f64,
    slots: &'a mut [MaybeUninit<Block>],
) -> Option<&'a [Block]> {
    if slots.is_empty() {
        return None;
    }
    let blocks = init_slice(slots, |i| Block::mass(masses[i]));
    let beta = half * (half + damping);
    for edge in springs {
        let e = edge.ends;
        let [p, c] = blocks.get_disjoint_mut([e.a, e.b]).unwrap();
        // A pure translation is identical at either socket, regardless
        // of its arm. Only the torque of the returned wrench changes.
        for j in 0..3 {
            let load = edge.k.load(unit(j));
            let parent = wrench(load, e.ra);
            add(&mut p.lower[j], parent, beta);
            add(&mut c.lower[j], wrench(load, e.rb), beta);
            add(&mut c.gain[j], parent, beta);
        }
        // A rotation shifts each socket differently.
        for j in 3..6 {
            let u = unit(j);
            let a = edge.k.load(u.shifted(e.ra));
            let b = edge.k.load(u.shifted(e.rb));
            add(&mut p.lower[j], wrench(a, e.ra), beta);
            add(&mut c.lower[j], wrench(b, e.rb), beta);
            add(&mut c.gain[j], wrench(b, e.ra), beta);
        }
        if !c.factor() {
            return None;
        }
        // No fill between siblings. Each child contributes -G^T G to
        // its parent's diagonal before that parent is eliminated.
        for j in 0..6 {
            let mut g = c.gain[j];
            for k in 0..j {
                add(&mut g, c.gain[k], -c.lower[j][k]);
            }
            for x in &mut g {
                *x *= c.lower[j][j];
            }
            c.gain[j] = g;
            for (row, scale) in p.lower.iter_mut().zip(g) {
                add(row, g, -scale);
            }
        }
    }
    blocks[0].factor().then_some(blocks)
}

impl Step<'_> {
    pub(super) fn tree(
        &self,
        blocks: &[Block],
        half: f64,
        r: &[Loads],
        a: &mut [Deflection],
    ) -> bool {
        // A deflection and a right-hand side both have six components.
        // Use the output to hold partially solved rows. Keep the original
        // loads intact for the residual and a possible iterative retry.
        let a = &mut a[..r.len()];
        for (v, &load) in a.iter_mut().zip(r) {
            *v = twist(wrench(load, Vec3::ZERO));
        }
        for edge in self.springs {
            let e = edge.ends;
            let c = &blocks[e.b];
            let mut child = components(a[e.b]);
            let mut parent = components(a[e.a]);
            c.forward(&mut child);
            for (&g, scale) in c.gain.iter().zip(child) {
                add(&mut parent, g, scale);
            }
            a[e.b] = twist(child);
            a[e.a] = twist(parent);
        }
        let mut root = components(a[0]);
        blocks[0].forward(&mut root);
        blocks[0].backward(&mut root);
        a[0] = twist(root);
        for edge in self.springs.iter().rev() {
            let e = edge.ends;
            let c = &blocks[e.b];
            let mut child = components(a[e.b]);
            let parent = components(a[e.a]);
            for (x, &g) in child.iter_mut().zip(&c.gain) {
                *x += dot(g, parent);
            }
            c.backward(&mut child);
            a[e.b] = twist(child);
        }
        self.check_solution::<false>(half, r, a)
    }
}

#[cfg(test)]
#[test]
fn t04_tree_checks_all_six_axes_against_the_socket_operator() {
    use super::{DAMPING, Structure};
    use crate::craft::{Craft, Part};

    let mut craft = Craft::decode("KSP7 0 Ba").unwrap();
    for (angle, row) in [(0, -30), (11, -10), (22, 10), (33, 30)] {
        craft.attach(Part::GR1, 0, angle, row, 8).unwrap();
    }
    let frame = Structure::new(&craft, &craft.check());
    let stack = &frame.stacks[0];
    let masses: Vec<_> = stack.members.iter().map(|m| Mass::new(m, 0.)).collect();
    let step = Step {
        masses: &masses,
        springs: &stack.springs,
        history: &[],
        patch: &[],
        damping: DAMPING,
    };
    let mut slots = storage(&masses, &stack.springs);
    // An earlier solve may have left anything in the output. The
    // extra slot belongs to a different stage and must be left alone.
    let mut a = vec![twist([f64::NAN; 6]); masses.len() + 1];
    for half in [0.5 / 9600., 0.5 / 360.] {
        let blocks = prepare(&masses, step.springs, half, DAMPING, &mut slots).unwrap();
        for j in 0..6 {
            let u = unit(j);
            for i in 0..masses.len() {
                let mut loads = vec![Loads::default(); masses.len()];
                loads[i] = Loads {
                    force: u.translation,
                    torque: u.rotation,
                };
                // tree checks the original matrix product. Calling it
                // directly rules out a recovery by conjugate gradients.
                assert!(step.tree(blocks, half, &loads, &mut a), "{half} {j} {i}");
                assert!(components(a[masses.len()]).iter().all(|x| x.is_nan()));
            }
        }
    }
}

#[cfg(test)]
#[test]
fn t04_tree_fallback_keeps_the_original_load_and_active_wall() {
    use super::{DAMPING, Normal, Structure};
    use crate::craft::{Craft, Part};

    let mut craft = Craft::decode("KSP7 0 Ba").unwrap();
    for row in [-30, -10, 10, 30] {
        craft.attach(Part::GR1, 0, 0, row, 8).unwrap();
    }
    let frame = Structure::new(&craft, &craft.check());
    let stack = &frame.stacks[0];
    let masses: Vec<_> = stack.members.iter().map(|m| Mass::new(m, 0.)).collect();
    let n = masses.len();
    assert_eq!(n, 33);
    let wall = Normal {
        ends: stack.springs[0].ends,
        normal: Vec3::X,
        gap: 0.,
        stiffness: 1e10,
    };
    let step = Step {
        masses: &masses,
        springs: &stack.springs,
        history: &[],
        patch: &[wall],
        damping: DAMPING,
    };
    let mut load = vec![Loads::default(); n];
    load[wall.ends.b].force = wall.normal;
    let half = 1e-6;
    let mut slots = storage(&masses, &stack.springs);
    let solve = |blocks: Option<&[Block]>, tangent: &[f64]| {
        let mut a = vec![Deflection::default(); n];
        assert!(step.solve(half, blocks, tangent, &mut load.clone(), &mut a));
        a
    };
    // A factor for another interval fails the unmodified residual test.
    let stale = prepare(&masses, &stack.springs, 10. * half, DAMPING, &mut slots).unwrap();
    let mut a = vec![Deflection::default(); n];
    assert!(!step.tree(stale, half, &load, &mut a));
    assert_eq!(solve(Some(stale), &[]), solve(None, &[]));

    // Even a good factor lacks the stiffness of a newly active wall.
    let fresh = prepare(&masses, &stack.springs, half, DAMPING, &mut slots).unwrap();
    assert!(step.tree(fresh, half, &load, &mut a));
    let closed = solve(None, &[wall.stiffness]);
    assert_ne!(a, closed);
    assert_eq!(solve(Some(fresh), &[wall.stiffness]), closed);
}
