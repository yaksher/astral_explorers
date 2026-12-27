//! Inspection belongs to the local view, including on a remote or paused ship.
use super::*;
use crate::spatial::Camera;
use flight::Flight;
#[path = "part_readings.rs"]
mod part_readings;
use part_readings::Readings;
#[path = "part_controls.rs"]
mod part_controls;
use part_controls::{Controls, Slider};

type Point = (f32, f32);
const WIDTH: f32 = 267.;
const HEADER: f32 = 32.;

#[derive(Default)]
pub(in crate::mission) struct Inspector {
    windows: Vec<Window>,
    press: Option<(Point, Option<usize>)>,
    drag: Option<(usize, Point)>,
    slider: Option<Slider>,
}

struct Window {
    id: usize,
    pinned: bool,
    bounds: Rect,
    data: Readings,
    controls: Controls,
    first: usize,
}

fn close(r: Rect) -> Rect {
    rect(r.right() - 29., r.y + 4., 24., 24.)
}
fn pin(r: Rect) -> Rect {
    rect(r.right() - 56., r.y + 4., 24., 24.)
}

fn fit(g: &Canvas, mut r: Rect) -> Rect {
    r.x = r.x.clamp(267., (g.w - 272. - r.w).max(267.));
    r.y = r.y.clamp(112., (g.h - 257. - r.h).max(112.));
    r
}

fn place(g: &Canvas, anchor: Point, height: f32, windows: &[Window]) -> Rect {
    let sign = if anchor.0 < g.w * 0.5 - 8. { -1. } else { 1. };
    let mut best = None;
    for side in [sign, -sign] {
        let x = anchor.0 + side * 95. - if side < 0. { WIDTH } else { 0. };
        for y in [anchor.1 - 54., 112., g.h - 257. - height] {
            let r = fit(g, rect(x, y, WIDTH, height));
            let mut penalty = if r.inset(-24.).has(anchor.0, anchor.1) {
                WIDTH * height
            } else {
                0.
            };
            for other in windows {
                let b = other.bounds.inset(-6.);
                let w = (r.right().min(b.right()) - r.x.max(b.x)).max(0.);
                let h = (r.bottom().min(b.bottom()) - r.y.max(b.y)).max(0.);
                penalty += w * h;
            }
            if penalty == 0. {
                return r;
            }
            if best.is_none_or(|(score, _)| score > penalty) {
                best = Some((penalty, r));
            }
        }
    }
    best.unwrap().1
}

impl Inspector {
    pub(in crate::mission) fn cancel_drag(&mut self) {
        self.press = None;
        self.drag = None;
        self.slider = None;
    }

    pub(in crate::mission) fn dismiss(&mut self) -> bool {
        self.cancel_drag();
        self.windows.pop().is_some()
    }

    pub(in crate::mission) fn captures(&self, g: &Canvas) -> bool {
        // Drags that started on the sky must continue crossing a window.
        self.drag.is_some()
            || self.slider.is_some()
            || (g.i.pressed || g.i.right_pressed || !(g.i.down || g.i.right_down))
                && self.windows.iter().any(|w| g.over(w.bounds))
    }

