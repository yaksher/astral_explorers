//! Draft one logical panel and compare its polar with the stock section.
//! The assembly is only checked and rebuilt when the user accepts an edit.
use super::*;
use astral_explorers::flight::wind::WingPolar;
use craft::{Airfoil, Wing};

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
    error: Option<&'static str>,
}

enum Action {
    Stay,
    Cancel,
    Install(Option<Airfoil>),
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
            error: None,
        }));
    }

    pub(crate) fn capture_airfoil(&mut self) -> Result<(), &'static str> {
        let (i, wing) = (0..self.craft.logical_len())
            .filter_map(|i| Some((i, self.craft.config(i)?.wing?)))
            .min_by_key(|(_, w)| (w.airfoil.is_none(), w.movable))
            .ok_or("No wing on this craft")?;
        self.open_airfoil(i, wing);
        Ok(())
    }

    pub(super) fn draw_airfoil(&mut self, g: &mut Canvas, time: f32) {
        let mut bench = self.airfoil.take().unwrap();
        let i = bench.index;
        let bay = rect(0., 0., g.w, g.h);
        g.scene(0, bay, time);
        self.view
            .draw_assembly(g, bay, &self.orbit, &self.craft, &self.report);
        g.fill(bay, alpha(BLACK, 172));
        match bench.draw(g, self.craft.copies(i)) {
            Action::Stay => self.airfoil = Some(bench),
            Action::Install(foil) if foil != bench.wing.airfoil => {
                let mut next = self.craft.clone();
                let mut config = next.config(i).unwrap();
                config.wing.as_mut().unwrap().airfoil = foil;
                if let Err(reason) = next.set_config(i, config) {
                    // A thicker envelope may foul another part. Keep the draft.
                    bench.error = Some(reason);
                    self.airfoil = Some(bench);
                    return;
                }
                let report = next.check();
                self.commit(next, report, Some(i));
            }
            _ => {}
        }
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
    fn draw(&mut self, g: &mut Canvas, copies: u8) -> Action {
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
        let before = self.draft;
        self.section(g, section_area(r));
        if self.draft != before {
            self.error = None;
            self.plots.rebake(self.wing, self.draft);
        }
        self.plots
            .draw(g, rect(x + 586., y, 518., 468.), &mut self.drag);
        if !g.i.down || g.i.released {
            self.drag = None;
        }

        let buttons = r.bottom() - 55.;
        let installed = self.wing.airfoil.is_some();
        if installed && key(g, rect(x, buttons, 132., 36.), "Restore stock", false) {
            return Action::Install(None);
        }
        g.txt(
            x + if installed { 150. } else { 0. },
            buttons + 10.,
            13.,
            if self.error.is_some() { RED } else { STEEL },
            NORMAL,
            self.error.unwrap_or(
                "Drag a point to shape the section. Move over either plot to compare with stock.",
            ),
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
    v = v.clamp(0, max);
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
            let (lift, drag, _) = polar.sample(4_f64.to_radians(), mach);
            for reading in [
                format!("{lift:.3}"),
                format!("{drag:.3}"),
                format!("Mach {mach:.2}"),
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
