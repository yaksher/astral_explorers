use super::*;

const STEPS: usize = 100;
const SCALE: f32 = 860.;

pub(super) struct Shape {
    samples: [[f32; 2]; STEPS + 1],
    thickness: f32,
    camber: f32,
}

impl Shape {
    pub(super) fn new(foil: Airfoil) -> Self {
        let mut thickness = 0_f32;
        let mut camber = 0_f32;
        let surface = foil.interpolator();
        let samples = std::array::from_fn(|i| {
            let [u, l] = surface(i as f64 / STEPS as f64).map(|y| y as f32);
            thickness = thickness.max(u - l);
            let mid = (u + l) * 0.5;
            if mid.abs() > camber.abs() {
                camber = mid;
            }
            [u, l]
        });
        Self {
            samples,
            thickness,
            camber,
        }
    }
}

fn point(plot: Rect, x: f64, y: f32) -> (f32, f32) {
    (plot.x + x as f32 * plot.w, plot.cy() - y * SCALE)
}

impl Designer {
    fn handle(&self, plot: Rect, i: usize, upper: bool) -> (f32, f32) {
        let height = if upper {
            self.draft.upper[i]
        } else {
            self.draft.lower[i]
        };
        point(plot, Airfoil::STATIONS[i], f32::from(height) * 0.001)
    }

    pub(super) fn section(&mut self, g: &mut Canvas, r: Rect) {
        let before = self.draft;
        for (i, (label, foil)) in [
            ("Symmetric", Airfoil::SYMMETRIC),
            ("Cambered", Airfoil::CAMBERED),
            ("Thin wedge", Airfoil::THIN),
        ]
        .into_iter()
        .enumerate()
        {
            if key(
                g,
                rect(r.x + i as f32 * 140., r.y, 132., 34.),
                label,
                self.draft == foil,
            ) {
                self.draft = foil;
            }
        }
        if key(g, rect(r.right() - 110., r.y, 110., 34.), "Flip", false) {
            self.draft = self.draft.flipped();
            self.upper = !self.upper;
        }
        let plot = rect(r.x + 18., r.y + 74., r.w - 36., 238.);
        if g.i.pressed {
            let mut nearest = if g.pointer.touch() { 22. } else { 13. };
            for i in 0..5 {
                for upper in [true, false] {
                    let (x, y) = self.handle(plot, i, upper);
                    let distance = (g.mx - x).hypot(g.my - y);
                    if distance < nearest {
                        nearest = distance;
                        self.selected = i;
                        self.upper = upper;
                        self.drag = Some(Drag::Point(g.my - y));
                    }
                }
            }
        }
        let i = self.selected;
        let sign = if self.upper { 1 } else { -1 };
        let mut height = if self.upper {
            self.draft.upper[i]
        } else {
            -self.draft.lower[i]
        };
        if let Some(Drag::Point(offset)) = self.drag {
            let h = (plot.cy() - g.my + offset) * 1000. / SCALE * sign as f32;
            height = (h.round() as i8).clamp(Airfoil::MIN, Airfoil::MAX);
        }
        let bar = height_track(r);
        height = Airfoil::MIN
            + adjust(
                g,
                bar,
                &mut self.drag,
                Drag::Height,
                (height - Airfoil::MIN).into(),
                (Airfoil::MAX - Airfoil::MIN).into(),
            ) as i8;
        if self.upper {
            self.draft.upper[i] = height;
        } else {
            self.draft.lower[i] = -height;
        }
        if before != self.draft {
            self.shape = Shape::new(self.draft);
        }

        g.txt(r.x, r.y + 48., 13., STEEL, BOLD, "CROSS SECTION");
        g.right(
            r.right(),
            r.y + 48.,
            13.,
            STEEL,
            NORMAL,
            "Heights exaggerated",
        );
        well(g, rect(r.x, plot.y, r.w, plot.h));
        for n in -2..=2 {
            let y = plot.cy() + n as f32 * 0.05 * SCALE;
            g.line(
                (plot.x, y),
                (plot.right(), y),
                1.,
                if n == 0 { STEEL } else { GRID },
            );
        }
        for x in Airfoil::STATIONS {
            let x = point(plot, x, 0.).0;
            g.line((x, plot.y + 8.), (x, plot.bottom() - 8.), 1., GRID);
        }
        for (j, pair) in self.shape.samples.windows(2).enumerate() {
            let section = |k: usize| pair[k].map(|y| point(plot, (j + k) as f64 / STEPS as f64, y));
            let [a, b] = section(0);
            let [c, d] = section(1);
            g.quad(
                [a, c, d, b],
                [
                    alpha(BLUE, 60),
                    alpha(BLUE, 60),
                    alpha(MINT, 24),
                    alpha(MINT, 24),
                ],
            );
            g.line(a, c, 2.4, BLUE);
            g.line(b, d, 2.4, MINT);
            if j % 2 == 0 {
                g.line(
                    (a.0, (a.1 + b.1) * 0.5),
                    (c.0, (c.1 + d.1) * 0.5),
                    1.4,
                    GOLD,
                );
            }
        }
        for j in 0..5 {
            for upper in [true, false] {
                let (x, y) = self.handle(plot, j, upper);
                let selected = (i, self.upper) == (j, upper);
                let hot = (g.mx - x).hypot(g.my - y) < 11.;
                g.circle(x, y, if selected || hot { 8. } else { 6. }, BLACK);
                g.circle(
                    x,
                    y,
                    if selected || hot { 5.8 } else { 4.5 },
                    if selected {
                        GOLD
                    } else if hot {
                        WHITE
                    } else if upper {
                        BLUE
                    } else {
                        MINT
                    },
                );
            }
        }
        let foot = plot.bottom() + 5.;
        g.txt(plot.x, foot, 12., STEEL, NORMAL, "Leading edge");
        g.right(plot.right(), foot, 12., STEEL, NORMAL, "Trailing edge");
        let color = if self.upper { BLUE } else { MINT };
        let side = if self.upper { "Upper" } else { "Lower" };
        g.txt(
            r.x,
            r.y + 343.,
            15.,
            WHITE,
            BOLD,
            format_args!(
                "{side} surface   /   {:.0}% chord",
                Airfoil::STATIONS[i] * 100.
            ),
        );
        g.right(
            r.right(),
            r.y + 343.,
            15.,
            color,
            MONO,
            format_args!("Height  {:+.1}%", sign as f32 * f32::from(height) * 0.1),
        );
        g.txt(r.x, r.y + 426., 14., STEEL, BOLD, "Max thickness");
        g.txt(
            r.x + 134.,
            r.y + 426.,
            15.,
            WHITE,
            MONO,
            format_args!("{:.1}%", self.shape.thickness * 100.),
        );
        g.txt(r.x + 280., r.y + 426., 14., STEEL, BOLD, "Max camber");
        g.right(
            r.right(),
            r.y + 426.,
            15.,
            GOLD,
            MONO,
            format_args!("{:+.1}%", self.shape.camber * 100.),
        );
    }
}