    fn interact(&mut self, g: &Canvas, cam: &Camera, f: &Flight, blocked: bool) {
        let cursor = (g.mx, g.my);
        if let Some((id, offset)) = self.drag {
            if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
                w.bounds.x = g.mx - offset.0;
                w.bounds.y = g.my - offset.1;
                w.bounds = fit(g, w.bounds);
            }
            if !g.i.down || g.i.released {
                self.drag = None;
            }
            return;
        }
        if g.i.pressed || g.i.right_pressed {
            self.press = None;
            if let Some(index) = self.windows.iter().rposition(|w| g.over(w.bounds)) {
                if g.i.pressed {
                    let mut w = self.windows.remove(index);
                    let r = w.bounds;
                    if g.over(close(r)) {
                        return;
                    }
                    if g.over(pin(r)) {
                        w.pinned = !w.pinned;
                        if !w.pinned {
                            self.windows.retain(|other| other.pinned);
                        }
                    } else if g.my < r.y + HEADER && g.i.down {
                        self.drag = Some((w.id, (g.mx - r.x, g.my - r.y)));
                    }
                    self.windows.push(w);
                }
                return;
            }
            if blocked {
                return;
            }
            if g.i.right_pressed {
                let id = cam.pick_flight(g, f).and_then(|i| f.part_id(i));
                self.press = Some((cursor, id));
            } else {
                self.windows.retain(|w| w.pinned);
            }
        }
        // Use the part under the initial press, even if the ship has moved.
        // AppKit may deliver press and release on the same rendered frame.
        if let Some((start, id)) = self.press {
            if (g.mx - start.0).hypot(g.my - start.1) > 5. || g.i.down {
                self.press = None;
            } else if !g.i.right_down {
                self.press = None;
                let toggle = self.windows.iter().any(|w| Some(w.id) == id && !w.pinned);
                self.windows.retain(|w| w.pinned);
                if let Some(id) = id
                    && !toggle
                {
                    if let Some(i) = self.windows.iter().position(|w| w.id == id) {
                        let w = self.windows.remove(i);
                        self.windows.push(w);
                    } else {
                        self.windows.push(Window {
                            id,
                            pinned: false,
                            data: Readings::default(),
                            controls: Controls::default(),
                            first: 0,
                            bounds: rect(start.0, start.1, 0., 0.),
                        });
                    }
                }
            }
        }
    }

    pub(in crate::mission) fn draw(
        &mut self,
        g: &mut Canvas,
        cam: &Camera,
        f: &Flight,
        blocked: bool,
        enabled: bool,
        lan: bool,
    ) -> Option<Command> {
        let command = self.input(g, enabled);
        self.interact(g, cam, f, blocked);
        if self.windows.is_empty() {
            return None;
        }
        // A structural failure can compact slots without changing the stage.
        let mut slots = std::collections::HashMap::new();
        for i in 0..f.display_group().instances.len() {
            if let Some(id) = f.part_id(i) {
                slots.insert(id, i);
            }
        }
        self.windows.retain(|w| slots.contains_key(&w.id));
        let active = self
            .windows
            .iter()
            .rposition(|w| g.over(w.bounds))
            .or(self.windows.len().checked_sub(1));
        for i in 0..self.windows.len() {
            let (other, rest) = self.windows.split_at_mut(i);
            let w = &mut rest[0];
            let slot = slots[&w.id];
            w.data.refresh(f, slot);
            w.controls.refresh(f, slot, enabled, lan);
            let height = w.full_height().min((g.h - 369.).max(300.));
            let anchor = cam.part_anchor(f, slot);
            if w.bounds.w == 0. {
                w.bounds = place(g, anchor.unwrap_or((w.bounds.x, w.bounds.y)), height, other);
            } else {
                w.bounds.h = height;
                w.bounds = fit(g, w.bounds);
            }
            w.first = w.first.min(w.last_start());
            let hot = active == Some(i);
            if hot {
                g.f.scene[70] = (slot + 1) as f32;
            }
            if let Some(p) = anchor
                && rect(0., 0., g.w, g.h).has(p.0, p.1)
            {
                w.leader(g, p, hot);
            }
        }
        // Lay the cards over all the leader lines, including those of
        // windows which have just been brought to the front.
        for (i, w) in self.windows.iter().enumerate() {
            w.draw(g, active == Some(i));
        }
        command
    }
}

impl part_readings::Row {
    fn height(&self) -> f32 {
        if self.bar.is_some() { 32. } else { 23. }
    }
}

impl Window {
    fn full_height(&self) -> f32 {
        68. + self.controls.height() + self.data.rows.iter().map(|row| row.height()).sum::<f32>()
    }

    fn overflow(&self) -> bool {
        self.full_height() > self.bounds.h
    }

