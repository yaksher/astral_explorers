//! Shared, cached Mach chart for a single section and a complete aircraft.
use super::*;

const LAST: usize = 120;

pub(in crate::editor) struct Sweep {
    target: Target,
    values: [[f64; 2]; LAST],
    last: usize,
    limits: [f64; 2],
}

impl Sweep {
    pub const CAPACITY: usize = LAST;

    pub fn new(target: Target) -> Self {
        // Leave at least one Mach number above the design band. At the
        // low end avoid the undefined L/D of an aircraft at rest.
        let last = (target.high + 19) / 20 + 1;
        Self {
            target,
            values: [[0.; 2]; LAST],
            last: last.max(2) as usize * 20,
            limits: [0.; 2],
        }
    }

    pub fn sample(&mut self, mut read: impl FnMut(usize, f64) -> [f64; 2]) {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for (i, pair) in self.values[..self.last].iter_mut().enumerate() {
            *pair = read(i, Target::mach(i as i32 + 1));
            for &v in pair.iter() {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        let pad = ((hi - lo) * 0.1).max(0.05);
        self.limits = [lo - pad, hi + pad];
    }

    /// Mean change below, within and above the target on the displayed grid.
    pub fn changes(&self) -> [Option<f64>; 3] {
        let low = self.target.low as usize - 1;
        let high = self.target.high as usize;
        [0..low, low..high, high..self.last].map(|range| {
            let band = &self.values[range];
            (!band.is_empty())
                .then(|| band.iter().map(|[a, b]| b - a).sum::<f64>() / band.len() as f64)
        })
    }

    pub fn select(&self, r: Rect, x: f32) -> i32 {
        (((x - r.x) / r.w * self.last as f32).round() as i32).clamp(1, self.last as i32)
    }

    pub fn at(&self, step: i32) -> [f64; 2] {
        self.values[step as usize - 1]
    }

    pub fn grid_index(&self, mach: f64) -> Option<usize> {
        let step = (mach * 20.).round() as i32;
        ((1..=self.last as i32).contains(&step) && (mach - Target::mach(step)).abs() < 1e-9)
            .then(|| step as usize - 1)
    }

    pub fn draw(&self, g: &mut Canvas, r: Rect, mach: f64) {
        let [lo, hi] = self.limits;
        let max = Target::mach(self.last as i32);
        let x = |m: f64| r.x + r.w * (m / max) as f32;
        let y = |v: f64| r.bottom() - r.h * ((v - lo) / (hi - lo)) as f32;
        well(g, r.inset(-4.));
        let left = x(Target::mach(self.target.low));
        let right = x(Target::mach(self.target.high));
        g.fill(rect(left, r.y, right - left, r.h), alpha(MINT, 36));
        for i in 0..=4 {
            let m = max * f64::from(i) * 0.25;
            g.line((x(m), r.y), (x(m), r.bottom()), 1., GRID);
            g.center(
                x(m),
                r.bottom() + 8.,
                11.,
                STEEL,
                MONO,
                format_args!("{m:.2}"),
            );
        }
        for v in [lo, (lo + hi) * 0.5, hi] {
            g.line((r.x, y(v)), (r.right(), y(v)), 1., GRID);
            g.right(
                r.x - 10.,
                y(v) - 6.,
                11.,
                STEEL,
                MONO,
                format_args!("{v:.2}"),
            );
        }
        for u in [left, right] {
            g.line((u, r.y), (u, r.bottom()), 1., alpha(MINT, 150));
        }
        for (i, pair) in self.values[..self.last].windows(2).enumerate() {
            let u = x(Target::mach(i as i32 + 1));
            let v = x(Target::mach(i as i32 + 2));
            g.line((u, y(pair[0][1])), (v, y(pair[1][1])), 2.5, MINT);
            if i % 2 == 0 {
                g.line((u, y(pair[0][0])), (v, y(pair[1][0])), 1.8, STEEL);
            }
        }
        if let Some(i) = self.grid_index(mach) {
            let u = x(mach);
            g.line((u, r.y), (u, r.bottom()), 1., GOLD);
            for (v, tint) in self.values[i].into_iter().zip([STEEL, MINT]) {
                g.circle(u, y(v), 4., BLACK);
                g.circle(u, y(v), 3., tint);
            }
        }
    }
}

impl Target {
    pub fn change_color(delta: f64) -> Color {
        if delta < -0.005 {
            RED
        } else if delta > 0.005 {
            MINT
        } else {
            STEEL
        }
    }

    pub fn readout(self, g: &mut Canvas, r: Rect, mach: f64, pair: Option<[f64; 2]>) {
        // The slider multiplies by 0.05 while the graph divides by 20.
        let in_range = mach >= Self::mach(self.low) - 1e-9 && mach <= Self::mach(self.high) + 1e-9;
        let status = if in_range { "Target" } else { "Off-design" };
        g.txt(
            r.x,
            r.y,
            13.,
            if in_range { MINT } else { GOLD },
            BOLD,
            format_args!("{status}   Mach {mach:.2}"),
        );
        if let Some([a, b]) = pair {
            g.right(
                r.right() - 195.,
                r.y,
                13.,
                STEEL,
                MONO,
                format_args!("Before {a:.2}"),
            );
            g.right(
                r.right() - 92.,
                r.y,
                13.,
                MINT,
                MONO,
                format_args!("Now {b:.2}"),
            );
            let delta = b - a;
            let color = Self::change_color(delta);
            g.right(
                r.right(),
                r.y,
                13.,
                color,
                MONO,
                format_args!("{delta:+.2}"),
            );
        } else {
            g.right(r.right(), r.y, 13., STEEL, MONO, "L/D unavailable at rest");
        }
    }
}

#[test]
fn airfoil_mean_change_separates_design_range_and_handles_empty_lower_band() {
    for low in [1, 5] {
        let mut chart = Sweep::new(Target {
            low,
            high: 10,
            angle: 8,
        });
        chart.sample(|_, mach| {
            let delta = if mach < Target::mach(low) {
                -1.
            } else if mach > 0.5 {
                -2.
            } else {
                3.
            };
            [5., 5. + delta]
        });
        assert_eq!(
            chart.changes(),
            [(low > 1).then_some(-1.), Some(3.), Some(-2.)]
        );
        assert_eq!(chart.grid_index(0.), None);
        assert_eq!(chart.grid_index(0.05), Some(0));
        assert_eq!(chart.grid_index(0.06), None);
        assert_eq!(chart.grid_index(2.05), None);
        assert_eq!(chart.grid_index(2.), Some(39));
    }
}
