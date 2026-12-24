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
            return Some(sweep([a, b, c], patches));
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

// Three to eight simultaneous wakes dominate the repeated trajectory
// samples in a collapsing stack. Keep their edges and active sets local.
const INLINE: usize = 8;

#[inline(never)]
fn sweep([a, b, c]: [Patch; 3], mut patches: impl Iterator<Item = Patch>) -> Integral {
    let Some(d) = patches.next() else {
        return small(&mut [a, b, c]);
    };
    let mut list = [a; INLINE];
    list[1] = b;
    list[2] = c;
    list[3] = d;
    for i in 4..INLINE {
        let Some(p) = patches.next() else {
            return small(&mut list[..i]);
        };
        list[i] = p;
    }
    let Some(next) = patches.next() else {
        return small(&mut list);
    };
    large(list.into_iter().chain([next]).chain(patches))
}

// Each open strip carries the set of rectangles covering it. At a
// crossing the lowest common bit is the most opaque active wake.
// Visit even adjacent cells with equal opacity in the same x/y order
// as the general sweep to preserve the force and moment sums exactly.
#[inline(always)]
fn small(list: &mut [Patch]) -> Integral {
    list.sort_unstable_by(|a, b| b.opacity.total_cmp(&a.opacity));
    let strips = |axis: fn(&Patch) -> [f64; 2]| {
        let mut edges = [(0., 0u8); 2 * INLINE];
        for (i, p) in list.iter().enumerate() {
            let [lo, hi] = axis(p);
            edges[2 * i] = (lo, 1 << i);
            edges[2 * i + 1] = (hi, 1 << i);
        }
        let used = &mut edges[..list.len() * 2];
        used.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut on = 0;
        for e in used {
            on ^= e.1;
            e.1 = on;
        }
        edges
    };
    let xs = strips(|p| p.x);
    let ys = strips(|p| p.y);
    let n = list.len() * 2;
    let mut result = Integral::default();
    for pair in xs[..n].windows(2) {
        let (x, seen) = pair[0];
        if seen == 0 || x == pair[1].0 {
            continue;
        }
        for row in ys[..n].windows(2) {
            let (y, other) = row[0];
            let mask = seen & other;
            if mask != 0 && y < row[1].0 {
                result.add(Patch {
                    x: [x, pair[1].0],
                    y: [y, row[1].0],
                    opacity: list[mask.trailing_zeros() as usize].opacity,
                });
            }
        }
    }
    result
}

fn large(patches: impl Iterator<Item = Patch>) -> Integral {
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
            (&[c, b, a, b, c, a, b, c][..], 0.),
            (&[c, b, a, b, c, a, b, c, a][..], 0.),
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
