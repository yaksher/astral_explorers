//! The part window edits one logical part, including its symmetry copies.
//! A slider previews the live report, but records only one undo on release.
use super::*;
use astral_explorers::craft::{Config, EngineRole};

pub(super) fn title(part: Part, config: Config) -> &'static str {
    let spec = part.spec();
    spec.booster_titles
        .as_ref()
        .map_or(&spec.title, |names| &names[usize::from(config.solid)])
}

// The catalogue tooltip expands to show the full name. Fixed panels can
// use the same short name as the part's tile when space is limited.
pub(super) fn fitted_title(
    part: Part,
    config: Config,
    width: f32,
    size: f32,
    font: u32,
) -> &'static str {
    let name = title(part, config);
    if crate::platform::measure(name, size, font) <= width {
        name
    } else {
        &part.spec().label
    }
}

pub(super) fn editable(part: Part) -> bool {
    part.tank() || (part.stageable() && !part.chute())
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Fuel,
    Oxidizer,
    Priority,
    Limit,
}
use Field::*;

impl Field {
    fn fields(part: Part, config: Config) -> &'static [Self] {
        match part.spec().profile {
            Profile::Booster if part.spec().fuel == 0. => &[Limit],
            Profile::Booster if config.solid => &[Fuel, Limit],
            Profile::Booster => &[Fuel, Oxidizer, Priority, Limit],
            Profile::Tank { .. } if part.spec().liquid_only => &[Fuel, Priority],
            Profile::Tank { .. } => &[Fuel, Oxidizer, Priority],
            Profile::Engine { .. } | Profile::Jet => &[Limit],
            _ => &[],
        }
    }
    fn value(self, c: Config) -> i32 {
        match self {
            Fuel => c.fuel.into(),
            Oxidizer => c.oxidizer.into(),
            Priority => c.priority.into(),
            Limit => c.limit.into(),
        }
    }
    fn range(self) -> (i32, i32) {
        match self {
            Priority => (-10, 10),
            _ => (0, 100),
        }
    }
    fn set(self, c: &mut Config, value: i32) {
        let (lo, hi) = self.range();
        let value = value.clamp(lo, hi);
        match self {
            Fuel => c.fuel = value as u8,
            Oxidizer => c.oxidizer = value as u8,
            Priority => c.priority = value as i8,
            Limit => c.limit = value as u8,
        }
    }
}

const WIDTH: f32 = 302.;
const ROW: f32 = 56.;
const ROLE_ROW: f32 = 41.;
const ROLES: [(EngineRole, &str); 3] = [
    (EngineRole::Main, "Main"),
    (EngineRole::Reaction, "RCS"),
    (EngineRole::Shared, "Shared"),
];

fn liquid_motor(part: Part, config: Config) -> bool {
    part.spec().thrust > 0. && !config.solid
}

fn role_key(r: Rect, i: usize) -> Rect {
    rect(r.x + 67. + 76. * i as f32, r.bottom() - 82., 71., 31.)
}

#[derive(Clone, Copy)]
pub(super) struct Window {
    index: usize,
    at: (f32, f32),
    drag: Option<(Field, Config)>,
}

impl Window {
    pub(super) fn dragging(self) -> bool {
        self.drag.is_some()
    }
    fn bounds(self, g: &Canvas, part: Part, config: Config) -> Rect {
        let height = rows_top(part)
            + ROW * Field::fields(part, config).len() as f32
            + 44.
            + if liquid_motor(part, config) {
                ROLE_ROW
            } else {
                0.
            };
        // Keep the mode switch in place as the liquid controls expand.
        let reserve = if part.spec().booster_titles.is_some() && config.solid {
            2. * ROW + ROLE_ROW
        } else {
            0.
        };
        let left = LEFT + 8.;
        let right = (g.w - RIGHT - WIDTH - 8.).max(left);
        // Favor the outside of the vehicle so the window doesn't cover
        // the stack when inspecting its left-hand symmetry copy.
        let gap = if (self.at.0 - g.w * 0.5).abs() < 50. {
            96.
        } else {
            42.
        };
        let x = if self.at.0 > left + WIDTH + 24.
            && (self.at.0 < g.w * 0.5 || self.at.0 + 24. > right)
        {
            self.at.0 - WIDTH - gap
        } else {
            self.at.0 + gap
        };
        let lo = Tools::bounds().bottom() + 10.;
        let hi = g.h - FOOT - 16. - height - reserve;
        rect(
            x.clamp(left, right),
            (self.at.1 - 45.).clamp(lo, hi.max(lo)),
            WIDTH,
            height,
        )
    }
}

