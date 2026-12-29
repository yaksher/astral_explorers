//! The wheel and snap button sit outside the catalog's discard area.
//! Read them before projecting a held part, draw them over the bottom rail.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const STRIP: [(&str, u8, Tool); 3] = [
    ("Place", b'B', Tool::Place),
    ("Translate", b'T', Tool::Translate),
    ("Rotate", b'G', Tool::Rotate),
];

fn button(i: usize) -> Rect {
    rect(LEFT + 9. + 55. * i as f32, TOP + 6., 52., 44.)
}

fn mode_button() -> Rect {
    rect(Tools::strut_button().right() + 7., button(0).y, 97., 44.)
}

fn wheel(h: f32) -> Rect {
    rect(5., h - DIAL_HEIGHT + 4., LEFT * 0.52 - 5., DIAL_HEIGHT - 8.)
}

fn symmetry_kind(h: f32) -> Rect {
    let r = wheel(h);
    rect(r.x + 3., r.bottom() - 23., r.w - 6., 22.)
}

fn snap(h: f32) -> Rect {
    let r = wheel(h);
    rect(r.right(), r.y, LEFT - r.right() - 5., r.h)
}

impl Tools {
    pub(in crate::editor) fn bounds() -> Rect {
        rect(LEFT, TOP, mode_button().right() + 9. - LEFT, 57.)
    }

    pub(in crate::editor) fn weld_button() -> Rect {
        button(3)
    }

    pub(in crate::editor) fn strut_button() -> Rect {
        button(4)
    }

    fn cycle(&mut self, reverse: bool) {
        if self.mirror {
            self.copies = 3 - self.copies;
            return;
        }
        let n = SYMMETRY.len();
        let i = SYMMETRY.iter().position(|&v| v == self.copies).unwrap();
        self.copies = SYMMETRY[(i + if reverse { n - 1 } else { 1 }) % n];
    }

    pub(in crate::editor) fn input(&mut self, g: &Canvas, allow_switch: bool) {
        if allow_switch {
            for (i, (_, shortcut, tool)) in STRIP.iter().enumerate() {
                if g.clicked(button(i)) || g.hit(*shortcut) {
                    self.tool = *tool;
                }
            }
        }
        if g.clicked(snap(g.h)) || (g.hit(b'F') && !find_shortcut(g)) {
            self.snap = !self.snap;
        }
        let switch_mode =
            g.clicked(mode_button()) || (g.hit(b'R') && g.i.hits[crate::platform::ALT_R] == 0);
        if self.tool != Tool::Place {
            if allow_switch && switch_mode {
                self.axes = match self.axes {
                    gizmo::Axes::Relative => gizmo::Axes::Absolute,
                    gizmo::Axes::Absolute => gizmo::Axes::Relative,
                };
            }
            return;
        }
        if g.i.hits[crate::platform::ALT_A] != 0 {
            self.mode = Mode::Nodes;
        } else if g.i.hits[crate::platform::ALT_R] != 0 {
            self.mode = Mode::Surface;
        } else if switch_mode {
            self.mode = match self.mode {
                Mode::Auto => Mode::Nodes,
                Mode::Nodes => Mode::Surface,
                Mode::Surface => Mode::Auto,
            };
        }
        let dial = wheel(g.h);
        if g.clicked(symmetry_kind(g.h)) || g.hit(9) {
            if !self.mirror {
                self.radial_count = self.copies;
                self.copies = 2;
            } else {
                self.copies = self.radial_count;
            }
            self.mirror = !self.mirror;
            return;
        }
        let back = g.over(dial) && g.i.right_pressed;
        if g.hit(b'X') || g.clicked(dial) || back {
            self.cycle(back || g.i.keys[crate::platform::SHIFT] != 0);
        }
    }

