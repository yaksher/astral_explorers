//! Search in the designer only. A candidate costs one ordinary section bake
//! and one pass through the flight polar, independent of craft size.
use super::*;

#[cfg(test)]
mod timing;

/// Mach in twentieths, incidence in half degrees. Both Mach endpoints count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::editor) struct Target {
    pub low: i32,
    pub high: i32,
    pub angle: i32,
}

impl Default for Target {
    fn default() -> Self {
        Self {
            low: 6,
            high: 16,
            angle: 8,
        }
    }
}

impl Target {
    pub fn radians(self) -> f64 {
        (f64::from(self.angle) * 0.5).to_radians()
    }

    pub fn mach(step: i32) -> f64 {
        f64::from(step) / 20.
    }

    fn score(self, polar: WingPolar) -> f64 {
        let mut sum = 0.;
        let incidence = self.radians();
        for m in self.low..=self.high {
            let (cl, cd, stalled) = polar.sample(incidence, Self::mach(m));
            if stalled || cl <= 0. {
                return f64::NEG_INFINITY;
            }
            sum += cl / cd;
        }
        sum / f64::from(self.high - self.low + 1)
    }
}

fn polar(wing: Wing, draft: Airfoil) -> WingPolar {
    WingPolar::new(Wing {
        airfoil: Some(draft),
        ..wing
    })
}

// Allow a single crest on either surface. Leave room for a 6%-chord
// section at one of the spar stations, even when wave drag dominates.
fn feasible(foil: Airfoil) -> bool {
    let crest = |side: [i8; 5]| {
        let [a, b, c, d, e] = side;
        a <= b && d <= c && e <= d
    };
    foil.valid()
        && crest(foil.upper)
        && crest(foil.lower.map(|h| -h))
        && [1, 2]
            .into_iter()
            .any(|i| i16::from(foil.upper[i]) - i16::from(foil.lower[i]) >= 60)
}

fn search(wing: Wing, draft: Airfoil, target: Target) -> Airfoil {
    let mut best = draft;
    let mut score = target.score(polar(wing, draft));
    let mut improve = |best: &mut Airfoil, foil: Airfoil| {
        if foil != *best && feasible(foil) {
            let trial = target.score(polar(wing, foil));
            if trial > score + 1e-9 {
                score = trial;
                *best = foil;
            }
        }
    };
    // Start with both nose types and several thicknesses and cambers.
    // Then refine all ten handles at coarse, medium and editor resolution.
    for shape in [Airfoil::THIN.upper, Airfoil::SYMMETRIC.upper] {
        for peak in [30, 45, 60] {
            let scale = f64::from(peak) / f64::from(*shape.iter().max().unwrap());
            for bias in [-0.6, -0.3, 0., 0.3, 0.6] {
                let surface =
                    |s: f64| shape.map(|v| (f64::from(v) * scale * (s + bias)).round() as i8);
                improve(
                    &mut best,
                    Airfoil {
                        upper: surface(1.),
                        lower: surface(-1.),
                    },
                );
            }
        }
    }
    for step in [9, 3, 1] {
        for i in 0..5 {
            let base = best;
            for delta in [step, -step] {
                let mut upper = base;
                upper.upper[i] = upper.upper[i].saturating_add(delta);
                improve(&mut best, upper);
                let mut lower = base;
                lower.lower[i] = lower.lower[i].saturating_add(delta);
                improve(&mut best, lower);
            }
        }
    }
    best
}

pub(super) struct Optimizer {
    pub target: Target,
    start: Option<Airfoil>,
    chart: Sweep,
    means: [f64; 2],
    cursor: i32,
}

impl Optimizer {
    pub fn new(wing: Wing, draft: Airfoil) -> Self {
        let target = Target::default();
        let mut state = Self {
            target,
            start: None,
            chart: Sweep::new(target),
            means: [0.; 2],
            cursor: 0,
        };
        state.refresh(wing, draft);
        state
    }

    pub fn improved(&self, draft: Airfoil) -> bool {
        self.start.is_some_and(|start| start != draft)
    }

    pub fn manual(&mut self, wing: Wing, draft: Airfoil) {
        self.start = None;
        self.refresh(wing, draft);
    }

    fn refresh(&mut self, wing: Wing, draft: Airfoil) {
        let now = polar(wing, draft);
        let before = self.start.filter(|&a| a != draft).map(|a| polar(wing, a));
        let efficiency = |p: WingPolar, mach| {
            let (cl, cd, _) = p.sample(self.target.radians(), mach);
            cl / cd
        };
        self.chart = Sweep::new(self.target);
        self.chart.sample(|_, mach| {
            let value = efficiency(now, mach);
            [before.map_or(value, |p| efficiency(p, mach)), value]
        });
        self.cursor = (self.target.low + self.target.high) / 2;
        self.means = [before.unwrap_or(now), now].map(|p| self.target.score(p));
    }

    pub fn run(&mut self, wing: Wing, draft: &mut Airfoil) {
        let start = *self.start.get_or_insert(*draft);
        *draft = search(wing, start, self.target);
        self.refresh(wing, *draft);
    }

