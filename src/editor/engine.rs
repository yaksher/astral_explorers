//! The bench works on a private draft. Only Apply or Restore stock changes
//! the assembly, once for every linked copy, in a single undo step.
use super::*;
use astral_explorers::flight::G0;
use craft::{EngineCurve, EngineDesign, Propellant, Rating};

mod plots;
mod section;

const WIDTH: f32 = 1152.;
const HEIGHT: f32 = 644.;
const MARGIN: f32 = 24.;
const GRID: Color = 0x2a3b47ff;

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Pressure,
    Throat,
    Exit,
    Length,
    Contour,
}
use Field::*;

impl Field {
    const ALL: [Self; 5] = [Pressure, Throat, Exit, Length, Contour];

    fn label(self) -> &'static str {
        match self {
            Pressure => "Chamber pressure",
            Throat => "Throat diameter",
            Exit => "Exit diameter",
            Length => "Bell length",
            Contour => "Curvature",
        }
    }

    fn value(self, d: EngineDesign) -> i32 {
        match self {
            Pressure => d.pressure_bar.into(),
            Throat => d.throat.into(),
            Exit => d.exit.into(),
            Length => d.length.into(),
            Contour => d.contour.into(),
        }
    }

    fn bounds(self) -> (i32, i32) {
        fn limits<T: Copy + Into<i32>>(r: std::ops::RangeInclusive<T>) -> (i32, i32) {
            ((*r.start()).into(), (*r.end()).into())
        }
        match self {
            Pressure => limits(EngineDesign::PRESSURE),
            Throat => limits(EngineDesign::THROAT),
            Exit => limits(EngineDesign::EXIT),
            Length => limits(EngineDesign::LENGTH),
            Contour => limits(EngineDesign::CONTOUR),
        }
    }

    fn set(self, d: &mut EngineDesign, value: i32) {
        let (lo, hi) = self.bounds();
        let v = value.clamp(lo, hi);
        match self {
            Pressure => d.pressure_bar = v as u16,
            Throat => d.throat = v as u8,
            Exit => d.exit = v as u8,
            Length => d.length = v as u8,
            Contour => d.contour = v as u8,
        }
    }

    fn readout(self, part: Part, d: EngineDesign, g: &mut Canvas, bar: Rect, live: bool) {
        let (lo, hi) = self.bounds();
        let value = self.value(d);
        let color = if self == Pressure { AMBER } else { BLUE };
        let y = bar.y - 21.;
        g.txt(bar.x - 40., y, 14., WHITE, BOLD, self.label());
        let x = bar.right() + 40.;
        match self {
            Pressure => g.right(x, y, 14., color, MONO, format_args!("{value} bar")),
            Contour => g.right(x, y, 14., color, MONO, format_args!("{value}%")),
            _ => {
                let m = match self {
                    Throat => d.radius_at(part, 0.) * 2.,
                    Exit => d.exit_radius(part) * 2.,
                    _ => d.length(part),
                };
                g.right(x, y, 14., color, MONO, format_args!("{:.0} mm", m * 1000.));
            }
        }
        config::slider(g, bar, (value - lo) as f32 / (hi - lo) as f32, color, live);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Slider(Field),
    Rim(Field, i8),
}

pub(super) struct Designer {
    index: usize,
    part: Part,
    label: String,
    draft: EngineDesign,
    curve: EngineCurve,
    drag: Option<Drag>,
    burn: bool,
    sea: bool,
}

enum Action {
    Stay,
    Cancel,
    Install(Option<EngineDesign>),
}

impl Editor {
    pub(super) fn open_engine(&mut self, index: usize) {
        let part = self.craft.part(index).unwrap();
        let draft = self
            .craft
            .config(index)
            .unwrap()
            .engine
            .or_else(|| EngineDesign::for_part(part))
            .expect("liquid rocket");
        self.engine = Some(Box::new(Designer {
            index,
            part,
            // The desktop HUD glyph atlas uses ASCII.
            label: part.spec().label.replace('×', "x"),
            draft,
            curve: draft.curve(part),
            drag: None,
            burn: false,
            sea: self.estimates.sea_level,
        }));
    }

