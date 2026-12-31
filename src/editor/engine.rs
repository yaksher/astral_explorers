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

    fn diameter(self, part: Part, d: EngineDesign) -> f64 {
        2. * if self == Throat {
            d.radius_at(part, 0.)
        } else {
            d.exit_radius(part)
        }
    }

    /// Bells use discrete percentages of the available nozzle radius.
    /// Display the actual closest supported size, including on clusters.
    fn templates(self, part: Part, instances: &[craft::Instance]) -> Vec<i32> {
        let (lo, hi) = self.bounds();
        let mut settings = EngineDesign::for_part(part).unwrap();
        let mut size = |n| {
            self.set(&mut settings, n);
            (1e6 * self.diameter(part, settings)).round() as i32
        };
        let range = (size(lo), size(hi));
        let mut result = Vec::new();
        for d in config::sizes::candidates(instances, range) {
            let step = (lo..=hi).min_by_key(|&n| (size(n) - d).abs()).unwrap();
            if !result.contains(&step) {
                result.push(step);
            }
        }
        // No matching sockets on a very small bell. Use the most common
        // catalogue bell settings that fit this bearing.
        let mut counts = std::collections::BTreeMap::new();
        for &p in craft::parts() {
            if !p.spec().imported
                && let Some(preset) = EngineDesign::for_part(p)
            {
                *counts.entry(self.value(preset)).or_insert(0usize) += 1;
            }
        }
        let mut stock: Vec<_> = counts.into_iter().collect();
        stock.sort_by_key(|&(n, f)| (std::cmp::Reverse(f), n));
        for v in stock
            .into_iter()
            .map(|v| v.0)
            .chain([lo, (lo + hi) / 2, hi])
        {
            if result.len() >= 3 {
                break;
            }
            if !result.contains(&v) {
                result.push(v);
            }
        }
        result
    }

    fn readout(self, part: Part, d: EngineDesign, g: &mut Canvas, bar: Rect, live: bool) {
        let (lo, hi) = self.bounds();
        let value = self.value(d);
        let color = if self == Pressure { AMBER } else { BLUE };
        let y = bar.y - 21.;
        g.txt(bar.x - 40., y, 14., WHITE, BOLD, self.label());
        if matches!(self, Throat | Exit) {
            let b = config::sizes::label(bar);
            g.txt(b.right() - 4., y, 13., MINT, BOLD, "v");
        }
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
    gimbal_limit: u8,
    curve: EngineCurve,
    // Entry zero always belongs to this mount, even for a scenario-only part.
    references: Vec<Part>,
    reference: usize,
    sizes: [Vec<i32>; 2],
    tray: Option<(Field, usize)>,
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
        let config = self.craft.config(index).unwrap();
        let draft = config
            .engine
            .or_else(|| EngineDesign::for_part(part))
            .expect("liquid rocket");
        self.engine = Some(Box::new(Designer {
            index,
            part,
            // The desktop HUD glyph atlas uses ASCII.
            label: part.spec().label.replace('×', "x"),
            draft,
            gimbal_limit: config.gimbal_limit,
            curve: draft.curve(part),
            references: std::iter::once(part)
                .chain(
                    craft::parts()
                        .iter()
                        .copied()
                        .filter(|&p| p != part && EngineDesign::can_compare(p)),
                )
                .collect(),
            reference: 0,
            sizes: [Throat, Exit].map(|f| f.templates(part, self.report.instances())),
            tray: None,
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
        match bench.draw(g, self.craft.copies(i), config) {
            Action::Stay => self.engine = Some(bench),
            Action::Install(engine) => {
                let original = config;
                config.engine = engine;
                if engine.is_some() {
                    config.gimbal_limit = bench.gimbal_limit;
                }
                if config == original {
                    return;
                }
                let next = match self.craft.reconfigured(i, config) {
                    Ok(next) => next,
                    Err(reason) => {
                        self.notify(reason);
                        return;
                    }
                };
                let report = next.check();
                self.commit(next, report, Some(i));
            }
            Action::Cancel => {}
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
    fn draw(&mut self, g: &mut Canvas, copies: u8, config: craft::Config) -> Action {
        let installed = config.engine.is_some();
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
            let bar = track(r, field);
            field.readout(self.part, self.draft, g, bar, live);
            if let Some((f, page)) = self.tray
                && f == field
            {
                let sizes = &self.sizes[usize::from(f == Exit)];
                g.fill(rect(bar.x - 40., bar.y, bar.w + 80., bar.h), GRID);
                if sizes.len() > 3 {
                    for up in [false, true] {
                        key(
                            g,
                            config::step_key(bar, up),
                            if up { ">" } else { "<" },
                            false,
                        );
                    }
                }
                for (slot, &n) in sizes.iter().skip(page * 3).take(3).enumerate() {
                    let b = config::sizes::button(bar, slot);
                    let mut preview = self.draft;
                    f.set(&mut preview, n);
                    key(g, b, "", f.value(self.draft) == n);
                    g.center(
                        b.cx(),
                        b.cy() - 7.,
                        11.,
                        MINT,
                        MONO,
                        format_args!("{:.1} mm", 1000. * f.diameter(self.part, preview)),
                    );
                }
            }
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
        let overlap = self.sweep_control(g, profile, config.gimbal_limit);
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
            if overlap {
                "Bell envelopes overlap at this gimbal limit. Try a smaller exit or less travel."
            } else if self.gimbal_limit != config.gimbal_limit {
                "Apply to save the new gimbal limit with this engine."
            } else if self.burn {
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
                if matches!(f, Throat | Exit) && g.clicked(config::sizes::label(bar)) {
                    self.tray = (!self.tray.is_some_and(|(field, _)| field == f)).then_some((f, 0));
                    continue;
                }
                if let Some((field, page)) = self.tray
                    && field == f
                {
                    let sizes = &self.sizes[usize::from(f == Exit)];
                    let pages = sizes.len().div_ceil(3);
                    for up in [false, true] {
                        if pages > 1 && g.clicked(config::step_key(bar, up)) {
                            self.tray = Some((f, (page + if up { 1 } else { pages - 1 }) % pages));
                        }
                    }
                    for (slot, &v) in sizes.iter().skip(page * 3).take(3).enumerate() {
                        if g.clicked(config::sizes::button(bar, slot)) {
                            f.set(&mut self.draft, v);
                            self.tray = None;
                        }
                    }
                    continue;
                }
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

    fn click(e: &mut Editor, name: &str) -> Frame {
        let frame = draw(e, test_input());
        let button = frame.texts.iter().find(|t| t.text == name).unwrap();
        draw(
            e,
            Input {
                mx: button.x + 2.,
                my: button.y + 2.,
                pressed: true,
                ..test_input()
            },
        )
    }

    #[test]
    fn nozzle_templates_round_to_the_actual_bell_grid() {
        let p = Part::Main;
        let mut c = Craft::empty();
        c.insert(p, 0).unwrap();
        let mut cfg = c.config(0).unwrap();
        let mut engine = EngineDesign::for_part(p).unwrap();
        engine.throat = 18;
        engine.exit = 73;
        cfg.engine = Some(engine);
        c.set_config(0, cfg).unwrap();
        for (field, n) in [(Throat, 18), (Exit, 73)] {
            let tray = field.templates(p, c.check().instances());
            assert!(tray.len() >= 3 && tray.contains(&n));
        }
    }

    #[test]
    fn nozzle_templates_reuse_installed_diameters_on_a_different_bell() {
        let mut c = Craft::empty();
        c.insert(Part::Merlin, 0).unwrap();
        c.insert(Part::Split, 1).unwrap();
        c.insert(Part::RL10, 2).unwrap();
        let mut cfg = c.config(0).unwrap();
        let mut engine = EngineDesign::for_part(Part::Merlin).unwrap();
        engine.throat = 18;
        engine.exit = 73;
        cfg.engine = Some(engine);
        c.set_config(0, cfg).unwrap();

        // The 990 mm and 1030 mm mounts each reserve 4% for the skirt.
        // The nearest RL10 steps are round(18 * 990/1030) and round(73 * 990/1030).
        let mut e = Editor::with_design(c.clone(), "Two bells", false);
        e.open_engine(2);
        click(&mut e, "Throat diameter");
        click(&mut e, "168.1 mm");
        click(&mut e, "Exit diameter");
        click(&mut e, "692.2 mm");
        assert_eq!(e.craft, c);
        click(&mut e, "Apply    Enter");
        let installed = e.craft.config(2).unwrap().engine.unwrap();
        assert_eq!((installed.throat, installed.exit), (17, 70));
        assert_eq!(e.craft.config(0).unwrap(), cfg);
        e.history(true);
        assert_eq!(e.craft, c);
    }

    #[test]
    fn custom_engine_sweep_limit_only_changes_linked_gimbals_on_apply() {
        // Two independent physical clusters on one linked mount.
        let original = Craft::decode("KSP7 0 ~0191a 0,90,0,2,0,0,~0191a~0192a").unwrap();
        let mut e = Editor::with_design(original.clone(), "Pair", true);
        e.open_engine(2);
        click(&mut e, "Limit to 18%");
        let frame = draw(&mut e, test_input());
        assert!(frame.texts.iter().any(|t| t.text == "2.8 mm"));
        click(&mut e, "Reset limit");
        assert_eq!(e.engine.as_ref().unwrap().gimbal_limit, 100);
        click(&mut e, "Limit to 18%");
        click(&mut e, "Cancel    Esc");
        assert_eq!(e.craft, original);
        assert!(e.undo.is_empty());

        e.open_engine(2);
        click(&mut e, "Limit to 18%");
        click(&mut e, "Apply    Enter");
        assert_eq!(e.undo.len(), 1);
        let motors: Vec<_> = e
            .report
            .instances()
            .iter()
            .filter(|i| i.index == 2)
            .collect();
        assert_eq!(motors.len(), 2);
        for motor in motors {
            assert_eq!(motor.engine, EngineDesign::for_part(Part::FiveF1));
            assert_eq!(motor.gimbal_limit, 18);
            assert!((motor.gimbal_degrees() - 1.53).abs() < 1e-9);
        }
        assert_eq!(Craft::decode(&e.craft.encode()).unwrap(), e.craft);
        e.history(true);
        assert_eq!(e.craft, original);
        e.history(false);
        e.open_engine(2);
        click(&mut e, "Restore stock");
        assert_eq!(e.craft.config(2).unwrap().gimbal_limit, 18);
        assert_eq!(e.craft.config(2).unwrap().engine, None);
    }

    #[test]
    fn custom_engine_reference_changes_both_plots_without_editing_the_mount() {
        let mut e = Editor::lunar();
        let original = e.craft.clone();
        e.capture_engine().unwrap();
        let bench = e.engine.as_ref().unwrap();
        let mount = bench.part;
        let draft = bench.draft;
        let choices = bench.references.clone();
        assert_eq!(choices[0], mount);
        assert!(!choices[1..].contains(&mount));
        assert!(choices.contains(&Part::F1));
        for &part in craft::parts() {
            let s = part.spec();
            if !s.model.is_empty()
                && (part.motor() || part.booster())
                && !s.solid
                && !s.fuel_only_motor()
                && s.ion_kw == 0.
            {
                assert!(choices.contains(&part));
                assert!(!EngineDesign::supports(part));
            }
        }
        for excluded in [Part::NSTAR, Part::P120C, Part::JT8D, Part::GR1, Part::R4D] {
            assert!(!choices.contains(&excluded));
        }
        let r = bounds(&Canvas::new(&mut Frame::default(), &test_input()));
        let curve = draft.curve(mount);
        let model = curve.at_pressure(0.5);
        println!(
            "{} draft at 0.5 atm | {:.3} s, {:.3} kN, {:.3} kg/s",
            mount.spec().name,
            model.isp,
            model.thrust * 0.001,
            curve.flow
        );
        for &part in &choices[1..] {
            let f = click(&mut e, ">");
            let spec = part.spec();
            let flow = spec.thrust / (spec.isp * G0);
            assert!(f.texts.iter().any(|t| t.text == *spec.label));
            assert!(f.texts.iter().any(|t| t.text == format!("{flow:.2} kg/s")));
            // Hover halfway across the pressure chart. Some imported
            // Hermite curves have an explicit key or a bend here.
            let f = draw(
                &mut e,
                Input {
                    mx: r.x + MARGIN + 666. + 61. + 182.,
                    my: r.y + 170.,
                    ..test_input()
                },
            );
            let Rating { isp, thrust } = spec.rating(0.5);
            assert!((thrust / (isp * G0) - flow).abs() < flow * 1e-12);
            for expected in [
                format!("Ref {isp:.1}"),
                format!("Ref {:.1}", thrust * 0.001),
                format!("{:.1} s", model.isp),
                format!("{:.1} kN", model.thrust * 0.001),
            ] {
                assert!(f.texts.iter().any(|t| t.text == expected), "{expected}");
            }
            println!(
                "{} at 0.5 atm | {isp:.3} s, {:.3} kN, {flow:.3} kg/s",
                spec.name,
                thrust * 0.001
            );
        }
        click(&mut e, ">");
        assert_eq!(e.engine.as_ref().unwrap().reference, 0);
        click(&mut e, "<");
        click(&mut e, "1 atm");
        let burn = click(&mut e, "10 s burn");
        let kn = choices.last().unwrap().spec().thrust_at_pressure(1.) * 0.001;
        assert!(
            burn.texts
                .iter()
                .any(|t| t.text == format!("Ref {:.1}", kn * 10.))
        );
        let stock = click(&mut e, "Stock");
        let expected = mount.spec().thrust_at_pressure(1.) / 1000.;
        assert!(
            stock
                .texts
                .iter()
                .any(|t| t.text == format!("Stock {expected:.1}"))
        );
        assert_eq!(e.engine.as_ref().unwrap().draft, draft);
        assert_eq!(e.craft, original);
        assert!(e.undo.is_empty());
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