fn rows_top(part: Part) -> f32 {
    match part.spec().profile {
        Profile::Booster if part.spec().booster_titles.is_some() => 118.,
        Profile::Separator | Profile::Rail => 114.,
        _ => 78.,
    }
}
fn close(r: Rect) -> Rect {
    rect(r.right() - 40., r.y + 7., 30., 27.)
}
fn reset(r: Rect) -> Rect {
    rect(r.right() - 79., r.bottom() - 39., 67., 28.)
}
fn toggle(r: Rect, enabled: bool) -> Rect {
    rect(r.x + if enabled { 153. } else { 12. }, r.y + 76., 137., 32.)
}
fn track(r: Rect, part: Part, row: usize) -> Rect {
    rect(
        r.x + 52.,
        r.y + rows_top(part) + ROW * row as f32 + 19.,
        r.w - 104.,
        28.,
    )
}
fn step_key(track: Rect, up: bool) -> Rect {
    rect(
        if up {
            track.right() + 11.
        } else {
            track.x - 40.
        },
        track.y,
        29.,
        track.h,
    )
}

impl Editor {
    pub(super) fn open_part(&mut self, g: &Canvas, index: usize) {
        self.selected = Some(index);
        self.part_window = Some(Window {
            index,
            at: (g.mx, g.my),
            drag: None,
        });
    }

    pub(super) fn part_click(&mut self, g: &mut Canvas, camera: &spatial::Camera, inside: bool) {
        if !inside || self.grip.is_some() || self.handle.is_some() || g.i.down {
            self.right_click = None;
            return;
        }
        if g.i.right_pressed {
            self.right_click = camera.pick(g).map(|i| (i, g.mx, g.my));
        }
        if let Some((i, x, y)) = self.right_click {
            // The orbit camera owns right drags. A press and release may
            // arrive in one frame, so also check the button on the press.
            if (g.mx - x).hypot(g.my - y) > 5. {
                self.right_click = None;
            } else if !g.i.right_down {
                self.right_click = None;
                self.copy = self.closest_copy(g, camera, i);
                self.open_part(g, i);
            }
        }
    }

