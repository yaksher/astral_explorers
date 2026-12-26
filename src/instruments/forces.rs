//! Optional flight diagnostics. Project only the retained craft, using the
//! current rendered transforms and the last published simulation state.
use super::*;
#[path = "aero.rs"]
mod aero;
#[path = "crush.rs"]
mod crush;
use crate::{draw::handle::Perspective, spatial::Camera};
use astral_explorers::{
    craft::Group,
    flight::{Actuator, AttachmentLoad, Flight, PartPose, Vec3},
};
use std::collections::VecDeque;

const GRAPH_HEIGHT: f32 = 184.;
const WIDTH: f32 = 256.;
const GREEN: Color = 0x77edafff;
const BACK: Color = 0x10161df5;
type Point = (f32, f32);

#[derive(Default)]
pub(super) struct Overlays {
    pub(super) loads: bool,
    pub(super) aero: bool,
    air_probe: flight::AeroProbe,
    history: History,
    inspected: Option<(u64, usize)>,
}

impl Mission {
    pub(crate) fn overlays(&self) -> crate::pause::Overlays {
        let forces = &self.hud.forces;
        crate::pause::Overlays {
            loads: forces.loads,
            aero: forces.aero,
        }
    }

    pub(crate) fn set_overlays(&mut self, settings: crate::pause::Overlays) {
        let forces = &mut self.hud.forces;
        if forces.loads != settings.loads {
            forces.loads = settings.loads;
            forces.history = History::default();
            forces.inspected = None;
        }
        forces.aero = settings.aero;
    }

    pub(crate) fn show_aero(&mut self) {
        self.hud.forces.aero = true;
    }

    pub(crate) fn record_capture_load(&mut self) {
        let f = &self.run.sim;
        let peak = f
            .attachment_loads()
            .map(|a| a.utilization())
            .fold(0., f64::max);
        self.hud.forces.history.sample(f.time, peak);
    }

    pub(crate) fn show_loads(&mut self) {
        self.hud.forces.loads = true;
    }
}

fn switches(h: f32, f: &Flight) -> Rect {
    let base = h - 70. - 42. * f.stages().len().min(3) as f32;
    rect(0., base - 40., SWITCH_WIDTH, 38.)
}

fn fine_button(bar: Rect) -> Rect {
    rect(bar.x + 6., bar.y + 4., bar.w - 12., 30.)
}

impl Instruments {
    pub(in crate::mission) fn fine_clicked(&self, g: &Canvas, f: &Flight) -> bool {
        !self.help && g.clicked(fine_button(switches(g.h, f))) && !self.parts.captures(g)
    }

    pub(super) fn over_forces(&self, g: &Canvas, f: &Flight) -> bool {
        let r = switches(g.h, f);
        let height = if self.forces.loads { GRAPH_HEIGHT } else { 0. }
            + if self.forces.aero { aero::HEIGHT } else { 0. };
        !self.help
            && (g.over(r)
                || g.over(rect(0., r.y - height, WIDTH, height))
                || self.forces.loads
                    && !f.part_crush().is_empty()
                    && g.over(crush::panel(r.y - height)))
    }

    pub(in crate::mission) fn draw_forces(
        &mut self,
        g: &mut Canvas,
        cam: &Camera,
        group: &Group,
        f: &Flight,
    ) {
        if self.help {
            return;
        }
        let r = switches(g.h, f);
        // At planet scale, leave the camera's craft locator legible.
        let pixels = f64::from(group.size.height()) * cam.view_scale(cam.view_point(Vec3::ZERO).z);
        let view = (pixels >= 16.).then_some(cam);
        if self.forces.aero {
            let bottom = if self.forces.loads {
                r.y - GRAPH_HEIGHT
            } else {
                r.y
            };
            aero::draw(
                g,
                view,
                group,
                f,
                self.forces.air_probe.sample(f),
                bottom,
                self.forces.loads,
            );
        }
        if self.forces.loads {
            let panel = rect(-5., r.y - GRAPH_HEIGHT, WIDTH + 5., GRAPH_HEIGHT - 3.);
            self.forces.history.graph(g, view, group, f, panel);
            let top = panel.y - if self.forces.aero { aero::HEIGHT } else { 0. };
            self.forces.crush(g, view, group, f, crush::panel(top));
        }
        g.rounded(r, 4., BACK);
        key(g, fine_button(r), "FINE STEERING   6", self.fine);
    }
}

