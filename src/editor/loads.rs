//! Optional wet-mass, full-throttle load case. Recompute only after an
//! accepted edit. Camera motion and socket inspection only project it.
use super::*;
use astral_explorers::flight::{Actuator, IgnitionLoads, Loss, Vec3};

pub(super) struct Preview {
    loads: IgnitionLoads,
    focus: usize,
}

pub(super) fn bounds(h: f32) -> Rect {
    rect(LEFT + 10., h - FOOT - 218., 529., 204.)
}

fn color(ratio: f64) -> Color {
    if ratio >= 1. {
        RED
    } else if ratio >= 0.75 {
        AMBER
    } else {
        MINT
    }
}

fn point(c: &spatial::Camera, p: Vec3) -> (f32, f32) {
    c.project(p.x as f32, -p.y as f32, p.z as f32)
}

impl Preview {
    pub(super) fn new(craft: &Craft) -> Self {
        let loads = craft.ignition_loads();
        let focus = loads.first.map_or_else(
            || {
                loads
                    .joints
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.utilization().total_cmp(&b.1.utilization()))
                    .map_or(0, |p| p.0)
            },
            |first| first.index,
        );
        Self { loads, focus }
    }
    pub(super) fn draw(
        &mut self,
        g: &mut Canvas,
        c: &spatial::Camera,
        report: &Report,
        work: Rect,
    ) {
        let r = bounds(g.h);
        let view = rect(work.x, TOP + 75., work.w, work.h - 75.).inset(13.);
        let visible = |p| {
            let (x, y) = point(c, p);
            view.has(x, y) && !r.has(x, y) && c.view_point(p).z > 0.1
        };
        let joints = &self.loads.joints;
        let walls = &self.loads.walls;
        let n = joints.len() + walls.len();
        let mut nearest = 14_f32.powi(2);
        for (i, socket) in joints
            .iter()
            .map(|j| j.socket)
            .chain(walls.iter().map(|w| w.socket))
            .enumerate()
        {
            if !visible(socket) {
                continue;
            }
            let (x, y) = point(c, socket);
            let d2 = (x - g.mx).powi(2) + (y - g.my).powi(2);
            if d2 < nearest {
                nearest = d2;
                self.focus = i;
            }
        }
        for load in joints {
            if !visible(load.socket) {
                continue;
            }
            let (x, y) = point(c, load.socket);
            let hue = color(load.utilization());
            let [a, b] = load
                .strut
                .unwrap_or([
                    load.socket - load.normal * 0.45,
                    load.socket + load.normal * 0.45,
                ])
                .map(|p| point(c, p));
            g.line(a, b, 6., BLACK);
            g.line(a, b, 2., hue);
            g.circle(x, y, 8., BLACK);
            if load.strut.is_some() {
                load_path::strut_marker(g, x, y, hue);
            } else if load.weld {
                g.quad(
                    [(x, y - 6.), (x + 6., y), (x, y + 6.), (x - 6., y)],
                    [hue; 4],
                );
            } else {
                g.ring(x, y, 5., 2.5, hue);
            }
        }
        for wall in walls {
            if visible(wall.socket) {
                bearing::marker(g, point(c, wall.socket), *wall);
            }
        }
        panel(g, r);
        g.txt(r.x + 13., r.y + 10., 14., WHITE, BOLD, "IGNITION LOADS");
        g.right(
            r.right() - 13.,
            r.y + 11.,
            12.,
            STEEL,
            MONO,
            "WET   /   100%",
        );
        let glass = rect(r.x + 8., r.y + 36., r.w - 16., r.h - 44.);
        well(g, glass);
        if n == 0 {
            g.center(
                glass.cx(),
                glass.cy() - 8.,
                14.,
                STEEL,
                NORMAL,
                "No connections at ignition",
            );
            return;
        }
        let x = glass.x + 10.;
        let y = glass.y + 11.;
        let right = glass.right() - 10.;
        if key(g, rect(x, y, 27., 25.), "<", false) {
            self.focus = (self.focus + n - 1) % n;
        }
        if key(g, rect(right - 27., y, 27., 25.), ">", false) {
            self.focus = (self.focus + 1) % n;
        }
        let (kind, slots, socket) = if let Some(load) = joints.get(self.focus) {
            (load_path::kind(load), load.slots, load.socket)
        } else {
            let wall = walls[self.focus - joints.len()];
            ("PANEL", wall.slots, wall.socket)
        };
        if visible(socket) {
            let (x, y) = point(c, socket);
            g.ring(x, y, 11., 4., BLACK);
            g.ring(x, y, 11., 2., GOLD);
        }
        let group = report.groups.last().unwrap();
        let [a, b] = slots.map(|i| &group.instances[i].part.spec().label);
        let route = self.loads.alternate_path(self.focus);
        let path = if route.is_some() { "  /  LOOP" } else { "" };
        g.center(
            glass.cx(),
            y + 4.,
            13.,
            GOLD,
            MONO,
            format_args!("{kind}  {:02} / {n:02}{path}", self.focus + 1),
        );
        let names = format_args!("{a}  /  {b}");
        if let Some(first) = self.loads.first.filter(|first| first.index == self.focus) {
            g.txt(x, y + 32., 15., WHITE, BOLD, names);
            let label = match first.loss {
                Loss::Break => "BREAK",
                Loss::Jam => "JAM",
            };
            if first.seconds < 0.01 {
                g.right(
                    right,
                    y + 33.,
                    13.,
                    RED,
                    MONO,
                    format_args!("IF HELD   {label} <0.01 s"),
                );
            } else {
                g.right(
                    right,
                    y + 33.,
                    13.,
                    RED,
                    MONO,
                    format_args!("IF HELD   {label} {:.2} s", first.seconds),
                );
            }
        } else if let Some(Actuator::Margin(m)) = joints.get(self.focus).map(|j| j.actuator) {
            g.txt(x, y + 32., 15., WHITE, BOLD, names);
            g.right(
                right,
                y + 33.,
                13.,
                STEEL,
                MONO,
                format_args!("JAM MARGIN  {:.2} mm", m * 1000.),
            );
        } else {
            g.center(glass.cx(), y + 32., 15., WHITE, BOLD, names);
        }
        let Some(load) = joints.get(self.focus) else {
            bearing::readout(
                g,
                rect(x, y + 60., right - x, 87.),
                walls[self.focus - joints.len()],
            );
            return;
        };
        if let Some(route) = route {
            load_path::trace(g, load, route, group, &[], |p| {
                visible(p).then(|| point(c, p))
            });
        }
        // Both gauges have the same 100% endpoint. Reserve a separate
        // monospaced column even when a fitting is far beyond yield.
        let bar_x = x + 61.;
        let label_width = crate::platform::measure("999999.9% yield", 13., MONO);
        let width = right - label_width - 10. - bar_x;
        let fitting = if load.strut.is_some() {
            "Strut"
        } else {
            "Fitting"
        };
        for (i, (name, ratio)) in [(fitting, load.fitting_ratio), ("Wall", load.wall_ratio)]
            .into_iter()
            .enumerate()
        {
            let row = y + 60. + i as f32 * 23.;
            g.txt(x, row, 13., WHITE, NORMAL, name);
            g.fill(rect(bar_x, row + 4., width, 9.), 0x32434cff);
            g.fill(
                rect(bar_x, row + 4., width * ratio.min(1.) as f32, 9.),
                color(ratio),
            );
            let percent = 100. * ratio;
            if percent >= 999_999.95 {
                g.right(
                    right,
                    row,
                    13.,
                    color(ratio),
                    MONO,
                    format_args!("{percent:.1e}% yield"),
                );
            } else {
                g.right(
                    right,
                    row,
                    13.,
                    color(ratio),
                    MONO,
                    format_args!("{percent:.1}% yield"),
                );
            }
        }
        g.fill(rect(x, y + 109., right - x, 1.), 0x394852ff);
        let (kn, direction) = load_path::force_kn(load);
        g.txt(
            x,
            y + 121.,
            14.,
            STEEL,
            MONO,
            format_args!("{kn:.2} kN{direction}"),
        );
        g.right(
            right,
            y + 121.,
            14.,
            STEEL,
            MONO,
            format_args!("{:.2} kN m", load.torque.len() * 0.001),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, test_input};
    use astral_explorers::flight::Flight;

    #[test]
    fn strut_inspector_shows_the_signed_axial_load_on_a_loop() {
        let mut e = Editor::default();
        e.replace(Craft::decode(include_str!("../../examples/struts.craft")).unwrap());
        e.show_loads();
        let panel = e.loads.insert(Preview::new(&e.craft));
        panel.focus = panel
            .loads
            .joints
            .iter()
            .position(|j| j.strut.is_some())
            .unwrap();
        let mut input = test_input();
        input.mx = 0.;
        for (force, expected) in [(-400_000., "400.00 kN push"), (400_000., "400.00 kN pull")] {
            let panel = e.loads.as_mut().unwrap();
            let load = &mut panel.loads.joints[panel.focus];
            load.force = load.normal * force;
            let mut frame = Frame::default();
            let mut g = Canvas::new(&mut frame, &input);
            e.draw(&mut g, 0.);
            let text = &g.f.texts[..g.text_count];
            assert!(
                text.iter()
                    .any(|t| t.text.starts_with("STRUT") && t.text.ends_with("LOOP"))
            );
            assert!(text.iter().any(|t| t.text == expected));
        }
    }

    #[test]
    fn overload_bars_stop_before_the_uncapped_percentages() {
        let mut e = Editor::default();
        e.show_loads();
        let panel = e.loads.insert(Preview::new(&e.craft));
        let load = &mut panel.loads.joints[panel.focus];
        load.fitting_ratio = 1.185;
        load.wall_ratio = 123.456;
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        e.draw(&mut g, 0.);
        for label in ["118.5% yield", "12345.6% yield"] {
            let text = g.f.texts.iter().find(|t| t.text == label).unwrap();
            let end =
                g.f.vertices
                    .iter()
                    .filter(|v| v.color == RED && (v.y - text.y - 4. * g.scale).abs() < 0.01)
                    .map(|v| v.x)
                    .max_by(f32::total_cmp)
                    .unwrap();
            assert!(end + 9. * g.scale <= text.x);
        }
    }

    #[test]
    fn welded_ignition_readout_matches_powered_flight_and_invalidates_on_edit() {
        let craft = Craft::decode(include_str!("../../examples/weld-yard.craft")).unwrap();
        let seams = craft
            .weld_sites()
            .into_iter()
            .filter(|s| !s.blocked)
            .map(|s| s.slots)
            .collect();
        let welded = craft.with_welds(seams).unwrap();
        let mut e = Editor::default();
        e.replace(welded);
        e.show_loads();
        let mut frame = Frame::default();
        let mut input = test_input();
        input.mx = 0.;
        e.draw(&mut Canvas::new(&mut frame, &input), 0.);
        let panel = e.loads.as_ref().unwrap();
        assert_eq!(panel.loads.joints.iter().filter(|l| l.weld).count(), 4);
        assert!(panel.loads.walls.is_empty());
        let seam = panel.loads.joints.iter().position(|l| l.weld).unwrap();
        let alternate = panel.loads.alternate_path(seam).unwrap().count();
        assert!(alternate >= 3);

        let mut f = Flight::try_new(&e.craft).unwrap();
        // Match the preview's free, non-rotating load case.
        f.orbit_test();
        f.set_sas(false);
        f.set_throttle(1.);
        f.step(0.001);
        assert_eq!(panel.loads.joints.len(), f.attachment_loads().len());
        assert_eq!(f.alternate_path(seam).unwrap().count(), alternate);
        for (a, b) in panel.loads.joints.iter().zip(f.attachment_loads()) {
            assert_eq!(a.slots, b.slots);
            assert!(
                (a.force - b.force).len() < 1e-5 && (a.torque - b.torque).len() < 1e-5,
                "{a:?} {b:?}"
            );
        }
        e.replace(craft);
        assert!(e.loads.is_none());
        e.draw(&mut Canvas::new(&mut frame, &input), 0.);
        let panel = e.loads.as_mut().unwrap();
        assert!(panel.loads.joints.iter().all(|l| !l.weld));
        assert!(panel.loads.alternate_path(0).is_none());
        assert_eq!(panel.loads.walls.len(), 4);
        panel.focus = panel.loads.joints.len();
        let mut frame = Frame::default();
        let mut g = Canvas::new(&mut frame, &input);
        e.draw(&mut g, 0.);
        let text = &g.f.texts[..g.text_count];
        assert_eq!(text.iter().filter(|t| t.text == "Gap").count(), 2);
        assert!(text.iter().any(|t| t.text == "NORMAL FORCE"));
    }
}
