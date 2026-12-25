//! Standalone benchmark for the experimental circle matcher from 71151d2.
//! The live renderer uses fitted axial neighbors in src/assembly_art.rs.
type V = [f32; 3];

// Small tolerance in renderer-local coordinates, not a physical connection
// test. Sort quantized cells to avoid quadratic matching on long columns.
const CENTER_EPS: f32 = 1e-4;
const CELL: f64 = 4. * CENTER_EPS as f64;
const MAX_BUCKET: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Flags {
    pub lower: bool,
    pub upper: bool,
}

#[cfg(test)]
impl Flags {
    pub fn any(self) -> bool {
        self.lower || self.upper
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Span {
    pub slot: usize,
    pub first: usize,
    pub end: usize,
    pub flags: Flags,
}

#[derive(Clone, Copy)]
struct Endpoint {
    cell: [i64; 3],
    span: usize,
    slot: usize,
    upper: bool,
    center: V,
    normal: V,
    radius: f32,
    mate: Option<usize>,
}

impl Endpoint {
    fn new(
        span: usize,
        slot: usize,
        upper: bool,
        center: V,
        normal: V,
        radius: f32,
    ) -> Option<Self> {
        if !center.iter().all(|x| x.is_finite() && x.abs() <= 1e6)
            || !(0.999..=1.001).contains(&normal.iter().map(|v| v * v).sum::<f32>())
            || !radius.is_finite()
            || radius <= 0.
        {
            return None;
        }
        Some(Self {
            cell: center.map(|v| (f64::from(v) / CELL).floor() as i64),
            span,
            slot,
            upper,
            center,
            normal,
            radius,
            mate: None,
        })
    }

    fn matches(self, other: Self) -> bool {
        self.slot != other.slot
            && (self.radius - other.radius).abs() <= 1e-5 * self.radius.max(other.radius).max(1.)
            && self
                .center
                .into_iter()
                .zip(other.center)
                .map(|(a, b)| (a - b) * (a - b))
                .sum::<f32>()
                <= CENTER_EPS * CENTER_EPS
            && self
                .normal
                .into_iter()
                .zip(other.normal)
                .map(|(a, b)| a * b)
                .sum::<f32>()
                <= -0.99999
    }
}

#[derive(Default)]
pub(crate) struct Scratch {
    spans: Vec<Span>,
    ends: Vec<Endpoint>,
    #[cfg(test)]
    checks: usize,
}

impl Scratch {
    pub fn clear(&mut self) {
        self.spans.clear();
        self.ends.clear();
    }

    pub fn register(
        &mut self,
        slot: usize,
        first: usize,
        end: usize,
        centers: [V; 2],
        outward: [V; 2],
        radii: [f32; 2],
    ) {
        let span = self.spans.len();
        let Some(lo) = Endpoint::new(span, slot, false, centers[0], outward[0], radii[0]) else {
            return;
        };
        let Some(hi) = Endpoint::new(span, slot, true, centers[1], outward[1], radii[1]) else {
            return;
        };
        self.spans.push(Span {
            slot,
            first,
            end,
            flags: Flags::default(),
        });
        self.ends.extend([lo, hi]);
    }

    pub fn solve(&mut self) {
        self.ends.sort_unstable_by_key(|e| e.cell);
        #[cfg(test)]
        {
            self.checks = 0;
        }
        // Only mutual one-to-one pairs may become flush. Extremely crowded
        // visual cells are ambiguous and retain their free appearance; this
        // also bounds the number of candidate comparisons per endpoint.
        for i in 0..self.ends.len() {
            let a = self.ends[i];
            let mut match_index = None;
            let mut ambiguous = false;
            // A candidate within the tolerance can only lie in the cell
            // interval intersecting its coordinate bounding box. Cells four
            // times wider than the tolerance need at most eight lookups.
            let lo_cell = a
                .center
                .map(|v| ((f64::from(v) - f64::from(CENTER_EPS)) / CELL).floor() as i64);
            let hi_cell = a
                .center
                .map(|v| ((f64::from(v) + f64::from(CENTER_EPS)) / CELL).floor() as i64);
            'neighbors: for x in lo_cell[0]..=hi_cell[0] {
                for y in lo_cell[1]..=hi_cell[1] {
                    for z in lo_cell[2]..=hi_cell[2] {
                        let cell = [x, y, z];
                        let lo = self.ends.partition_point(|e| e.cell < cell);
                        let hi = self.ends.partition_point(|e| e.cell <= cell);
                        if hi - lo > MAX_BUCKET {
                            ambiguous = true;
                            break 'neighbors;
                        }
                        for j in lo..hi {
                            #[cfg(test)]
                            {
                                self.checks += 1;
                            }
                            if i != j && a.matches(self.ends[j]) {
                                if match_index.is_some() {
                                    ambiguous = true;
                                    break 'neighbors;
                                }
                                match_index = Some(j);
                            }
                        }
                    }
                }
            }
            self.ends[i].mate = if ambiguous { None } else { match_index };
        }
        for (i, end) in self.ends.iter().enumerate() {
            if end.mate.is_some_and(|mate| self.ends[mate].mate == Some(i)) {
                let flags = &mut self.spans[end.span].flags;
                if end.upper {
                    flags.upper = true;
                } else {
                    flags.lower = true;
                }
            }
        }
    }

    pub fn spans(&self) -> &[Span] {
        &self.spans
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn add(s: &mut Scratch, slot: usize, top: f32, radius: f32, gap_x: f32) {
        s.register(
            slot,
            slot * 10,
            slot * 10 + 10,
            [[gap_x, top - 1., 0.], [gap_x, top, 0.]],
            [[0., -1., 0.], [0., 1., 0.]],
            [radius; 2],
        );
    }
    #[test]
    fn visual_seams_matching_independent_ends_mismatch_gap_and_ambiguity() {
        let mut s = Scratch::default();
        for i in 0..3 {
            add(&mut s, i, -(i as f32), 0.5, 0.);
        }
        s.solve();
        assert_eq!(
            s.spans().iter().map(|s| s.flags).collect::<Vec<_>>(),
            [
                Flags {
                    lower: true,
                    upper: false
                },
                Flags {
                    lower: true,
                    upper: true
                },
                Flags {
                    lower: false,
                    upper: true
                }
            ]
        );
        for (i, span) in s.spans().iter().enumerate() {
            assert_eq!((span.slot, span.first, span.end), (i, i * 10, (i + 1) * 10));
        }
        let cap = (s.spans.capacity(), s.ends.capacity());
        s.clear();
        add(&mut s, 0, 0., 0.5, 0.);
        add(&mut s, 1, -1., 0.48, 0.);
        s.solve();
        assert!(s.spans().iter().all(|s| !s.flags.any()));
        s.clear();
        add(&mut s, 0, 0., 0.5, 0.);
        add(&mut s, 1, -1.01, 0.5, 0.);
        s.solve();
        assert!(s.spans().iter().all(|s| !s.flags.any()));
        s.clear();
        add(&mut s, 0, 0., 0.5, 0.);
        add(&mut s, 1, -1., 0.5, 0.01);
        s.solve();
        assert!(s.spans().iter().all(|s| !s.flags.any()));
        s.clear();
        add(&mut s, 0, 0., 0.5, 0.);
        add(&mut s, 1, -1., 0.5, 0.);
        add(&mut s, 2, -1., 0.5, 0.);
        s.solve();
        assert!(s.spans().iter().all(|s| !s.flags.any()));
        assert_eq!(cap, (s.spans.capacity(), s.ends.capacity()));
    }

    #[test]
    fn visual_seams_long_column_and_crowded_endpoints_have_bounded_candidates() {
        let mut s = Scratch::default();
        let n = 1000;
        for i in 0..n {
            add(&mut s, i, -(i as f32), 0.5, 0.);
        }
        s.solve();
        assert_eq!(
            s.spans()
                .iter()
                .map(|s| usize::from(s.flags.lower) + usize::from(s.flags.upper))
                .sum::<usize>(),
            2 * (n - 1)
        );
        assert!(s.checks <= n * 8);
        s.clear();
        for i in 0..n {
            add(&mut s, i, 0., 0.5, 0.);
        }
        s.solve();
        assert!(s.spans().iter().all(|s| !s.flags.any()));
        assert!(s.checks <= n * 8);
    }
}