    /// Return whether the window has captured the pointer for this frame.
    pub(super) fn configure(&mut self, g: &Canvas) -> bool {
        let Some(mut window) = self.part_window.take() else {
            return false;
        };
        let i = window.index;
        let (Some(part), Some(current)) = (self.craft.part(i), self.craft.config(i)) else {
            return false;
        };
        let r = window.bounds(g, part, current);
        let captured = g.over(r) || window.dragging();
        let outside = !captured && (g.i.pressed || g.i.right_pressed);
        if outside || !window.dragging() && g.clicked(close(r)) {
            return captured;
        }
        let start = window.drag.map_or(current, |(_, original)| original);
        let mut next = current;
        if g.i.pressed && !window.dragging() {
            if editable(part) && g.clicked(reset(r)) {
                next = Config::for_part(part);
            }
            if liquid_motor(part, current) {
                for (i, (role, _)) in ROLES.into_iter().enumerate() {
                    if g.clicked(role_key(r, i)) {
                        next.role = role;
                    }
                }
            }
            for enabled in [false, true] {
                if g.clicked(toggle(r, enabled)) {
                    match part.spec().profile {
                        Profile::Booster if part.spec().booster_titles.is_some() => {
                            next.solid = enabled;
                            if enabled {
                                next.oxidizer = 100;
                                next.priority = 0;
                                next.role = EngineRole::Main;
                            }
                        }
                        Profile::Separator | Profile::Rail => next.crossfeed = enabled,
                        _ => {}
                    }
                }
            }
        }
        for (row, &field) in Field::fields(part, current).iter().enumerate() {
            let bar = track(r, part, row);
            if g.i.pressed && !window.dragging() {
                for up in [false, true] {
                    if g.clicked(step_key(bar, up)) {
                        field.set(&mut next, field.value(current) + if up { 1 } else { -1 });
                    }
                }
                if g.clicked(rect(bar.x - 8., bar.y, bar.w + 16., bar.h)) {
                    window.drag = Some((field, current));
                }
            }
            if window.drag.is_some_and(|(held, _)| held == field) {
                let (lo, hi) = field.range();
                let t = ((g.mx - bar.x) / bar.w).clamp(0., 1.);
                field.set(&mut next, lo + (t * (hi - lo) as f32).round() as i32);
                if g.i.released || !g.i.down {
                    window.drag = None;
                }
            }
        }
        let cancel = g.hit(27);
        if cancel {
            next = start;
        }
        if next != current {
            if let Err(e) = self.craft.set_config(i, next) {
                self.notify(e);
                return captured;
            }
            self.invalidate_preview();
            self.report = self.craft.check();
        }
        if !window.dragging() && next != start {
            let mut previous = self.craft.clone();
            previous
                .set_config(i, start)
                .expect("previous part configuration");
            self.remember(previous);
            self.notice = None;
        }
        if !cancel {
            self.part_window = Some(window);
        }
        captured
    }

    pub(super) fn draw_part_window(&self, g: &mut Canvas) {
        let Some(window) = self.part_window else {
            return;
        };
        let i = window.index;
        let part = self.craft.part(i).unwrap();
        let config = self.craft.config(i).unwrap();
        let r = window.bounds(g, part, config);
        let x = r.x + 14.;
        let right = r.right() - 14.;
        let copies = self.craft.copies(i);
        panel(g, r);
        lamp(g, x + 4., r.y + 21., AMBER);
        let button = close(r);
        let name = fitted_title(part, config, button.x - x - 26., 16., BOLD);
        g.txt(x + 18., r.y + 11., 16., WHITE, BOLD, name);
        key(g, button, "", false);
        for dy in [4., -4.] {
            g.line(
                (button.cx() - 4., button.cy() - dy),
                (button.cx() + 4., button.cy() + dy),
                1.7,
                WHITE,
            );
        }
        well(g, rect(r.x + 11., r.y + 39., r.w - 22., 29.));
        let status = if self.craft.is_floating(i) {
            "PARKED"
        } else if copies > 1 {
            "LINKED"
        } else {
            "ATTACHED"
        };
        let kg = part.spec().dry + config.mass(part);
        let unit = if copies > 1 { "kg each" } else { "kg" };
        g.txt(
            x + 6.,
            r.y + 46.,
            12.,
            STEEL,
            MONO,
            format_args!("{status}  {copies}x"),
        );
        g.right(
            right - 6.,
            r.y + 46.,
            12.,
            MINT,
            MONO,
            format_args!("{kg:.1} {unit}"),
        );
        if !editable(part) {
            g.txt(x, r.y + 76., 13., WHITE, BOLD, &part.spec().kind);
            g.txt(
                x,
                r.y + 96.,
                12.,
                STEEL,
                MONO,
                format_args!(
                    "{:.2} m tall    {:.2} m wide",
                    part.spec().height,
                    part.spec().width
                ),
            );
            return;
        }
        match part.spec().profile {
            Profile::Booster if part.spec().booster_titles.is_some() => {
                key(g, toggle(r, false), "Liquid", !config.solid);
                key(g, toggle(r, true), "Solid (SRB)", config.solid);
            }
            Profile::Rail | Profile::Separator => {
                key(g, toggle(r, false), "Block flow", !config.crossfeed);
                key(g, toggle(r, true), "Crossfeed", config.crossfeed);
            }
            _ => {}
        }
        for (row, &field) in Field::fields(part, config).iter().enumerate() {
            let bar = track(r, part, row);
            let live = window.drag.is_some_and(|(held, _)| held == field);
            field.draw(g, bar, part, config, live, self.estimates.pressure_atm());
        }
        if liquid_motor(part, config) {
            g.txt(x, r.bottom() - 75., 13., STEEL, BOLD, "Role");
            for (i, (role, label)) in ROLES.into_iter().enumerate() {
                key(g, role_key(r, i), label, role == config.role);
            }
        }
        let note = match part.spec().profile {
            Profile::Booster if config.solid => "Fixed burn until empty",
            Profile::Booster | Profile::Jet | Profile::Engine { .. } => match config.role {
                EngineRole::Main => "Main throttle only",
                EngineRole::Reaction => "Reaction control only",
                EngineRole::Shared => "Main throttle and RCS",
            },
            Profile::Rail | Profile::Separator if config.crossfeed => "Fuel can cross this joint",
            Profile::Rail | Profile::Separator => "Fuel stops at this joint",
            Profile::Tank { .. } => "Higher priority drains first",
            _ => "Maximum thrust in flight",
        };
        g.txt(x, r.bottom() - 33., 12., STEEL, BOLD, note);
        key(g, reset(r), "Reset", false);
    }
}