    fn page_keys(&self) -> [Rect; 2] {
        let r = self.bounds;
        [r.x + 9., r.right() - 46.].map(|x| rect(x, r.bottom() - 30., 37., 24.))
    }

    fn capacity(&self, rows: impl Iterator<Item = f32>) -> usize {
        let mut room = self.bounds.h - 68. - self.controls.height() - 30.;
        rows.take_while(|height| {
            room -= height;
            room >= 0.
        })
        .count()
    }

    fn visible(&self) -> usize {
        if !self.overflow() {
            return self.data.rows.len();
        }
        self.capacity(self.data.rows.iter().skip(self.first).map(|r| r.height()))
    }

    fn last_start(&self) -> usize {
        if !self.overflow() {
            return 0;
        }
        self.data.rows.len() - self.capacity(self.data.rows.iter().rev().map(|r| r.height()))
    }

    fn leader(&self, g: &mut Canvas, p: Point, hot: bool) {
        let r = self.bounds;
        if r.has(p.0, p.1) {
            return;
        }
        let q = (
            p.0.clamp(r.x, r.right()),
            p.1.clamp(r.y + 6., r.bottom() - 6.),
        );
        let ink = if hot { AMBER } else { SILVER };
        g.line(p, q, 3., alpha(NIGHT, 175));
        g.line(p, q, 1.25, alpha(ink, 212));
        g.circle(p.0, p.1, 4., NIGHT);
        g.circle(p.0, p.1, 2.4, ink);
    }