    pub fn draw(
        &mut self,
        g: &mut Canvas,
        r: Rect,
        drag: &mut Option<Drag>,
        wing: Wing,
        draft: &mut Airfoil,
    ) {
        let old = self.target;
        let changed = self.improved(*draft);
        let t = &mut self.target;
        let bar = |dy| rect(r.x + 194., r.y + dy, r.w - 234., 28.);
        // Both endpoints use the same Mach scale. Neither can cross its neighbour.
        t.low = adjust_range(g, bar(49.), drag, Drag::Low, t.low, 100, 1..=t.high - 1);
        t.high = adjust_range(g, bar(89.), drag, Drag::High, t.high, 100, t.low + 1..=100);
        t.angle = adjust(g, bar(129.), drag, Drag::Incidence, t.angle - 2, 14) + 2;
        for (dy, name, step) in [(49., "Min Mach", t.low), (89., "Max Mach", t.high)] {
            g.txt(r.x, r.y + dy + 6., 14., WHITE, NORMAL, name);
            g.right(
                r.x + 141.,
                r.y + dy + 6.,
                14.,
                BLUE,
                MONO,
                format_args!("{:.2}", Target::mach(step)),
            );
        }
        g.txt(r.x, r.y + 135., 14., WHITE, NORMAL, "Angle");
        g.right(
            r.x + 141.,
            r.y + 135.,
            14.,
            BLUE,
            MONO,
            format_args!("{:.1} deg", f64::from(t.angle) * 0.5),
        );
        let run = key(g, rect(r.x, r.y + 174., 143., 34.), "Run search", true);
        let revert = changed && key(g, rect(r.x + 152., r.y + 174., 85., 34.), "Revert", false);
        if run {
            self.run(wing, draft);
        } else if old != self.target || revert {
            // A new target starts from the same hand-drawn section.
            if let Some(start) = self.start.take() {
                *draft = start;
            }
            self.refresh(wing, *draft);
        }
        let [a, b] = self.means;
        g.right(r.right(), r.y + 9., 14., GOLD, BOLD, "Maximize mean L/D");
        if self.improved(*draft) {
            if a.is_finite() {
                g.right(
                    r.right(),
                    r.y + 182.,
                    15.,
                    MINT,
                    MONO,
                    format_args!("Mean L/D  {a:.2} to {b:.2}"),
                );
            } else {
                g.right(
                    r.right(),
                    r.y + 182.,
                    14.,
                    MINT,
                    MONO,
                    format_args!("Attached flow   L/D {b:.2}"),
                );
            }
        } else {
            let label = if self.start.is_some() {
                "No better section found"
            } else if a.is_finite() {
                "Keep positive lift and avoid stall"
            } else {
                "Draft stalls or loses lift in range"
            };
            g.right(r.right(), r.y + 183., 14., STEEL, NORMAL, label);
        }
        g.txt(r.x, r.y + 234., 14., WHITE, BOLD, "Panel lift / drag");
        g.right(
            r.right(),
            r.y + 235.,
            13.,
            STEEL,
            NORMAL,
            "Dashed = starting draft     Shaded = target",
        );
        let plot = rect(r.x + 58., r.y + 266., r.w - 75., 118.);
        if drag.is_none() && g.over(plot) {
            self.cursor = self.chart.select(plot, g.mx);
        }
        let mach = Target::mach(self.cursor);
        self.chart.draw(g, plot, mach);
        self.target.readout(
            g,
            rect(r.x, r.y + 429., r.w, 20.),
            mach,
            Some(self.chart.at(self.cursor)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airfoil_search_trades_low_speed_efficiency_for_supersonic_drag() {
        let wing = Wing::for_preset(Part::Wing).unwrap();
        let slow = Target {
            low: 4,
            high: 12,
            angle: 4,
        };
        let fast = Target {
            low: 36,
            high: 60,
            ..slow
        };
        let a = search(wing, Airfoil::SYMMETRIC, slow);
        let b = search(wing, Airfoil::SYMMETRIC, fast);
        let score = |target: Target, foil| target.score(polar(wing, foil));
        for foil in [Airfoil::SYMMETRIC, a, b] {
            eprintln!(
                "{foil:?}   slow {:.4}  fast {:.4}",
                score(slow, foil),
                score(fast, foil)
            );
        }
        assert!(score(slow, a) > score(slow, b));
        assert!(score(fast, b) > score(fast, a));
        assert!(score(slow, a) > score(slow, Airfoil::SYMMETRIC));
        assert!(score(fast, b) > score(fast, Airfoil::SYMMETRIC));
    }

    #[test]
    fn airfoil_search_respects_draft_and_checks_both_ends_of_the_band() {
        let wing = Wing {
            sweep_deg: 47,
            ..Wing::for_preset(Part::Wing).unwrap()
        };
        for (low, high, angle) in [(1, 2, 2), (15, 32, 16), (1, 100, 8), (99, 100, 4)] {
            let target = Target { low, high, angle };
            for draft in [
                Airfoil::CAMBERED.flipped(),
                Airfoil::THIN,
                Airfoil::SYMMETRIC,
            ] {
                let result = search(wing, draft, target);
                assert_eq!(result, search(wing, draft, target));
                assert!(feasible(result));
                let p = polar(wing, result);
                let mut sum = 0.;
                for step in low..=high {
                    let (cl, cd, stalled) = p.sample(target.radians(), f64::from(step) / 20.);
                    assert!(cl > 0. && cd > 0. && !stalled);
                    sum += cl / cd;
                }
                assert_eq!(target.score(p), sum / f64::from(high - low + 1));
                assert!(target.score(p) >= target.score(polar(wing, draft)));
            }
        }
    }
}
