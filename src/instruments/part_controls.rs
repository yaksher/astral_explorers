//! Controls stay above the changing telemetry. A slider owns its original
//! rail and physical target until release, even outside the window.
use super::*;
use astral_explorers::craft::EngineRole;
use flight::{DockState, PartAction};

const STEP: f32 = 30.;
const ROLES: [(EngineRole, &str); 3] = [
    (EngineRole::Main, "Main"),
    (EngineRole::Reaction, "RCS"),
    (EngineRole::Shared, "Main + RCS"),
];

#[derive(Clone, Copy)]
enum Setting {
    Thrust,
    Gimbal,
    Authority,
    Priority,
    Joint(u32),
}

impl Setting {
    fn command(self, id: usize, value: u8) -> Command {
        let action = match self {
            Self::Thrust => PartAction::Thrust(value),
            Self::Gimbal => PartAction::Gimbal(value),
            Self::Authority => PartAction::Authority(value),
            Self::Priority => PartAction::FlowPriority((value / 5) as i8 - 10),
            Self::Joint(id) => {
                return Command::Joint {
                    id,
                    goal: Some(value),
                };
            }
        };
        Command::Part {
            id: id as u32,
            action,
        }
    }
}

pub(super) struct Slider {
    id: usize,
    setting: Setting,
    rail: Rect,
    last: Option<u8>,
}

impl Slider {
    fn sample(&mut self, x: f32) -> Option<Command> {
        let value = ((x - self.rail.x) / self.rail.w).clamp(0., 1.) * 100.;
        let n = if matches!(self.setting, Setting::Priority) {
            (value / 5.).round() as u8 * 5
        } else {
            value.round() as u8
        };
        (self.last.replace(n) != Some(n)).then(|| self.setting.command(self.id, n))
    }
}