    fn draw(&self, g: &mut Canvas, hot: bool) {
        let data = &self.data;
        let r = self.bounds;
        // Metal batches glyphs after all the panel geometry. A label from a
        // covered card would otherwise show through the foreground card.
        for t in &mut g.f.texts[..g.text_count] {
            if t.y < r.bottom() * g.scale
                && t.y + t.size > r.y * g.scale
                && t.x < r.right() * g.scale
                && t.x + crate::platform::measure(&t.text, t.size, t.font) > r.x * g.scale
            {
                t.text.clear();
            }
        }
        let (x, right) = (r.x + 13., r.right() - 13.);
        g.rounded(r, 5., 0x20272df7);
        let top = rect(r.x, r.y, r.w, HEADER);
        let color = if hot { 0xc37d19ff } else { 0x6a563aff };
        bevel(g, top, 4., mix(color, WHITE, 0.12), mix(color, NIGHT, 0.2));
        let mut size = 15.;
        while size > 10. && crate::platform::measure(data.title, size, BOLD) > pin(r).x - x - 4. {
            size -= 1.;
        }
        g.txt(
            x,
            r.y + (HEADER - size) * 0.5 - 2.,
            size,
            WHITE,
            BOLD,
            data.title,
        );
        for button in [pin(r), close(r)] {
            let hover = g.over(button);
            g.rounded(button, 3., if hover { 0x111921dd } else { 0x11192188 });
        }
        let (cx, cy) = (pin(r).cx(), pin(r).cy());
        let ink = if self.pinned { GOLD } else { WHITE };
        let point = |x: f32, y: f32| {
            if self.pinned {
                (cx + x, cy + y)
            } else {
                (cx + 0.8 * x - 0.6 * y, cy + 0.6 * x + 0.8 * y)
            }
        };
        g.line(point(-4., -6.), point(4., -6.), 2., ink);
        g.quad(
            [
                point(-2., -5.),
                point(2., -5.),
                point(3., 0.),
                point(-3., 0.),
            ],
            [ink; 4],
        );
        g.line(point(-5., 1.), point(5., 1.), 2., ink);
        g.line(point(0., 1.), point(0., 7.), 1.5, ink);
        for side in [-1., 1.] {
            let (x, y) = (close(r).cx(), close(r).cy());
            g.line((x - 4., y - 4. * side), (x + 4., y + 4. * side), 1.8, WHITE);
        }
        let mut y = r.y + HEADER;
        well(g, rect(r.x + 5., y + 4., r.w - 10., 23.));
        lamp(g, x + 4., y + 15., data.ink);
        g.txt(x + 15., y + 9., 11., data.ink, BOLD, data.state);
        g.right(
            right,
            y + 8.,
            12.,
            SILVER,
            MONO,
            format_args!("PART {:02}", self.id + 1),
        );
        self.controls.draw(g, r, hot);
        y += 30. + self.controls.height();
        if self.overflow() {
            let [up, down] = self.page_keys();
            key(g, up, "<", false);
            key(g, down, ">", false);
            g.center(
                r.cx(),
                up.y + 5.,
                11.,
                SILVER,
                MONO,
                format_args!(
                    "Readings {}-{} / {}",
                    self.first + 1,
                    self.first + self.visible(),
                    data.rows.len()
                ),
            );
        }
        for row in data.rows.iter().skip(self.first).take(self.visible()) {
            g.txt(x, y + 4., 12., SILVER, NORMAL, row.label);
            let size = if row.value.len() > 16 { 12. } else { 13. };
            g.right(right, y + 3., size, row.color, MONO, &row.value);
            if let Some(t) = row.bar {
                let bar = rect(x, y + 21., right - x, 6.);
                g.fill(bar, NIGHT);
                g.gradient(
                    rect(bar.x, bar.y, bar.w * t, bar.h),
                    row.color,
                    mix(row.color, NIGHT, 0.35),
                );
                y += 9.;
            }
            y += 23.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};

    fn render(m: &mut Mission, mut input: Input) -> Frame {
        let mut out = Frame::default();
        input.dt = 0.;
        let mut g = Canvas::new(&mut out, &input);
        m.draw(&mut g, 0., &mut None, &mut Default::default());
        g.f.active_labels = g.text_count;
        out
    }

    fn inspect(m: &Mission, slot: usize) -> Input {
        let f = &m.run.sim;
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        let area = rect(0., 77., g.w, g.h - 330.);
        let (cam, _) =
            crate::spatial::pilot_scene(&mut g, area, &mut m.camera.clone(), f.display_group(), f);
        (g.mx, g.my) = cam.part_anchor(f, slot).unwrap();
        assert_eq!(cam.pick_flight(&g, f), Some(slot));
        Input {
            mx: g.mx * g.scale,
            my: g.my * g.scale,
            right_pressed: true,
            ..input
        }
    }

    fn press(r: Rect) -> Input {
        Input {
            mx: r.cx(),
            my: r.cy(),
            pressed: true,
            down: true,
            ..test_input()
        }
    }

    fn has(frame: &Frame, label: &str) -> bool {
        frame.texts[..frame.active_labels]
            .iter()
            .any(|t| t.text == label)
    }

    #[test]
    fn inspector_thrust_slider_captures_drag_and_engine_button_launches() {
        let mut editor = Editor::default();
        editor.replace(astral_explorers::craft::Craft::decode("KSP7 0 AaBaDa").unwrap());
        let mut m = Mission::new(&editor).unwrap();
        let click = inspect(&m, 2);
        let frame = render(&mut m, click);
        let bounds = m.hud.parts.windows[0].bounds;
        let press_row = |label: &str| {
            let text = frame.texts[..frame.active_labels]
                .iter()
                .find(|text| text.text == label)
                .unwrap();
            press(rect(bounds.x, text.y, bounds.w, text.size))
        };
        let mut drag = press_row("Thrust limit");
        render(&mut m, drag.clone());
        let limit = m.run.sim.part_supply(2).unwrap().limiter;
        assert!(limit > 0. && limit < 1.);
        drag.pressed = false;
        drag.mx = bounds.x - 20.;
        render(&mut m, drag.clone());
        assert_eq!(m.run.sim.part_supply(2).unwrap().limiter, 0.);
        drag.mx = bounds.right() + 20.;
        drag.down = false;
        drag.released = true;
        render(&mut m, drag);
        assert_eq!(m.run.sim.part_supply(2).unwrap().limiter, 1.);
        assert!(m.hud.parts.slider.is_none());
        assert_eq!(m.run.sim.status, Status::Pad);
        render(&mut m, press_row("Activate engine"));
        assert_eq!(m.run.sim.status, Status::Flying);
        assert!(m.run.sim.part_supply(2).unwrap().enabled);
    }

    #[test]
    fn ion_drive_inspector_shows_xenon_power_and_vacuum_limit() {
        use crate::editor::Departure;
        use astral_explorers::craft::{Craft, Part};
        let mut craft = Craft::empty();
        craft.insert(Part::FriendshipCommand, 0).unwrap();
        craft.insert(Part::NSTAR, 1).unwrap();
        let mut editor = Editor::default();
        editor.replace(craft);

        for (departure, state, thrust, power, flow) in [
            (
                Departure::Orbit(flight::Body::Earth),
                "FIRING",
                "46.0 mN",
                "1.25 / 2.50 kW",
                "1.513 mg/s",
            ),
            (
                Departure::Pad,
                "VACUUM ONLY",
                "0.0 mN",
                "0.00 / 2.50 kW",
                "0.000 mg/s",
            ),
        ] {
            let mut m = Mission::depart(&editor, departure, false).unwrap();
            m.run.sim.set_throttle(0.5);
            m.advance(1. / 60.);
            // The assembled pod now fills the default frame. Extreme zoom
            // places the heat shield between the camera and the grid.
            m.camera.set_view("free", 1.).unwrap();
            let click = inspect(&m, 1);
            let frame = render(&mut m, click);
            let rows = &m.hud.parts.windows.last().unwrap().data.rows;
            for (label, value) in [
                ("Thrust", thrust),
                ("Input power", power),
                ("Xenon flow", flow),
                ("Xenon", "81.5 / 81.5 kg"),
                ("Specific impulse", "3100.0 s"),
            ] {
                assert_eq!(rows.iter().find(|r| r.label == label).unwrap().value, value);
                assert!(has(&frame, label) && has(&frame, value));
            }
            assert!(has(&frame, state));
            for label in [
                "Engine",
                "Fuel flow",
                "Flow priority",
                "Liquid fuel",
                "Oxidizer",
                "Solid fuel",
                "RCS",
            ] {
                assert!(!rows.iter().any(|r| r.label == label || r.value == label));
            }
        }
    }

    #[test]
    fn part_readout_tracks_the_selected_hinge_and_omits_it_on_fixed_fins() {
        let mut f = Flight::try_new(&astral_explorers::craft::Craft::default()).unwrap();
        f.orbit_test();
        f.set_sas(false);
        let mut data = Readings::default();
        for pitch in [-1., 1.] {
            f.steer(pitch, 0., 0.);
            f.step(3. / 60.);
            for c in f.control_surfaces() {
                assert!(c.angle.abs() > 0.01);
                data.refresh(&f, c.slot);
                let angle = data.rows.iter().find(|r| r.label == "Deflection").unwrap();
                assert_eq!(angle.value, format!("{:+.1} deg", c.angle.to_degrees()));
            }
        }
        let fixed = f
            .display_group()
            .instances
            .iter()
            .position(|v| v.wing.is_some_and(|w| !w.movable()))
            .unwrap();
        data.refresh(&f, fixed);
        assert!(data.rows.iter().any(|r| r.label == "Panel area"));
        assert!(
            data.rows
                .iter()
                .all(|r| !matches!(r.label, "Deflection" | "Target" | "Hinge"))
        );
    }

    fn check_instrument_rows(window: &mut Window, expected: [(&str, &str); 2]) {
        use crate::{platform::measure, ui_scale::UiScale};
        let input = test_input();
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut frame = Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            window.draw(&mut g, true);
            let texts = &g.f.texts[..g.text_count];
            for (label, value) in expected {
                let key = texts.iter().find(|t| t.text == label).unwrap();
                let text = texts
                    .iter()
                    .find(|t| t.text == value && (t.y - key.y).abs() <= 2. * g.scale)
                    .unwrap();
                assert!(key.x + measure(&key.text, key.size, key.font) < text.x);
                assert!(
                    text.x + measure(&text.text, text.size, text.font)
                        <= window.bounds.right() * g.scale
                );
            }
        }
    }