    pub(crate) fn capture_engine(&mut self) -> Result<(), &'static str> {
        let i = (0..self.craft.logical_len())
            .rev()
            .find(|&i| EngineDesign::supports(self.craft.part(i).unwrap()))
            .ok_or("No liquid rocket engine on this craft")?;
        self.open_engine(i);
        Ok(())
    }

    pub(super) fn draw_engine(&mut self, g: &mut Canvas, time: f32) {
        let mut bench = self.engine.take().unwrap();
        let i = bench.index;
        let mut config = self.craft.config(i).unwrap();
        let bay = rect(0., 0., g.w, g.h);
        g.scene(0, bay, time);
        self.view
            .draw_assembly(g, bay, &self.orbit, &self.craft, &self.report);
        g.fill(bay, alpha(BLACK, 172));
        match bench.draw(g, self.craft.copies(i), config.engine.is_some()) {
            Action::Stay => self.engine = Some(bench),
            Action::Install(engine) if config.engine != engine => {
                let mut next = self.craft.clone();
                config.engine = engine;
                if let Err(reason) = next.set_config(i, config) {
                    self.notify(reason);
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

#[cfg(test)]
pub(super) fn pressure_track(g: &Canvas) -> Rect {
    track(bounds(g), Pressure)
}

fn track(r: Rect, field: Field) -> Rect {
    rect(
        r.x + MARGIN + 40.,
        r.y + 194. + 64. * field as u8 as f32,
        226.,
        28.,
    )
}

impl Designer {
    fn draw(&mut self, g: &mut Canvas, copies: u8, installed: bool) -> Action {
        let r = bounds(g);
        let x = r.x + MARGIN;
        let right = r.right() - MARGIN;
        let y = r.y + 80.;
        let profile = rect(x + 332., y + 30., 308., 337.);
        let before = self.draft;
        panel(g, r);
        g.txt(x, r.y + 19., 23., WHITE, BOLD, "Engine designer");
        let n = self.draft.bells(self.part);
        let label = &self.label;
        g.txt(
            x + 220.,
            r.y + 25.,
            15.,
            STEEL,
            BOLD,
            format_args!(
                "{label}    /    {n} {} per engine",
                if n == 1 { "bell" } else { "bells" }
            ),
        );
        for dy in [60., 568.] {
            g.fill(rect(x, r.y + dy, right - x, 1.), BLACK);
            g.fill(rect(x, r.y + dy + 1., right - x, 1.), 0x535e65ff);
        }

        g.txt(x, y, 13., STEEL, BOLD, "FUEL");
        g.right(
            x + 306.,
            y,
            13.,
            STEEL,
            NORMAL,
            "Oxidizer   /   Liquid oxygen",
        );
        for (i, fuel) in [
            Propellant::Kerosene,
            Propellant::Methane,
            Propellant::Hydrogen,
        ]
        .into_iter()
        .enumerate()
        {
            let button = rect(x + 104. * i as f32, y + 26., 98., 34.);
            if key(g, button, fuel.name(), fuel == self.draft.propellant) {
                self.draft.propellant = fuel;
            }
        }
        self.controls(g, r, profile);
        if before != self.draft {
            self.curve = self.draft.curve(self.part);
        }
        let dry = self.draft.dry_mass(self.part);
        if copies > 1 {
            g.right(
                right,
                r.y + 25.,
                14.,
                MINT,
                BOLD,
                format_args!("{copies} linked engines   /   Dry mass   {dry:.1} kg each"),
            );
        } else {
            g.right(
                right,
                r.y + 25.,
                14.,
                MINT,
                BOLD,
                format_args!("Dry mass   /   {dry:.1} kg"),
            );
        }
        for field in Field::ALL {
            let live = matches!(self.drag, Some(Drag::Slider(f) | Drag::Rim(f, _)) if field == f);
            field.readout(self.part, self.draft, g, track(r, field), live);
        }
        g.txt(x, y + 413., 12., STEEL, NORMAL, "Straight cone");
        g.right(x + 306., y + 413., 12., STEEL, NORMAL, "Curved bell");
        let propellant = self.draft.propellant;
        let [fuel, oxygen] = propellant.mixture().map(|share| share * self.curve.flow);
        g.txt(x, y + 439., 13., STEEL, BOLD, "Oxygen / fuel by mass");
        g.right(
            x + 306.,
            y + 439.,
            14.,
            WHITE,
            MONO,
            format_args!("{:.2} : 1", propellant.oxidizer_ratio()),
        );
        g.txt(
            x,
            y + 461.,
            12.,
            MINT,
            MONO,
            format_args!("Fuel {fuel:.2} kg/s"),
        );
        g.right(
            x + 306.,
            y + 461.,
            12.,
            BLUE,
            MONO,
            format_args!("LOX {oxygen:.2} kg/s"),
        );
        self.section(g, profile);
        self.plots(g, rect(x + 666., y, right - x - 666., 466.));

        let buttons = r.bottom() - 55.;
        if installed && key(g, rect(x, buttons, 132., 36.), "Restore stock", false) {
            return Action::Install(None);
        }
        g.txt(
            x + if installed { 150. } else { 0. },
            buttons + 10.,
            13.,
            STEEL,
            NORMAL,
            if self.burn {
                "Steady burn at full throttle with an unlimited supply of propellant."
            } else {
                "Full throttle before the limiter. Hover over a curve to read both values."
            },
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

    fn controls(&mut self, g: &Canvas, r: Rect, profile: Rect) {
        if g.i.pressed {
            for f in Field::ALL {
                let bar = track(r, f);
                for up in [false, true] {
                    if g.clicked(config::step_key(bar, up)) {
                        let delta = if up { 1 } else { -1 };
                        let v = f.value(self.draft);
                        f.set(&mut self.draft, v + delta);
                    }
                }
                if g.clicked(rect(bar.x - 8., bar.y, bar.w + 16., bar.h)) {
                    self.drag = Some(Drag::Slider(f));
                }
            }
        }
        self.handles(g, profile);
        if let Some(Drag::Slider(f)) = self.drag {
            let (lo, hi) = f.bounds();
            let bar = track(r, f);
            let t = ((g.mx - bar.x) / bar.w).clamp(0., 1.);
            f.set(&mut self.draft, lo + (t * (hi - lo) as f32).round() as i32);
        }
        if g.i.released || !g.i.down || g.i.focus_lost {
            self.drag = None;
        }
    }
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
    fn custom_engine_slider_and_burn_readouts_apply_to_linked_motors() {
        let craft = Craft::decode("KSP7 0 Fa 0,90,0,2,0,0,BaDa").unwrap();
        let mut e = Editor::with_design(craft.clone(), "Pair", true);
        e.open_engine(2);
        let r = bounds(&Canvas::new(&mut Frame::default(), &test_input()));
        for field in Field::ALL {
            let bar = track(r, field);
            draw(
                &mut e,
                Input {
                    mx: bar.cx(),
                    my: bar.cy(),
                    pressed: true,
                    down: true,
                    ..test_input()
                },
            );
            draw(
                &mut e,
                Input {
                    mx: bar.right() + 20.,
                    my: 0.,
                    released: true,
                    ..test_input()
                },
            );
            let d = e.engine.as_ref().unwrap().draft;
            assert_eq!(field.value(d), field.bounds().1);
        }
        let f = draw(&mut e, test_input());
        let tab = f.texts.iter().find(|t| t.text == "10 s burn").unwrap();
        let f = draw(
            &mut e,
            Input {
                mx: tab.x + 3.,
                my: tab.y + 3.,
                pressed: true,
                ..test_input()
            },
        );
        let bench = e.engine.as_ref().unwrap();
        let draft = bench.draft;
        let kn = draft.curve(Part::Engine).at_pressure(1.).thrust / 1000.;
        assert!(
            f.texts
                .iter()
                .any(|t| t.text == format!("{:.1} kN s", kn * 10.))
        );
        let f = draw(
            &mut e,
            Input {
                mx: r.x + MARGIN + 666. + 61. + 182.,
                my: r.y + 170.,
                ..test_input()
            },
        );
        assert!(f.texts.iter().any(|t| t.text == "5.00 s"));
        assert!(
            f.texts
                .iter()
                .any(|t| t.text == format!("{:.1} kN s", kn * 5.))
        );
        assert_eq!(e.craft, craft);
        let mut enter = test_input();
        enter.hits[13] = 1;
        draw(&mut e, enter);
        assert_eq!(e.undo.len(), 1);
        let motors = e.report.instances().iter().filter(|i| i.index == 2);
        assert_eq!(motors.count(), 2);
        for motor in e.report.instances().iter().filter(|i| i.index == 2) {
            assert_eq!(motor.engine, Some(draft));
        }
        assert_eq!(Craft::decode(&e.craft.encode()).unwrap(), e.craft);
    }
}
