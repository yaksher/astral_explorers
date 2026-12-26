//! Both plots sample the same baked polar that resolves the live strips.
//! Moving the cursor reads two points and never rebuilds a sweep.
use super::*;

const STEPS: usize = 100;

#[derive(Clone, Copy, Default)]
struct Sample {
    values: [f32; 2],
    moment: f32,
    stalled: bool,
}

pub(super) struct Plots {
    polars: [WingPolar; 2],
    samples: [[Sample; 2]; STEPS + 1],
    mach_sweep: bool,
    mach: i32,  // hundredths
    angle: i32, // half degrees
}

impl Plots {
    pub(super) fn new(wing: Wing, draft: Airfoil) -> Self {
        let stock = WingPolar::new(Wing {
            airfoil: None,
            ..wing
        });
        let mut plots = Self {
            polars: [stock; 2],
            samples: [[Sample::default(); 2]; STEPS + 1],
            mach_sweep: false,
            mach: 30,
            angle: 8,
        };
        plots.rebake(wing, draft);
        plots
    }

    pub(super) fn rebake(&mut self, wing: Wing, draft: Airfoil) {
        self.polars[0] = WingPolar::new(Wing {
            airfoil: Some(draft),
            ..wing
        });
        self.sweep();
    }

    fn read(&self, angle: f64, mach: f64) -> [Sample; 2] {
        self.polars.each_ref().map(|p| {
            let (cl, cd, cm, stalled) = p.sample_with_moment(angle.to_radians(), mach);
            Sample {
                values: [cl as f32, cd as f32],
                moment: cm as f32,
                stalled,
            }
        })
    }

    fn sweep(&mut self) {
        for i in 0..=STEPS {
            let t = i as f64 / STEPS as f64;
            self.samples[i] = if self.mach_sweep {
                self.read(f64::from(self.angle) * 0.5, t * 5.)
            } else {
                self.read(48. * t - 24., f64::from(self.mach) * 0.01)
            };
        }
    }