fn color(ratio: f64) -> Color {
    if ratio >= 1. {
        RED
    } else if ratio >= 0.75 {
        AMBER
    } else {
        GREEN
    }
}

fn project(cam: &Camera, p: Vec3) -> Option<Point> {
    let v = cam.view_point(p);
    (v.z >= 0.1).then(|| cam.screen(v))
}

fn stroke(g: &mut Canvas, a: Point, b: Point, hue: Color, width: f32) {
    g.line(a, b, width + 2.4, 0x081018dc);
    g.line(a, b, width, hue);
}

fn poses(f: &Flight, slots: [usize; 2]) -> [PartPose; 2] {
    slots.map(|slot| {
        f.part_poses()
            .get(slot)
            .copied()
            .unwrap_or(PartPose::IDENTITY)
    })
}

fn connection(
    g: &mut Canvas,
    cam: &Camera,
    group: &Group,
    f: &Flight,
    load: &AttachmentLoad,
) -> Option<Point> {
    let (joint, ends) = load_path::geometry(load.into(), group, f.part_poses());
    let p = project(cam, joint)?;
    let ratio = load.utilization();
    let hue = color(ratio);
    for end in ends {
        if let Some(c) = project(cam, end) {
            stroke(g, c, p, hue, if ratio >= 1. { 3. } else { 1.7 });
        }
    }
    let (x, y) = p;
    g.circle(x, y, 6., NIGHT);
    if load.strut.is_some() {
        load_path::strut_marker(g, x, y, hue);
    } else if load.weld {
        g.quad(
            [(x, y - 5.), (x + 5., y), (x, y + 5.), (x - 5., y)],
            [hue; 4],
        );
    } else {
        g.ring(x, y, 4., 2., hue);
    }
    if ratio >= 1. {
        g.ring(x, y, 8., 2., RED);
    }
    if load.actuator == Actuator::Jammed {
        stroke(g, (x - 6., y + 6.), (x + 6., y - 6.), RED, 2.);
    }
    Some(p)
}

// Ten buckets per second keep brief spikes visible and bound storage at
// every refresh rate. Bucket by mission time so pausing freezes the plot.
#[derive(Default)]
struct History {
    samples: VecDeque<(u64, f64)>,
    last_time: Option<f64>,
}
impl History {
    const SPAN: u64 = 120;
    fn sample(&mut self, time: f64, value: f64) {
        // A restored flight may move back even inside one plot bucket.
        // Never retain load samples from that abandoned future.
        if self.last_time.is_some_and(|last| time < last) {
            self.samples.clear();
        }
        self.last_time = Some(time);
        let t = (time * 10.).floor() as u64;
        while self
            .samples
            .front()
            .is_some_and(|&(old, _)| t.saturating_sub(old) >= Self::SPAN)
        {
            self.samples.pop_front();
        }
        if let Some((last, peak)) = self.samples.back_mut()
            && *last == t
        {
            *peak = peak.max(value);
        } else {
            self.samples.push_back((t, value));
        }
    }

    fn peak(&self) -> f64 {
        self.samples
            .iter()
            .map(|&(_, value)| value)
            .fold(0., f64::max)
    }

    fn readout(&self, g: &mut Canvas, x: f32, y: f32, end: f32, current: f64, over: usize) {
        g.txt(x, y, 12., WHITE, BOLD, "JOINT LOADS");
        g.right(
            end,
            y,
            12.,
            color(current),
            MONO,
            format_args!("NOW {:.1}%", current * 100.),
        );
        let recent = self.peak();
        g.txt(
            x,
            y + 17.,
            11.,
            color(recent),
            MONO,
            format_args!("12 s peak {:.1}%", recent * 100.),
        );
        if over > 0 {
            g.right(
                end,
                y + 17.,
                10.,
                RED,
                BOLD,
                format_args!("{over} OVER YIELD"),
            );
        }
    }