    #[test]
    fn part_readout_shows_travel_to_the_last_panel_target() {
        let mut f = Flight::try_new(&astral_explorers::craft::Craft::default()).unwrap();
        f.orbit_test();
        f.set_sas(false);
        // At a quarter tick the hinge can travel only 1.5 degrees.
        f.steer(-1., -1., -1.);
        f.step(1. / 240.);
        let slot = f
            .control_surfaces()
            .find(|c| {
                f.panel_target(c.slot)
                    .is_some_and(|t| (t - c.angle).abs() > 0.01)
            })
            .expect("one of the moving panels should still be turning")
            .slot;
        let mut window = Window {
            id: slot,
            pinned: false,
            bounds: rect(450., 120., WIDTH, 500.),
            data: Readings::default(),
            controls: Controls::default(),
            first: 0,
        };
        let check = |window: &mut Window, f: &Flight, settled| {
            let panel = f.control_surfaces().find(|c| c.slot == slot).unwrap();
            let target = f.panel_target(slot).unwrap();
            let remaining = (target - panel.angle).abs().to_degrees();
            assert_eq!(remaining < 1e-6, settled);
            let target_text = format!("{:+.1} deg", target.to_degrees());
            let hinge_text = if settled {
                "At target".to_owned()
            } else {
                assert!(remaining >= 0.1);
                format!("{remaining:.1} deg left")
            };
            window.data.refresh(f, slot);
            let row = window
                .data
                .rows
                .iter()
                .find(|r| r.label == "Hinge")
                .unwrap();
            assert_eq!(row.value, hinge_text);
            assert_eq!(row.color, if settled { MINT } else { AMBER });
            assert_eq!(
                window
                    .data
                    .rows
                    .iter()
                    .find(|r| r.label == "Target")
                    .unwrap()
                    .value,
                target_text
            );
            check_instrument_rows(window, [("Target", &target_text), ("Hinge", &hinge_text)]);
        };
        check(&mut window, &f, false);
        for _ in 0..12 {
            f.step(1. / 60.);
        }
        check(&mut window, &f, true);
    }

