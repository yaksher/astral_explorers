//! Steady-flow test of the current assembly. The editor owns the
//! preview until exit. Stage and control changes never edit the craft.
use super::*;
use crate::draw::handle::Perspective;
use astral_explorers::{
    craft::{Group, Instance},
    flight::{
        Vec3,
        wind::{FrameTest, Reading, Site, Tunnel, Wind},
    },
};

mod comparison;
mod controls;
mod frame;
mod mach;
mod plot;
mod view;

const WIDTH: f32 = 286.;
const HEIGHT: f32 = 644.;
const PAD: f32 = 16.;
const CYAN: Color = 0x63dcfaff;
const HEAT: Color = 0xff975dff;
const LIFT: Color = 0x89eda6ff;
const LIMIT: f64 = 30.;
const SAMPLES: usize = 31;
const SPACING: f64 = LIMIT * 2. / (SAMPLES - 1) as f64;
const ANGLES: [&str; 3] = ["-30", "0", "+30"];

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Loads,
    Mach,
    Frame,
}

#[derive(Clone, Copy, PartialEq)]
enum Overlay {
    Total,
    Parts,
    Heat,
}

#[derive(Clone, Copy, PartialEq)]
enum Dial {
    Mach,
    Altitude,
    Incidence,
    Roll,
    Control,
    RollControl,
    Fuel,
    Plot,
    Comparison,
}

#[derive(Clone, Copy, PartialEq)]
enum Metric {
    Lift,
    Drag,
    Pitch,
    Roll,
    Heat,
}
impl Metric {
    const ALL: [Self; 5] = [Self::Lift, Self::Drag, Self::Pitch, Self::Roll, Self::Heat];
    fn color(self) -> Color {
        match self {
            Self::Lift => LIFT,
            Self::Drag => CYAN,
            Self::Pitch => GOLD,
            Self::Roll => 0xd1adffff,
            Self::Heat => HEAT,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Lift => "Lift",
            Self::Drag => "Drag",
            Self::Pitch => "Pitch moment",
            Self::Roll => "Roll moment",
            Self::Heat => "Heat input",
        }
    }
    fn read(self, r: &Reading) -> f64 {
        match self {
            Self::Lift => r.lift,
            Self::Drag => r.drag,
            Self::Pitch => r.pitch,
            Self::Roll => r.moment.y,
            Self::Heat => r.watts,
        }
    }
    fn unit(self) -> &'static str {
        match self {
            Self::Lift | Self::Drag => "N",
            Self::Pitch | Self::Roll => "Nm",
            Self::Heat => "W",
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Sample {
    values: [f64; Metric::ALL.len()],
    stalled: bool,
}

pub(super) struct Preview {
    tunnel: Tunnel,
    comparison: Option<Box<comparison::Comparison>>,
    row: usize,
    wind: Wind,
    applied: Option<(usize, Wind)>,
    page: Page,
    displayed: Page,
    speed: Box<mach::Sweep>,
    frame: Option<Box<FrameTest>>,
    current: Reading,
    curve: [Sample; SAMPLES],
    // The editor normally picks an entire symmetry group. Give the
    // preview mesh independent IDs so the windward side is selectable.
    instances: Vec<Instance>,
    overlay: Overlay,
    metric: Metric,
    drag: Option<Dial>,
    pinned: Option<usize>,
    orbit: spatial::Orbit,
}

/// Match the optimization target and the initial full-aircraft comparison.
pub(super) fn reference_flow(horizontal: bool) -> Wind {
    Wind {
        incidence: 8_f64.to_radians(),
        // Wind::roll selects the lift plane from +X toward +Z.
        // In the aircraft hangar +Z points up through the cockpit.
        roll: if horizontal {
            std::f64::consts::FRAC_PI_2
        } else {
            0.
        },
        ..Wind::default()
    }
}

impl Editor {
    pub(crate) fn open_wind(&mut self) -> Result<(), &'static str> {
        let tunnel = Tunnel::new(&self.report)?;
        let mut p = Box::new(Preview {
            tunnel,
            comparison: None,
            row: self.report.groups.len() - 1,
            wind: reference_flow(self.is_hangar()),
            applied: None,
            page: Page::Loads,
            displayed: Page::Loads,
            speed: Box::default(),
            frame: None,
            current: Reading::default(),
            curve: [Sample::default(); SAMPLES],
            instances: Vec::new(),
            overlay: Overlay::Total,
            metric: Metric::Lift,
            drag: None,
            pinned: None,
            orbit: spatial::Orbit::assembly(self.is_hangar()),
        });
        if let Some(baseline) = &self.baseline {
            p.comparison = Some(comparison::Comparison::new(baseline, &mut p.wind)?);
        }
        p.sample(&self.report);
        self.part_window = None;
        self.right_click = None;
        self.wind = Some(p);
        Ok(())
    }

    pub(crate) fn capture_wind_mach(&mut self) -> Result<(), &'static str> {
        self.open_wind()?;
        let p = self.wind.as_mut().unwrap();
        p.wind.mach = 1.05;
        p.wind.incidence = 3_f64.to_radians();
        p.page = Page::Mach;
        if p.orbit.horizontal {
            p.orbit.yaw = -0.98;
            p.orbit.elevation = 0.72;
        }
        Ok(())
    }

