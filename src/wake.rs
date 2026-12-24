//! Union of projected sidewall wakes. Each patch has constant opacity.
//! At overlaps the strongest local wake wins. Integrating its first
//! moment keeps the remaining pressure at the exposed area centroid.
use crate::craft::Slots;

#[derive(Clone, Copy)]
pub(super) struct Patch {
    pub x: [f64; 2],
    pub y: [f64; 2],
    pub opacity: f64,
}

#[derive(Default)]
pub(super) struct Integral {
    pub area: f64,
    pub x: f64,
    pub y: f64,
}

impl Integral {
    #[inline]
    fn add(&mut self, p: Patch) {
        let area = (p.x[1] - p.x[0]) * (p.y[1] - p.y[0]) * p.opacity;
        self.area += area;
        self.x += 0.5 * (p.x[1] + p.x[0]) * area;
        self.y += 0.5 * (p.y[1] + p.y[0]) * area;
    }
}

/// One and two blockers need no sorting and no scratch arrays.
#[inline]
pub(super) fn union(mut patches: impl Iterator<Item = Patch>) -> Option<Integral> {
    let a = patches.next()?;
    let mut total = Integral::default();
    total.add(a);
    if let Some(b) = patches.next() {
        if let Some(c) = patches.next() {
            return Some(sweep([a, b, c].into_iter().chain(patches)));
        }
        total.add(b);
        let overlap = |a: [f64; 2], b: [f64; 2]| [a[0].max(b[0]), a[1].min(b[1])];
        let x = overlap(a.x, b.x);
        let y = overlap(a.y, b.y);
        if x[0] < x[1] && y[0] < y[1] {
            total.add(Patch {
                x,
                y,
                opacity: -a.opacity.min(b.opacity),
            });
        }
    }
    (total.area > 0.).then_some(total)
}

// Only three or more overlapping wakes need an edge sweep.
#[inline(never)]
fn sweep(patches: impl Iterator<Item = Patch>) -> Integral {
    let mut list: Vec<_> = patches.collect();
    let count = list.len();
    list.sort_unstable_by(|a, b| b.opacity.total_cmp(&a.opacity));
    let mut xs = crate::scratch::Scratch::new(2 * count, (0., 0usize));
    let mut ys = crate::scratch::Scratch::new(2 * count, (0., 0usize));
    for (i, p) in list.iter().enumerate() {
        for j in 0..2 {
            xs[2 * i + j] = (p.x[j], i);
            ys[2 * i + j] = (p.y[j], i);
        }
    }
    xs.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    ys.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut result = Integral::default();
    let mut active_x = Slots::new();
    let mut x0 = xs[0].0;
    for &(x1, bit) in xs.iter() {
        if !active_x.is_empty() && x1 > x0 {
            let mut active_y = Slots::new();
            let mut y0 = ys[0].0;
            for &(y1, toggle) in ys.iter() {
                if y1 > y0
                    && let Some(best) = active_y.first()
                {
                    result.add(Patch {
                        x: [x0, x1],
                        y: [y0, y1],
                        opacity: list[best].opacity,
                    });
                }
                if active_x.contains(toggle) {
                    active_y.toggle(toggle);
                }
                y0 = y1;
            }
        }
        active_x.toggle(bit);
        x0 = x1;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edge_sweep_separates_over_a_word_of_wakes() {
        let result = union((0..257).map(|i| Patch {
            x: [i as f64, i as f64 + 1.],
            y: [0., 1.],
            opacity: 1.,
        }))
        .unwrap();
        assert_eq!(result.area, 257.);
        assert_eq!(result.x, 257. * 257. / 2.);
    }

    #[test]
    fn partial_wakes_are_integrated_once_in_any_order() {
        let a = Patch {
            x: [0., 2.],
            y: [0., 2.],
            opacity: 0.25,
        };
        let b = Patch {
            x: [1., 3.],
            y: [1., 2.],
            opacity: 0.75,
        };
        let c = Patch {
            x: [2., 3.],
            y: [0., 1.],
            opacity: 0.5,
        };
        // Independent cell oracle on the integer unit squares.
        let values = [[0.25, 0.25, 0.5], [0.25, 0.75, 0.75]];
        for (set, missing) in [
            (&[a, b][..], 0.5),
            (&[a, b, c][..], 0.),
            (&[c, b, a, b, c][..], 0.),
        ] {
            let result = union(set.iter().copied()).unwrap();
            let mut expected = [0.; 3];
            for (j, row) in values.into_iter().enumerate() {
                for (i, v) in row.into_iter().enumerate() {
                    let w = if (i, j) == (2, 0) { v - missing } else { v };
                    expected[0] += w;
                    expected[1] += w * (i as f64 + 0.5);
                    expected[2] += w * (j as f64 + 0.5);
                }
            }
            assert_eq!([result.area, result.x, result.y], expected);
        }
    }
}