    #[test]
    fn gimbal_readout_follows_target_reversal_selection_and_stage() {
        let mut f = Flight::try_new(&astral_explorers::craft::Craft::default()).unwrap();
        f.orbit_test();
        f.set_sas(false);
        f.set_throttle(1.);
        f.steer(1., 0., 0.);
        for _ in 0..12 {
            f.step(1. / 60.);
        }
        let slot = (0..f.display_group().instances.len())
            .find(|&i| f.gimbal_reading(i).is_some_and(|r| r.target > 0.01))
            .unwrap();
        let tank = f
            .display_group()
            .instances
            .iter()
            .position(|v| v.part.tank())
            .unwrap();
        let mut window = Window {
            id: slot,
            pinned: false,
            bounds: rect(300., 110., WIDTH, 530.),
            data: Readings::default(),
            controls: Controls::default(),
            first: 0,
        };
        let check = |window: &mut Window, f: &Flight, left: &str, tilt: &str, ink| {
            window.data.refresh(f, slot);
            let rows = &window.data.rows;
            let state = rows.iter().find(|row| row.label == "Gimbal").unwrap();
            assert_eq!(state.color, ink);
            assert_eq!(state.value, left);
            check_instrument_rows(window, [("Gimbal", left), ("Tilt / target", tilt)]);
        };
        check(&mut window, &f, "At target", "5.0 / 5.0 deg", MINT);
        f.steer(-1., 0., 0.);
        f.step(1. / 60.);
        check(&mut window, &f, "8.0 deg left", "3.0 / 5.0 deg", AMBER);
        let absent = |data: &mut Readings, f: &Flight, slot| {
            data.refresh(f, slot);
            assert!(
                data.rows
                    .iter()
                    .all(|r| !matches!(r.label, "Gimbal" | "Tilt / target"))
            );
        };
        absent(&mut window.data, &f, tank);
        check(&mut window, &f, "8.0 deg left", "3.0 / 5.0 deg", AMBER);
        assert!(f.stage());
        for i in 0..f.display_group().instances.len() {
            absent(&mut window.data, &f, i);
        }
    }

