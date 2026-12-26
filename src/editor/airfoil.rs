//! Draft one logical panel and compare its polar with the stock section.
//! Aircraft searches check a private copy. Only Apply edits the assembly.
use super::*;
use astral_explorers::flight::wind::WingPolar;
use craft::{Airfoil, Wing};

mod comparison;
mod optimize;
pub(super) use comparison::Sweep;
pub(super) use optimize::Target;

mod plots;
mod section;

const GRID: Color = 0x30414dff;
const WIDTH: f32 = 1152.;
const HEIGHT: f32 = 644.;

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Point(f32),
    Height,
    Test,
    Low,
    High,
    Incidence,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Angle,
    Mach,
    Optimize,
}

pub(super) struct Baseline {
    pub target: Target,
    pub index: usize,
    pub report: Report,
}

pub(super) struct Designer {
    index: usize,
    wing: Wing,
    draft: Airfoil,
    selected: usize,
    upper: bool,
    drag: Option<Drag>,
    shape: section::Shape,
    plots: plots::Plots,
    tab: Tab,
    optimizer: Option<Box<optimize::Optimizer>>,
    error: Option<&'static str>,
}

enum Action {
    Stay,
    Cancel,
    Install(Option<Airfoil>),
    Test,
}

impl Editor {
    pub(super) fn open_airfoil(&mut self, index: usize, wing: Wing) {
        let draft = wing.airfoil.unwrap_or(Airfoil::SYMMETRIC);
        self.airfoil = Some(Box::new(Designer {
            index,
            wing,
            draft,
            selected: 1,
            upper: true,
            drag: None,
            shape: section::Shape::new(draft),
            plots: plots::Plots::new(wing, draft),
            tab: Tab::Angle,
            optimizer: None,
            error: None,
        }));
    }

    pub(crate) fn capture_airfoil(&mut self) -> Result<(), &'static str> {
        let (i, wing) = (0..self.craft.logical_len())
            .filter_map(|i| Some((i, self.craft.config(i)?.wing?)))
            .min_by_key(|(_, w)| (w.airfoil.is_none(), w.movable()))
            .ok_or("No wing on this craft")?;
        self.open_airfoil(i, wing);
        Ok(())
    }

    pub(crate) fn capture_optimization(&mut self, aircraft: bool) -> Result<(), &'static str> {
        self.capture_airfoil()?;
        let horizontal = self.is_hangar();
        let bench = self.airfoil.as_mut().unwrap();
        let mut opt = Box::new(optimize::Optimizer::new(bench.wing, bench.draft));
        if aircraft {
            let assembly = optimize::Assembly {
                craft: &self.craft,
                index: bench.index,
                horizontal,
            };
            opt.capture_aircraft(assembly, &mut bench.draft)?;
        } else {
            opt.run(bench.wing, &mut bench.draft);
        }
        bench.optimizer = Some(opt);
        bench.tab = Tab::Optimize;
        bench.shape = section::Shape::new(bench.draft);
        bench.plots.rebake(bench.wing, bench.draft);
        Ok(())
    }

    pub(crate) fn capture_comparison(&mut self) -> Result<(), &'static str> {
        self.capture_optimization(false)?;
        let bench = self.airfoil.take().unwrap();
        if bench.target().is_none() || bench.wing.airfoil == Some(bench.draft) {
            return Err("No improvement to compare");
        }
        self.install_airfoil(&bench, Some(bench.draft))?;
        self.open_wind()
    }

    pub(super) fn draw_airfoil(&mut self, g: &mut Canvas, time: f32) {
        let mut bench = self.airfoil.take().unwrap();
        let bay = rect(0., 0., g.w, g.h);
        g.scene(0, bay, time);
        self.view
            .draw_assembly(g, bay, &self.orbit, &self.craft, &self.report);
        g.fill(bay, alpha(BLACK, 172));
        let action = bench.draw(g, &self.craft, self.is_hangar());
        let foil = match action {
            Action::Stay => {
                self.airfoil = Some(bench);
                return;
            }
            Action::Cancel => return,
            Action::Install(foil) => foil,
            Action::Test => Some(bench.draft),
        };
        if foil == bench.wing.airfoil {
            return;
        }
        if let Err(reason) = self.install_airfoil(&bench, foil) {
            // A thicker envelope may foul another part. Keep the draft.
            bench.error = Some(reason);
            self.airfoil = Some(bench);
        } else if matches!(action, Action::Test)
            && let Err(reason) = self.open_wind()
        {
            self.notify(reason);
        }
    }

    fn install_airfoil(
        &mut self,
        bench: &Designer,
        foil: Option<Airfoil>,
    ) -> Result<(), &'static str> {
        let i = bench.index;
        let mut next = self.craft.clone();
        let mut config = next.config(i).unwrap();
        config.wing.as_mut().unwrap().airfoil = foil;
        next.set_config(i, config)?;
        let report = next.check();
        // Retain the exact old assembly, including mirrored copies, for this
        // editor revision. Never store the target or history in flight data.
        let baseline = bench
            .target()
            .filter(|_| foil.is_some() && !next.is_floating(i))
            .map(|target| {
                Box::new(Baseline {
                    target,
                    index: i,
                    report: std::mem::take(&mut self.report),
                })
            });
        self.commit(next, report, Some(i));
        self.baseline = baseline;
        Ok(())
    }
}

