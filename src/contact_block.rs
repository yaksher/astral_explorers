//! Extra normal impulses for a small group that is still compressing.
//! Work in contact space so a very light spacer can carry a large load
//! between two heavy bodies without having to bounce between them.
use super::{Constraint, Motion, Vec3};

pub(super) const SETTLED: f64 = 1e-4;
const SPEED: f64 = 1e-6;
type Column<const N: usize> = [f64; N];
type Matrix<const N: usize> = [Column<N>; N];

// Normal velocity of i due to a unit impulse on j. A common body
// contributes once per shared endpoint, including any free vibration.
fn response(i: &Constraint, j: &Constraint, motion: &[Motion]) -> f64 {
    let mut sum = 0.;
    for (a, id) in i.ids.into_iter().enumerate() {
        let b = if j.ids[0] == id {
            0
        } else if j.ids[1] == id {
            1
        } else {
            continue;
        };
        let m = &motion[id];
        let ni = i.hit.normal;
        let nj = j.hit.normal;
        let wi = [i.hit.arm_a, i.hit.arm_b][a].cross(ni);
        let wj = [j.hit.arm_a, j.hit.arm_b][b].cross(nj);
        let mut v = m.inv_mass * ni.dot(nj) + wi.dot(m.inv_i.apply(wj));
        if m.mode.responds() {
            v += i.axes[a].dot(ni) * j.axes[b].dot(nj);
        }
        sum += if a == b { v } else { -v };
    }
    sum
}

// Factor the selected principal submatrix in contact order. Singular
// and nearly redundant faces go back to the scalar projections.
fn solve<const MAX: usize>(a: &mut Matrix<MAX>, b: &mut Column<MAX>, n: usize) -> bool {
    // Symmetric elimination on the upper triangle. Track each original
    // diagonal for a scale-independent pivot threshold.
    let mut diagonal = [0.; MAX];
    for (i, x) in diagonal[..n].iter_mut().enumerate() {
        *x = a[i][i];
    }
    for i in 0..n {
        if a[i][i] <= 1e-11 * diagonal[i] {
            return false;
        }
        let inv = a[i][i].recip();
        let (done, rest) = a.split_at_mut(i + 1);
        let pivot = &done[i];
        for (j, row) in (i + 1..n).zip(rest) {
            let factor = pivot[j] * inv;
            for (x, y) in row[j..n].iter_mut().zip(&pivot[j..n]) {
                *x -= factor * y;
            }
            b[j] -= factor * b[i];
        }
    }
    for i in (0..n).rev() {
        for j in i + 1..n {
            b[i] -= a[i][j] * b[j];
        }
        b[i] /= a[i][i];
    }
    b[..n].iter().all(|v| v.is_finite())
}

fn residual(c: &Constraint, motion: &[Motion]) -> f64 {
    c.rebound.min(0.) - c.relative(motion).dot(c.hit.normal)
}

// Recheck all contacts using actual velocities, even those outside
// the working set. A ground patch can lift another foot just as easily
// as it can drive one closed. Break ties in the original order.
fn closing(
    rows: &[Constraint],
    motion: &[Motion],
    mut limit: f64,
    active: &[usize],
) -> Option<usize> {
    let mut worst = None;
    for (i, c) in rows.iter().enumerate() {
        let v = residual(c, motion);
        if v > limit {
            // Recheck every row touched by a trial impulse at the
            // tight tolerance. An unrelated pair that already passed
            // the scalar solve should see no extra pressure. Its
            // vibration can be at a stop that forbids even a tiny
            // additional impulse.
            if v <= SETTLED
                && !active
                    .iter()
                    .any(|&j| rows[j].ids.iter().any(|id| c.ids.contains(id)))
            {
                continue;
            }
            limit = v;
            worst = Some(i);
        }
    }
    worst
}