    pub(in crate::editor) fn draw(&self, g: &mut Canvas, craft: &Craft) {
        let r = Self::bounds();
        panel(g, r);
        for (i, (label, shortcut, tool)) in STRIP
            .into_iter()
            .chain([("Weld", b'V', Tool::Place), ("Strut", b'L', Tool::Place)])
            .enumerate()
        {
            let b = button(i);
            let active = i < STRIP.len() && self.tool == tool;
            key(g, b, "", active);
            let c = if g.over(b) {
                GOLD
            } else if active {
                MINT
            } else {
                WHITE
            };
            tool_icon(g, i, b.cx(), b.y + 15., c);
            g.center(b.cx(), b.y + 28., 10., c, BOLD, label);
            let count = match i {
                3 => Some(craft.welds().len()),
                4 => Some(craft.struts().len()),
                _ => None,
            };
            if count.is_some_and(|n| n > 0) {
                lamp(g, b.right() - 7., b.y + 7., MINT);
            }
            if g.over(b) {
                let tip = rect(r.x + 8., r.bottom() + 3., 143., 25.);
                well(g, tip);
                if let Some(n) = count {
                    g.center(
                        tip.cx(),
                        tip.y + 5.,
                        12.,
                        WHITE,
                        BOLD,
                        format_args!("{}  {label}s   {n}", shortcut as char),
                    );
                } else {
                    g.center(
                        tip.cx(),
                        tip.y + 5.,
                        12.,
                        WHITE,
                        BOLD,
                        format_args!("{}   {label}", shortcut as char),
                    );
                }
            }
        }
        let b = mode_button();
        if self.tool == Tool::Place {
            let label = match self.mode {
                _ if free_face(g) => "Free face",
                Mode::Auto => "Auto",
                Mode::Nodes => "Axial",
                Mode::Surface => "Radial",
            };
            key(g, b, "", self.mode != Mode::Auto);
            g.center(b.cx(), b.y + 6., 10., STEEL, BOLD, "R   ATTACH");
            g.center(b.cx(), b.y + 19., 15., WHITE, BOLD, label);
            if g.over(b) {
                let hint = rect(b.right() - 260., b.bottom() + 5., 260., 24.);
                well(g, hint);
                g.center(
                    hint.cx(),
                    hint.y + 5.,
                    12.,
                    WHITE,
                    BOLD,
                    if cfg!(target_os = "macos") {
                        "Option+A  Axial    Option+R  Radial"
                    } else {
                        "Alt+A  Axial     Alt+R  Radial"
                    },
                );
            }
        } else {
            let label = match self.axes {
                gizmo::Axes::Relative => "Relative",
                gizmo::Axes::Absolute => "Absolute",
            };
            key(g, b, "", self.axes == gizmo::Axes::Absolute);
            g.center(b.cx(), b.y + 6., 10., STEEL, BOLD, "R   AXES");
            g.center(b.cx(), b.y + 19., 15., WHITE, BOLD, label);
        }
        self.dials(g);
    }

    fn dials(&self, g: &mut Canvas) {
        let dial = wheel(g.h);
        let step = snap(g.h);
        let base = rect(0., dial.y - 4., LEFT, g.h - dial.y + 4.);
        g.gradient(base, 0x414950ff, 0x242a2eff);
        g.fill(rect(0., base.y, LEFT, 2.), BLACK);
        g.fill(rect(0., base.y + 2., LEFT, 1.), 0x717b83ff);
        for x in [7., LEFT - 7.] {
            screw(g, x, base.y + 9.);
            screw(g, x, g.h - 7.);
        }

        let y = dial.y + 35.;
        let place = self.tool == Tool::Place;
        let lit = place && g.over(dial);
        let x = dial.cx();
        socket(g, x, y, 33., lit);
        let color = if lit {
            0xffed87ff
        } else if place {
            0xffca3aff
        } else {
            0x887c55ff
        };
        g.circle(x, y + 1., 24., mix(color, BLACK, 0.36));
        g.circle(x, y - 1., 24., color);
        if self.mirror && self.copies > 1 {
            g.line((x, y - 23.), (x, y + 23.), 1.6, BLACK);
            for sign in [-1., 1.] {
                g.triangle(
                    (x + sign * 5., y - 12.),
                    (x + sign * 18., y + 7.),
                    (x + sign * 5., y + 3.),
                    BLACK,
                );
            }
        } else if self.copies > 1 {
            for n in 0..self.copies {
                let a = TAU * n as f32 / self.copies as f32 - FRAC_PI_2;
                g.line((x, y), (x + a.cos() * 25., y + a.sin() * 25.), 2.8, BLACK);
            }
        }
        let tag = rect(x + 14., y + 12., 31., 20.);
        bevel(g, tag, 3., BLACK, 0x182023ff);
        g.center(
            tag.cx(),
            tag.y + 1.,
            14.,
            color,
            MONO,
            format_args!("{}x", self.copies),
        );
        let kind = symmetry_kind(g.h);
        key(g, kind, "", self.mirror);
        g.center(
            x,
            kind.y + 3.,
            12.,
            if lit { GOLD } else { WHITE },
            BOLD,
            if self.mirror { "Mirror" } else { "Radial" },
        );

        let x = step.cx();
        socket(g, x, y, 26., g.over(step));
        let c = if g.over(step) { 0xffed87ff } else { GOLD };
        if self.snap {
            let point = |i: i32| {
                let a = PI * i as f32 / 3.;
                (x + a.cos() * 16., y + a.sin() * 16.)
            };
            for i in 0..6 {
                g.line(point(i), point(i + 1), 3., c);
            }
        } else {
            g.ring(x, y, 15., 2.5, STEEL);
        }
        g.circle(x, y, 5., c);
        let label = match (self.snap, self.tool) {
            (false, _) => "F  Free",
            (true, Tool::Translate) => "F  10 cm",
            _ => "F  15 deg",
        };
        g.center(
            x,
            step.bottom() - 19.,
            12.,
            if g.over(step) { GOLD } else { WHITE },
            BOLD,
            label,
        );
    }

