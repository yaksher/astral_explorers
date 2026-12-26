//! Re-sample both assemblies at the same stage, incidence and test settings.
//! A Mach scrub reads the existing sweep and updates only the live loads.
use super::*;
use airfoil::{Baseline, Sweep, Target};

pub(super) struct Comparison {
    previous: Tunnel,
    index: usize,
    target: Target,
    sweep: Sweep,
    // Reuse the old aircraft's solve for the force and trim comparison.
    reference: [[f64; 3]; Sweep::CAPACITY],
    before: [f64; 3],
    changes: [Option<f64>; 3],
    dirty: bool,
    visible: bool,
    collapsed: bool,
}

const LOADS: [Metric; 3] = [Metric::Lift, Metric::Drag, Metric::Pitch];

fn loads(r: Reading) -> [f64; 3] {
    LOADS.map(|m| m.read(&r))
}

fn ratio([lift, drag, _]: [f64; 3]) -> f64 {
    if drag > 0. { lift / drag } else { 0. }
}

impl Comparison {
    pub fn new(b: &Baseline, wind: &mut Wind) -> Result<Box<Self>, &'static str> {
        wind.mach = Target::mach((b.target.low + b.target.high) / 2);
        wind.incidence = b.target.radians();
        Ok(Box::new(Self {
            previous: Tunnel::new(&b.report)?,
            index: b.index,
            target: b.target,
            sweep: Sweep::new(b.target),
            reference: [[0.; 3]; Sweep::CAPACITY],
            before: [0.; 3],
            changes: [None; 3],
            dirty: true,
            visible: false,
            collapsed: false,
        }))
    }

    pub fn needs_refresh(&self) -> bool {
        self.visible && !self.collapsed && self.dirty
    }

    pub fn sample(
        &mut self,
        now: &mut Tunnel,
        group: &Group,
        row: usize,
        wind: Wind,
        applied: Option<(usize, Wind)>,
    ) {
        if applied.is_none_or(|(old, _)| old != row) {
            self.visible = group.instances.iter().any(|v| v.index == self.index);
        }
        if !self.visible || self.collapsed {
            self.dirty = true;
            return;
        }
        if self.dirty
            || applied.is_none_or(|(old, w)| {
                old != row
                    || Wind {
                        mach: wind.mach,
                        ..w
                    } != wind
            })
        {
            self.dirty = false;
            self.sweep.sample(|i, mach| {
                let at = Wind { mach, ..wind };
                let a = self.previous.sample(row, at).expect("before installation");
                let b = now.sample(row, at).expect("after installation");
                self.reference[i] = loads(a);
                [ratio(self.reference[i]), ratio(loads(b))]
            });
            self.changes = self.sweep.changes();
        }
        self.before = self
            .sweep
            .grid_index(wind.mach)
            .map(|i| self.reference[i])
            .unwrap_or_else(|| loads(self.previous.sample(row, wind).expect("matched controls")));
    }

    fn bounds(&self, work: Rect) -> Rect {
        let h = if self.collapsed { 42. } else { 258. };
        rect(work.cx() - 280., work.bottom() - 70. - h, 560., h)
    }

    fn plot(&self, work: Rect) -> Rect {
        let r = self.bounds(work);
        rect(r.x + 68., r.y + 54., r.w - 94., 80.)
    }

    pub fn input(&mut self, g: &Canvas, work: Rect, drag: &mut Option<Dial>, wind: &mut Wind) {
        if !self.visible || self.collapsed {
            return;
        }
        let plot = self.plot(work);
        if g.clicked(plot) {
            *drag = Some(Dial::Comparison);
        }
        if *drag == Some(Dial::Comparison) {
            wind.mach = Target::mach(self.sweep.select(plot, g.mx));
        }
    }

    pub fn covers(&self, g: &Canvas, work: Rect) -> bool {
        self.visible && g.over(self.bounds(work))
    }

    pub fn draw(&mut self, g: &mut Canvas, work: Rect, wind: Wind, now: Reading) {
        if !self.visible {
            return;
        }
        let r = self.bounds(work);
        panel(g, r);
        g.txt(r.x + 16., r.y + 13., 14., WHITE, BOLD, "Aircraft L/D");
        let t = self.target;
        g.txt(
            r.x + 128.,
            r.y + 14.,
            13.,
            MINT,
            MONO,
            format_args!(
                "Target M{:.2}-{:.2}",
                Target::mach(t.low),
                Target::mach(t.high)
            ),
        );
        g.txt(
            r.x + 296.,
            r.y + 14.,
            13.,
            STEEL,
            NORMAL,
            "Dashed = before install",
        );
        if !self.collapsed {
            self.sweep.draw(g, self.plot(work), wind.mach);
            let pair = (now.drag > 0.).then(|| [ratio(self.before), ratio(loads(now))]);
            t.readout(
                g,
                rect(r.x + 18., r.y + 166., r.w - 36., 20.),
                wind.mach,
                pair,
            );
            let y = r.y + 192.;
            g.txt(r.x + 18., y, 13., WHITE, BOLD, "Change");
            for (i, label) in ["Lift", "Drag", "Pitch"].into_iter().enumerate() {
                let m = LOADS[i];
                let delta = m.read(&now) - self.before[i];
                let (scale, prefix) = units(delta);
                let x = r.x + 91. + i as f32 * 157.;
                g.txt(x, y, 13., STEEL, NORMAL, label);
                g.right(
                    x + 137.,
                    y,
                    13.,
                    m.color(),
                    MONO,
                    format_args!("{:+.2} {prefix}{}", delta * scale, m.unit()),
                );
            }
            let y = r.y + 230.;
            g.fill(rect(r.x + 16., y - 10., r.w - 32., 1.), 0x47565fff);
            g.txt(r.x + 18., y, 13., WHITE, BOLD, "Mean L/D change");
            for (i, label) in ["Below", "In range", "Above"].into_iter().enumerate() {
                let x = r.x + 156. + i as f32 * 134.;
                g.txt(x, y, 13., STEEL, NORMAL, label);
                if let Some(delta) = self.changes[i] {
                    g.right(
                        x + 114.,
                        y,
                        13.,
                        Target::change_color(delta),
                        MONO,
                        format_args!("{delta:+.2}"),
                    );
                } else {
                    g.right(x + 114., y, 13., STEEL, MONO, "n/a");
                }
            }
        }
        if key(
            g,
            rect(r.right() - 68., r.y + 7., 60., 28.),
            if self.collapsed { "Show" } else { "Hide" },
            false,
        ) {
            self.collapsed = !self.collapsed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};

    #[test]
    fn airfoil_comparison_matches_independent_aircraft_and_keeps_current_loads() {
        let mut e = Editor::plane_bench();
        let mut original = Tunnel::new(&e.report).unwrap();
        e.capture_optimization(true).unwrap();
        let mut installed = Tunnel::new(&e.report).unwrap();
        let p = e.wind.as_mut().unwrap();
        let row = p.row;
        assert_eq!(p.wind.mach, 0.55);
        let mut frame = Frame::default();
        let run = |p: &mut Preview, f: &mut Frame, i: &Input| {
            f.texts.clear();
            p.draw(&mut Canvas::new(f, i), 0., &e.craft, &e.report, true);
        };
        run(p, &mut frame, &test_input());
        let work = rect(
            0.,
            TOP,
            test_input().width,
            test_input().height - TOP - FOOT,
        );
        let graph = p.comparison.as_ref().unwrap().plot(work);
        for (step, label) in [(2, "Off-design"), (12, "Target"), (38, "Off-design")] {
            run(
                p,
                &mut frame,
                &Input {
                    mx: graph.x + graph.w * step as f32 / 40.,
                    my: graph.cy(),
                    pressed: true,
                    down: true,
                    ..test_input()
                },
            );
            assert_eq!(p.wind.mach, Target::mach(step));
            assert!(
                frame
                    .texts
                    .iter()
                    .any(|t| t.text.starts_with(&format!("{label}   Mach")))
            );
            assert!(p.pinned.is_none());
            let reference = original.sample(row, p.wind).unwrap();
            assert_eq!(p.comparison.as_ref().unwrap().before, loads(reference));
            for m in LOADS {
                let delta = m.read(&p.current) - m.read(&reference);
                let (scale, prefix) = units(delta);
                let text = format!("{:+.2} {prefix}{}", delta * scale, m.unit());
                assert!(frame.texts.iter().any(|t| t.text == text), "{text}");
            }
        }
        for deg in [4_f64, -3., 12.] {
            p.wind.incidence = deg.to_radians();
            p.wind.control = deg / 15.;
            p.sample(&e.report);
            let c = p.comparison.as_ref().unwrap();
            for step in [1, 6, 10, 16, 20, 31, 40] {
                let w = Wind {
                    mach: Target::mach(step),
                    ..p.wind
                };
                let before = original.sample(row, w).unwrap();
                let now = installed.sample(row, w).unwrap();
                assert_eq!(c.reference[step as usize - 1], loads(before));
                assert_eq!(
                    c.sweep.at(step),
                    [before.lift / before.drag, now.lift / now.drag]
                );
            }
            let live = installed.sample(row, p.wind).unwrap();
            assert_eq!(p.current.lift, live.lift);
            for (a, b) in installed.sites().zip(p.tunnel.sites()) {
                assert_eq!(a.force, b.force);
                assert_eq!(a.watts, b.watts);
            }
        }
        p.comparison.as_mut().unwrap().collapsed = true;
        p.wind.incidence = 0.13;
        p.sample(&e.report);
        assert!(p.comparison.as_ref().unwrap().dirty);
        p.comparison.as_mut().unwrap().collapsed = false;
        p.sample(&e.report);
        let c = p.comparison.as_ref().unwrap();
        assert!(!c.dirty);
        assert_eq!(c.before, loads(original.sample(row, p.wind).unwrap()));
        for mach in [0.27, 6.] {
            p.wind.mach = mach;
            p.sample(&e.report);
            assert_eq!(
                p.comparison.as_ref().unwrap().before,
                loads(original.sample(row, p.wind).unwrap())
            );
        }
        p.wind.mach = 0.;
        run(p, &mut frame, &test_input());
        assert!(
            frame
                .texts
                .iter()
                .any(|t| t.text.contains("unavailable at rest"))
        );
    }

    #[test]
    fn airfoil_tunnel_hides_comparison_when_the_wing_is_staged_away() {
        let mut e = Editor::default();
        e.capture_optimization(true).unwrap();
        let p = e.wind.as_mut().unwrap();
        assert!(p.comparison.as_ref().unwrap().visible);
        let last = p.row;
        p.row = 0;
        p.sample(&e.report);
        assert!(!p.comparison.as_ref().unwrap().visible);
        p.row = last;
        p.sample(&e.report);
        assert!(p.comparison.as_ref().unwrap().visible);
    }
}