    pub(crate) fn capture_wind_frame(&mut self) -> Result<(), &'static str> {
        self.capture_wind_mach()?;
        self.wind.as_mut().unwrap().page = Page::Frame;
        Ok(())
    }

    pub(crate) fn capture_wind_roll(&mut self) -> Result<(), &'static str> {
        self.open_wind()?;
        let p = self.wind.as_mut().unwrap();
        p.wind.roll_control = 1.;
        p.wind.incidence = 0.;
        if p.orbit.horizontal {
            // Look down both trailing edges from behind the aircraft.
            p.orbit.yaw = -0.48;
            p.orbit.elevation = 0.74;
        }
        p.metric = Metric::Roll;
        p.overlay = Overlay::Parts;
        p.pinned = p
            .tunnel
            .control_surfaces()
            .find(|c| c.aileron)
            .map(|c| c.slot);
        Ok(())
    }

    pub(super) fn draw_wind(&mut self, g: &mut Canvas, time: f32, open: bool) {
        let preview = self.wind.as_mut().expect("wind preview");
        if preview.draw(g, time, &self.craft, &self.report, open) {
            self.wind = None;
        }
    }
}

impl Preview {
    // Sweep only the visible plot. Always finish on the selected point
    // so the force arrows and per-part buffers describe that pose.
    fn sample(&mut self, report: &Report) {
        let refresh = self.comparison.as_ref().is_some_and(|c| c.needs_refresh());
        let changed_page = self.displayed != self.page;
        if !changed_page && !refresh && self.applied == Some((self.row, self.wind)) {
            return;
        }
        let changed_stage = self.applied.is_none_or(|(row, _)| row != self.row);
        if changed_stage {
            let group = &report.groups[self.row];
            self.instances.clone_from(&group.instances);
            for (slot, instance) in self.instances.iter_mut().enumerate() {
                instance.index = slot;
            }
            self.pinned = None;
        }
        if self.page == Page::Loads
            && (changed_page
                || changed_stage
                || self.applied.is_none_or(|(_, old)| {
                    Wind {
                        incidence: self.wind.incidence,
                        ..old
                    } != self.wind
                }))
        {
            for (i, p) in self.curve.iter_mut().enumerate() {
                let incidence = (SPACING * i as f64 - LIMIT).to_radians();
                let r = self
                    .tunnel
                    .sample(
                        self.row,
                        Wind {
                            incidence,
                            ..self.wind
                        },
                    )
                    .expect("bounded sweep");
                *p = Sample {
                    values: Metric::ALL.map(|m| m.read(&r)),
                    stalled: r.stalled != 0,
                };
            }
        }
        if self.page == Page::Mach {
            self.speed.refresh(&mut self.tunnel, self.row, self.wind);
        }
        if let Some(comparison) = &mut self.comparison {
            comparison.sample(
                &mut self.tunnel,
                &report.groups[self.row],
                self.row,
                self.wind,
                self.applied,
            );
        }
        self.current = self
            .tunnel
            .sample(self.row, self.wind)
            .expect("bounded controls");
        self.displayed = self.page;
        self.applied = Some((self.row, self.wind));
    }

