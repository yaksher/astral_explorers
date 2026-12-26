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

// For modest overlaps, compare the masks of the two strips directly.
// Bit zero is the most opaque wake.
fn masked(list: &[Patch], xs: &[(f64, usize)], ys: &[(f64, usize)]) -> Integral {
    let mut masks = [0_u64; 64];
    let mut active = 0_u64;
    for (&(_, bit), mask) in ys.iter().zip(&mut masks) {
        active ^= 1 << bit;
        *mask = active;
    }
    debug_assert_eq!(active, 0);
    let mut result = Integral::default();
    for pair in xs.windows(2) {
        let (x, bit) = pair[0];
        active ^= 1 << bit;
        if active == 0 || x == pair[1].0 {
            continue;
        }
        for (row, mask) in ys.windows(2).zip(&masks) {
            let both = active & mask;
            if both != 0 && row[0].0 < row[1].0 {
                result.add(Patch {
                    x: [x, pair[1].0],
                    y: [row[0].0, row[1].0],
                    opacity: list[both.trailing_zeros() as usize].opacity,
                });
            }
        }
    }
    result
}

// For larger sets most cells are empty. Keep the winning opacity of
// each y strip between successive x edges. An arriving patch can only
// darken its own rows. A departing winner exposes the next strongest
// patch in the intersection of the two ordered masks.
fn occupied<const WORDS: usize>(
    list: &[Patch],
    xs: &[(f64, usize)],
    ys: &[(f64, usize)],
) -> Integral {
    #[derive(Clone, Copy, Default)]
    struct Strip {
        opacity: f64,
        height: f64,
        center: f64,
    }
    let mut span = vec![(usize::MAX, 0); list.len()];
    let mut masks = vec![[0_u64; WORDS]; ys.len()];
    let mut rows = vec![Strip::default(); ys.len()];
    let mut active = [0_u64; WORDS];
    for (k, &(y, bit)) in ys.iter().enumerate() {
        span[bit].0 = span[bit].0.min(k);
        span[bit].1 = k;
        active[bit / 64] ^= 1 << (bit % 64);
        masks[k] = active;
        if let Some(&(next, _)) = ys.get(k + 1) {
            rows[k].height = next - y;
            rows[k].center = 0.5 * (next + y);
        }
    }
    debug_assert_eq!(active, [0; WORDS]);
    // At most two y edges per patch. Visit the occupied strips in the
    // same order as the full scan, keeping even inactive boundaries.
    let mut used = [0_u64; 8];
    let mut result = Integral::default();
    for pair in xs.windows(2) {
        let (x, bit) = pair[0];
        let right = pair[1].0;
        let flag = 1 << (bit % 64);
        active[bit / 64] ^= flag;
        let opacity = list[bit].opacity;
        let (start, end) = span[bit];
        if active[bit / 64] & flag != 0 {
            for (j, row) in rows[start..end].iter_mut().enumerate() {
                if row.opacity == 0. && row.height > 0. {
                    let k = start + j;
                    used[k / 64] |= 1 << (k % 64);
                }
                row.opacity = row.opacity.max(opacity);
            }
        } else {
            for k in start..end {
                if rows[k].opacity != opacity {
                    continue;
                }
                rows[k].opacity = 0.;
                for (i, &bits) in active.iter().enumerate() {
                    let both = bits & masks[k][i];
                    if both != 0 {
                        rows[k].opacity = list[64 * i + both.trailing_zeros() as usize].opacity;
                        break;
                    }
                }
                if rows[k].opacity == 0. {
                    used[k / 64] &= !(1 << (k % 64));
                }
            }
        }
        if x == right || active == [0; WORDS] {
            continue;
        }
        for (i, &bits) in used[..2 * WORDS].iter().enumerate() {
            for j in Slots::in_word(bits) {
                let row = rows[64 * i + j];
                let area = (right - x) * row.height * row.opacity;
                result.area += area;
                result.x += 0.5 * (right + x) * area;
                result.y += row.center * area;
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
    // Cap the strip arrays at 512 masks and 512 rows, plus 256
    // ranges (32 KiB). Keep the general sweep for larger sets.
    match count {
        ..=32 => return masked(&list, &xs, &ys),
        33..=64 => return occupied::<1>(&list, &xs, &ys),
        65..=128 => return occupied::<2>(&list, &xs, &ys),
        129..=256 => return occupied::<4>(&list, &xs, &ys),
        _ => {}
    }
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
        for (count, step) in [(33, 2.), (256, 2.), (257, 1.)] {
            let result = union((0..count).map(|i| Patch {
                x: [step * f64::from(i), step * f64::from(i) + 1.],
                y: [0., 1.],
                opacity: 1.,
            }))
            .unwrap();
            let n = f64::from(count);
            assert_eq!(result.area, n);
            assert_eq!(result.x, n * (step * (n - 1.) + 1.) / 2.);
            assert_eq!(result.y, n / 2.);
        }
    }

    #[test]
    fn large_wake_sweeps_match_ordered_cells_across_bit_boundaries() {
        let patch = |x, y, opacity| Patch { x, y, opacity };
        let pattern = [
            patch([-1.27, 1.32], [-0.84, 2.51], 0.61),
            patch([-0.86, 0.73], [-0.23, 1.17], 0.93),
            patch([1.32, 2.41], [0.37, 2.51], 0.37),
            patch([-0.38, 1.32], [-0.84, 0.76], 0.53),
            patch([-0.57, 1.91], [0.76, 1.64], 0.48),
        ];
        // The last sorted bit overlaps other wakes, then wins alone on
        // the right. Even there, inactive wakes still partition y.
        let weakest = patch([1.01, 3.27], [-0.97, 2.83], 0.17);
        for n in [9, 31, 32, 33, 63, 64, 65, 127, 128, 129, 255, 256, 257] {
            let list: Vec<_> = pattern
                .into_iter()
                .cycle()
                .take(n - 1)
                .chain([weakest])
                .collect();
            check_cells(list);
        }
    }

    #[test]
    fn occupied_rows_follow_winners_across_many_distinct_strip_edges() {
        // Stagger the edges across several words of y intervals.
        // Equal opacities can leave a row in either order.
        let list = (0..173)
            .map(|i| {
                let x = f64::from(i * 37 % 173) / 171. - 0.5;
                let y = f64::from(i * 41 % 173) / 169. - 0.5;
                Patch {
                    x: [x, x + 0.13],
                    y: [y, y + 0.11],
                    opacity: f64::from(i % 7 + 1) / 8.,
                }
            })
            .collect();
        check_cells(list);
    }

    fn check_cells(list: Vec<Patch>) {
        let n = list.len();
        let edges = |axis: fn(&Patch) -> [f64; 2]| {
            let mut points: Vec<_> = list.iter().flat_map(axis).collect();
            points.sort_unstable_by(f64::total_cmp);
            points.dedup();
            points
        };
        let xs = edges(|p| p.x);
        let ys = edges(|p| p.y);
        let mut expected = [0.; 3];
        for (&x0, &x1) in xs.iter().zip(&xs[1..]) {
            let x = 0.5 * (x0 + x1);
            for (&y0, &y1) in ys.iter().zip(&ys[1..]) {
                let y = 0.5 * (y0 + y1);
                let opacity = list
                    .iter()
                    .filter(|p| p.x[0] < x && x < p.x[1] && p.y[0] < y && y < p.y[1])
                    .map(|p| p.opacity)
                    .fold(0_f64, f64::max);
                let area = (x1 - x0) * (y1 - y0) * opacity;
                expected[0] += area;
                expected[1] += x * area;
                expected[2] += y * area;
            }
        }
        let actual = union(list.into_iter()).unwrap();
        assert_eq!([actual.area, actual.x, actual.y], expected, "{n} patches");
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