// Twice the change in kinetic energy in the frame of any prescribed
// support. Evaluate rigid work at midpoint velocities. Vibration can
// be clipped at a stop, so add its actual energy change once per body.
// Keep separate impacts independent even in the same solver batch.
fn passive<const MAX: usize>(
    rows: &[Constraint],
    motion: &[Motion],
    ids: &[usize],
    saved: &[[Motion; 2]],
    p: &Column<MAX>,
) -> bool {
    let mut group = [0usize; MAX];
    let mut work = [0.; MAX];
    for (i, &idx) in ids.iter().enumerate() {
        group[i] = i;
        let c = &rows[idx];
        let speed = |a: &Motion, b: &Motion| {
            let u = a.at(c.hit.arm_a, Vec3::ZERO);
            let v = b.at(c.hit.arm_b, Vec3::ZERO);
            (v - u).dot(c.hit.normal)
        };
        let [a, b] = c.ids;
        work[i] = p[i] * (speed(&saved[i][0], &saved[i][1]) + speed(&motion[a], &motion[b]));
        for (j, id) in c.ids.into_iter().enumerate() {
            if let Some(k) = ids[..i].iter().position(|&r| rows[r].ids.contains(&id)) {
                let g = group[k];
                if g != i {
                    for label in &mut group[..i] {
                        if *label == g {
                            *label = i;
                        }
                    }
                    work[i] += work[g];
                    work[g] = 0.;
                }
            } else {
                let old = saved[i][j].mode.value();
                let new = motion[id].mode.value();
                work[i] += (new - old) * (new + old);
            }
        }
    }
    work[..ids.len()].iter().all(|&w| w <= 0.)
}

pub(super) fn resolve(rows: &mut [Constraint], motion: &mut [Motion]) -> bool {
    if rows.iter().any(|c| c.drive != Vec3::ZERO) {
        return false;
    }
    let Some(first) = closing(rows, motion, super::CLOSING, &[]) else {
        return false;
    };
    // Most stacks fit in eight rows. Keep the larger scratch off that
    // path, but allow a chain of fragments to press on several feet.
    if rows.len() <= 8 {
        project::<8>(rows, motion, first)
    } else {
        project::<16>(rows, motion, first)
    }
}