    fn draw(
        &mut self,
        g: &mut Canvas,
        time: f32,
        craft: &Craft,
        report: &Report,
        open: bool,
    ) -> bool {
        let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
        let work = rect(WIDTH + 2. * PAD, TOP, g.w - 2. * (WIDTH + 2. * PAD), bay.h);
        let left = rect(PAD, bay.cy() - HEIGHT * 0.5, WIDTH, HEIGHT);
        let right = rect(g.w - PAD - WIDTH, left.y, WIDTH, HEIGHT);
        if !g.i.down && !g.i.released {
            self.drag = None;
        }
        let close = self.header(g, report);
        self.plot_input(g, right);
        if let Some(comparison) = &mut self.comparison {
            comparison.input(g, work, &mut self.drag, &mut self.wind);
        }
        self.controls(g, left, &report.groups[self.row]);
        if g.i.released {
            self.drag = None;
        }
        let solve = self.page == Page::Frame
            && (self.page != self.displayed || self.applied != Some((self.row, self.wind)));
        self.sample(report);
        if solve {
            self.frame
                .get_or_insert_with(|| {
                    Box::new(FrameTest::new(craft, report).expect("checked wind assembly"))
                })
                .sample(&self.tunnel)
                .expect("sampled assembly");
        }
        if g.hit(b'C') {
            self.orbit = spatial::Orbit::assembly(self.orbit.horizontal);
        }
        self.orbit.update_bay(g, work, false);
        g.scene(0, bay, time);
        let group = &report.groups[self.row];
        let camera = spatial::bay_pose(
            g,
            bay,
            &self.orbit,
            &self.instances,
            spatial::design_struts(craft, report, &group.instances),
            group.size,
            self.wind.gear_down && group.instances.iter().any(|v| v.part.gear()),
        );
        g.f.model.preview_wheels(
            &self.instances,
            if self.wind.gear_down {
                astral_explorers::flight::Gear::Deployed
            } else {
                astral_explorers::flight::Gear::Stowed
            },
        );
        g.f.scene[14..18].copy_from_slice(&self.current.fins);
        g.f.model.deflect(&[], self.tunnel.control_surfaces());
        let site = self.view(g, &camera, work, time, open);
        if let Some(comparison) = &mut self.comparison {
            comparison.draw(g, work, self.wind, self.current);
        }
        self.summary(g, left);
        self.results(g, right, site);
        close || g.hit(27) || (open && g.hit(b'N'))
    }
}

// Use engineering prefixes rather than switching the instruments to
// exponential notation on entry or when testing a small upper stage.
fn units(v: f64) -> (f64, &'static str) {
    match v.abs() {
        a if a >= 1e9 => (1e-9, "G"),
        a if a >= 1e6 => (1e-6, "M"),
        a if a >= 1e3 => (1e-3, "k"),
        _ => (1., ""),
    }
}
fn quantity(g: &mut Canvas, x: f32, y: f32, v: f64, unit: &str, color: Color) {
    let (k, prefix) = units(v);
    let n = v * k;
    let precision = if n.abs() >= 100. { 1 } else { 2 };
    g.right(
        x,
        y,
        15.,
        color,
        MONO,
        format_args!("{n:.precision$} {prefix}{unit}"),
    );
}