fn bounds(g: &Canvas) -> Rect {
    rect((g.w - WIDTH) * 0.5, (g.h - HEIGHT) * 0.5, WIDTH, HEIGHT)
}

fn height_track(r: Rect) -> Rect {
    rect(r.x + 40., r.y + 372., r.w - 80., 28.)
}

fn section_area(r: Rect) -> Rect {
    rect(r.x + 24., r.y + 80., 540., 468.)
}

#[cfg(test)]
pub(super) fn height_slider(g: &Canvas) -> Rect {
    height_track(section_area(bounds(g)))
}

impl Designer {
    fn target(&self) -> Option<Target> {
        self.optimizer
            .as_ref()
            .filter(|opt| opt.improved(self.draft))
            .map(|opt| opt.target)
    }

    fn draw(&mut self, g: &mut Canvas, craft: &Craft, horizontal: bool) -> Action {
        let copies = craft.copies(self.index);
        let connected = !craft.is_floating(self.index);
        let r = bounds(g);
        let x = r.x + 24.;
        let right = r.right() - 24.;
        let y = r.y + 80.;
        panel(g, r);
        g.txt(x, r.y + 19., 23., WHITE, BOLD, "Airfoil designer");
        g.txt(
            x + 219.,
            r.y + 25.,
            15.,
            STEEL,
            BOLD,
            &self.wing.preset.spec().label,
        );
        g.right(
            right,
            r.y + 25.,
            14.,
            MINT,
            MONO,
            format_args!(
                "{} {}    /    Span {:.2} m    /    Root {:.2} m",
                copies,
                if copies == 1 {
                    "panel"
                } else {
                    "linked panels"
                },
                self.wing.span(),
                self.wing.root()
            ),
        );
        for dy in [60., 568.] {
            g.fill(rect(x, r.y + dy, right - x, 1.), BLACK);
            g.fill(rect(x, r.y + dy + 1., right - x, 1.), 0x535e65ff);
        }
        g.fill(rect(x + 562., y, 1., 468.), BLACK);
        if g.i.focus_lost || g.pointer.touch() && !g.i.down && !g.i.released {
            self.drag = None;
        }
        let rhs = rect(x + 586., y, 518., 468.);
        for (i, (tab, title)) in [
            (Tab::Angle, "Angle sweep"),
            (Tab::Mach, "Mach sweep"),
            (Tab::Optimize, "Optimize"),
        ]
        .into_iter()
        .enumerate()
        {
            if key(
                g,
                rect(rhs.x + i as f32 * 109., y, 103., 34.),
                title,
                tab == self.tab,
            ) {
                self.tab = tab;
            }
        }
        let before = self.draft;
        if self.tab == Tab::Optimize {
            let optimizer = self
                .optimizer
                .get_or_insert_with(|| Box::new(optimize::Optimizer::new(self.wing, self.draft)));
            let assembly = connected.then_some(optimize::Assembly {
                craft,
                index: self.index,
                horizontal,
            });
            optimizer.draw(g, rhs, &mut self.drag, self.wing, &mut self.draft, assembly);
            if self.draft != before {
                self.shape = section::Shape::new(self.draft);
            }
        } else if let Some(opt) = &mut self.optimizer {
            opt.cancel_pending();
        }
        let drawn = self.draft;
        self.section(g, section_area(r));
        if self.draft != drawn
            && let Some(opt) = &mut self.optimizer
        {
            opt.manual(self.wing, self.draft);
        }
        if self.draft != before {
            self.error = None;
            self.plots.rebake(self.wing, self.draft);
        }
        if self.tab != Tab::Optimize {
            self.plots
                .draw(g, rhs, &mut self.drag, self.tab == Tab::Mach);
        }
        if !g.i.down || g.i.released {
            self.drag = None;
        }

        let buttons = r.bottom() - 55.;
        let installed = self.wing.airfoil.is_some();
        if installed && key(g, rect(x, buttons, 132., 36.), "Restore stock", false) {
            return Action::Install(None);
        }
        let can_test =
            connected && self.target().is_some() && self.wing.airfoil != Some(self.draft);
        if can_test
            && key(
                g,
                rect(right - 448., buttons, 138., 36.),
                "Apply + Wind",
                false,
            )
        {
            return Action::Test;
        }
        let busy = self.optimizer.as_ref().is_some_and(|o| o.busy());
        let tip = if busy {
            "Testing each fit at 10 km with neutral controls. Editing cancels the search."
        } else if can_test {
            "Compare aircraft L/D in the wind tunnel."
        } else if self.tab == Tab::Optimize
            && self.optimizer.as_ref().is_some_and(|o| o.whole_aircraft())
        {
            "Whole aircraft at 10 km. As loaded, gear up, controls neutral."
        } else if self.tab == Tab::Optimize {
            "Search for a section at least 6% thick. Changing the target resets the result."
        } else {
            "Drag a point to shape the section. Move over either plot to compare with stock."
        };
        g.txt(
            x + if installed { 150. } else { 0. },
            buttons + 10.,
            13.,
            if self.error.is_some() { RED } else { STEEL },
            NORMAL,
            self.error.unwrap_or(tip),
        );
        if key(
            g,
            rect(right - 290., buttons, 130., 36.),
            "Cancel    Esc",
            false,
        ) || g.hit(27)
        {
            return Action::Cancel;
        }
        if busy {
            return Action::Stay;
        }
        if key(
            g,
            rect(right - 150., buttons, 150., 36.),
            "Apply    Enter",
            true,
        ) || g.hit(13)
        {
            return Action::Install(Some(self.draft));
        }
        Action::Stay
    }
}