    #[test]
    fn click_opens_on_release_and_updates_during_burn_but_drag_orbits() {
        let mut m = Mission::new(&Editor::default()).unwrap();
        let click = inspect(&m, 9);
        let mut held = Input {
            right_down: true,
            ..click.clone()
        };
        let before = render(&mut m, held.clone());
        assert!(m.hud.parts.windows.is_empty());
        held.mx += 60.;
        held.right_pressed = false;
        let after = render(&mut m, held);
        assert_ne!(before.scene[23..26], after.scene[23..26]);
        let release = Input {
            right_pressed: false,
            ..click
        };
        render(&mut m, release);
        assert!(m.hud.parts.windows.is_empty());

        let mut m = Mission::new(&Editor::default()).unwrap();
        let click = inspect(&m, 9);
        render(
            &mut m,
            Input {
                right_down: true,
                ..click.clone()
            },
        );
        let pad = render(
            &mut m,
            Input {
                right_pressed: false,
                ..click
            },
        );
        assert!(has(&pad, "Solid fuel") && has(&pad, "6150.0 / 6150 kg"));
        assert_eq!(pad.scene[70], 10.);
        m.run.sim.launch();
        m.advance(1.);
        let flying = render(&mut m, test_input());
        assert!(has(&flying, "FIRING") && !has(&flying, "6150.0 / 6150 kg"));
        assert_eq!(flying.scene[70], 10.);
        let mut escape = test_input();
        escape.hits[27] = 1;
        render(&mut m, escape);
        assert!(m.hud.parts.windows.is_empty() && !m.menu);
    }

    #[test]
    fn pinned_comparisons_follow_hardware_and_close_on_separation() {
        let mut editor = Editor::default();
        editor.replace(
            astral_explorers::craft::Craft::default()
                .assign_stage(8, 2)
                .unwrap(),
        );
        let mut m = Mission::new(&editor).unwrap();
        for slot in [9, 0] {
            let click = inspect(&m, slot);
            render(&mut m, click);
            let r = m.hud.parts.windows.last().unwrap().bounds;
            render(&mut m, press(pin(r)));
            assert!(m.hud.parts.windows.last().unwrap().pinned);
        }
        assert_eq!(m.hud.parts.windows.len(), 2);
        let r = m.hud.parts.windows[1].bounds;
        let underneath = m.hud.parts.windows[0].bounds;
        m.hud.parts.windows[0].bounds = r;
        let overlapped = render(&mut m, test_input());
        assert!(has(&overlapped, "Crew") && !has(&overlapped, "Thrust"));
        m.hud.parts.windows[0].bounds = underneath;
        let mut drag = press(rect(r.x, r.y, 100., HEADER));
        let before = render(&mut m, drag.clone());
        drag.pressed = false;
        drag.my += 25.;
        let after = render(&mut m, drag);
        assert_eq!(before.scene[23..26], after.scene[23..26]);
        assert_eq!(m.hud.parts.windows[1].bounds.y, r.y + 25.);
        m.run.sim.launch();
        let frame = render(&mut m, test_input());
        assert_eq!(m.hud.parts.windows.len(), 1);
        assert!(has(&frame, "Crew") && !has(&frame, "Solid fuel"));
        assert_eq!(frame.scene[70], 1.);
        let button = close(m.hud.parts.windows[0].bounds);
        render(&mut m, press(button));
        assert!(m.hud.parts.windows.is_empty());
    }
}
