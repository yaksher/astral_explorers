//! Eliminate a tree of bonded members from the leaves toward slot zero.
//! The midpoint matrix depends on mass, sockets, damping and step length.
//! Within one response the pulse, plastic offsets and current state change
//! only the right hand side. Factor once for all equal-length substeps.
use super::{Deflection, Loads, Mass, MaybeUninit, Scratch, Spring, Step, Vec3, init_slice};

type Row = [f64; 6];

#[derive(Clone, Copy)]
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
    fn mass(m: Mass) -> Self {
        let lower = std::array::from_fn(|i| wrench(m.apply::<false>(unit(i)), Vec3::ZERO));
        Self {
            lower,
            gain: [[0.; 6]; 6],
        }
    }

    fn factor(&mut self) -> bool {
        for i in 0..6 {
            let mut row = self.lower[i];
            for j in 0..i {
                let other = self.lower[j];
                let mut value = row[j];
                for k in 0..j {
                    value -= row[k] * other[k];
                }
                row[j] = value * other[j];
                row[i] -= row[j] * row[j];
            }
            if row[i] <= 0. || !row[i].is_finite() {
                return false;
            }
            row[i] = row[i].sqrt().recip();
            self.lower[i] = row;
        }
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
    let blocks = init_slice(slots, |i| Block::mass(masses[i]));
    let beta = half * (half + damping);
    for edge in springs {
        let e = edge.ends;
        let [p, c] = blocks.get_disjoint_mut([e.a, e.b]).unwrap();
        // A maps center motion to the socket. Wrenches return with
        // A^T. K is symmetric, so one row needs two socket evaluations.
        for j in 0..6 {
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
        let mut slots = Scratch::new(r.len(), MaybeUninit::uninit());
        let z = init_slice(&mut slots, |i| wrench(r[i], Vec3::ZERO));
        for edge in self.springs {
            let e = edge.ends;
            let c = &blocks[e.b];
            c.forward(&mut z[e.b]);
            for (&g, scale) in c.gain.iter().zip(z[e.b]) {
                add(&mut z[e.a], g, scale);
            }
        }
        blocks[0].forward(&mut z[0]);
        blocks[0].backward(&mut z[0]);
        a[0] = twist(z[0]);
        for edge in self.springs.iter().rev() {
            let e = edge.ends;
            let c = &blocks[e.b];
            let parent = z[e.a];
            for (x, &g) in z[e.b].iter_mut().zip(&c.gain) {
                *x += dot(g, parent);
            }
            c.backward(&mut z[e.b]);
            a[e.b] = twist(z[e.b]);
        }
        self.check_solution::<false>(half, r, a)
    }
}