#[test]
fn assembly_wind_controls_keep_the_edited_craft_and_sample_the_visible_stage() {
    use crate::platform::{Frame, Input, test_input};
    let mut editor = Editor::default();
    let original = editor.craft.encode();
    let mut frame = Frame::default();
    let run = |e: &mut Editor, f: &mut Frame, i: &Input| {
        f.texts.clear();
        assert!(e.draw(&mut Canvas::new(f, i), 0.).is_none());
    };
    let click = |x, y| Input {
        mx: x,
        my: y,
        pressed: true,
        down: true,
        ..test_input()
    };
    let keypress = |key: u8| {
        let mut i = test_input();
        i.hits[key as usize] = 1;
        i
    };
    let button = balance::Balance::wind_button(test_input().height);
    run(&mut editor, &mut frame, &click(button.cx(), button.cy()));
    let first = editor.wind.as_ref().unwrap();
    let mass = first.current.mass;
    let model = frame.model.revision;
    assert!(first.current.has_panels && !first.current.has_fins);
    assert_eq!(frame.model.active_flex, 0);
    let check_controls = |p: &Preview, frame: &Frame| {
        let neutral = astral_explorers::flight::PartPose::IDENTITY;
        assert_eq!(frame.model.active_flex, p.instances.len() + 1);
        assert_eq!(p.tunnel.control_surfaces().count(), 4);
        for c in p.tunnel.control_surfaces() {
            assert!(p.instances[c.slot].movable_panel() && c.angle.abs() > 0.01);
            assert_eq!(frame.model.flex[1 + c.slot], c.pose(neutral).packed());
        }
    };
    let y = TOP + (test_input().height - TOP - FOOT - HEIGHT) * 0.5;
    run(&mut editor, &mut frame, &click(245., y + 66.));
    assert!(editor.wind.as_ref().unwrap().current.watts > 0.);
    run(&mut editor, &mut frame, &click(258., y + 334.));
    check_controls(editor.wind.as_ref().unwrap(), &frame);
    let (slot, initial) = {
        let p = editor.wind.as_mut().unwrap();
        let c = p.tunnel.control_surfaces().next().unwrap();
        p.pinned = Some(c.slot);
        (c.slot, c.angle)
    };
    let check_angle = |f: &Frame, angle: f64| {
        assert!(f.texts.iter().any(|t| t.text == "Hinge angle"));
        assert!(
            f.texts
                .iter()
                .any(|t| t.text == format!("{:+.1} deg", angle.to_degrees()))
        );
    };
    run(&mut editor, &mut frame, &test_input());
    check_angle(&frame, initial);
    run(&mut editor, &mut frame, &click(38., y + 334.));
    let p = editor.wind.as_ref().unwrap();
    let reversed = p
        .tunnel
        .control_surfaces()
        .find(|c| c.slot == slot)
        .unwrap()
        .angle;
    assert!(reversed * initial < 0.);
    check_angle(&frame, reversed);
    let fixed = p
        .instances
        .iter()
        .position(|v| v.wing.is_some_and(|w| !w.movable()))
        .expect("a fixed wing on the fixture");
    editor.wind.as_mut().unwrap().pinned = Some(fixed);
    run(&mut editor, &mut frame, &test_input());
    assert!(frame.texts.iter().any(|t| t.text == "Hinge angle"));
    assert!(frame.texts.iter().any(|t| t.text == "Fixed"));
    assert!(
        !frame
            .texts
            .iter()
            .any(|t| t.text == format!("{:+.1} deg", reversed.to_degrees()))
    );
    editor.wind.as_mut().unwrap().pinned = Some(slot);
    run(&mut editor, &mut frame, &click(258., y + 334.));
    check_angle(&frame, initial);
    let plot_x = test_input().width - PAD - WIDTH + 64.;
    run(&mut editor, &mut frame, &click(plot_x, y + 278.));
    let p = editor.wind.as_ref().unwrap();
    assert!(p.wind.incidence < -0.49 && p.current.stalled != 0);
    assert_eq!(model, frame.model.revision);
    run(&mut editor, &mut frame, &keypress(b'['));
    let core = editor.wind.as_ref().unwrap();
    assert!(core.current.mass < mass && !core.instances.iter().any(|v| v.part.booster()));
    assert!(core.pinned.is_none());
    check_controls(core, &frame);
    run(&mut editor, &mut frame, &keypress(b'['));
    let stage = editor.wind.as_ref().unwrap();
    assert!(!stage.current.has_panels && !stage.current.has_fins);
    assert!(stage.pinned.is_none());
    assert!(!frame.texts.iter().any(|t| t.text == "Hinge angle"));
    assert_eq!(frame.model.active_flex, 0);
    assert_eq!(frame.scene[14..18], [0.; 4]);
    let drag = stage.current.drag;
    run(&mut editor, &mut frame, &keypress(b'G'));
    let p = editor.wind.as_ref().unwrap();
    assert!(p.wind.gear_down && p.current.drag != drag);
    assert_eq!(
        p.tunnel.sites().len(),
        editor.report.groups[0].instances.len()
    );
    run(&mut editor, &mut frame, &keypress(27));
    assert!(editor.wind.is_none() && editor.undo.is_empty());
    assert_eq!(original, editor.craft.encode());
}