/// The same step buttons and tracks as the engine designer.
fn adjust(
    g: &mut Canvas,
    bar: Rect,
    drag: &mut Option<Drag>,
    field: Drag,
    value: i32,
    max: i32,
) -> i32 {
    adjust_range(g, bar, drag, field, value, max, 0..=max)
}

fn adjust_range(
    g: &mut Canvas,
    bar: Rect,
    drag: &mut Option<Drag>,
    field: Drag,
    value: i32,
    max: i32,
    allowed: std::ops::RangeInclusive<i32>,
) -> i32 {
    let mut v = value;
    if g.clicked(config::step_key(bar, true)) {
        v += 1;
    }
    if g.clicked(config::step_key(bar, false)) {
        v -= 1;
    }
    if g.clicked(rect(bar.x - 8., bar.y, bar.w + 16., bar.h)) {
        *drag = Some(field);
    }
    let live = *drag == Some(field);
    if live {
        v = ((g.mx - bar.x) / bar.w * max as f32).round() as i32;
    }
    v = v.clamp(*allowed.start(), *allowed.end());
    config::slider(g, bar, v as f32 / max as f32, BLUE, live);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};

    fn draw(e: &mut Editor, input: Input) -> Frame {
        let mut frame = Frame::default();
        assert!(e.draw(&mut Canvas::new(&mut frame, &input), 0.).is_none());
        frame
    }

    fn click(e: &mut Editor, label: &str) -> Frame {
        let frame = draw(e, test_input());
        let text = frame
            .texts
            .iter()
            .find(|t| t.text == label)
            .unwrap_or_else(|| panic!("missing {label}"));
        draw(
            e,
            Input {
                mx: text.x + 2.,
                my: text.y + 3.,
                pressed: true,
                ..test_input()
            },
        )
    }

    #[test]
    fn airfoil_aircraft_job_only_installs_on_apply_and_supports_revert_and_undo() {
        use std::time::{Duration, Instant};
        let mut e = Editor::plane_bench();
        let before =
            Craft::decode(include_str!("../../benchmarks/air/cambered-jet.craft")).unwrap();
        e.replace(before.clone());
        let history = e.undo.len();
        e.capture_airfoil().unwrap();
        click(&mut e, "Optimize");
        click(&mut e, "Aircraft L/D");
        let run = |e: &mut Editor| {
            let pending = click(e, "Run search");
            assert!(
                pending
                    .texts
                    .iter()
                    .any(|s| s.text == "Testing aircraft in wind tunnel...")
            );
            assert!(!pending.texts.iter().any(|s| s.text == "Apply    Enter"));
            let start = Instant::now();
            loop {
                let f = draw(e, test_input());
                if !f.texts.iter().any(|s| s.text == "Stop search") {
                    assert!(f.texts.iter().any(|s| s.text == "Aircraft lift / drag"));
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(10));
                std::thread::yield_now();
            }
            assert!(e.airfoil.as_ref().unwrap().target().is_some());
            assert_eq!(e.craft, before);
            assert_eq!(e.undo.len(), history);
        };
        run(&mut e);
        let answer = e.airfoil.as_ref().unwrap().draft;
        assert_ne!(answer, Airfoil::CAMBERED);
        click(&mut e, "Revert");
        assert_eq!(e.airfoil.as_ref().unwrap().draft, Airfoil::CAMBERED);
        run(&mut e);
        click(&mut e, "Apply + Wind");
        let comparison = draw(&mut e, test_input());
        assert!(comparison.texts.iter().any(|s| s.text == "Aircraft L/D"));
        assert!(e.airfoil.is_none() && e.wind.is_some() && e.baseline.is_some());
        assert_eq!(e.undo.len(), history + 1);
        let mut input = test_input();
        input.hits[27] = 1;
        draw(&mut e, input);
        let mut input = test_input();
        input.hits[b'Z' as usize] = 1;
        draw(&mut e, input);
        assert_eq!(e.craft, before);
        assert!(e.baseline.is_none());
    }

    #[test]
    fn airfoil_optimization_is_a_reversible_draft_until_installation() {
        let mut e = Editor::plane_bench();
        let original = e.craft.clone();
        e.capture_airfoil().unwrap();
        click(&mut e, "Cambered");
        click(&mut e, "Optimize");
        click(&mut e, "Run search");
        assert!(e.airfoil.as_ref().unwrap().target().is_some());
        click(&mut e, "Revert");
        assert_eq!(e.airfoil.as_ref().unwrap().draft, Airfoil::CAMBERED);
        click(&mut e, "Run search");
        let r = bounds(&Canvas::new(&mut Frame::default(), &test_input()));
        let set = |e: &mut Editor, row: i32, t: f32| {
            draw(
                e,
                Input {
                    mx: r.x + 610. + 194. + 284. * t,
                    my: r.y + 80. + 63. + 40. * row as f32,
                    pressed: true,
                    ..test_input()
                },
            );
        };
        set(&mut e, 0, 1.);
        assert_eq!(e.airfoil.as_ref().unwrap().draft, Airfoil::CAMBERED);
        let target = |e: &Editor| {
            e.airfoil
                .as_ref()
                .unwrap()
                .optimizer
                .as_ref()
                .unwrap()
                .target
        };
        assert_eq!(target(&e).low, 15);
        set(&mut e, 1, 0.);
        assert_eq!(target(&e).high, 16);
        set(&mut e, 1, 0.6);
        set(&mut e, 0, 0.36);
        set(&mut e, 2, 0.);
        let fast = Target {
            low: 36,
            high: 60,
            angle: 2,
        };
        assert_eq!(target(&e), fast);
        click(&mut e, "Run search");
        let draft = e.airfoil.as_ref().unwrap().draft;
        assert_ne!(draft, Airfoil::CAMBERED);
        assert_eq!(original, e.craft);
        assert!(e.undo.is_empty());
        click(&mut e, "Flip");
        assert!(e.airfoil.as_ref().unwrap().target().is_none());
        click(&mut e, "Cancel    Esc");
        assert!(e.baseline.is_none() && e.undo.is_empty());
        e.capture_airfoil().unwrap();
        click(&mut e, "Optimize");
        set(&mut e, 1, 0.6);
        set(&mut e, 0, 0.36);
        set(&mut e, 2, 0.);
        click(&mut e, "Run search");
        click(&mut e, "Mach sweep");
        click(&mut e, "Apply + Wind");
        assert!(e.wind.is_some());
        let b = e.baseline.as_ref().unwrap();
        assert_eq!(b.target, fast);
        assert_eq!(e.undo.len(), 1);
        let installed = e.craft.clone();
        assert_eq!(Craft::decode(&installed.encode()).unwrap(), installed);
        let mut close = test_input();
        close.hits[27] = 1;
        draw(&mut e, close);
        assert!(e.wind.is_none());
        e.open_wind().unwrap();
        let frame = draw(&mut e, test_input());
        assert!(frame.texts.iter().any(|t| t.text == "Aircraft L/D"));
        e.history(true);
        assert_eq!(e.craft, original);
        assert!(e.wind.is_none() && e.baseline.is_none());
        e.history(false);
        assert_eq!(e.craft, installed);
    }

    #[test]
    fn airfoil_clearance_failure_keeps_the_draft_for_correction() {
        // Adjacent sockets fit the original 18 cm panels. The round
        // section on a six-metre chord is too thick for the same gap.
        let original = Craft::decode(
            "KSP10 0 Ba 0,0,0,1,0,0,wa[w:500:600:160:0:false] 0,29,0,1,0,0,wa[w:500:240:160:0:false]"
        ).unwrap();
        let mut e = Editor::with_design(original.clone(), "Close panels", false);
        e.capture_airfoil().unwrap();
        let mut apply = test_input();
        apply.hits[13] = 1;
        draw(&mut e, apply.clone());
        assert_eq!(e.craft, original);
        assert!(e.undo.is_empty());
        assert_eq!(e.airfoil.as_ref().unwrap().error, Some("Parts overlap"));
        let frame = draw(&mut e, test_input());
        let thin = frame.texts.iter().find(|t| t.text == "Thin wedge").unwrap();
        draw(
            &mut e,
            Input {
                mx: thin.x + 2.,
                my: thin.y + 3.,
                pressed: true,
                ..test_input()
            },
        );
        draw(&mut e, apply);
        assert!(e.airfoil.is_none());
        assert_eq!(e.undo.len(), 1);
        assert_eq!(
            e.craft.config(1).unwrap().wing.unwrap().airfoil,
            Some(Airfoil::THIN)
        );
    }

    #[test]
    fn airfoil_direct_handles_and_sweeps_use_the_flight_polar() {
        let mut e = Editor::plane_bench();
        e.capture_airfoil().unwrap();
        let before = e.craft.clone();
        let r = bounds(&Canvas::new(&mut Frame::default(), &test_input()));
        let x = r.x + 24.;
        let y = r.y + 80.;
        let mut input = test_input();
        let first = draw(&mut e, input.clone());
        assert!(first.texts.iter().any(|t| t.text.contains("Subsonic")));
        assert!(first.texts.iter().any(|t| t.text == "Neutral"));
        input.mx = x + 18. + 0.25 * 504.;
        input.my = y + 193. - 0.060 * 860.;
        input.down = true;
        input.pressed = true;
        draw(&mut e, input.clone());
        input.pressed = false;
        input.my -= 0.025 * 860.;
        draw(&mut e, input.clone());
        input.down = false;
        input.released = true;
        draw(&mut e, input.clone());
        let bench = e.airfoil.as_ref().unwrap();
        let mut draft = Airfoil::SYMMETRIC;
        draft.upper[1] = 85;
        assert_eq!(bench.draft, draft);
        assert_eq!(before, e.craft);
        let polar = WingPolar::new(Wing {
            airfoil: Some(draft),
            ..bench.wing
        });

        input = test_input();
        input.mx = x + 586. + 192.;
        input.my = y + 15.;
        input.pressed = true;
        draw(&mut e, input.clone());
        input.pressed = false;
        for (mach, model) in [(0.3, "Subsonic"), (1., "Transonic"), (2., "Supersonic")] {
            input.mx = x + 586. + 65. + 438. * (mach as f32 / 5.);
            input.my = y + 190.;
            let frame = draw(&mut e, input.clone());
            let angle = 4_f64.to_radians();
            let (lift, drag, moment, _) = polar.sample_with_moment(angle, mach);
            let reference = 25. * (1. + polar.supersonic_fraction(angle, mach));
            for reading in [
                format!("{lift:.3}"),
                format!("{drag:.3}"),
                format!("Mach {mach:.2}"),
                format!("Pitch Cm {moment:+.3}"),
                format!("About {reference:.0}% chord"),
            ] {
                assert!(frame.texts.iter().any(|t| t.text == reading), "{reading}");
            }
            assert!(frame.texts.iter().any(|t| t.text.contains(model)));
        }
        assert!(e.undo.is_empty());
        input.hits[13] = 1;
        draw(&mut e, input);
        assert_eq!(e.undo.len(), 1);
        assert!(e.craft.encode().starts_with("KSP17 "));
    }
}