    pub(in crate::editor) fn hint(&self, g: &Canvas) -> Option<(&'static str, &'static str)> {
        if g.over(mode_button()) && self.tool == Tool::Place {
            return Some(("Opt / Alt  Free face", "Ctrl-click  Lift one"));
        }
        if g.over(symmetry_kind(g.h)) {
            return Some(("Switch mirror / radial", "Tab to switch"));
        }
        if g.over(wheel(g.h)) {
            return Some(if self.tool == Tool::Place {
                ("Click or X to cycle", "RMB or Shift+X back")
            } else {
                ("B  Place", "to change symmetry")
            });
        }
        if g.over(snap(g.h)) {
            return Some(("F  Toggle snap", "Angle and position"));
        }
        match self.tool {
            Tool::Translate => Some(("Drag an axis to move", "Shift for 1 cm")),
            Tool::Rotate => Some(("Drag ring or QWEASD", "Shift for 1 deg")),
            Tool::Place => None,
        }
    }
}

fn socket(g: &mut Canvas, x: f32, y: f32, r: f32, hot: bool) {
    g.circle(x, y + 1., r + 1., BLACK);
    g.circle(x, y, r, 0x555f66ff);
    g.arc(
        (x, y),
        r - 1.,
        PI,
        TAU,
        2.,
        if hot { GOLD } else { 0x909ba2ff },
    );
    g.circle(x, y + 1., r - 4., BLACK);
    g.arc((x, y + 1.), r - 4., 0., PI, 1.5, 0x76828bff);
}