#[cfg(test)]
mod plane_tests {
    use super::*;
    #[test]
    fn swift_gear_toggle_updates_drag_and_translation_without_rebuilding_the_jet() {
        use crate::platform::{Frame, test_input};
        let mut e = Editor::plane_bench();
        e.replace(Craft::decode(include_str!("../../examples/sonic-jet.craft")).unwrap());
        e.capture_wind_mach().unwrap();
        let mut wind = e.wind.take().unwrap();
        let mut f = Frame::default();
        let mut revision = None;
        for mach in [1.05, 2.] {
            wind.wind.mach = mach;
            let mut clean = None;
            for (press, down) in [(false, false), (true, true), (true, false)] {
                let mut input = test_input();
                input.hits[b'G' as usize] = u8::from(press);
                f.texts.clear();
                wind.draw(
                    &mut Canvas::new(&mut f, &input),
                    0.,
                    &e.craft,
                    &e.report,
                    false,
                );
                assert_eq!(wind.wind.gear_down, down);
                assert_eq!(*revision.get_or_insert(f.model.revision), f.model.revision);
                let up = *clean.get_or_insert(wind.current.drag);
                assert_eq!(wind.current.drag > up, down);
                let mut count = 0;
                for (i, v) in wind.instances.iter().enumerate() {
                    if v.part == Part::SwiftGear {
                        count += 1;
                        let offset = &f.model.flex[i + 1][4..7];
                        let distance = offset.iter().map(|x| x * x).sum::<f32>().sqrt();
                        assert!((distance - if down { 0. } else { 1.19 }).abs() < 0.0001);
                        let site = wind.tunnel.sites().nth(i).unwrap();
                        assert_eq!(site.force.len() > 0., down);
                        // At 10 km the recovery temperature only exceeds
                        // the initial skin temperature for the Mach 2 case.
                        assert_eq!(site.watts > 0., down && mach == 2.);
                    }
                }
                assert_eq!(count, 3);
            }
        }
    }

    #[test]
    fn wind_roll_reverses_only_the_aileron_fittings_on_the_main_wings() {
        use crate::platform::{Frame, Input, test_input};
        use astral_explorers::flight::PartPose;
        let mut e = Editor::plane_bench();
        e.replace(Craft::decode(include_str!("../../examples/aileron-jet.craft")).unwrap());
        e.capture_wind_roll().unwrap();
        let mut p = e.wind.take().unwrap();
        let mut f = Frame::default();
        let mut revision = None;
        let y = TOP + (test_input().height - TOP - FOOT - HEIGHT) * 0.5;
        for input in [
            test_input(),
            Input {
                mx: 34.,
                my: y + 390.,
                pressed: true,
                down: true,
                ..test_input()
            },
        ] {
            f.texts.clear();
            p.draw(
                &mut Canvas::new(&mut f, &input),
                0.,
                &e.craft,
                &e.report,
                false,
            );
            assert!(f.texts.iter().any(|t| t.text == "Aileron angle"));
            assert!(f.texts.iter().any(|t| t.text == "Roll moment"));
            assert!(p.current.moment.y * if input.pressed { -1. } else { 1. } > 1.);
            assert_eq!(*revision.get_or_insert(f.model.revision), f.model.revision);
            let mut count = 0;
            for c in p.tunnel.control_surfaces().filter(|c| c.aileron) {
                let index = p.instances.len() + count;
                let neutral = PartPose::IDENTITY;
                assert_eq!(f.model.flex[1 + c.slot], neutral.packed());
                assert_eq!(f.model.flex[1 + index], c.pose(neutral).packed());
                let mut moving = 0;
                for v in f
                    .model
                    .mesh
                    .vertices
                    .iter()
                    .filter(|v| v.slot as usize == c.slot)
                {
                    if v.part & crate::vehicle::GIMBAL != 0 {
                        assert_eq!(v.part & (crate::vehicle::GIMBAL - 1), index as u32);
                        moving += 1;
                    }
                }
                assert!(moving > 0);
                count += 1;
            }
            assert_eq!(count, 2);
        }
    }

    #[test]
    fn hangar_tunnel_sweeps_dorsal_incidence_without_fake_fin_gauges() {
        let mut e = Editor::plane_bench();
        e.open_wind().unwrap();
        let mut p = e.wind.take().unwrap();
        assert_eq!(p.wind.roll, std::f64::consts::FRAC_PI_2);
        assert!(p.current.has_panels && !p.current.has_fins);
        let neutral = p.current.pitch;
        p.wind.control = 0.7;
        p.sample(&e.report);
        assert!((neutral - p.current.pitch).abs() > 1.);
        assert!(p.curve.iter().any(|s| s.stalled));
        assert!(p.current.fins.iter().all(|f| *f == 0.));
        let mut frame = crate::platform::Frame::default();
        p.draw(
            &mut Canvas::new(&mut frame, &crate::platform::test_input()),
            0.,
            &e.craft,
            &e.report,
            false,
        );
        assert!(frame.texts.iter().any(|t| t.text == "Fixed wheels"));
    }
}