    fn plot(&self, g: &mut Canvas, r: Rect) {
        let Some(&(now, _)) = self.samples.back() else {
            return;
        };
        well(g, r);
        let scale = self.samples.iter().map(|&(_, v)| v).fold(1.2_f64, f64::max);
        let dy = (r.h - 5.) / scale as f32;
        let base = r.bottom() - 2.;
        let w = (r.w - 4.) / Self::SPAN as f32;
        for &(t, v) in &self.samples {
            let x = r.right() - 2. - (1 + now - t) as f32 * w;
            let h = (v as f32 * dy).max(1.);
            g.fill(rect(x, base - h, w, h), color(v));
        }
        g.fill(rect(r.x + 2., base - dy, r.w - 4., 1.), alpha(RED, 190));
    }

    fn graph(
        &mut self,
        g: &mut Canvas,
        cam: Option<&Camera>,
        group: &Group,
        f: &Flight,
        panel: Rect,
    ) {
        let mut peak = 0_f64;
        let mut over = 0;
        let mut worst = None;
        let mut hovered = None;
        let mut nearest = 14_f32.powi(2);
        for (index, load) in f.attachment_loads().enumerate() {
            let ratio = load.utilization();
            if ratio >= 1. {
                over += 1;
            }
            let p = cam.and_then(|c| connection(g, c, group, f, &load));
            if worst.is_none() || ratio > peak {
                peak = ratio;
                worst = Some((index, load, p));
            }
            if let Some((x, y)) = p {
                let d = (x - g.mx).powi(2) + (y - g.my).powi(2);
                if d < nearest && !g.over(panel) {
                    nearest = d;
                    hovered = Some((index, load, p));
                }
            }
        }
        // Inspect an open span on hover. Otherwise prefer a loaded
        // bearing over an elastic joint, but keep overloads visible.
        let mut bearing = None;
        let mut prefer_pressure = hovered.is_none() && over == 0;
        let mut pressed = 0.;
        for (i, wall) in f.wall_loads().enumerate() {
            let p = cam.and_then(|c| {
                let [a, b] = poses(f, wall.slots);
                project(c, (a.point(wall.socket) + b.point(wall.socket)) * 0.5)
            });
            if let Some((x, y)) = p {
                bearing::marker(g, (x, y), wall);
                let d = (x - g.mx).powi(2) + (y - g.my).powi(2);
                if d < nearest && !g.over(panel) {
                    nearest = d;
                    prefer_pressure = false;
                    bearing = Some((i, wall, p));
                }
            }
            if prefer_pressure && wall.newtons() > pressed {
                pressed = wall.newtons();
                bearing = Some((i, wall, p));
            }
        }
        self.sample(f.time, peak);
        let selected = hovered.or(worst);
        let route = selected
            .filter(|_| bearing.is_none())
            .and_then(|(i, _, _)| f.alternate_path(i));
        let looped = route.is_some();
        if let (Some(cam), Some(route), Some((_, load, _))) = (cam, route, &selected) {
            load_path::trace(g, load, route, group, f.part_poses(), |p| project(cam, p));
        }
        let ring = match bearing {
            Some((_, _, p)) => p,
            None => selected.and_then(|(_, _, p)| p),
        };
        if let Some((x, y)) = ring {
            g.ring(x, y, 11., 4., NIGHT);
            g.ring(x, y, 11., 1.8, GOLD);
        }
        g.rounded(panel, 5., BACK);
        let (x, y, end) = (13., panel.y + 9., panel.right() - 12.);
        self.readout(g, x, y, end, peak, over);
        self.plot(g, rect(x, y + 33., end - x - 50., 27.));
        g.right(end, y + 33., 10., RED, MONO, "100%");
        g.right(end, y + 49., 11., MUTED, MONO, "12 s");
        if let Some((i, wall, _)) = bearing {
            let [a, b] = wall.slots.map(|i| &group.instances[i].part.spec().label);
            g.txt(
                x,
                y + 68.,
                12.,
                GOLD,
                MONO,
                format_args!("PANEL {:02}", i + 1),
            );
            g.right(end, y + 68., 12., WHITE, BOLD, format_args!("{a} / {b}"));
            bearing::readout(g, rect(x, y + 89., end - x, 81.), wall);
            return;
        }
        let Some((index, load, _)) = selected else {
            g.center(
                panel.cx(),
                y + 90.,
                13.,
                MUTED,
                NORMAL,
                "No connected parts",
            );
            return;
        };
        let kind = load_path::kind(&load);
        let path = if looped { "  LOOP" } else { "" };
        let [a, b] = load.slots.map(|i| &group.instances[i].part.spec().label);
        g.txt(
            x,
            y + 68.,
            12.,
            GOLD,
            MONO,
            format_args!("{kind} {:02}{path}", index + 1),
        );
        g.right(end, y + 68., 12., WHITE, BOLD, format_args!("{a} / {b}"));
        let fitting = if load.strut.is_some() {
            "Strut"
        } else {
            "Fitting"
        };
        for (i, (label, v)) in [(fitting, load.fitting_ratio), ("Wall", load.wall_ratio)]
            .into_iter()
            .enumerate()
        {
            let top = y + 89. + i as f32 * 19.;
            g.txt(x, top, 12., SILVER, NORMAL, label);
            let bar = rect(x + 53., top + 4., 89., 6.);
            g.fill(bar, SLATE);
            g.fill(
                rect(bar.x, bar.y, bar.w * v.min(1.) as f32, bar.h),
                color(v),
            );
            g.right(
                end,
                top,
                12.,
                color(v),
                MONO,
                format_args!("{:.1}%", 100. * v),
            );
        }
        let (kn, direction) = load_path::force_kn(&load);
        g.txt(
            x,
            y + 130.,
            12.,
            WHITE,
            MONO,
            format_args!("{kn:.2} kN{direction}"),
        );
        g.right(
            end,
            y + 130.,
            12.,
            WHITE,
            MONO,
            format_args!("{:.2} kN m", load.torque.len() * 0.001),
        );
        let hue = color(load.damage);
        let row = y + 149.;
        match load.actuator {
            Actuator::Passive => {
                g.txt(x, row, 12., MUTED, NORMAL, "Permanent damage");
                g.right(
                    end,
                    row,
                    12.,
                    hue,
                    MONO,
                    format_args!("{:.1}%", load.damage * 100.),
                );
            }
            actuator => {
                g.txt(
                    x,
                    row,
                    12.,
                    hue,
                    MONO,
                    format_args!("DMG {:.1}%", load.damage * 100.),
                );
                if let Actuator::Margin(m) = actuator {
                    if m < 0.00001 {
                        g.right(end, row, 12., AMBER, MONO, "JAM MARGIN <0.01 mm");
                    } else {
                        g.right(
                            end,
                            row,
                            12.,
                            MUTED,
                            MONO,
                            format_args!("JAM MARGIN {:.2} mm", m * 1000.),
                        );
                    }
                } else {
                    g.right(end, row, 12., RED, BOLD, "JAMMED");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};

    fn render(m: &mut Mission, mut i: Input) -> Frame {
        let mut out = Frame::default();
        i.dt = 0.;
        let mut g = Canvas::new(&mut out, &i);
        m.draw(&mut g, 0., &mut None, &mut Default::default());
        g.f.active_labels = g.text_count;
        out
    }

    fn has(frame: &Frame, label: &str) -> bool {
        frame.texts[..frame.active_labels]
            .iter()
            .any(|t| t.text == label)
    }

    #[test]
    fn overload_history_preserves_spikes_and_expires_in_mission_time() {
        let mut h = History::default();
        for t in 0..120 {
            h.sample(0.1 * t as f64, 0.2);
        }
        h.sample(11.91, 1.385);
        h.sample(11.99, 0.2);
        assert_eq!(h.samples.back(), Some(&(119, 1.385)));
        let mut frame = Frame::default();
        let r = rect(20., 30., 180., 40.);
        h.plot(&mut Canvas::new(&mut frame, &test_input()), r);
        assert!(frame.vertices.iter().any(|v| v.color == RED));
        assert!(frame.vertices.iter().all(|v| r.inset(-1.).has(v.x, v.y)));
        let read = |h: &History, current, over| {
            let mut frame = Frame::default();
            h.readout(
                &mut Canvas::new(&mut frame, &test_input()),
                13.,
                9.,
                244.,
                current,
                over,
            );
            frame.texts.into_iter().map(|t| t.text).collect::<Vec<_>>()
        };
        assert!(read(&h, 0.2, 0).contains(&"NOW 20.0%".to_owned()));
        assert!(read(&h, 0.2, 0).contains(&"12 s peak 138.5%".to_owned()));
        assert!(read(&h, 1.385, 1).contains(&"1 OVER YIELD".to_owned()));
        // Multiple paused renders have exactly the same mission time.
        let before = h.samples.clone();
        for _ in 0..100 {
            h.sample(11.99, 0.2);
        }
        assert_eq!(h.samples, before);
        assert_eq!(h.peak(), 1.385);
        h.sample(24., 0.2);
        assert_eq!(h.samples.len(), 1);
        assert_eq!(h.peak(), 0.2);
        assert!(read(&h, 0.2, 0).contains(&"12 s peak 20.0%".to_owned()));
        // Both an intra-bucket rewind and a large rewind discard future peaks.
        h.sample(24.08, 1.385);
        h.sample(24.01, 0.2);
        assert_eq!(h.peak(), 0.2);
        h.sample(27., 1.385);
        h.sample(4., 0.2);
        assert_eq!(h.samples.len(), 1);
        assert_eq!(h.peak(), 0.2);
        h.plot(&mut Canvas::new(&mut Frame::default(), &test_input()), r);
        assert_eq!(color(0.75), AMBER);
        assert_eq!(color(1.), RED);
    }

    fn debug_toggle(m: &mut Mission, label: &str) {
        let click = |frame: &Frame, text: &str| {
            let t = frame.texts[..frame.active_labels]
                .iter()
                .find(|t| t.text == text)
                .unwrap();
            Input {
                pressed: true,
                mx: t.x + 5.,
                my: t.y + 5.,
                ..test_input()
            }
        };
        let mut escape = test_input();
        escape.hits[27] = 1;
        let menu = render(m, escape.clone());
        assert!(!has(&menu, "GROUND TEST") && !has(&menu, label));
        let debug = render(m, click(&menu, "DEBUG"));
        assert!(!has(&debug, "CLOUDS") && !has(&debug, "SAVE FLIGHT"));
        render(m, click(&debug, label));
        assert!(m.menu);
        render(m, escape);
        assert!(!m.menu);
    }

    #[test]
    fn force_shortcuts_are_local_to_debug_and_share_the_paused_view() {
        let mut m = Mission::new(&Editor::default()).unwrap();
        m.run.paused = true;
        let mut both = test_input();
        both.hits[b'3' as usize] = 1;
        both.hits[b'4' as usize] = 1;
        let normal = render(&mut m, both.clone());
        for hidden in ["LOADS   3", "AERO   4", "JOINT LOADS", "NO AIR LOAD"] {
            assert!(!has(&normal, hidden));
        }
        m.set_menu(true);
        render(&mut m, both.clone());
        assert!(!m.hud.forces.loads && !m.hud.forces.aero);
        m.capture_debug();
        render(&mut m, both);
        assert!(m.hud.forces.loads && m.hud.forces.aero);
        m.set_menu(false);
        let inspected = render(&mut m, test_input());
        assert!(has(&inspected, "JOINT LOADS") && has(&inspected, "NO AIR LOAD"));
        debug_toggle(&mut m, "AERO FORCES   4");
        assert!(m.hud.forces.loads && !m.hud.forces.aero && m.paused());
        assert_eq!(m.run.sim.time, 0.);
    }

    #[test]
    fn live_graph_tracks_the_retained_craft_and_toggles_while_paused() {
        let editor = Editor::default();
        let mut m = Mission::new(&editor).unwrap();
        assert!(!has(&render(&mut m, test_input()), "JOINT LOADS"));
        debug_toggle(&mut m, "STRUCTURAL LOADS   3");
        assert!(has(&render(&mut m, test_input()), "JOINT LOADS"));
        m.run.sim.launch();
        m.advance(15.);
        for step in 0..2 {
            if step == 1 {
                assert!(m.run.sim.stage());
            }
            let frame = render(&mut m, test_input());
            let f = &m.run.sim;
            let peak = f
                .attachment_loads()
                .map(|a| a.utilization())
                .fold(0., f64::max);
            assert!(has(&frame, "Fitting") && has(&frame, "Wall"));
            assert!(has(&frame, &format!("{:.1}%", 100. * peak)));
            assert!(has(&frame, &format!("NOW {:.1}%", 100. * peak)));
            assert!(has(
                &frame,
                &format!("12 s peak {:.1}%", 100. * m.hud.forces.history.peak())
            ));
            assert!(
                frame
                    .vertices
                    .iter()
                    .all(|v| v.x.is_finite() && v.y.is_finite())
            );
        }
        m.view = View::Map;
        assert!(!has(&render(&mut m, test_input()), "JOINT LOADS"));
        m.view = View::Pilot;
        m.run.paused = true;
        debug_toggle(&mut m, "STRUCTURAL LOADS   3");
        assert!(!has(&render(&mut m, test_input()), "JOINT LOADS"));
        assert!(m.hud.forces.history.samples.is_empty());
    }

    #[test]
    fn inspect_each_crushed_part_of_the_parked_stack() {
        let mut editor = Editor::default();
        // A nose strike compresses two attached parts. The failed engine
        // at the other end has no axial load and no entry in this panel.
        editor.replace(astral_explorers::craft::Craft::decode("KSP7 0 AaBaDa").unwrap());
        let mut m = Mission::new(&editor).unwrap();
        m.show_loads();
        m.show_aero();
        m.run.sim.nose_test();
        assert!(!has(&render(&mut m, test_input()), "NARROWER"));
        for _ in 0..600 {
            m.advance(1. / 60.);
        }
        m.run.paused = true;
        let now = m.run.sim.time;
        let settled = render(&mut m, test_input());
        let folds = m.run.sim.part_crush();
        assert_eq!(folds[2].axial, 0.);
        let mut parts = [("Aster", folds[0].axial), ("T-22", folds[1].axial)];
        parts.sort_by(|a, b| b.1.total_cmp(&a.1));
        assert!(parts[1].1 > 0. && parts[0].1 > parts[1].1);
        let [(first_part, large), (next_part, small)] = parts;
        let large = format!("{:.0} mm", large * 1000.);
        let small = format!("{:.0} mm", small * 1000.);
        assert!(has(&settled, first_part) && has(&settled, &large));
        let next = settled.texts[..settled.active_labels]
            .iter()
            .find(|t| t.text == "NEXT")
            .unwrap();
        let click = Input {
            mx: next.x + 4.,
            my: next.y + 4.,
            pressed: true,
            ..test_input()
        };
        let tank = render(&mut m, click.clone());
        assert!(has(&tank, next_part) && has(&tank, &small));
        let first = render(&mut m, click);
        assert!(has(&first, &large) && !has(&first, &small));
        assert_eq!(m.run.sim.time, now);
    }

    #[test]
    fn fine_steering_button_and_key_share_one_mode() {
        let mut m = Mission::new(&Editor::default()).unwrap();
        let frame = render(&mut m, test_input());
        let button = frame.texts[..frame.active_labels]
            .iter()
            .find(|t| t.text == "FINE STEERING   6")
            .unwrap();
        let click = Input {
            mx: button.x + 2.,
            my: button.y + 3.,
            pressed: true,
            ..test_input()
        };
        assert!(!m.hud.fine);
        render(&mut m, click);
        assert!(m.hud.fine && !m.hud.forces.aero && !m.hud.forces.loads);
        let mut keys = test_input();
        keys.hits[b'6' as usize] = 1;
        render(&mut m, keys);
        assert!(!m.hud.fine);
    }

    #[test]
    fn aero_probe_displays_drag_area_and_turns_the_cone_off_below_sound_speed() {
        let editor = Editor::default();
        let mut m = Mission::new(&editor).unwrap();
        m.show_aero();
        m.run.sim.launch();
        m.advance(5.);
        m.run.paused = true;
        for speed in [220., 640., 150.] {
            let f = &mut m.run.sim;
            f.pos = Vec3::Y * (flight::EARTH_RADIUS + 5000.);
            f.vel = f.body.surface_velocity(f.pos) + f.direction() * speed + f.right() * 12.;
            let air = f.air_data().unwrap();
            let (drag, lift) = f
                .aerodynamic_loads()
                .fold((Vec3::ZERO, Vec3::ZERO), |(drag, lift), part| {
                    (drag + part.drag, lift + part.lift)
                });
            let frame = render(&mut m, test_input());
            assert!(has(
                &frame,
                &format!("{:.3} m^2", drag.len() / air.pressure)
            ));
            assert!(has(&frame, &format!("L/D {:.2}", lift.len() / drag.len())));
            let cone = frame.texts[..frame.active_labels]
                .iter()
                .find(|s| s.text.starts_with("Cone "));
            if air.mach > 1. {
                assert_eq!(
                    cone.unwrap().text,
                    format!("Cone {:.1} deg", air.mach.recip().asin().to_degrees())
                );
            } else {
                assert!(cone.is_none());
            }
            assert!(
                frame
                    .vertices
                    .iter()
                    .all(|v| v.x.is_finite() && v.y.is_finite())
            );
        }
    }

    #[test]
    fn air_vectors_only_appear_with_airflow_and_can_share_the_view() {
        let editor = Editor::default();
        let mut m = Mission::new(&editor).unwrap();
        debug_toggle(&mut m, "AERO FORCES   4");
        let pad = render(&mut m, test_input());
        assert!(has(&pad, "NO AIR LOAD"));
        m.run.sim.launch();
        m.advance(32.);
        m.show_loads();
        let f = &m.run.sim;
        let before = (f.time, f.pos, f.vel, f.mass());
        let expected = f
            .aerodynamic_loads()
            .fold(Vec3::ZERO, |sum, part| sum + part.drag);
        let frame = render(&mut m, test_input());
        assert!(has(&frame, "JOINT LOADS") && has(&frame, "AIR FORCES"));
        assert!(has(&frame, &format!("{:.2} kN", expected.len() * 0.001)));
        let f = &m.run.sim;
        assert_eq!(before, (f.time, f.pos, f.vel, f.mass()));
        let arrows = |frame: &Frame, color| {
            frame
                .vertices
                .iter()
                .any(|v| v.x > 300. && v.color == color)
        };
        for hue in [aero::DRAG, aero::LIFT] {
            assert!(arrows(&frame, hue));
        }
        let mut orbit = Mission::new(&editor).unwrap();
        orbit.run.sim.orbit_test();
        debug_toggle(&mut orbit, "AERO FORCES   4");
        let vacuum = render(&mut orbit, test_input());
        assert!(has(&vacuum, "VACUUM") && !has(&vacuum, "JOINT LOADS"));
        for hue in [aero::DRAG, aero::LIFT] {
            assert!(!arrows(&vacuum, hue));
        }
    }
}
