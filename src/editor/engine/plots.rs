//! Compare at the same ambient pressure. For a steady test firing the
//! integral of force is exact and does not need a numerical time step.
use super::*;

const STEPS: usize = 64;
const SECONDS: f64 = 10.;

impl Designer {
    fn sample(&self, t: f64) -> [[f64; 2]; 2] {
        let atm = if self.burn { f64::from(self.sea) } else { t };
        [
            self.curve.at_pressure(atm),
            self.references[self.reference].spec().rating(atm),
        ]
        .map(|Rating { thrust, isp }| {
            let kn = thrust * 0.001;
            [kn, if self.burn { kn * SECONDS * t } else { isp }]
        })
    }

    fn legend(&mut self, g: &mut Canvas, r: Rect) {
        let y = r.y + 447.;
        for i in [0., 12., 24.] {
            g.line((r.x + i, y + 7.), (r.x + i + 7., y + 7.), 1.8, STEEL);
        }
        let n = self.references.len();
        if key(g, rect(r.x + 41., y - 8., 32., 30.), "<", false) {
            self.reference = (self.reference + n - 1) % n;
        }
        if key(g, rect(r.x + 213., y - 8., 32., 30.), ">", false) {
            self.reference = (self.reference + 1) % n;
        }
        if key(
            g,
            rect(r.x + 252., y - 8., 60., 30.),
            "Stock",
            self.reference == 0,
        ) {
            self.reference = 0;
        }
        let spec = self.references[self.reference].spec();
        fitted_label(g, (r.x + 82., y), r.x + 205., 13., STEEL, BOLD, &spec.label);
        let flow = spec.thrust / (spec.isp * G0);
        g.right(
            r.right(),
            y,
            13.,
            STEEL,
            MONO,
            format_args!("{flow:.2} kg/s"),
        );
    }

    pub(super) fn plots(&mut self, g: &mut Canvas, r: Rect) {
        for (i, label) in ["Pressure", "10 s burn"].into_iter().enumerate() {
            if key(
                g,
                rect(r.x + i as f32 * 109., r.y, 104., 32.),
                label,
                self.burn == (i == 1),
            ) {
                self.burn = i == 1;
            }
        }
        for (i, label) in ["Vacuum", "1 atm"].into_iter().enumerate() {
            if key(
                g,
                rect(r.right() - 176. + i as f32 * 90., r.y, 86., 32.),
                label,
                self.sea == (i == 1),
            ) {
                self.sea = i == 1;
            }
        }
        let area = rect(r.x + 61., r.y + 79., r.w - 74., 107.);
        let mut cursor = if self.burn || self.sea { 1. } else { 0. };
        let mut charts = [area; 2];
        charts[1].y += 180.;
        for chart in charts {
            if g.over(chart) {
                cursor = (g.mx - chart.x) / chart.w;
            }
        }
        self.legend(g, r);
        let current = self.sample(cursor.into());
        let samples: [_; STEPS + 1] = std::array::from_fn(|i| self.sample(i as f64 / STEPS as f64));
        let reference = if self.reference == 0 { "Stock" } else { "Ref" };
        let second = if self.burn {
            ("Total impulse", "kN s", BLUE)
        } else {
            ("Specific impulse", "s", BLUE)
        };
        for (i, (name, unit, color)) in [("Thrust", "kN", MINT), second].into_iter().enumerate() {
            let a = charts[i];
            let y = a.y - 30.;
            g.txt(r.x, y, 15., WHITE, BOLD, name);
            g.right(
                r.right(),
                y,
                15.,
                color,
                MONO,
                format_args!("{:.1} {unit}", current[0][i]),
            );
            g.right(
                r.right() - 154.,
                y + 2.,
                12.,
                STEEL,
                MONO,
                format_args!("{reference} {:.1}", current[1][i]),
            );
            let mut max = 0_f64;
            let mut min = f64::INFINITY;
            for pair in &samples {
                for values in pair {
                    min = min.min(values[i]);
                    max = max.max(values[i]);
                }
            }
            let pad = (max - min).max(0.25 * max) * 0.12;
            let low = if self.burn { 0. } else { (min - pad).max(0.) };
            let high = max + pad;
            let point = |t: f32, v: f64| {
                (
                    a.x + a.w * t,
                    a.bottom() - a.h * ((v - low) / (high - low)) as f32,
                )
            };
            well(g, rect(a.x - 5., a.y - 5., a.w + 10., a.h + 10.));
            for j in 0..=4 {
                let t = j as f32 * 0.25;
                let x = a.x + t * a.w;
                g.line((x, a.y), (x, a.bottom()), 1., GRID);
                if self.burn {
                    g.center(
                        x,
                        a.bottom() + 9.,
                        11.,
                        STEEL,
                        MONO,
                        format_args!("{:.1}", f64::from(t) * SECONDS),
                    );
                } else {
                    g.center(x, a.bottom() + 9., 11., STEEL, MONO, format_args!("{t:.2}"));
                }
            }
            for t in [0., 0.5, 1.] {
                let value = low + (high - low) * t;
                let y = point(0., value).1;
                g.line((a.x, y), (a.right(), y), 1., GRID);
                let prec = usize::from(high < 100.);
                g.right(
                    a.x - 10.,
                    y - 7.,
                    11.,
                    STEEL,
                    MONO,
                    format_args!("{value:.prec$}"),
                );
            }
            for (j, w) in samples.windows(2).enumerate() {
                let t0 = j as f32 / STEPS as f32;
                let t1 = (j + 1) as f32 / STEPS as f32;
                let p = point(t0, w[0][0][i]);
                let q = point(t1, w[1][0][i]);
                g.quad(
                    [p, q, (q.0, a.bottom()), (p.0, a.bottom())],
                    [
                        alpha(color, 35),
                        alpha(color, 35),
                        alpha(color, 2),
                        alpha(color, 2),
                    ],
                );
                if j % 2 == 0 {
                    g.line(point(t0, w[0][1][i]), point(t1, w[1][1][i]), 1.7, STEEL);
                }
                g.line(p, q, 2.6, color);
            }
            let p = point(cursor, current[0][i]);
            g.line((p.0, a.y), (p.0, a.bottom()), 1., GOLD);
            g.circle(p.0, p.1, 5., BLACK);
            g.circle(p.0, p.1, 3.5, color);
        }
        let y = r.y + 412.;
        if self.burn {
            g.txt(r.x, y, 13., WHITE, BOLD, "Elapsed time");
            g.right(
                r.right(),
                y,
                14.,
                GOLD,
                MONO,
                format_args!("{:.2} s", f64::from(cursor) * SECONDS),
            );
        } else {
            g.txt(r.x, y, 13., WHITE, BOLD, "Ambient pressure");
            g.right(
                r.right(),
                y,
                14.,
                GOLD,
                MONO,
                format_args!("{cursor:.2} atm"),
            );
        }
    }
}