    pub(super) fn draw(
        &mut self,
        g: &mut Canvas,
        r: Rect,
        drag: &mut Option<Drag>,
        mach_sweep: bool,
    ) {
        let before = (self.mach_sweep, self.angle, self.mach);
        self.mach_sweep = mach_sweep;
        let bar = rect(r.x + 182., r.y + 47., r.w - 222., 28.);
        if self.mach_sweep {
            self.angle = adjust(g, bar, drag, Drag::Test, self.angle + 48, 96) - 48;
            g.txt(
                r.x,
                bar.y + 6.,
                14.,
                BLUE,
                MONO,
                format_args!("{:+.1} deg", self.angle as f32 * 0.5),
            );
        } else {
            self.mach = adjust(g, bar, drag, Drag::Test, self.mach, 500);
            g.txt(
                r.x,
                bar.y + 6.,
                14.,
                BLUE,
                MONO,
                format_args!("Mach {:.2}", self.mach as f32 * 0.01),
            );
        }
        if before != (self.mach_sweep, self.angle, self.mach) {
            self.sweep();
        }
        let charts = [135., 295.].map(|dy| rect(r.x + 65., r.y + dy, r.w - 80., 96.));
        if drag.is_none() {
            for a in charts {
                if g.over(a) {
                    let t = (g.mx - a.x) / a.w;
                    if self.mach_sweep {
                        self.mach = (t * 500.).round() as i32;
                    } else {
                        self.angle = (t * 96.).round() as i32 - 48;
                    }
                }
            }
        }
        let angle = f64::from(self.angle) * 0.5;
        let mach = f64::from(self.mach) * 0.01;
        let current = self.read(angle, mach);
        let cursor = if self.mach_sweep {
            self.mach as f32 / 500.
        } else {
            (self.angle + 48) as f32 / 96.
        };
        if self.mach_sweep {
            g.right(
                r.right(),
                r.y + 8.,
                15.,
                GOLD,
                MONO,
                format_args!("Mach {mach:.2}"),
            );
        } else {
            g.right(
                r.right(),
                r.y + 8.,
                15.,
                GOLD,
                MONO,
                format_args!("Incidence {angle:+.1} deg"),
            );
        }
        for (i, (a, name, color)) in [
            (charts[0], "Lift coefficient   CL", MINT),
            (charts[1], "Drag coefficient   CD", BLUE),
        ]
        .into_iter()
        .enumerate()
        {
            let y = a.y - 32.;
            g.txt(r.x, y, 15., WHITE, BOLD, name);
            g.right(
                r.right() - 114.,
                y + 1.,
                13.,
                STEEL,
                MONO,
                format_args!("Stock {:.3}", current[1].values[i]),
            );
            g.right(
                r.right(),
                y,
                15.,
                color,
                MONO,
                format_args!("{:.3}", current[0].values[i]),
            );
            let (mut lo, mut hi) = (0_f32, 0.01_f32);
            for s in self.samples.iter().flatten() {
                lo = lo.min(s.values[i]);
                hi = hi.max(s.values[i]);
            }
            let pad = (hi - lo) * 0.08;
            if lo < 0. {
                lo -= pad;
            }
            hi += pad;
            let point = |t: f32, v: f32| (a.x + a.w * t, a.bottom() - a.h * (v - lo) / (hi - lo));
            well(g, rect(a.x - 5., a.y - 5., a.w + 10., a.h + 10.));
            for j in 0..=4 {
                let t = j as f32 * 0.25;
                let x = point(t, 0.).0;
                g.line((x, a.y), (x, a.bottom()), 1., GRID);
                if self.mach_sweep {
                    g.center(
                        x,
                        a.bottom() + 9.,
                        11.,
                        STEEL,
                        MONO,
                        format_args!("{:.2}", t * 5.),
                    );
                } else {
                    g.center(
                        x,
                        a.bottom() + 9.,
                        11.,
                        STEEL,
                        MONO,
                        format_args!("{:.0}", 48. * t - 24.),
                    );
                }
            }
            for v in [lo, (lo + hi) * 0.5, hi] {
                let y = point(0., v).1;
                g.line((a.x, y), (a.right(), y), 1., GRID);
                g.right(a.x - 10., y - 7., 11., STEEL, MONO, format_args!("{v:.2}"));
            }
            let zero = point(0., 0.).1;
            g.line((a.x, zero), (a.right(), zero), 1., STEEL);
            for (j, pair) in self.samples.windows(2).enumerate() {
                let t = j as f32 / STEPS as f32;
                let u = (j + 1) as f32 / STEPS as f32;
                let p = point(t, pair[0][0].values[i]);
                let q = point(u, pair[1][0].values[i]);
                if pair[0][0].stalled {
                    g.fill(rect(p.0, a.y, q.0 - p.0, a.h), alpha(RED, 43));
                }
                if j % 2 == 0 {
                    g.line(
                        point(t, pair[0][1].values[i]),
                        point(u, pair[1][1].values[i]),
                        1.8,
                        STEEL,
                    );
                }
                g.line(p, q, 2.6, color);
            }
            let p = point(cursor, current[0].values[i]);
            g.line((p.0, a.y), (p.0, a.bottom()), 1., GOLD);
            g.circle(p.0, p.1, 5., BLACK);
            g.circle(p.0, p.1, 3.5, color);
        }
        let y = r.y + 434.;
        for dx in [0., 11., 22.] {
            g.line((r.x + dx, y), (r.x + dx + 6., y), 2., STEEL);
        }
        g.txt(r.x + 37., y - 8., 13., STEEL, NORMAL, "Stock section");
        g.fill(rect(r.x + 155., y - 6., 13., 13.), alpha(RED, 110));
        g.txt(r.x + 177., y - 8., 13., STEEL, NORMAL, "Stall");
        let weight = self.polars[0].supersonic_fraction(angle.to_radians(), mach);
        let model = if weight == 0. {
            "Subsonic"
        } else if weight == 1. {
            "Supersonic"
        } else {
            "Transonic"
        };
        let stalled = current[0].stalled;
        g.right(
            r.right(),
            y - 9.,
            14.,
            if stalled { RED } else { MINT },
            BOLD,
            format_args!(
                "{model}   /   {}",
                if stalled { "Stalled" } else { "Attached flow" }
            ),
        );
        let cm = current[0].moment;
        let (value, direction) = if cm.abs() < 0.0005 {
            (0., "Neutral")
        } else if cm > 0. {
            (cm, "Nose up")
        } else {
            (cm, "Nose down")
        };
        g.txt(
            r.x,
            y + 16.,
            14.,
            WHITE,
            MONO,
            format_args!("Pitch Cm {value:+.3}"),
        );
        g.txt(r.x + 155., y + 16., 14., GOLD, BOLD, direction);
        g.right(
            r.right(),
            y + 16.,
            14.,
            STEEL,
            NORMAL,
            format_args!("About {:.0}% chord", 25. * (1. + weight)),
        );
    }
}