impl Field {
    fn draw(self, g: &mut Canvas, bar: Rect, part: Part, c: Config, live: bool, atm: f64) {
        let [liquid, oxidizer, solid] = c.amounts(part);
        let value = self.value(c);
        let (name, color, amount) = match self {
            Fuel if c.solid => ("Solid fuel", AMBER, solid),
            Fuel => ("Liquid fuel", MINT, liquid),
            Oxidizer => ("Oxidizer", BLUE, oxidizer),
            Limit => (
                "Thrust limiter",
                AMBER,
                part.spec().thrust_at_pressure(atm) * f64::from(c.limit) / 100000.,
            ),
            Priority => ("Drain priority", STEEL, 0.),
        };
        let y = bar.y - 20.;
        let right = bar.right() + 39.;
        g.txt(bar.x - 38., y, 13., WHITE, BOLD, name);
        if matches!(self, Priority) {
            let hint = if part.booster() {
                "High first"
            } else {
                "-10 to +10"
            };
            let sign = if value > 0 { "+" } else { "" };
            g.right(right - 59., y, 12., STEEL, NORMAL, hint);
            g.right(right, y, 13., color, MONO, format_args!("{sign}{value}"));
        } else {
            let unit = if matches!(self, Limit) { "kN" } else { "kg" };
            g.right(
                right - 59.,
                y,
                12.,
                STEEL,
                MONO,
                format_args!("{amount:.1} {unit}"),
            );
            g.right(right, y, 13., color, MONO, format_args!("{value}%"));
        }
        key(g, step_key(bar, false), "-", false);
        key(g, step_key(bar, true), "+", false);
        let (lo, hi) = self.range();
        let t = (value - lo) as f32 / (hi - lo) as f32;
        let x = bar.x + bar.w * t;
        let y = bar.cy();
        g.fill(rect(bar.x, y - 3., bar.w, 6.), BLACK);
        g.fill(rect(bar.x, y - 3., bar.w * t, 6.), color);
        let knob = rect(x - 6.5, y - 10., 13., 20.);
        bevel(g, knob, 3., BLACK, BLACK);
        bevel(
            g,
            knob.inset(1.),
            2.,
            if live || g.over(bar) { AMBER } else { WHITE },
            STEEL,
        );
        g.line((x, y - 5.), (x, y + 5.), 1.5, BLACK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};
    use astral_explorers::craft::{
        Placement,
        stock::{Booster, Split, Tank},
    };

    fn draw(e: &mut Editor, input: Input) -> Frame {
        let mut frame = Frame::default();
        assert!(e.draw(&mut Canvas::new(&mut frame, &input), 0.).is_none());
        frame
    }

    fn hit(e: &mut Editor, key: u8) {
        let mut input = test_input();
        input.hits[key as usize] = 1;
        draw(e, input);
    }

    fn at(e: &Editor, i: usize) -> (f32, f32) {
        let g = test_input();
        let bay = rect(0., TOP, g.width, g.height - TOP - FOOT);
        let camera = e.view.camera(bay, &e.orbit);
        let [x, y, z] = e.focus_part(&e.craft, &e.report, i).unwrap().center();
        camera.project(x, -y, z)
    }

    fn open(e: &mut Editor, i: usize) -> Rect {
        let (mx, my) = at(e, i);
        let input = Input {
            mx,
            my,
            right_pressed: true,
            ..test_input()
        };
        let mut frame = draw(e, input.clone());
        let window = e.part_window.expect("right click opens a part");
        assert_eq!(window.index, i);
        window.bounds(
            &Canvas::new(&mut frame, &input),
            e.craft.part(i).unwrap(),
            e.craft.config(i).unwrap(),
        )
    }

    fn click(e: &mut Editor, r: Rect) -> Frame {
        let f = draw(
            e,
            Input {
                mx: r.cx(),
                my: r.cy(),
                pressed: true,
                down: true,
                ..test_input()
            },
        );
        assert!(e.grip.is_none() && e.handle.is_none() && e.stage_drag.is_none());
        draw(
            e,
            Input {
                mx: r.cx(),
                my: r.cy(),
                released: true,
                ..test_input()
            },
        );
        f
    }

    #[test]
    fn right_drag_orbits_and_window_consumes_clicks() {
        let mut e = Editor::default();
        let (mx, my) = at(&e, 6);
        let yaw = e.orbit.yaw;
        draw(
            &mut e,
            Input {
                mx,
                my,
                right_down: true,
                right_pressed: true,
                ..test_input()
            },
        );
        draw(
            &mut e,
            Input {
                mx: mx + 50.,
                my,
                right_down: true,
                ..test_input()
            },
        );
        draw(
            &mut e,
            Input {
                mx,
                my,
                ..test_input()
            },
        );
        assert!(e.part_window.is_none());
        assert_ne!(e.orbit.yaw, yaw);
        let panel = open(&mut e, 6);
        click(&mut e, rect(panel.x + 22., panel.y + 6., 40., 20.));
        assert_eq!(e.selected, Some(6));
        assert!(e.undo.is_empty());
        click(&mut e, close(panel));
        assert!(e.part_window.is_none());
        assert_eq!(e.selected, Some(6));
    }

    #[test]
    fn tank_drag_updates_live_has_one_undo_and_can_cancel() {
        let mut e = Editor::default();
        let initial = e.craft.clone();
        let mass = e.report.mass;
        let panel = open(&mut e, 1);
        let bar = track(panel, Tank, 0);
        let drag = |e: &mut Editor, x, pressed, released| {
            draw(
                e,
                Input {
                    mx: x,
                    my: bar.cy(),
                    pressed,
                    released,
                    down: !released,
                    ..test_input()
                },
            )
        };
        drag(&mut e, bar.cx(), true, false);
        assert_eq!(e.craft.config(1).unwrap().fuel, 50);
        assert_eq!(e.report.mass, mass - 495.);
        assert!(e.undo.is_empty());
        drag(&mut e, bar.x + 12., false, false);
        let f = drag(&mut e, 40., false, true);
        assert_eq!(e.craft.config(1).unwrap().fuel, 0);
        assert!(f.texts.iter().any(|t| t.text == "1650 kg"));
        assert_eq!(e.undo.len(), 1);
        hit(&mut e, b'Z');
        assert_eq!(e.craft, initial);
        assert!(e.part_window.is_none());
        open(&mut e, 1);
        drag(&mut e, bar.cx(), true, false);
        hit(&mut e, 27);
        assert_eq!(e.craft, initial);
        assert_eq!(e.report.mass, mass);
        assert!(e.undo.is_empty());
        hit(&mut e, b'Y');
        assert_eq!(e.craft.config(1).unwrap().fuel, 0);
    }

    #[test]
    fn default_srb_can_switch_to_liquid_and_unlink_its_controls() {
        let mut e = Editor::default();
        let booster = e
            .report
            .instances()
            .iter()
            .find(|v| v.part == Booster)
            .unwrap()
            .index;
        let b = catalogue::tile(test_input().height, 6);
        let f = draw(
            &mut e,
            Input {
                mx: b.cx(),
                my: b.cy(),
                ..test_input()
            },
        );
        assert!(f.texts.iter().any(|t| t.text.contains("switch to liquid")));
        assert!(e.craft.config(booster).unwrap().solid);
        let panel = open(&mut e, booster);
        let f = click(&mut e, toggle(panel, false));
        assert!(f.texts.iter().any(|t| t.text.contains("LINKED")));
        assert!(!e.craft.config(booster).unwrap().solid);
        click(&mut e, step_key(track(panel, Booster, 1), false));
        click(&mut e, step_key(track(panel, Booster, 2), true));
        assert_eq!(e.craft.config(booster).unwrap().oxidizer, 99);
        assert_eq!(e.craft.config(booster).unwrap().priority, 1);
        let window = e.part_window.unwrap();
        let extended = window.bounds(
            &Canvas::new(&mut Frame::default(), &test_input()),
            Booster,
            e.craft.config(booster).unwrap(),
        );
        assert_eq!(extended.y, panel.y);
        let preview = click(&mut e, role_key(extended, 1));
        assert!(
            preview
                .texts
                .iter()
                .any(|t| t.text.contains("Reaction control only"))
        );
        assert_eq!(e.craft.config(booster).unwrap().role, EngineRole::Reaction);
        click(&mut e, role_key(extended, 2));
        click(&mut e, toggle(panel, true));
        assert_eq!(e.craft.config(booster), Some(Config::for_part(Booster)));
        hit(&mut e, b'Z');
        let liquid = e.craft.config(booster).unwrap();
        assert_eq!(liquid.priority, 1);
        assert_eq!(liquid.oxidizer, 99);
        assert_eq!(liquid.role, EngineRole::Shared);
        open(&mut e, booster);
        click(&mut e, rect(1220., 232., 60., 20.));
        assert!(e.part_window.is_none());
        assert_eq!(e.craft.copies(booster), 1);
        let panel = open(&mut e, booster);
        click(&mut e, reset(panel));
        assert!(e.craft.config(booster).unwrap().solid);
        let other = e
            .report
            .instances()
            .iter()
            .find(|v| v.part == Booster && v.index != booster)
            .unwrap();
        assert_eq!(e.craft.config(other.index).unwrap(), liquid);
    }

    #[test]
    fn parked_settings_are_restored_when_reattached() {
        let mut e = Editor::default();
        let (c, id) = e.craft.parked(9, [850, 820, 50], 0).unwrap();
        e.replace(c);
        let mass = e.report.mass;
        let panel = open(&mut e, id);
        let f = click(&mut e, track(panel, Booster, 1));
        assert!(f.texts.iter().any(|t| t.text.contains("PARKED")));
        assert_eq!(e.craft.config(id).unwrap().limit, 50);
        assert_eq!(e.report.mass, mass);
        let target = Placement::Rail(8);
        e.apply(e.craft.reattach(id, target, false, 0));
        assert!(e.part_window.is_none());
        assert_eq!(e.craft.config(9).unwrap().limit, 50);
    }

    #[test]
    fn staging_and_selection_can_configure_an_occluded_decoupler() {
        let mut e = Editor::default();
        draw(
            &mut e,
            Input {
                mx: 1190.,
                my: 560.,
                right_pressed: true,
                ..test_input()
            },
        );
        assert_eq!(e.selected, Some(4));
        assert!(e.part_window.is_some());
        hit(&mut e, 27);
        click(&mut e, rect(1150., 230., 60., 20.));
        let mut f = Frame::default();
        let g = test_input();
        let panel =
            e.part_window
                .unwrap()
                .bounds(&Canvas::new(&mut f, &g), Split, Config::for_part(Split));
        click(&mut e, toggle(panel, true));
        assert!(e.craft.config(4).unwrap().crossfeed);
        hit(&mut e, b'Z');
        assert!(!e.craft.config(4).unwrap().crossfeed);
    }
}