#[test]
#[ignore = "release timing for changing wind-tunnel controls"]
fn airfoil_tunnel_timing() {
    use crate::thread_clock::thread_ns;
    let stress = Editor::with_design(
        Craft::decode(include_str!("../../../benchmarks/air/panel-stress.craft")).unwrap(),
        "Panel stress",
        false,
    );
    // Benchmark the widest available Mach sweep, with both aircraft present.
    for (name, mut editor) in [("Dove", Editor::plane_bench()), ("56 panels", stress)] {
        editor.capture_optimization(true).unwrap();
        let baseline = editor.baseline.as_mut().unwrap();
        baseline.target.high = 100;
        editor.open_wind().unwrap();
        let p = editor.wind.as_mut().unwrap();
        for scrub in [true, false] {
            let mut times = [0; 61];
            for (i, time) in times.iter_mut().enumerate() {
                if scrub {
                    p.wind.mach = Target::mach(i as i32 + 1);
                } else {
                    p.wind.incidence = (i as f64 * 0.25 - 4.).to_radians();
                }
                let start = thread_ns();
                p.sample(&editor.report);
                std::hint::black_box(&p);
                *time = thread_ns() - start;
            }
            times.sort_unstable();
            let axis = if scrub { "Mach" } else { "angle" };
            eprintln!(
                "{name}, {axis} scrub, median {:.1} us, p95 {:.1} us",
                times[30] as f64 / 1000.,
                times[57] as f64 / 1000.
            );
        }
    }
}