fn tool_icon(g: &mut Canvas, i: usize, x: f32, y: f32, c: Color) {
    match i {
        0 => {
            g.triangle((x - 7., y - 10.), (x - 4., y + 7.), (x + 7., y - 1.), c);
            g.line((x, y), (x + 6., y + 9.), 3.5, c);
        }
        1 => {
            for (u, v) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                let p = |a: f32, b: f32| (x + u * a - v * b, y + v * a + u * b);
                g.line((x, y), p(7., 0.), 2., c);
                g.triangle(p(11., 0.), p(6., 3.5), p(6., -3.5), c);
            }
        }
        2 => {
            g.arc((x, y), 8., -1.4, 3.8, 2.3, c);
            g.triangle((x - 1., y - 2.), (x - 9., y - 4.), (x - 4., y - 10.), c);
            g.circle(x, y, 2., c);
        }
        3 => {
            for sign in [-1., 1.] {
                g.fill(rect(x + sign * 7. - 3., y - 7., 6., 15.), c);
            }
            for n in -1..=1 {
                let t = y + 5. * n as f32;
                g.line((x - 2., t + 1.), (x + 2., t - 1.), 2., GOLD);
            }
        }
        _ => strut::icon(g, x, y, c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, SHIFT, test_input};
    use crate::ui_scale::UiScale;

    #[test]
    fn attach_hint_names_both_native_shortcuts_at_each_ui_limit() {
        let modifier = if cfg!(target_os = "macos") {
            "Option"
        } else {
            "Alt"
        };
        for scale in [UiScale::MIN, UiScale::MAX] {
            let button = mode_button();
            let input = crate::platform::Input {
                mx: button.cx() * scale.factor(),
                my: button.cy() * scale.factor(),
                ..test_input()
            };
            let mut frame = Frame::default();
            let mut canvas = Canvas::scaled(&mut frame, &input, scale);
            Tools::default().draw(&mut canvas, &Craft::empty());
            let axial = format!("{modifier}+A");
            let radial = format!("{modifier}+R");
            assert!(
                canvas.f.texts[..canvas.text_count]
                    .iter()
                    .any(|t| t.text.contains(&axial) && t.text.contains(&radial))
            );
        }
    }

    #[test]
    fn modifier_edges_select_modes_after_option_is_released() {
        let mut tools = Tools::default();
        let mut frame = Frame::default();
        for (key, edge, expected) in [
            (b'R', crate::platform::ALT_R, Mode::Surface),
            (b'A', crate::platform::ALT_A, Mode::Nodes),
            (b'A', crate::platform::ALT_A, Mode::Nodes),
        ] {
            let mut input = test_input();
            input.hits[key as usize] = 1;
            input.hits[edge] = 1;
            tools.input(&Canvas::new(&mut frame, &input), false);
            assert!(tools.mode == expected);
        }
    }

    #[test]
    fn shortcuts_leave_transform_axes_and_ordinary_rotation_alone() {
        let mut frame = Frame::default();
        let mut tools = Tools {
            tool: Tool::Rotate,
            ..Tools::default()
        };
        let axes = tools.axes;
        let mut input = test_input();
        input.hits[b'A' as usize] = 1;
        input.hits[b'R' as usize] = 1;
        input.hits[crate::platform::ALT_A] = 1;
        input.hits[crate::platform::ALT_R] = 1;
        let canvas = Canvas::new(&mut frame, &input);
        tools.input(&canvas, true);
        assert_eq!(tools.axes, axes);
        assert_eq!(gizmo::keyboard(&canvas), None);
        input.hits[crate::platform::ALT_A] = 0;
        input.hits[crate::platform::ALT_R] = 0;
        input.keys[crate::platform::ALT] = 1; // pressed only after the letter
        let canvas = Canvas::new(&mut frame, &input);
        tools.input(&canvas, true);
        assert_ne!(tools.axes, axes);
        assert_eq!(gizmo::keyboard(&canvas), Some((2, 1)));
    }

    #[test]
    fn axis_space_is_shared_by_transform_tools_and_respects_input_ownership() {
        let mut tools = Tools {
            axes: gizmo::Axes::Relative,
            ..Tools::default()
        };
        let mut frame = Frame::default();
        let mut input = test_input();
        input.hits[b'R' as usize] = 1;
        tools.input(&Canvas::new(&mut frame, &input), true);
        assert!(tools.mode == Mode::Nodes);
        assert_eq!(tools.axes, gizmo::Axes::Relative);

        input.hits[b'T' as usize] = 1;
        tools.input(&Canvas::new(&mut frame, &input), true);
        assert!(tools.tool == Tool::Translate);
        assert_eq!(tools.axes, gizmo::Axes::Absolute);
        assert!(tools.mode == Mode::Nodes);

        input.hits[b'T' as usize] = 0;
        tools.input(&Canvas::new(&mut frame, &input), false);
        assert_eq!(tools.axes, gizmo::Axes::Absolute);
        input.hits[b'R' as usize] = 0;
        input.hits[b'G' as usize] = 1;
        tools.input(&Canvas::new(&mut frame, &input), true);
        assert!(tools.tool == Tool::Rotate);
        assert_eq!(tools.axes, gizmo::Axes::Absolute);

        for scale in [UiScale::MIN, UiScale::MAX] {
            tools.axes = gizmo::Axes::Absolute;
            let button = mode_button();
            let input = crate::platform::Input {
                mx: button.cx() * scale.factor(),
                my: button.cy() * scale.factor(),
                pressed: true,
                ..test_input()
            };
            let canvas = Canvas::scaled(&mut frame, &input, scale);
            tools.input(&canvas, false);
            assert_eq!(tools.axes, gizmo::Axes::Absolute);
            tools.input(&canvas, true);
            assert_eq!(tools.axes, gizmo::Axes::Relative);
            assert!(tools.mode == Mode::Nodes);
        }
    }

    #[test]
    fn wheel_tracks_the_full_cycle_at_both_ui_limits() {
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut input = test_input();
            let mut frame = Frame::default();
            let mut tools = Tools::default();
            let dial = wheel(input.height / scale.factor());
            input.mx = dial.cx() * scale.factor();
            input.my = dial.cy() * scale.factor();
            input.pressed = true;
            for count in [3, 4, 6, 8, 1, 2] {
                tools.input(&Canvas::scaled(&mut frame, &input, scale), false);
                assert_eq!(tools.copies, count);
            }
            input.pressed = false;
            input.right_pressed = true;
            tools.input(&Canvas::scaled(&mut frame, &input, scale), false);
            assert_eq!(tools.copies, 1);
            input.right_pressed = false;
            input.hits[b'X' as usize] = 1;
            input.keys[SHIFT] = 1;
            tools.input(&Canvas::scaled(&mut frame, &input, scale), false);
            assert_eq!(tools.copies, 8);
        }
    }
}