fn project<const MAX: usize>(rows: &mut [Constraint], motion: &mut [Motion], first: usize) -> bool {
    // A busy scene may have many independent supports. Build a dense
    // matrix only for faces that actually need extra pressure.
    let mut ids = [0usize; MAX];
    ids[0] = first;
    let mut n = 1;
    let mut saved = [[motion[0]; 2]; MAX];
    // Bound the search independently of the size of the scratch.
    'active: for _ in 0..36 {
        ids[..n].sort_unstable();
        for i in 0..n {
            saved[i] = rows[ids[i]].ids.map(|id| motion[id]);
        }
        let restore = |motion: &mut [Motion]| {
            for i in 0..n {
                let [a, b] = rows[ids[i]].ids;
                [motion[a], motion[b]] = saved[i];
            }
        };
        let mut p = [0.; MAX];
        for trial in 0..4 {
            let mut a = [[0.; MAX]; MAX];
            let mut rhs = [0.; MAX];
            for i in 0..n {
                let c = &rows[ids[i]];
                rhs[i] = residual(c, motion);
                for j in 0..=i {
                    let v = response(c, &rows[ids[j]], motion);
                    a[j][i] = v;
                    a[i][j] = v;
                }
            }
            // Refit a clipped mode using its new slope, then apply the
            // new total extra pressure from the original endpoint state.
            if trial > 0 {
                for i in 0..n {
                    rhs[i] += a[i].iter().zip(p).take(n).map(|(x, y)| x * y).sum::<f64>();
                }
                restore(motion);
            }
            if !solve(&mut a, &mut rhs, n) {
                return false;
            }
            p = rhs;
            if let Some(i) = (0..n)
                .filter(|&i| p[i] < 0.)
                .min_by(|&i, &j| p[i].total_cmp(&p[j]))
            {
                if n == 1 {
                    return false;
                }
                n -= 1;
                ids[i] = ids[n];
                continue 'active;
            }
            for i in 0..n {
                let c = &rows[ids[i]];
                c.apply(motion, c.hit.normal * p[i]);
            }
            if !ids[..n]
                .iter()
                .all(|&i| residual(&rows[i], motion).abs() <= SPEED)
            {
                continue;
            }
            if let Some(j) = closing(rows, motion, SPEED, &ids[..n]) {
                restore(motion);
                if n == MAX {
                    return false;
                }
                ids[n] = j;
                n += 1;
                continue 'active;
            }
            if !passive(rows, motion, &ids[..n], &saved[..n], &p) {
                break;
            }
            for i in 0..n {
                rows[ids[i]].push += p[i];
            }
            return true;
        }
        restore(motion);
        return false;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::{Tensor, Touch, finish_compression, impulse::Mode};
    use super::*;

    fn stack() -> ([Motion; 4], [Constraint; 3]) {
        let body = |mass: f64, speed: f64| Motion {
            mode: Mode::default(),
            vel: Vec3::Y * speed,
            spin: Vec3::ZERO,
            inv_mass: mass.recip(),
            inv_i: Tensor::symmetric(|v| v * (6. / mass)),
        };
        let mut m = [body(1e5, -3.), body(1., 0.), body(1e5, 1.), body(1., -4.)];
        // The upper face of the spacer starts in motion. Pressure
        // consumes that vibration before the whole stack can settle.
        m[1].mode = Mode::new(0.5);
        let rows = std::array::from_fn(|i| {
            let mut c = Constraint::new(
                [i + 1, i],
                [0; 2],
                Touch {
                    time: 0.,
                    normal: Vec3::Y,
                    arm_a: Vec3::Y * 0.5,
                    arm_b: Vec3::Y * (-0.5),
                    penetration: 0.,
                },
            );
            if i == 0 {
                c.axes[0] = Vec3::Y;
            }
            c.prepare(Vec3::Y, &m, super::super::HARDWARE);
            c
        });
        (m, rows)
    }

    #[test]
    fn t05_light_spacer_transmits_pressure_and_releases_the_open_face() {
        let (mut m, mut rows) = stack();
        finish_compression(&mut rows, &mut m, |_| true);
        assert!(residual(&rows[0], &m) > 3.);
        let (mut m, mut rows) = stack();
        assert!(resolve(&mut rows, &mut m));
        let expected = -2e5 / 200001.;
        for body in &m[..3] {
            assert!((body.vel - Vec3::Y * expected).len() < 1e-8);
            assert_eq!(body.spin, Vec3::ZERO);
        }
        assert_eq!(m[1].mode.factor(), 0.);
        assert_eq!(m[3].vel, Vec3::Y * (-4.));
        assert_eq!(rows[2].push, 0.);
        assert!(
            rows[..2]
                .iter()
                .all(|c| c.push > 1e5 && residual(c, &m).abs() < 1e-8)
        );
    }

    #[test]
    fn t05_rejected_projection_leaves_no_partial_pressure() {
        let (mut m, rows) = stack();
        // Previous loads have clipped the surface velocity. Withdrawing
        // them would let this trial do work at the upper stop.
        m[1].apply(Vec3::ZERO, Vec3::Y, Vec3::Y * 1e6);
        for body in &mut m {
            body.vel = Vec3::ZERO;
        }
        // The energy dissipated in an unrelated collision must not
        // make the inadmissible transfer look affordable.
        let (other, mut separate) = stack();
        for c in &mut separate {
            c.ids = c.ids.map(|i| i + m.len());
        }
        let start = [m, other].concat();
        let mut m = start.clone();
        let mut rows = rows.into_iter().chain(separate).collect::<Vec<_>>();
        assert!(!resolve(&mut rows, &mut m));
        for (a, b) in m.iter().zip(start) {
            assert_eq!((a.vel, a.spin), (b.vel, b.spin));
        }
        assert!(rows.iter().all(|c| c.push == 0.));
        // The same clipped mode now barely closes. An unrelated
        // stack must settle exactly as it does in isolation.
        rows[0].axes[0] = Vec3::Y * (SETTLED * 0.5);
        let (mut reference, mut single) = stack();
        assert!(resolve(&mut single, &mut reference));
        assert!(resolve(&mut rows, &mut m));
        assert!(rows[..3].iter().all(|c| c.push == 0.));
        assert_eq!(residual(&rows[0], &m), SETTLED * 0.5);
        for (a, b) in m[4..].iter().zip(reference) {
            assert_eq!(
                (a.vel, a.spin, a.mode.factor()),
                (b.vel, b.spin, b.mode.factor())
            );
        }
        // Unload the previous impulse to check the hidden mode sum too.
        m[1].apply(Vec3::ZERO, Vec3::Y, Vec3::Y * (-1000000.5));
        assert_eq!(m[1].mode.factor(), 0.5);
    }
}
