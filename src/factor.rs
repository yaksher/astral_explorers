//! Compact Cholesky factor for small dense positive definite systems.
//! Diagonals hold reciprocals. Both triangular passes visit contiguous
//! rows, with the reverse pass scattering a scaled row into the prefix.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Factor {
    rows: Vec<f64>,
}

fn start(i: usize) -> usize {
    i * (i + 1) / 2
}

impl Factor {
    pub fn bake(n: usize, mut entry: impl FnMut(usize, usize) -> f64) -> Self {
        let mut rows = Vec::with_capacity(start(n));
        for i in 0..n {
            for j in 0..=i {
                let row = &rows[start(i)..];
                let other = &rows[start(j)..start(j) + j];
                let mut v = entry(i, j);
                for k in 0..j {
                    v -= row[k] * other[k];
                }
                if i == j {
                    // Every socket must have positive stiffness in all
                    // six axes. Mechanisms get a separate joint solve.
                    assert!(
                        v.is_finite() && v > 0.,
                        "invalid structural stiffness at row {i}"
                    );
                    rows.push(v.sqrt().recip());
                } else {
                    rows.push(v * rows[start(j) + j]);
                }
            }
        }
        Self { rows }
    }

    pub fn solve(&self, x: &mut [f64]) {
        debug_assert_eq!(self.rows.len(), start(x.len()));
        for i in 0..x.len() {
            let row = &self.rows[start(i)..=start(i) + i];
            let mut v = x[i];
            for j in 0..i {
                v -= row[j] * x[j];
            }
            x[i] = v * row[i];
        }
        for i in (0..x.len()).rev() {
            let row = &self.rows[start(i)..=start(i) + i];
            let v = x[i] * row[i];
            x[i] = v;
            for j in 0..i {
                x[j] -= row[j] * v;
            }
        }
    }
}