enum Control {
    Button(&'static str, Command),
    Adjust(&'static str, Setting, u8),
    Role(EngineRole),
}

#[derive(Default)]
pub(super) struct Controls {
    rows: Vec<Control>,
    enabled: bool,
}

impl Controls {
    pub(super) fn height(&self) -> f32 {
        STEP * self.rows.len() as f32
    }

    pub(super) fn refresh(&mut self, f: &Flight, slot: usize, enabled: bool, lan: bool) {
        use Control::*;
        use PartAction as A;
        self.rows.clear();
        let id = f.part_id(slot).unwrap() as u32;
        let part = f.display_group().instances[slot].part;
        self.enabled = enabled && (!f.dock_passenger() || part.docking_port());
        if !f.dock_passenger() {
            f.part_controls(slot, |action| {
                let cmd = Command::Part { id, action };
                self.rows.push(match action {
                    A::Engine(true) => Button("Activate engine", cmd),
                    A::Engine(false) => Button("Deactivate engine", cmd),
                    A::Thrust(n) if part.spec().prop_installation().is_some() => {
                        Adjust("Power limit", Setting::Thrust, n)
                    }
                    A::Thrust(n) => Adjust("Thrust limit", Setting::Thrust, n),
                    A::Gimbal(n) => Adjust("Gimbal limit", Setting::Gimbal, n),
                    A::Authority(n) => Adjust("Authority", Setting::Authority, n),
                    A::Role(role) => Role(role),
                    A::FlowPriority(n) => {
                        Adjust("Flow priority", Setting::Priority, (n + 10) as u8 * 5)
                    }
                    A::Deploy(true) if part.bay() => Button("Open doors", cmd),
                    A::Deploy(false) if part.bay() => Button("Close doors", cmd),
                    A::Deploy(true) => Button("Deploy array", cmd),
                    A::Deploy(false) => Button("Fold array", cmd),
                    A::Gear(true) if part.gear() => Button("Deploy legs", cmd),
                    A::Gear(false) if part.gear() => Button("Retract legs", cmd),
                    A::Gear(true) => Button("Deploy wheels", cmd),
                    A::Gear(false) => Button("Retract wheels", cmd),
                    A::Decouple
                        if Some(part) == astral_explorers::craft::Part::from_code(b'K'.into()) =>
                    {
                        Button("Fire impactor", cmd)
                    }
                    A::Decouple => Button("Decouple", cmd),
                    A::Jettison => Button("Jettison fairing", cmd),
                    A::ArmChute => Button("Arm parachute", cmd),
                    A::ArmCharge => Button("Arm burst charge", cmd),
                    A::FireBeam => Button("Fire heat pulse", cmd),
                    A::FireCannon => Button("Fire cannon", cmd),
                });
            });
            if f.has_rcs() && f.part_supply(slot).is_some_and(|s| s.role.reaction()) {
                self.rows.push(Button(
                    if f.rcs() {
                        "Disarm ship RCS"
                    } else {
                        "Arm ship RCS"
                    },
                    Command::Rcs,
                ));
            }
            if part.spec().torque > 0. || part.command() {
                self.rows.push(Button(
                    if f.sas() { "Disable SAS" } else { "Enable SAS" },
                    Command::Sas,
                ));
            }
            if !lan && f.pilot_slot() == Some(slot) && f.eva_available() {
                self.rows.push(Button("EVA", Command::Eva));
            }
            if part.robotic() && !f.docked() && f.status != Status::Pad {
                for j in f.joints().filter(|j| j.part_id() == id as usize) {
                    let axis = j.id as u32;
                    self.rows.push(Adjust(
                        j.label(),
                        Setting::Joint(axis),
                        (j.target * 100.).round() as u8,
                    ));
                    self.rows.push(Button(
                        "Stop",
                        Command::Joint {
                            id: axis,
                            goal: None,
                        },
                    ));
                }
            }
        }
        if part.docking_port()
            && let Some(info) = f.dock_telemetry()
            && !info.releasing
            && f.status == Status::Flying
        {
            let (label, intent) = if info.connected {
                ("Undock", DockState::Release)
            } else if info.armed {
                ("Close docking ports", DockState::Closed)
            } else {
                ("Arm docking ports", DockState::Armed)
            };
            self.rows.push(Button(label, Command::Dock(intent)));
        }
    }

    fn bounds(window: Rect, i: usize) -> Rect {
        rect(
            window.x + 9.,
            window.y + HEADER + 31. + i as f32 * STEP,
            window.w - 18.,
            STEP - 4.,
        )
    }

    fn rail(r: Rect) -> Rect {
        rect(r.x + 90., r.y, r.w - 137., r.h)
    }

    fn role(r: Rect, i: usize) -> Rect {
        let w = (r.w + 3.) / 3.;
        rect(r.x + i as f32 * w, r.y, w - 3., r.h)
    }

    pub(super) fn draw(&self, g: &mut Canvas, window: Rect, hot: bool) {
        let cursor = (g.mx, g.my);
        if !hot || !self.enabled {
            (g.mx, g.my) = (-1., -1.);
        }
        for (i, control) in self.rows.iter().enumerate() {
            let r = Self::bounds(window, i);
            match *control {
                Control::Button(label, _) => {
                    key(g, r, label, false);
                }
                Control::Role(current) => {
                    for (j, (role, label)) in ROLES.into_iter().enumerate() {
                        key(g, Self::role(r, j), label, current == role);
                    }
                }
                Control::Adjust(label, setting, value) => {
                    let rail = Self::rail(r);
                    let y = rail.cy();
                    let x = rail.x + rail.w * f32::from(value) / 100.;
                    let color = if g.over(rail.inset(-4.)) { GOLD } else { MINT };
                    g.txt(r.x + 3., y - 8., 12., WHITE, BOLD, label);
                    well(g, rect(rail.x - 4., y - 6., rail.w + 8., 12.));
                    g.fill(rect(rail.x, y - 2., x - rail.x, 4.), color);
                    g.circle(x, y, 6., NIGHT);
                    g.circle(x, y, 4.5, color);
                    if matches!(setting, Setting::Priority) {
                        g.right(
                            r.right() - 2.,
                            y - 8.,
                            13.,
                            color,
                            MONO,
                            format_args!("{:+}", value as i16 / 5 - 10),
                        );
                    } else {
                        g.right(
                            r.right() - 2.,
                            y - 8.,
                            13.,
                            color,
                            MONO,
                            format_args!("{value}%"),
                        );
                    }
                }
            }
            if !self.enabled {
                g.fill(r, 0x20272d88);
            }
        }
        (g.mx, g.my) = cursor;
    }
}

#[test]
fn inspector_offers_eva_only_in_solo_flight() {
    let f = Flight::try_new(&astral_explorers::craft::Craft::default()).unwrap();
    let slot = f.pilot_slot().unwrap();
    let mut controls = Controls::default();
    for lan in [false, true] {
        controls.refresh(&f, slot, true, lan);
        let offers_eva = controls
            .rows
            .iter()
            .any(|row| matches!(row, Control::Button(_, Command::Eva)));
        assert_eq!(offers_eva, !lan);
    }
}

impl Inspector {
    // Use the controls the pilot actually saw. Commands for released
    // hardware are also checked against the current hull by the writer.
    pub(super) fn input(&mut self, g: &Canvas, enabled: bool) -> Option<Command> {
        if let Some(mut slider) = self.slider.take() {
            if !enabled || !self.windows.iter().any(|w| w.id == slider.id) {
                return None;
            }
            let cmd = slider.sample(g.mx);
            if g.i.down && !g.i.released {
                self.slider = Some(slider);
            }
            return cmd;
        }
        let w = self.windows.iter_mut().rev().find(|w| g.over(w.bounds))?;
        if w.overflow() {
            let [up, down] = w.page_keys();
            if g.clicked(up) || g.i.scroll > 0. {
                w.first = w
                    .first
                    .saturating_sub(if g.clicked(up) { w.visible() } else { 1 });
            } else if g.clicked(down) || g.i.scroll < 0. {
                w.first += if g.clicked(down) { w.visible() } else { 1 };
            }
        }
        if !enabled || !w.controls.enabled || !g.i.pressed {
            return None;
        }
        for (i, control) in w.controls.rows.iter().enumerate() {
            let r = Controls::bounds(w.bounds, i);
            if !g.over(r) {
                continue;
            }
            match control {
                Control::Button(_, cmd) => return Some(cmd.clone()),
                Control::Role(current) => {
                    for (j, (role, _)) in ROLES.into_iter().enumerate() {
                        if g.over(Controls::role(r, j)) && role != *current {
                            return Some(Command::Part {
                                id: w.id as u32,
                                action: PartAction::Role(role),
                            });
                        }
                    }
                }
                Control::Adjust(_, setting, _) => {
                    let rail = Controls::rail(r);
                    if g.over(rail.inset(-5.)) {
                        let mut slider = Slider {
                            id: w.id,
                            setting: *setting,
                            rail,
                            last: None,
                        };
                        let cmd = slider.sample(g.mx);
                        if g.i.down && !g.i.released {
                            self.slider = Some(slider);
                        }
                        return cmd;
                    }
                }
            }
        }
        None
    }
}
