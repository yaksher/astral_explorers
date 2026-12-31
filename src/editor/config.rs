//! The part window edits one logical part, including its symmetry copies.
//! A slider previews the live report, but records only one undo on release.
pub(super) mod sizes;
mod snap;
mod travel;
use super::*;
use astral_explorers::craft::{
    Config, Contents, EngineDesign, EngineRole, SeparationRing, TankShape, Wing, WingControl,
};
use astral_explorers::flight::G0;
use snap::Sockets;

fn preset(part: Part, config: Config) -> Part {
    config.wing.map_or(part, |wing| wing.preset)
}

pub(super) fn title(part: Part, config: Config) -> &'static str {
    let spec = preset(part, config).spec();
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
        &preset(part, config).spec().label
    }
}

pub(super) fn editable(part: Part) -> bool {
    part.deployable()
        || part == Part::Fairing
        || part.tank()
        || part.cone()
        || part.box_member()
        || part.adjustable_shell()
        || (part.adapter() && TankShape::for_part(part).is_some())
        || (part.stageable() && !part.chute())
        || part.spec().wing_area > 0.
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Field {
    Fuel,
    Oxidizer,
    Priority,
    Limit,
    Gimbal,
    Span,
    RootChord,
    TipChord,
    Sweep,
    TopDiameter,
    BottomDiameter,
    CaseDiameter,
    BeamWidth,
    Thickness,
    RingDiameter,
    ExplosiveCharge,
    Reinforcement,
    Height,
    NoseTip,
    NoseCurve,
    SkewX,
    SkewZ,
    Frame,
    FairDiameter,
    Barrel,
    FairNose,
    Sides,
    Ejection,
}
use Field::*;

impl Field {
    fn fields(part: Part, config: Config) -> &'static [Self] {
        if part == Part::StackSeparator {
            return &[RingDiameter, ExplosiveCharge, Reinforcement];
        }
        if part == Part::Fairing {
            return &[FairDiameter, Barrel, FairNose, Sides, Ejection];
        }
        if config.wing.is_some() {
            return &[Span, RootChord, TipChord, Sweep];
        }
        let spec = part.spec();
        if spec.ion_kw > 0. {
            return &[Fuel, Limit];
        }
        if let Some(t) = config.tank_shape(part) {
            if part == Part::TailSpike {
                return &[TopDiameter, NoseTip, Height, NoseCurve, Frame];
            }
            if part.cone() {
                return &[NoseTip, BottomDiameter, Height, NoseCurve, Frame];
            }
            if part.box_member() {
                return &[BeamWidth, Thickness, Height, Frame];
            }
            if part == Part::UnionPort {
                return &[CaseDiameter, Frame];
            }
            if part.adjustable_shell() {
                return &[CaseDiameter, Height, Frame];
            }
            if part.adapter() {
                return &[TopDiameter, BottomDiameter, Height, Frame];
            }
            if part.tank() {
                return match t.contents {
                    Contents::Mixture => &[
                        Fuel,
                        Oxidizer,
                        Priority,
                        TopDiameter,
                        BottomDiameter,
                        Height,
                        Frame,
                    ],
                    Contents::Fuel => &[Fuel, Priority, TopDiameter, BottomDiameter, Height, Frame],
                    Contents::Oxidizer => &[
                        Oxidizer,
                        Priority,
                        TopDiameter,
                        BottomDiameter,
                        Height,
                        Frame,
                    ],
                };
            }
            let motor: &[Self] = if config.solid {
                &[Fuel, Limit, CaseDiameter, Height, Gimbal]
            } else {
                &[
                    Fuel,
                    Oxidizer,
                    Priority,
                    Limit,
                    CaseDiameter,
                    Height,
                    Gimbal,
                ]
            };
            return &motor[..motor.len() - usize::from(spec.gimbal_degrees == 0.)];
        }
        let motor: &[Self] = match spec.profile {
            Profile::Booster if spec.fuel > 0. && config.solid => &[Fuel, Limit, Gimbal],
            Profile::Booster if spec.fuel > 0. => &[Fuel, Oxidizer, Priority, Limit, Gimbal],
            Profile::Booster | Profile::Engine { .. } | Profile::Jet => &[Limit, Gimbal],
            Profile::Tank { .. } if spec.liquid_only => return &[Fuel, Priority],
            Profile::Tank { .. } => return &[Fuel, Oxidizer, Priority],
            _ => return &[],
        };
        if spec.gimbal_degrees > 0. {
            motor
        } else {
            &motor[..motor.len() - 1]
        }
    }
    fn dimension(self) -> bool {
        matches!(
            self,
            TopDiameter
                | BottomDiameter
                | CaseDiameter
                | RingDiameter
                | Height
                | NoseTip
                | BeamWidth
                | Thickness
        )
    }
    fn value(self, c: Config, part: Part) -> i32 {
        match self {
            NoseTip if part == Part::TailSpike => c.tank_shape(part).unwrap().bottom_um,
            TopDiameter | CaseDiameter | NoseTip | BeamWidth => c.tank_shape(part).unwrap().top_um,
            RingDiameter => c.separator.unwrap().diameter_um,
            ExplosiveCharge => c.separator.unwrap().charge_g.into(),
            Reinforcement => c.separator.unwrap().reinforcement_pct.into(),
            SkewX | SkewZ => c.tank_shape(part).unwrap().skew_cm[usize::from(self == SkewZ)].into(),
            NoseCurve => c.tank_shape(part).unwrap().nose_curve.into(),
            Frame => c.tank_shape(part).unwrap().frame_pct.into(),
            BottomDiameter | Thickness => c.tank_shape(part).unwrap().bottom_um,
            Height => c.tank_shape(part).unwrap().height_um,
            Fuel => c.fuel.into(),
            Oxidizer => c.oxidizer.into(),
            Priority => c.priority.into(),
            Limit => c.limit.into(),
            Gimbal => c.gimbal_limit.into(),
            Span => c.wing.unwrap().span_cm.into(),
            RootChord => c.wing.unwrap().root_cm.into(),
            TipChord => c.wing.unwrap().tip_cm.into(),
            Sweep => c.wing.unwrap().sweep_deg.into(),
            FairDiameter => c.fairing.unwrap().diameter_cm.into(),
            Barrel => c.fairing.unwrap().barrel_cm.into(),
            FairNose => c.fairing.unwrap().nose_cm.into(),
            Sides => c.fairing.unwrap().sides.into(),
            Ejection => c.fairing.unwrap().ejection.into(),
        }
    }
    fn range(self) -> (i32, i32) {
        let bounds = match self {
            Priority => -10..=10,
            TopDiameter | BottomDiameter | CaseDiameter | RingDiameter | BeamWidth => {
                TankShape::DIAMETER
            }
            Thickness => TankShape::THICKNESS,
            ExplosiveCharge => SeparationRing::CHARGE_G,
            Reinforcement => SeparationRing::REINFORCEMENT,
            Height => TankShape::HEIGHT,
            NoseTip => TankShape::TIP,
            Frame => TankShape::FRAME,
            NoseCurve => 0..=100,
            SkewX | SkewZ => TankShape::SKEW_CM,
            Span => Wing::SPAN_CM,
            RootChord => Wing::ROOT_CM,
            TipChord => Wing::TIP_CM,
            Sweep => Wing::SWEEP_DEG,
            FairDiameter => 125..=800,
            Barrel => 25..=2000,
            FairNose => 25..=1000,
            Sides => 2..=6,
            Ejection => 1..=100,
            _ => 0..=100,
        };
        (*bounds.start(), *bounds.end())
    }
    fn set(self, c: &mut Config, part: Part, value: i32) {
        let (lo, hi) = self.range();
        let value = value.clamp(lo, hi);
        match self {
            TopDiameter | BottomDiameter | CaseDiameter | Height | NoseTip | NoseCurve | Frame
            | BeamWidth | Thickness | SkewX | SkewZ => {
                let mut t = c.tank_shape(part).unwrap();
                match self {
                    NoseTip if part == Part::TailSpike => t.bottom_um = value,
                    TopDiameter | NoseTip | BeamWidth => t.top_um = value,
                    SkewX | SkewZ => t.skew_cm[usize::from(self == SkewZ)] = value as i16,
                    NoseCurve => t.nose_curve = value as u8,
                    Frame => t.frame_pct = value as u8,
                    BottomDiameter | Thickness => t.bottom_um = value,
                    CaseDiameter => {
                        t.top_um = value;
                        t.bottom_um = value;
                    }
                    Height => t.height_um = value,
                    _ => unreachable!(),
                }
                c.tank = (Some(t) != TankShape::for_part(part)).then_some(t);
            }
            Fuel => c.fuel = value as u8,
            Oxidizer => c.oxidizer = value as u8,
            Priority => c.priority = value as i8,
            Limit => c.limit = value as u8,
            Gimbal => c.gimbal_limit = value as u8,
            Span => c.wing.as_mut().unwrap().span_cm = value as u16,
            RootChord => c.wing.as_mut().unwrap().root_cm = value as u16,
            TipChord => c.wing.as_mut().unwrap().tip_cm = value as u16,
            Sweep => c.wing.as_mut().unwrap().sweep_deg = value as i16,
            RingDiameter => c.separator.as_mut().unwrap().diameter_um = value,
            ExplosiveCharge => c.separator.as_mut().unwrap().charge_g = value as u16,
            Reinforcement => c.separator.as_mut().unwrap().reinforcement_pct = value as u8,
            FairDiameter => c.fairing.as_mut().unwrap().diameter_cm = value as u16,
            Barrel => c.fairing.as_mut().unwrap().barrel_cm = value as u16,
            FairNose => c.fairing.as_mut().unwrap().nose_cm = value as u16,
            Sides => c.fairing.as_mut().unwrap().sides = value as u8,
            Ejection => c.fairing.as_mut().unwrap().ejection = value as u8,
        }
    }
}

const WIDTH: f32 = 302.;
const HEADER: f32 = 39.;
// The mixture panel can contain seven sliders. Keep its header within
// reach above the footer at the largest UI scale.
fn row_height(part: Part) -> f32 {
    if part.tank() { 52. } else { 56. }
}
const ROLE_ROW: f32 = 41.;
const BURN_ROW: f32 = 58.;
const ROLES: [(EngineRole, &str); 3] = [
    (EngineRole::Main, "Main"),
    (EngineRole::Reaction, "RCS"),
    (EngineRole::Shared, "Shared"),
];

fn liquid_motor(part: Part, config: Config) -> bool {
    part.spec().thrust > 0. && part.spec().ion_kw == 0. && !config.solid
}

fn solid_motor(part: Part, config: Config) -> bool {
    part.spec().thrust > 0. && config.solid
}

fn role_key(r: Rect, i: usize) -> Rect {
    rect(r.x + 67. + 76. * i as f32, r.bottom() - 82., 71., 31.)
}

#[derive(Clone, Copy)]
enum Drag {
    Move { dx: f32, dy: f32 },
    Slider(Field, Config, Option<snap::Fine>),
}

#[derive(Clone, Copy)]
pub(super) struct Window {
    index: usize,
    at: (f32, f32),
    drag: Option<Drag>,
    // Full rating at the two pressure settings offered in the bay.
    thrust: [f64; 2],
    travel: Option<travel::Preview>,
    cutaway: bool,
    templates: Option<(Field, usize)>,
    advanced: bool,
}

impl Window {
    fn x_limits(width: f32) -> (f32, f32) {
        let left = LEFT + 8.;
        (left, (width - RIGHT - WIDTH - 8.).max(left))
    }

    fn open(g: &Canvas, index: usize, thrust: [f64; 2], travel: Option<travel::Preview>) -> Self {
        let (left, right) = Self::x_limits(g.w);
        // Choose the outside of the stack once. Dragging across the
        // centre of the bay must not flip the window to the other side.
        let gap = if (g.mx - g.w * 0.5).abs() < 50. {
            96.
        } else {
            42.
        };
        let x = if g.mx > left + WIDTH + 24. && (g.mx < g.w * 0.5 || g.mx + 24. > right) {
            g.mx - WIDTH - gap
        } else {
            g.mx + gap
        };
        Self {
            index,
            at: (x, g.my - 45.),
            drag: None,
            thrust,
            travel,
            cutaway: true,
            templates: None,
            advanced: false,
        }
    }

    fn fields(self, part: Part, config: Config) -> &'static [Field] {
        if self.advanced && part.skewable() {
            // Show the complete shape together. Fuel remains on the basic
            // page so both views stay within the smallest editor height.
            &[TopDiameter, BottomDiameter, Height, SkewX, SkewZ, Frame]
        } else {
            Field::fields(part, config)
        }
    }

    fn sliding(self, field: Field) -> bool {
        matches!(self.drag, Some(Drag::Slider(held, _, _)) if held == field)
    }

    pub(super) fn dragging(self) -> bool {
        self.drag.is_some()
    }

    pub(super) fn cutaway(self, craft: &Craft) -> Option<usize> {
        (self.cutaway && craft.part(self.index) == Some(Part::Fairing)).then_some(self.index)
    }

    fn bounds(self, g: &Canvas, part: Part, config: Config) -> Rect {
        self.layout(g.w, g.h, part, config)
    }

    pub(super) fn covers(self, craft: &Craft, w: f32, h: f32, x: f32, y: f32) -> bool {
        match (craft.part(self.index), craft.config(self.index)) {
            (Some(part), Some(config)) => self.layout(w, h, part, config).has(x, y),
            _ => false,
        }
    }

    fn layout(self, w: f32, h: f32, part: Part, config: Config) -> Rect {
        let height = rows_top(part)
            + row_height(part) * self.fields(part, config).len() as f32
            + 44.
            + if liquid_motor(part, config) {
                ROLE_ROW
            } else if solid_motor(part, config) {
                BURN_ROW
            } else if part.robotic() {
                travel::DRIVE_HEIGHT
            } else if config.wing.is_some_and(Wing::movable) {
                travel::PANEL_HEIGHT
            } else {
                0.
            };
        // Keep the mode switch in place as the liquid controls expand.
        let reserve = if part.tank()
            && config
                .tank_shape(part)
                .is_some_and(|t| t.contents != Contents::Mixture)
        {
            row_height(part)
        } else if part.spec().booster_titles.is_some() && config.solid {
            2. * row_height(part) + ROLE_ROW - BURN_ROW
        } else if config.wing.is_some_and(|w| !w.movable()) {
            // Toggling a hinge should leave the sliders under the pointer.
            travel::PANEL_HEIGHT
        } else {
            0.
        };
        let (left, right) = Self::x_limits(w);
        let lo = Tools::bounds().bottom() + 10.;
        let hi = h - FOOT - 16. - height - reserve;
        rect(
            self.at.0.clamp(left, right),
            self.at.1.clamp(lo, hi.max(lo)),
            WIDTH,
            height,
        )
    }
}

fn rows_top(part: Part) -> f32 {
    if crate::air_power::high_speed(part.spec()) {
        return 133.;
    }
    if part.deployable() {
        return 118.;
    }
    if part == Part::Fairing {
        return 198.;
    }
    if part.cone() {
        return 78.;
    }
    match part.spec().profile {
        Profile::Tank { .. } if TankShape::for_part(part).is_some() => 118.,
        Profile::Module { .. } if part.spec().wing_area > 0. => 158.,
        Profile::Booster if part.spec().booster_titles.is_some() => 118.,
        Profile::Separator | Profile::Rail => 114.,
        Profile::Engine { .. } if EngineDesign::supports(part) => 118.,
        _ => 78.,
    }
}
fn header(r: Rect) -> Rect {
    rect(r.x, r.y, close(r).x - r.x, HEADER)
}
fn close(r: Rect) -> Rect {
    rect(r.right() - 40., r.y + 7., 30., 27.)
}
fn design_key(r: Rect) -> Rect {
    rect(r.x + 12., r.y + 76., r.w - 24., 32.)
}
fn airfoil_key(r: Rect) -> Rect {
    rect(r.x + 12., r.y + 116., r.w - 24., 32.)
}
fn fairing_mode_key(r: Rect, i: usize) -> Rect {
    rect(r.x + 12. + 139. * i as f32, r.y + 116., 135., 32.)
}
fn cutaway_key(r: Rect) -> Rect {
    rect(r.x + 12., r.y + 156., r.w - 24., 32.)
}
fn advanced_key(r: Rect) -> Rect {
    rect(r.x + 12., r.bottom() - 39., 96., 28.)
}
fn reset(r: Rect) -> Rect {
    rect(r.right() - 79., r.bottom() - 39., 67., 28.)
}

fn burn_profile(g: &mut Canvas, r: Rect, part: Part, config: Config, rated_thrust: f64) {
    let rated = part.spec();
    let hardware = config.hardware(part);
    let charge = config.amounts(part)[2];
    let thrust = hardware.thrust * f64::from(config.limit) / 100.;
    let knots = match rated.burn_profile() {
        [] => &[[0., 1.], [1., 1.]],
        knots => knots,
    };
    let (duration, peak) = if charge > 0. && thrust > 0. {
        // Solid mass flow uses the vacuum rating at every ambient pressure.
        let duration = charge * rated.isp * G0 / (thrust * rated.average_power());
        let highest = knots.iter().map(|k| k[1]).fold(0., f64::max);
        let peak_kn = highest * thrust * (rated_thrust / rated.thrust) / 1000.;
        (duration, peak_kn)
    } else {
        (0., 0.)
    };
    g.txt(r.x, r.y, 13., WHITE, BOLD, "Thrust profile");
    g.right(
        r.right(),
        r.y,
        12.,
        AMBER,
        MONO,
        format_args!("{duration:.1} s / Peak {peak:.1} kN"),
    );
    let plot = rect(r.x, r.y + 19., r.w, r.h - 24.);
    well(g, plot);
    let plot = plot.inset(4.);
    g.line(
        (plot.x, plot.bottom()),
        (plot.right(), plot.bottom()),
        1.,
        STEEL,
    );
    let point = |[time, power]: [f64; 2]| {
        (
            plot.x + plot.w * time as f32,
            plot.bottom() - plot.h * power as f32,
        )
    };
    for pair in knots.windows(2) {
        g.line(point(pair[0]), point(pair[1]), 2., AMBER);
    }
}

const CONTENTS: [(Contents, &str); 3] = [
    (Contents::Mixture, "LF + Ox"),
    (Contents::Fuel, "Fuel"),
    (Contents::Oxidizer, "Oxidizer"),
];
const WING_CONTROLS: [(WingControl, &str); 3] = [
    (WingControl::Fixed, "Fixed"),
    (WingControl::Movable, "Movable"),
    (WingControl::Aileron, "Aileron"),
];
fn contents_key(r: Rect, i: usize) -> Rect {
    rect(r.x + 12. + 94. * i as f32, r.y + 76., 90., 32.)
}
fn toggle(r: Rect, enabled: bool) -> Rect {
    rect(r.x + if enabled { 153. } else { 12. }, r.y + 76., 137., 32.)
}
fn track(r: Rect, part: Part, row: usize) -> Rect {
    rect(
        r.x + 52.,
        r.y + rows_top(part) + row_height(part) * row as f32 + 19.,
        r.w - 104.,
        28.,
    )
}
pub(super) fn step_key(track: Rect, up: bool) -> Rect {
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
    pub(crate) fn capture_tank(&mut self, booster: bool) -> Result<(), &'static str> {
        let mut craft = Craft::empty();
        craft.insert(Part::FriendshipCommand, 0)?;
        craft.insert(Part::from_code(685).ok_or("Missing medium core tank")?, 1)?;
        let (index, title) = if booster {
            let index = craft.attach(Part::PSOM, 1, 90, 0, 2)?;
            let mut config = craft.config(index).unwrap();
            config.tank = Some(TankShape {
                top_um: 600_000,
                bottom_um: 600_000,
                height_um: 6_000_000,
                contents: Contents::Mixture,
                ..config
                    .tank_shape(Part::PSOM)
                    .ok_or("Missing booster dimensions")?
            });
            craft.set_config(index, config)?;
            (index, "Scaled PSOM-XL")
        } else {
            // Exercise the same insertion as Ctrl-clicking the joint in the bay.
            let part = Part::from_code(684).ok_or("Missing small core tank")?;
            let joint = craft::Placement::Node {
                index: 1,
                top: true,
            };
            let (fitted, i) = craft.placed(Source::New(part), joint, true)?;
            craft = fitted;
            let mut config = craft.config(i).unwrap();
            config.tank = Some(TankShape {
                height_um: 3_000_000,
                ..config.tank_shape(part).ok_or("Missing tank dimensions")?
            });
            craft.set_config(i, config)?;
            let index = craft.attach(Part::PSOM, 2, 90, 32, 2)?;
            let mut config = craft.config(index).unwrap();
            config.tank = Some(TankShape {
                top_um: 1_150_000,
                bottom_um: 1_150_000,
                height_um: 5_300_000,
                contents: Contents::Mixture,
                ..config
                    .tank_shape(Part::PSOM)
                    .ok_or("Missing booster dimensions")?
            });
            craft.set_config(index, config)?;
            (i, "Tapered stage")
        };
        self.replace(craft);
        self.title = Title::new(title);
        self.capture_config(index)
    }

    pub(crate) fn capture_config(&mut self, index: usize) -> Result<(), &'static str> {
        let part = self.craft.part(index).ok_or("No part at this index")?;
        self.selected = Some(index);
        let spec = part.spec();
        self.part_window = Some(Window {
            index,
            at: if self.is_hangar() && index == 0 {
                (1060., 176.)
            } else {
                (318., 176.)
            },
            drag: None,
            thrust: [0., 1.].map(|atm| spec.thrust_at_pressure(atm)),
            travel: travel::Preview::new(self, index, None),
            cutaway: true,
            templates: None,
            advanced: self
                .craft
                .config(index)
                .and_then(|c| c.tank)
                .is_some_and(|t| t.skew_cm != [0; 2]),
        });
        Ok(())
    }

    pub(super) fn open_part(&mut self, g: &Canvas, index: usize) {
        self.selected = Some(index);
        let part = self.craft.part(index).unwrap();
        let config = self.craft.config(index).unwrap();
        let curve = config.engine.map(|d| d.curve(part));
        let thrust = [0., 1.].map(|atm| {
            curve.as_ref().map_or_else(
                || part.spec().thrust_at_pressure(atm),
                |curve| curve.at_pressure(atm).thrust,
            )
        });
        let travel = travel::Preview::new(self, index, None);
        let mut window = Window::open(g, index, thrust, travel);
        window.advanced = config.tank.is_some_and(|t| t.skew_cm != [0; 2]);
        self.part_window = Some(window);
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
        if !window.dragging() && g.clicked(header(r)) {
            window.drag = Some(Drag::Move {
                dx: g.mx - r.x,
                dy: g.my - r.y,
            });
        }
        // Losing a touch (including a resize) leaves no pointer position.
        // Finish a live slider at its last value and keep its one undo.
        let lost = g.pointer.touch() && !g.i.down && !g.i.released;
        let mut origin = self
            .config_origin
            .take()
            .filter(|_| matches!(window.drag, Some(Drag::Slider(..))));
        let start = match window.drag {
            Some(Drag::Move { dx, dy }) => {
                if !lost {
                    window.at = (g.mx - dx, g.my - dy);
                }
                if g.i.released || !g.i.down {
                    window.drag = None;
                }
                self.part_window = (!g.hit(27)).then_some(window);
                return true;
            }
            Some(Drag::Slider(_, original, _)) => {
                if lost {
                    window.drag = None;
                }
                original
            }
            None => current,
        };
        let mut next = current;
        if g.i.pressed && !window.dragging() {
            if let Some(travel) = &mut window.travel {
                travel.select(g, r, self, i);
            }
            if let Some(wing) = current.wing
                && g.clicked(airfoil_key(r))
            {
                self.part_window = Some(window);
                self.open_airfoil(i, wing);
                return true;
            }
            if EngineDesign::supports(part) && g.clicked(design_key(r)) {
                self.part_window = Some(window);
                self.open_engine(i);
                return true;
            }
            if part.deployable() {
                for enabled in [false, true] {
                    if g.clicked(toggle(r, enabled)) {
                        next.deployed = enabled;
                    }
                }
            }
            if part.skewable() && g.clicked(advanced_key(r)) {
                window.advanced = !window.advanced;
                window.templates = None;
                self.part_window = Some(window);
                return true;
            }
            if editable(part) && g.clicked(reset(r)) {
                next = Config::for_part(preset(part, current));
            }
            if liquid_motor(part, current) {
                for (i, (role, _)) in ROLES.into_iter().enumerate() {
                    if g.clicked(role_key(r, i)) {
                        next.role = role;
                    }
                }
            }
            if part.tank()
                && let Some(mut t) = current.tank_shape(part)
            {
                for (slot, (contents, _)) in CONTENTS.into_iter().enumerate() {
                    if g.clicked(contents_key(r, slot)) && contents != t.contents {
                        t.contents = contents;
                        next.tank = (Some(t) != TankShape::for_part(part)).then_some(t);
                        if contents == Contents::Fuel {
                            next.oxidizer = 100;
                        }
                        if contents == Contents::Oxidizer {
                            next.fuel = 100;
                        }
                    }
                }
            }
            if let Some(wing) = &mut next.wing {
                for (slot, (control, _)) in WING_CONTROLS.into_iter().enumerate() {
                    if g.clicked(contents_key(r, slot)) {
                        wing.control = control;
                    }
                }
            }
            if let Some(fairing) = &mut next.fairing {
                if g.clicked(cutaway_key(r)) {
                    window.cutaway = !window.cutaway;
                }
                if g.clicked(toggle(r, false)) {
                    fairing.clamshell = false;
                }
                if g.clicked(toggle(r, true)) {
                    fairing.clamshell = true;
                }
                if g.clicked(fairing_mode_key(r, 0)) {
                    fairing.staged = true;
                }
                if g.clicked(fairing_mode_key(r, 1)) {
                    fairing.staged = false;
                }
            }
            for enabled in [false, true] {
                if g.clicked(toggle(r, enabled)) {
                    if next.wing.is_some() {
                        continue;
                    }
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
        for (row, &field) in window.fields(part, current).iter().enumerate() {
            let bar = track(r, part, row);
            if g.i.pressed && !window.dragging() {
                if field.sizes() && g.clicked(sizes::label(bar)) {
                    window.templates =
                        (!window.templates.is_some_and(|(f, _)| f == field)).then_some((field, 0));
                    continue;
                }
                if let Some((selected, page)) = window.templates
                    && field == selected
                {
                    let choices = field.templates(self.report.instances());
                    let pages = choices.len().div_ceil(3).max(1);
                    if pages > 1 {
                        for up in [false, true] {
                            if g.clicked(step_key(bar, up)) {
                                window.templates =
                                    Some((field, (page + if up { 1 } else { pages - 1 }) % pages));
                            }
                        }
                    }
                    for (slot, &value) in choices.iter().skip(page * 3).take(3).enumerate() {
                        if g.clicked(sizes::button(bar, slot)) {
                            field.set(&mut next, part, value);
                            window.templates = None;
                        }
                    }
                    continue;
                }
                for up in [false, true] {
                    if g.clicked(step_key(bar, up)) {
                        let step = if field.dimension() {
                            if g.i.press_control { 100_000 } else { 10_000 }
                        } else {
                            1
                        };
                        field.set(
                            &mut next,
                            part,
                            field.value(current, part) + if up { step } else { -step },
                        );
                    }
                }
                if g.clicked(rect(bar.x - 8., bar.y, bar.w + 16., bar.h)) {
                    window.drag = Some(Drag::Slider(field, current, None));
                }
            }
            if let Some(Drag::Slider(held, _, fine)) = &mut window.drag
                && *held == field
            {
                let free = g.i.keys[crate::platform::SHIFT] != 0;
                let sockets = Sockets::at(self.report.instances(), i);
                let value = if field.length() && (g.my - bar.cy()).abs() > bar.h {
                    fine.get_or_insert_with(|| snap::Fine::new(g.i.mx, field.value(current, part)))
                        .slide(field, g.i.mx, free, sockets)
                } else {
                    *fine = None;
                    field.drag((g.mx - bar.x) / bar.w, free, sockets)
                };
                field.set(&mut next, part, value);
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
            // Recompute each preview from the start of the gesture. Passing
            // across a contact and back must not leave a stray seam behind.
            let before = origin.as_ref().unwrap_or(&self.craft);
            match before.reconfigured(i, next) {
                Err(e) => {
                    // A wider panel can run into a neighbour. Keep the last
                    // valid preview and finish its undo even on a blocked drop.
                    next = current;
                    self.notify(e);
                }
                Ok(updated) => {
                    origin.get_or_insert(std::mem::replace(&mut self.craft, updated));
                    self.invalidate_preview();
                    self.report = self.craft.check();
                    if next.wing != current.wing {
                        let row = window.travel.map(travel::Preview::row);
                        window.travel = travel::Preview::new(self, i, row);
                    }
                    if next.engine != current.engine {
                        window.thrust = [0., 1.].map(|atm| part.spec().thrust_at_pressure(atm));
                    }
                    self.notice = None;
                }
            }
        }
        if !cancel && window.dragging() {
            self.config_origin = origin;
        } else if next != start
            && let Some(previous) = origin
        {
            self.remember(previous);
            if next.wing != start.wing
                || next.tank != start.tank
                || next.fairing != start.fairing
                || next.separator.map(|s| s.diameter_um) != start.separator.map(|s| s.diameter_um)
            {
                self.view = self.view.fit(&self.report, self.is_hangar());
            }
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
        let hot = g.over(header(r)) || matches!(window.drag, Some(Drag::Move { .. }));
        for dx in [1., 7.] {
            for dy in [15., 21., 27.] {
                g.circle(x + dx, r.y + dy, 1.7, if hot { AMBER } else { STEEL });
            }
        }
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
        well(g, rect(r.x + 11., r.y + HEADER, r.w - 22., 29.));
        let status = if self.craft.is_floating(i) {
            "PARKED"
        } else if copies > 1 {
            "LINKED"
        } else {
            "ATTACHED"
        };
        let amounts = self
            .report
            .loaded_amounts(i)
            .unwrap_or_else(|| config.amounts(part));
        let kg = config.dry(part) + amounts.iter().sum::<f64>();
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
        if let Some(travel) = window.travel {
            travel.draw(g, r, self, self.craft.is_floating(i));
        }
        if crate::air_power::high_speed(part.spec()) {
            let s = part.spec();
            let class = s.air_class().unwrap();
            let envelope = s.air_envelope().unwrap();
            let mut intake = 0.;
            let mut demand = 0.;
            for p in self.report.instances() {
                let other = p.part.spec();
                if !p.floating && other.air_class() == Some(class) {
                    intake += other.intake_kg_s;
                    demand += other.air_draw_kg_s;
                }
            }
            // Nameplate totals, not a prediction of in-flight capture.
            g.txt(
                x,
                r.y + 74.,
                12.,
                STEEL,
                BOLD,
                format_args!("{} supply / need", class.label()),
            );
            g.right(
                right,
                r.y + 74.,
                12.,
                if intake < demand { AMBER } else { MINT },
                MONO,
                format_args!("{intake:.0} / {demand:.0} kg/s"),
            );
            g.txt(
                x,
                r.y + 93.,
                12.,
                WHITE,
                MONO,
                format_args!(
                    "Mach {}-{}  /  {}-{} atm",
                    envelope.min_mach, envelope.max_mach, envelope.min_atm, envelope.max_atm
                ),
            );
            g.txt(
                x,
                r.y + 111.,
                12.,
                AMBER,
                BOLD,
                if s.intake_kg_s > 0. {
                    "Face the intake into the airflow"
                } else if intake == 0. {
                    "Add matching intakes in Aerodynamics"
                } else {
                    "Boost into range with liquid fuel aboard"
                },
            );
            if !editable(part) {
                return;
            }
        } else if !editable(part) {
            fitted_label(
                g,
                (x, r.y + 76.),
                right,
                13.,
                WHITE,
                BOLD,
                &part.spec().kind,
            );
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
        if EngineDesign::supports(part) {
            if let Some(engine) = config.engine {
                key(
                    g,
                    design_key(r),
                    format_args!("Edit engine    /    {} + LOX", engine.propellant.name()),
                    true,
                );
            } else {
                key(g, design_key(r), "Design engine", false);
            }
        }
        if part.tank()
            && let Some(t) = config.tank_shape(part)
        {
            for (slot, (contents, title)) in CONTENTS.into_iter().enumerate() {
                key(g, contents_key(r, slot), title, contents == t.contents);
            }
        }
        if let Some(wing) = config.wing {
            for (slot, (control, title)) in WING_CONTROLS.into_iter().enumerate() {
                key(g, contents_key(r, slot), title, wing.control == control);
            }
            let custom = wing.airfoil.is_some();
            key(
                g,
                airfoil_key(r),
                if custom {
                    "Edit airfoil"
                } else {
                    "Design airfoil"
                },
                custom,
            );
        }
        if part.deployable() {
            let labels = if part.bay() {
                ["Closed", "Open"]
            } else {
                ["Stowed", "Deployed"]
            };
            key(g, toggle(r, false), labels[0], !config.deployed);
            key(g, toggle(r, true), labels[1], config.deployed);
        }
        if let Some(fairing) = config.fairing {
            key(g, toggle(r, false), "Segmented", !fairing.clamshell);
            key(g, toggle(r, true), "Clamshell", fairing.clamshell);
            key(g, fairing_mode_key(r, 0), "Staged", fairing.staged);
            key(g, fairing_mode_key(r, 1), "Manual only", !fairing.staged);
            key(g, cutaway_key(r), "Payload cutaway", window.cutaway);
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
        let sockets = Sockets::at(self.report.instances(), i);
        let mut editing_length = false;
        for (row, &field) in window.fields(part, config).iter().enumerate() {
            let bar = track(r, part, row);
            let live = window.sliding(field);
            editing_length |= field.length() && (live || !window.dragging() && g.over(bar));
            field.draw(
                g,
                bar,
                FieldReadout {
                    part,
                    config,
                    amounts,
                    targets: sockets.targets(field),
                    templates: window.templates.is_some_and(|(f, _)| f == field),
                    thrust: window.thrust[self.estimates.sea_level as usize],
                },
                live,
            );
            if let Some((selected, page)) = window.templates
                && selected == field
            {
                field.draw_tray(
                    g,
                    bar,
                    self.report.instances(),
                    page,
                    field.value(config, part),
                );
            }
        }
        if liquid_motor(part, config) {
            g.txt(x, r.bottom() - 75., 13., STEEL, BOLD, "Role");
            for (i, (role, label)) in ROLES.into_iter().enumerate() {
                key(g, role_key(r, i), label, role == config.role);
            }
        } else if solid_motor(part, config) {
            burn_profile(
                g,
                rect(x, r.bottom() - 44. - BURN_ROW, right - x, BURN_ROW),
                part,
                config,
                window.thrust[self.estimates.sea_level as usize],
            );
        }
        key(g, reset(r), "Reset", false);
        if let Some(fairing) = config.fairing {
            if let Err(reason) = self.report.fairing_clearance() {
                fitted_label(
                    g,
                    (x, r.bottom() - 33.),
                    right - 80.,
                    12.,
                    RED,
                    BOLD,
                    reason,
                );
            } else {
                g.txt(
                    x,
                    r.bottom() - 33.,
                    12.,
                    STEEL,
                    BOLD,
                    format_args!("Shell {:.0} kg / Shift+J", fairing.shell_mass()),
                );
            }
            return;
        }
        // Keep ratings visible while resizing. Per-unit mass and symmetry
        // count already occupy the status bar above the sliders.
        if matches!(part, Part::BrickCell | Part::GyroPod) {
            let scale = part.equipment_scale(config.tank);
            let s = part.spec();
            let rating = if part == Part::BrickCell {
                format!("Storage  {:.1} EC", s.capacity * scale)
            } else {
                format!(
                    "{:.3} kN m  /  {:.3} EC/s",
                    s.torque * scale * 0.001,
                    s.wheel_drain * scale
                )
            };
            fitted_label(g, (x, r.bottom() - 33.), right, 12., MINT, MONO, &rating);
            return;
        }
        if editing_length {
            let free = g.i.keys[crate::platform::SHIFT] != 0;
            let tip = if free {
                "Shift held  /  Free slide"
            } else {
                "0.25 m  /  Shift for free slide"
            };
            g.txt(
                x,
                r.bottom() - 38.,
                12.,
                if free { MINT } else { STEEL },
                BOLD,
                tip,
            );
            let fine = matches!(window.drag, Some(Drag::Slider(_, _, Some(_))));
            let (hint, tint) = if fine {
                ("Fine control  /  Release to set", AMBER)
            } else {
                ("Drag up or down for fine control", STEEL)
            };
            g.txt(x, r.bottom() - 22., 11., tint, NORMAL, hint);
            return;
        }
        if let Some(ring) = config.separator {
            if ring.charge_g == 0 {
                g.txt(x, r.bottom() - 33., 12., STEEL, BOLD, "Passive release");
            } else {
                let energy = config.hardware(part).ejection_energy;
                g.txt(
                    x,
                    r.bottom() - 33.,
                    12.,
                    STEEL,
                    BOLD,
                    format_args!("Ejection energy  {:.1} kJ", energy * 0.001),
                );
            }
            return;
        }
        if let Some(wing) = config.wing {
            let unit = if copies > 1 { "m^2 each" } else { "m^2" };
            if g.over(contents_key(r, 2)) {
                g.txt(
                    x,
                    r.bottom() - 18.,
                    11.,
                    STEEL,
                    NORMAL,
                    "Trailing edge / Roll",
                );
            }
            g.txt(
                x,
                r.bottom() - 33.,
                12.,
                STEEL,
                BOLD,
                format_args!("Area {:.2} {unit}", wing.area()),
            );
            return;
        }
        if part.box_member() || part.adjustable_shell() {
            g.txt(
                x,
                r.bottom() - 33.,
                12.,
                STEEL,
                MONO,
                format_args!("{:.1} kg dry", config.hardware(part).dry),
            );
            return;
        }
        if (part.tank() || part.adapter() || part.cone())
            && let Some(t) = config.tank_shape(part)
        {
            if part.skewable() {
                key(
                    g,
                    advanced_key(r),
                    if window.advanced { "Basic" } else { "Advanced" },
                    window.advanced,
                );
                g.txt(
                    x + 104.,
                    r.bottom() - 39.,
                    11.,
                    STEEL,
                    MONO,
                    format_args!("{:.2} m^3", t.volume()),
                );
                g.txt(
                    x + 104.,
                    r.bottom() - 24.,
                    11.,
                    STEEL,
                    MONO,
                    format_args!("{:.0} kg dry", config.hardware(part).dry),
                );
                return;
            }
            if let Some(row) = window.fields(part, config).iter().position(|&f| f == Frame)
                && g.over(track(r, part, row))
            {
                g.txt(
                    x,
                    r.bottom() - 18.,
                    11.,
                    STEEL,
                    NORMAL,
                    "Heavier / stiffer / stronger",
                );
            }
            g.txt(
                x,
                r.bottom() - 33.,
                12.,
                STEEL,
                MONO,
                format_args!(
                    "{:.2} m^3  /  {:.0} kg dry",
                    t.volume(),
                    config.hardware(part).dry
                ),
            );
            return;
        }
        if part.spec().ion_kw > 0. {
            g.txt(
                x,
                r.bottom() - 33.,
                12.,
                STEEL,
                BOLD,
                format_args!("{:.1} kW / Vacuum only", part.spec().ion_kw),
            );
            return;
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
            Profile::Adapter { .. } => "Dry shell  /  Shift for free slide",
            Profile::Tank { .. } => "Higher priority drains first",
            _ => "Maximum thrust in flight",
        };
        g.txt(x, r.bottom() - 33., 12., STEEL, BOLD, note);
    }
}

struct FieldReadout {
    part: Part,
    config: Config,
    amounts: [f64; 3],
    targets: [Option<i32>; 2],
    templates: bool,
    thrust: f64,
}

impl Field {
    fn draw(self, g: &mut Canvas, bar: Rect, data: FieldReadout, live: bool) {
        let FieldReadout {
            part,
            config: c,
            amounts: [liquid, oxidizer, solid],
            targets,
            templates,
            thrust,
        } = data;
        let value = self.value(c, part);
        let spec = part.spec();
        let shaft_power = spec.shaft_power_kw();
        let thrust = if part.booster() {
            thrust * c.hardware(part).thrust / spec.thrust
        } else {
            thrust
        };
        let (name, color, amount) = match self {
            SkewX => ("Aft offset X", BLUE, f64::from(value) * 0.01),
            SkewZ => ("Aft offset Z", BLUE, f64::from(value) * 0.01),
            NoseTip => ("Tip diameter", MINT, TankShape::metres(value)),
            NoseCurve if part == Part::TailSpike => ("Tail shape", BLUE, 0.),
            NoseCurve => ("Nose shape", BLUE, 0.),
            Frame if part.packed() => ("Packing", AMBER, 0.),
            Frame => ("Frame", AMBER, 0.),
            TopDiameter if part == Part::TailSpike => {
                ("Base diameter", MINT, TankShape::metres(value))
            }
            TopDiameter => ("Top diameter", MINT, TankShape::metres(value)),
            BottomDiameter if part.cone() => ("Base diameter", MINT, TankShape::metres(value)),
            BottomDiameter => ("Bottom diameter", MINT, TankShape::metres(value)),
            BeamWidth => ("Width", MINT, TankShape::metres(value)),
            Thickness if part == Part::LandingSkid => ("Reach", MINT, TankShape::metres(value)),
            Thickness => ("Thickness", MINT, TankShape::metres(value)),
            CaseDiameter if part.adjustable_shell() => ("Diameter", MINT, TankShape::metres(value)),
            CaseDiameter => ("Case diameter", MINT, TankShape::metres(value)),
            RingDiameter => ("Diameter", MINT, TankShape::metres(value)),
            ExplosiveCharge => ("Explosive charge", AMBER, 0.),
            Reinforcement => ("Reinforcement", BLUE, 0.),
            Height if part.cone() || part == Part::LandingSkid => {
                ("Length", MINT, TankShape::metres(value))
            }
            Height => ("Height", MINT, TankShape::metres(value)),
            Fuel if spec.ion_kw > 0. => ("Xenon", MINT, solid),
            Fuel if c.solid => ("Solid fuel", AMBER, solid),
            Fuel => ("Liquid fuel", MINT, liquid),
            Oxidizer => ("Oxidizer", BLUE, oxidizer),
            Limit if shaft_power > 0. => (
                "Shaft power limit",
                AMBER,
                shaft_power * f64::from(c.limit) / 100.,
            ),
            Limit if crate::air_power::high_speed(spec) => (
                "Design limit",
                AMBER,
                spec.thrust * f64::from(c.limit) / 100000.,
            ),
            Limit if spec.ion_kw > 0. => (
                "Thrust limiter",
                AMBER,
                spec.thrust * f64::from(c.limit) * 10.,
            ),
            Limit => (
                "Thrust limiter",
                AMBER,
                thrust * f64::from(c.limit) / 100000.,
            ),
            Gimbal => ("Gimbal limit", BLUE, c.gimbal_degrees(part)),
            Priority => ("Drain priority", STEEL, 0.),
            Span => ("Span", MINT, c.wing.unwrap().span()),
            RootChord => ("Root chord", MINT, c.wing.unwrap().root()),
            TipChord => ("Tip chord", MINT, c.wing.unwrap().tip()),
            Sweep => ("Sweep", BLUE, 0.),
            FairDiameter => ("Diameter", MINT, f64::from(value) / 100.),
            Barrel => ("Barrel length", MINT, f64::from(value) / 100.),
            FairNose => ("Nose length", MINT, f64::from(value) / 100.),
            Sides => ("Sides", BLUE, 0.),
            Ejection => ("Ejection force", AMBER, 0.),
        };
        let y = bar.y - 20.;
        let right = bar.right() + 39.;
        if self.sizes() {
            let b = sizes::label(bar);
            let hot = g.over(b);
            g.rounded(
                b,
                4.,
                if hot || templates {
                    0x205452ff
                } else {
                    0x223339ff
                },
            );
            g.txt(
                b.x + 4.,
                y + 1.,
                12.,
                MINT,
                BOLD,
                if templates { "Templates  (m)" } else { name },
            );
            g.right(
                b.right() - 5.,
                y + 1.,
                12.,
                MINT,
                BOLD,
                if templates { "x" } else { "v" },
            );
        } else {
            g.txt(bar.x - 38., y, 13., WHITE, BOLD, name);
        }
        if matches!(self, SkewX | SkewZ) {
            g.right(right, y, 13., color, MONO, format_args!("{amount:+.2} m"));
        } else if matches!(self, FairDiameter | Barrel | FairNose) {
            g.right(right, y, 13., color, MONO, format_args!("{amount:.2} m"));
        } else if self == Sides {
            g.right(
                right,
                y,
                13.,
                color,
                MONO,
                format_args!("{value} / {} pieces", c.fairing.unwrap().pieces()),
            );
        } else if self == ExplosiveCharge {
            g.right(right, y, 13., color, MONO, format_args!("{value} g"));
        } else if self == Ejection {
            g.right(right, y, 13., color, MONO, format_args!("{value}%"));
        } else if self.length() {
            // The two right-hand columns have room for millimetres.
            let precision = |um: i32| {
                if self.dimension() && um % 10_000 != 0 {
                    3
                } else {
                    2
                }
            };
            if let Some(fit) = targets
                .into_iter()
                .flatten()
                .min_by_key(|fit| (value - fit).abs())
            {
                if fit == value {
                    g.right(right - 73., y, 12., MINT, BOLD, "Matched");
                } else {
                    g.right(
                        right - 73.,
                        y,
                        12.,
                        STEEL,
                        NORMAL,
                        format_args!("Fit {:.*} m", precision(fit), TankShape::metres(fit)),
                    );
                }
            }
            g.right(
                right,
                y,
                13.,
                color,
                MONO,
                format_args!("{:.*} m", precision(value), amount),
            );
        } else if matches!(self, NoseCurve | Frame | Reinforcement) {
            let hint = if self == NoseCurve {
                match value {
                    0 => "Cone",
                    100 => "Tangent",
                    _ => "Cone / tangent",
                }
            } else {
                match value.cmp(&100) {
                    std::cmp::Ordering::Less => "Lighter",
                    std::cmp::Ordering::Equal => "Standard",
                    std::cmp::Ordering::Greater if part.packed() => "Denser",
                    std::cmp::Ordering::Greater => "Stronger",
                }
            };
            g.right(right - 59., y, 12., STEEL, NORMAL, hint);
            g.right(right, y, 13., color, MONO, format_args!("{value}%"));
        } else if matches!(self, Sweep) {
            let direction = if value < 0 { "Forward" } else { "Aft" };
            if value != 0 {
                g.right(right - 66., y, 12., STEEL, NORMAL, direction);
            }
            g.right(right, y, 13., color, MONO, format_args!("{value} deg"));
        } else if matches!(self, Priority) {
            let hint = if part.booster() {
                "High first"
            } else {
                "-10 to +10"
            };
            let sign = if value > 0 { "+" } else { "" };
            g.right(right - 59., y, 12., STEEL, NORMAL, hint);
            g.right(right, y, 13., color, MONO, format_args!("{sign}{value}"));
        } else {
            let (unit, precision) = match self {
                Limit if shaft_power > 0. => ("kW", 1),
                Limit if spec.ion_kw > 0. => ("mN", 1),
                Limit => ("kN", 1),
                Gimbal => ("deg", 2),
                _ => ("kg", 1),
            };
            g.right(
                right - 59.,
                y,
                12.,
                STEEL,
                MONO,
                format_args!("{amount:.precision$} {unit}"),
            );
            g.right(right, y, 13., color, MONO, format_args!("{value}%"));
        }
        if templates {
            return;
        }
        slider(g, bar, self.position(value), color, live);
        for fit in targets.into_iter().flatten() {
            let x = bar.x + bar.w * self.position(fit);
            g.line((x, bar.cy() - 13.), (x, bar.cy() - 8.), 2., AMBER);
            g.line((x, bar.cy() + 8.), (x, bar.cy() + 13.), 2., AMBER);
        }
    }
}

pub(super) fn slider(g: &mut Canvas, bar: Rect, t: f32, color: Color, live: bool) {
    key(g, step_key(bar, false), "-", false);
    key(g, step_key(bar, true), "+", false);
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
    fn stack_separator_edits_snap_to_both_sockets_and_undo_in_both_rooms() {
        for hangar in [false, true] {
            let craft = Craft::decode(
                "KSP21 0 0 Ba[1.25:1.905:2:M:100:0]~0305a[1.25:20:100]Ba[2.5:1.25:2:M:100:0]",
            )
            .unwrap();
            let mut e = Editor::with_design(craft.clone(), "Separation", hangar);
            // Look squarely at the thin ring between the two wider tanks.
            e.orbit.yaw = -std::f64::consts::FRAC_PI_2;
            e.orbit.elevation = 0.;
            let panel = open(&mut e, 1);
            let part = Part::StackSeparator;
            let bar = track(panel, part, 0);
            let before = e.report.mass;
            let mut drag = |value, pressed, released| {
                draw(
                    &mut e,
                    Input {
                        mx: bar.x + bar.w * RingDiameter.position(value),
                        my: bar.cy(),
                        pressed,
                        released,
                        down: !released,
                        ..test_input()
                    },
                )
            };
            let first = drag(1_920_000, true, false);
            assert!(first.texts.iter().any(|t| t.text == "1.905 m"));
            drag(2_490_000, false, true);
            assert_eq!(e.report.instances()[1].width(), 2.5);
            assert!(e.report.mass > before);
            assert_eq!(e.undo.len(), 1);
            let charge = track(panel, part, 1);
            let frame = click(&mut e, rect(charge.x - 1., charge.y, 2., charge.h));
            assert!(frame.texts.iter().any(|t| t.text == "Passive release"));
            click(&mut e, step_key(charge, true));
            let frame = click(&mut e, step_key(track(panel, part, 2), true));
            for text in [
                "Diameter",
                "Explosive charge",
                "1 g",
                "Reinforcement",
                "101%",
                "Ejection energy  0.1 kJ",
            ] {
                assert!(frame.texts.iter().any(|t| t.text == text), "{text}");
            }
            click(&mut e, toggle(panel, true));
            let config = e.craft.config(1).unwrap();
            assert!(config.crossfeed);
            assert_eq!(
                config.separator,
                Some(SeparationRing {
                    diameter_um: 2_500_000,
                    charge_g: 1,
                    reinforcement_pct: 101,
                })
            );
            let edited = e.craft.clone();
            click(&mut e, reset(panel));
            assert_eq!(e.craft, craft);
            hit(&mut e, b'Z');
            assert_eq!(e.craft, edited);
            hit(&mut e, b'Y');
            assert_eq!(e.craft, craft);
        }
    }

    #[test]
    fn fairing_controls_edit_modes_dimensions_and_reset() {
        let mut craft = Craft::empty();
        craft.insert(Part::Fairing, 0).unwrap();
        let mut editor = Editor::default();
        editor.replace(craft);
        editor.capture_config(0).unwrap();
        let original = editor.craft.config(0).unwrap();
        assert!(editable(Part::Fairing));
        assert_eq!(
            Field::fields(Part::Fairing, original),
            &[FairDiameter, Barrel, FairNose, Sides, Ejection]
        );
        let input = test_input();
        let mut frame = Frame::default();
        let g = Canvas::new(&mut frame, &input);
        let r = editor
            .part_window
            .unwrap()
            .bounds(&g, Part::Fairing, original);
        assert_eq!(editor.part_window.unwrap().cutaway(&editor.craft), Some(0));
        let instances = editor.report.instances().to_vec();
        click(&mut editor, cutaway_key(r));
        assert_eq!(editor.part_window.unwrap().cutaway(&editor.craft), None);
        assert_eq!(editor.report.instances(), instances);
        click(&mut editor, cutaway_key(r));
        assert_eq!(editor.part_window.unwrap().cutaway(&editor.craft), Some(0));
        click(&mut editor, toggle(r, true));
        click(&mut editor, fairing_mode_key(r, 1));
        click(&mut editor, step_key(track(r, Part::Fairing, 3), true));
        let changed = editor.craft.config(0).unwrap().fairing.unwrap();
        assert!(changed.clamshell && !changed.staged);
        assert_eq!(changed.sides, (original.fairing.unwrap().sides + 1).min(6));
        let mut config = editor.craft.config(0).unwrap();
        FairDiameter.set(&mut config, Part::Fairing, i32::MAX);
        Barrel.set(&mut config, Part::Fairing, i32::MIN);
        FairNose.set(&mut config, Part::Fairing, i32::MAX);
        Ejection.set(&mut config, Part::Fairing, 0);
        let f = config.fairing.unwrap();
        assert_eq!(
            (f.diameter_cm, f.barrel_cm, f.nose_cm, f.ejection),
            (800, 25, 1000, 1)
        );
        click(&mut editor, reset(r));
        assert_eq!(editor.craft.config(0).unwrap(), original);
    }

    #[test]
    fn full_description_fits_read_only_settings_and_long_generic_text() {
        use crate::platform::measure;
        use crate::ui_scale::UiScale;
        let input = test_input();
        let mut craft = Craft::empty();
        craft.insert(Part::Cabin, 0).unwrap();
        let mut editor = Editor::default();
        editor.replace(craft.clone());
        assert!(!editable(Part::Cabin));
        let history = editor.undo.len();
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut frame = Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            let window = Window {
                index: 0,
                at: (300., 100.),
                drag: None,
                thrust: [0.; 2],
                travel: None,
                cutaway: true,
                templates: None,
                advanced: false,
            };
            editor.part_window = Some(window);
            let right = (window
                .bounds(&g, Part::Cabin, craft.config(0).unwrap())
                .right()
                - 14.)
                * g.scale;
            editor.draw_part_window(&mut g);
            let label =
                g.f.texts
                    .iter()
                    .find(|t| t.text == Part::Cabin.spec().kind.as_ref())
                    .unwrap();
            assert!(label.x + measure(&label.text, label.size, label.font) <= right);
            assert_eq!(label.size, 13. * g.scale);
            assert_eq!(editor.craft, craft);
            assert_eq!(editor.undo.len(), history);
            // Force the long-description fit in both font variants,
            // independent of what the locally installed catalogue contains.
            let long = "Original civilian laboratory exterior description ".repeat(5);
            for (font, normal_size) in [(MONO, 12.), (BOLD, 13.)] {
                let mut frame = Frame::default();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                fitted_label(&mut g, (10., 12.), 190., normal_size, WHITE, font, &long);
                let label = &g.f.texts[0];
                assert_eq!(label.text, long);
                assert_eq!(label.font, font);
                assert!(label.size < normal_size * g.scale);
                assert!(label.x + measure(&label.text, label.size, label.font) <= 190. * g.scale);
                fitted_label(
                    &mut g,
                    (10., 32.),
                    190.,
                    normal_size,
                    WHITE,
                    font,
                    "Laboratory",
                );
                assert_eq!(g.f.texts[1].size, normal_size * g.scale);
            }
        }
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
    fn drag_part_window_in_bay_and_hangar() {
        for horizontal in [false, true] {
            let craft = Craft::decode("KSP7 0 Ba").unwrap();
            let mut e = Editor::with_design(craft.clone(), "Tank", horizontal);
            let orbit = (e.orbit.yaw, e.orbit.elevation, e.orbit.zoom);
            let panel = open(&mut e, 0);
            let position = |e: &Editor| {
                e.part_window.unwrap().bounds(
                    &Canvas::new(&mut Frame::default(), &test_input()),
                    Tank,
                    e.craft.config(0).unwrap(),
                )
            };
            let drag = |e: &mut Editor, x, y, pressed, released: bool| {
                draw(
                    e,
                    Input {
                        mx: x + 81.,
                        my: y + 14.,
                        down: !released,
                        pressed,
                        released,
                        ..test_input()
                    },
                );
            };
            // Grab away from the title's centre, cross the craft, then
            // cross the palette. The window retains the original grab point.
            drag(&mut e, panel.x, panel.y, true, false);
            assert!(e.part_window.unwrap().dragging());
            drag(&mut e, 570., 262., false, false);
            let moving = position(&e);
            assert_eq!((moving.x, moving.y), (570., 262.));
            drag(&mut e, -40., 820., false, false);
            let edge = position(&e);
            assert!(edge.x >= LEFT && edge.bottom() <= test_input().height - FOOT);
            drag(&mut e, 320., 235., false, true);
            draw(&mut e, test_input());
            let moved = position(&e);
            assert_eq!((moved.x, moved.y), (320., 235.));
            assert!(!e.part_window.unwrap().dragging());
            assert_eq!((e.orbit.yaw, e.orbit.elevation, e.orbit.zoom), orbit);
            assert_eq!(e.selected, Some(0));
            assert_eq!(e.craft, craft);
            assert!(e.undo.is_empty());

            click(&mut e, track(moved, Tank, 0));
            assert_eq!(e.craft.config(0).unwrap().fuel, 50);
            assert_eq!(e.undo.len(), 1);
            click(&mut e, close(moved));
            assert!(e.part_window.is_none());
        }
    }

    #[test]
    fn tank_template_selects_an_exact_diameter_with_one_undo() {
        for horizontal in [true, false] {
            let c = Craft::decode("KSP15 0 BaBa[1.112345:1.905:2:M]").unwrap();
            let mut e = Editor::with_design(c.clone(), "Sizes", horizontal);
            let bar = track(open(&mut e, 0), Tank, 3);
            click(&mut e, sizes::label(bar));
            assert!(e.part_window.unwrap().templates.is_some());
            click(&mut e, sizes::button(bar, 0));
            assert_eq!(e.craft.config(0).unwrap().tank.unwrap().top_um, 1_112_345);
            hit(&mut e, b'Z');
            assert_eq!(e.craft, c);
        }
    }

    #[test]
    fn inline_fit_and_quarter_metres_release_with_shift_mid_drag() {
        for hangar in [false, true] {
            let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
            craft.insert(Part::NineMerlin, 2).unwrap();
            let mut e = Editor::with_design(craft.clone(), "Snap", hangar);
            let panel = open(&mut e, 1);
            let bar = track(panel, Tank, 4);
            let drag = |e: &mut Editor, cm, pressed, shift, released: bool| {
                let mut input = Input {
                    mx: bar.x + bar.w * BottomDiameter.position(cm * 10_000),
                    my: bar.cy(),
                    pressed,
                    down: !released,
                    released,
                    ..test_input()
                };
                input.keys[crate::platform::SHIFT] = u8::from(shift);
                let frame = draw(e, input);
                let t = e.craft.config(1).unwrap().tank_shape(Tank).unwrap();
                assert_eq!(t.top_um, 1_250_000);
                (t.bottom_um / 10_000, frame)
            };
            assert_eq!(drag(&mut e, 312, true, false, false).0, 300);
            let (cm, frame) = drag(&mut e, 377, false, false, false);
            assert_eq!(cm, 370);
            assert_eq!(
                frame.texts.iter().filter(|t| t.text == "Matched").count(),
                2
            );
            assert_eq!(drag(&mut e, 377, false, true, false).0, 377);
            assert_eq!(drag(&mut e, 377, false, false, true).0, 370);
            assert_eq!(e.undo.len(), 1);
            hit(&mut e, b'Z');
            assert_eq!(e.craft, craft);
        }
    }

    #[test]
    fn pulling_off_the_track_reaches_high_quarter_steps_and_live_millimetres() {
        for hangar in [false, true] {
            let craft = Craft::decode("KSP7 0 Ba").unwrap();
            let mut e = Editor::with_design(craft.clone(), "Fine", hangar);
            let bar = track(open(&mut e, 0), Tank, 5);
            let sample = |e: &mut Editor, dx: f32, dy: f32, pressed, free, released: bool| {
                let mut input = Input {
                    mx: bar.right() + dx,
                    my: bar.cy() + dy,
                    pressed,
                    down: !released,
                    released,
                    ..test_input()
                };
                input.keys[crate::platform::SHIFT] = u8::from(free);
                let frame = draw(e, input);
                if dy != 0. && !released {
                    assert!(
                        frame
                            .texts
                            .iter()
                            .any(|t| t.text == "Fine control  /  Release to set")
                    );
                }
                e.craft
                    .config(0)
                    .unwrap()
                    .tank_shape(Tank)
                    .unwrap()
                    .height_um
            };
            assert_eq!(sample(&mut e, 0., 0., true, false, false), 65_000_000);
            assert_eq!(sample(&mut e, 0., -40., false, false, false), 65_000_000);
            for step in 1..=5 {
                assert_eq!(
                    sample(&mut e, -10. * step as f32, -40., false, false, false),
                    65_000_000 - 250_000 * step
                );
            }
            assert_eq!(sample(&mut e, -53., -40., false, true, true), 63_747_000);
            assert_eq!(e.undo.len(), 1);
            hit(&mut e, b'Z');
            assert_eq!(e.craft, craft);
        }
    }

    #[test]
    fn measured_crew_socket_survives_resize_undo_reload_and_launch() {
        let design = include_str!("../../examples/adapter-fit.craft");
        let original = Craft::decode(design).unwrap();
        assert_eq!(original.encode(), design.trim());
        for hangar in [false, true] {
            let mut e = Editor::with_design(original.clone(), "Fit", hangar);
            let panel = open(&mut e, 1);
            let bar = track(panel, original.part(1).unwrap(), 0);
            click(&mut e, step_key(bar, true));
            assert_eq!(e.craft.config(1).unwrap().tank.unwrap().top_um, 1_915_000);
            let frame = draw(&mut e, test_input());
            assert!(frame.texts.iter().any(|t| t.text == "Fit 1.905 m"));
            let at = bar.x + bar.w * TopDiameter.position(1_890_000);
            click(&mut e, rect(at - 1., bar.y, 2., bar.h));
            let frame = draw(&mut e, test_input());
            assert!(frame.texts.iter().any(|t| t.text == "1.905 m"));
            assert_eq!(
                frame.texts.iter().filter(|t| t.text == "Matched").count(),
                2
            );
            assert_eq!(e.craft, original);
            hit(&mut e, b'Z');
            assert_eq!(e.craft.config(1).unwrap().tank.unwrap().top_um, 1_915_000);
            hit(&mut e, b'Z');
            assert_eq!(e.craft, original);
            let loaded = Craft::decode(&e.craft.encode()).unwrap();
            let mut flight = astral_explorers::flight::Flight::try_new(&loaded).unwrap();
            flight.launch();
            flight.step(0.1);
            let p = &flight.display_group().instances;
            assert_eq!(p[1].hardware().top_width, p[0].hardware().bottom_width);
            assert_eq!(p[1].hardware().bottom_width, p[2].hardware().top_width);
        }
    }

    #[test]
    fn adapter_between_dissimilar_faces_snaps_in_both_directions() {
        let c = Craft::decode("KSP15 0 AaBa[1.25:3.03:2:M]IaBa[0.99:1.25:1.7:M]Da").unwrap();
        let original = c.clone();
        let mut e = Editor::with_design(c, "Fit", false);
        let panel = open(&mut e, 2);
        for (i, field, value) in [
            (0, TopDiameter, 308),
            (1, BottomDiameter, 103),
            (2, Height, 142),
        ] {
            let bar = track(panel, Part::Adapter, i);
            click(
                &mut e,
                rect(
                    bar.x + bar.w * field.position(value * 10_000) - 1.,
                    bar.y,
                    2.,
                    bar.h,
                ),
            );
        }
        let t = e.craft.config(2).unwrap().tank.unwrap();
        assert_eq!(
            (t.top_um, t.bottom_um, t.height_um),
            (3_030_000, 990_000, 1_500_000)
        );
        assert_eq!(e.report.instances()[2].hardware().fuel, 0.);
        assert_eq!(
            Sockets::at(e.report.instances(), 1).target(BottomDiameter),
            Some(3_030_000)
        );
        assert_eq!(
            Sockets::at(e.report.instances(), 3).target(TopDiameter),
            Some(990_000)
        );
        click(&mut e, reset(panel));
        assert_eq!(e.craft, original);
    }

    #[test]
    fn inline_solid_case_snaps_to_either_face_in_both_rooms() {
        for hangar in [false, true] {
            let craft =
                Craft::decode("KSP15 0 AaBa[1.25:3.03:2:M]~01A5a[3.4:3.4:5:M]Ia[3.2:1.25:2:M]Da")
                    .unwrap();
            let mut e = Editor::with_design(craft.clone(), "Solid fit", hangar);
            let panel = open(&mut e, 2);
            let bar = track(panel, Part::PSOM, 2);
            assert_eq!(
                Sockets::at(e.report.instances(), 2).targets(CaseDiameter),
                [Some(3_030_000), Some(3_200_000)]
            );
            let drag = |e: &mut Editor, cm, pressed, shift, released: bool| {
                let mut input = Input {
                    mx: bar.x + bar.w * CaseDiameter.position(cm * 10_000),
                    my: bar.cy(),
                    pressed,
                    down: !released,
                    released,
                    ..test_input()
                };
                input.keys[crate::platform::SHIFT] = u8::from(shift);
                let frame = draw(e, input);
                let t = e.craft.config(2).unwrap().tank_shape(Part::PSOM).unwrap();
                assert_eq!(t.top_um, t.bottom_um);
                (t.top_um / 10_000, frame)
            };
            let (cm, frame) = drag(&mut e, 305, true, false, false);
            assert_eq!(cm, 303);
            assert!(frame.texts.iter().any(|t| t.text == "Matched"));
            assert_eq!(drag(&mut e, 312, false, false, false).0, 320);
            assert_eq!(drag(&mut e, 312, false, true, false).0, 312);
            assert_eq!(drag(&mut e, 312, false, false, true).0, 320);
            assert_eq!(e.undo.len(), 1);
            hit(&mut e, b'Z');
            assert_eq!(e.craft, craft);
        }
    }

    #[test]
    fn adjustable_tank_contents_geometry_and_reset_follow_undo() {
        let mut e = Editor::with_design(Craft::decode("KSP7 0 AaBaDa").unwrap(), "Test", false);
        let panel = open(&mut e, 1);
        let original = e.craft.clone();
        click(&mut e, step_key(track(panel, Tank, 3), false));
        click(&mut e, step_key(track(panel, Tank, 4), true));
        click(&mut e, step_key(track(panel, Tank, 5), true));
        let shape = e.craft.config(1).unwrap().tank.unwrap();
        assert_eq!(
            (shape.top_um, shape.bottom_um, shape.height_um),
            (1_240_000, 1_260_000, 1_710_000)
        );
        assert_eq!(e.undo.len(), 3);
        click(&mut e, contents_key(panel, 1));
        let lf = e.craft.config(1).unwrap().amounts(Tank);
        assert!(lf[0] > 0. && lf[1] == 0.);
        assert_eq!(e.report.dv, 0.);
        click(&mut e, contents_key(panel, 2));
        let ox = e.craft.config(1).unwrap().amounts(Tank);
        assert_eq!(ox, [0., lf[0], 0.]);
        click(&mut e, contents_key(panel, 0));
        assert!(e.report.dv > 0.);
        let design = e.craft.clone();
        let flight =
            astral_explorers::flight::Flight::try_new(&Craft::decode(&design.encode()).unwrap())
                .unwrap();
        assert_eq!(flight.display_group().instances[1].tank, Some(shape));
        click(&mut e, reset(panel));
        assert_eq!(e.craft, original);
        hit(&mut e, b'Z');
        assert_eq!(e.craft, design);
    }

    #[test]
    fn wren_limit_uses_installed_power_and_survives_reload() {
        for (part, half) in [(Part::WrenProp, "70.0 kW"), (Part::WrenProp180, "90.0 kW")] {
            let mut craft = Craft::empty();
            craft.insert(Part::WrenCabin, 0).unwrap();
            craft.insert(part, 0).unwrap();
            for hangar in [false, true] {
                let mut e = Editor::with_design(craft.clone(), "Nose engine", hangar);
                let panel = open(&mut e, 0);
                let frame = click(&mut e, track(panel, part, 0));
                for text in ["Shaft power limit", half, "50%"] {
                    assert!(frame.texts.iter().any(|t| t.text == text), "{text}");
                }
                let restored = Craft::decode(&e.craft.encode()).unwrap();
                assert_eq!(restored.config(0).unwrap().limit, 50);
                hit(&mut e, b'Z');
                assert_eq!(e.craft, craft);
            }
        }
    }

    #[test]
    fn caravan_limiter_displays_the_selected_shaft_power() {
        let part = Part::CaravanTurboprop;
        let mut craft = Craft::empty();
        craft.insert(Part::DoveLfFuselage, 0).unwrap();
        craft.insert(part, 1).unwrap();
        for hangar in [false, true] {
            let mut e = Editor::with_design(craft.clone(), "Caravan controls", hangar);
            let panel = open(&mut e, 1);
            let frame = draw(&mut e, test_input());
            for text in ["Shaft power limit", "647.0 kW", "100%"] {
                assert!(frame.texts.iter().any(|t| t.text == text), "{text}");
            }
            let bar = track(panel, part, 0);
            let frame = click(&mut e, bar);
            for text in ["Shaft power limit", "323.5 kW", "50%"] {
                assert!(frame.texts.iter().any(|t| t.text == text), "{text}");
            }
            assert!(!frame.texts.iter().any(|t| t.text == "Thrust limiter"));
            assert_eq!(e.craft.config(1).unwrap().limit, 50);
            let frame = click(&mut e, rect(bar.x - 1., bar.y, 2., bar.h));
            assert!(frame.texts.iter().any(|t| t.text == "0.0 kW"));
            assert_eq!(e.craft.config(1).unwrap().limit, 0);
            let frame = click(&mut e, rect(bar.right() - 1., bar.y, 2., bar.h));
            assert!(frame.texts.iter().any(|t| t.text == "647.0 kW"));
            assert_eq!(e.craft, craft);
            hit(&mut e, b'Z');
            assert_eq!(e.craft.config(1).unwrap().limit, 0);
            hit(&mut e, b'Z');
            assert_eq!(e.craft.config(1).unwrap().limit, 50);
            hit(&mut e, b'Z');
            assert_eq!(e.craft, craft);
        }
    }

    #[test]
    fn ion_engine_window_shows_only_xenon_and_vacuum_thrust_limit() {
        for hangar in [false, true] {
            let mut craft = Craft::empty();
            craft.insert(Part::FriendshipCommand, 0).unwrap();
            craft.insert(Part::NSTAR, 1).unwrap();
            let mut e = Editor::with_design(craft, "Ion controls", hangar);
            e.open_part(&Canvas::new(&mut Frame::default(), &test_input()), 1);
            let config = e.craft.config(1).unwrap();
            let panel = e.part_window.unwrap().bounds(
                &Canvas::new(&mut Frame::default(), &test_input()),
                Part::NSTAR,
                config,
            );
            let mut frame = Frame::default();
            e.draw_part_window(&mut Canvas::new(&mut frame, &test_input()));
            for text in [
                "Xenon",
                "81.5 kg",
                "Thrust limiter",
                "92.0 mN",
                "2.5 kW / Vacuum only",
            ] {
                assert!(frame.texts.iter().any(|t| t.text == text), "{text}");
            }
            for text in ["Role", "RCS", "Gimbal limit", "Design engine"] {
                assert!(!frame.texts.iter().any(|t| t.text == text), "{text}");
            }
            click(&mut e, step_key(track(panel, Part::NSTAR, 0), false));
            let frame = click(&mut e, step_key(track(panel, Part::NSTAR, 1), false));
            assert_eq!(e.craft.config(1).unwrap().fuel, 99);
            assert_eq!(e.craft.config(1).unwrap().limit, 99);
            assert!(frame.texts.iter().any(|t| t.text == "91.1 mN"));
            hit(&mut e, b'Z');
            hit(&mut e, b'Z');
            assert_eq!(e.craft.config(1).unwrap(), config);
        }
    }

    #[test]
    fn capture_tanks_use_visible_presets_and_match_the_mercury_socket() {
        for hangar in [false, true] {
            for booster in [false, true] {
                let mut e = Editor::with_design(Craft::empty(), "Capture", hangar);
                e.capture_tank(booster).unwrap();
                assert_eq!(e.is_hangar(), hangar);
                assert_eq!(e.craft.part(0), Some(Part::FriendshipCommand));
                assert_eq!(
                    e.craft.part(1),
                    Part::from_code(if booster { 685 } else { 684 })
                );
                let selected = e.selected.unwrap();
                if booster {
                    assert_eq!(e.craft.part(selected), Some(Part::PSOM));
                } else {
                    assert_eq!(selected, 1);
                    assert_eq!(e.craft.part(2), Part::from_code(685));
                    let sockets = Sockets::at(e.report.instances(), selected);
                    assert_eq!(sockets.target(TopDiameter), Some(1_905_000));
                    assert_eq!(sockets.target(BottomDiameter), Some(2_500_000));
                    let shape = e.craft.config(selected).unwrap().tank.unwrap();
                    assert_eq!([shape.top_um, shape.bottom_um], [1_905_000, 2_500_000]);
                    let panel = e.part_window.unwrap().bounds(
                        &Canvas::new(&mut Frame::default(), &test_input()),
                        e.craft.part(selected).unwrap(),
                        e.craft.config(selected).unwrap(),
                    );
                    let bar = track(panel, e.craft.part(selected).unwrap(), 3);
                    click(&mut e, step_key(bar, true));
                    assert_eq!(
                        e.craft.config(selected).unwrap().tank.unwrap().top_um,
                        1_915_000
                    );
                    let at = bar.x + bar.w * TopDiameter.position(1_890_000);
                    let frame = click(&mut e, rect(at - 1., bar.y, 2., bar.h));
                    assert_eq!(
                        e.craft.config(selected).unwrap().tank.unwrap().top_um,
                        1_905_000
                    );
                    assert!(frame.texts.iter().any(|t| t.text == "1.905 m"));
                }
            }
        }
    }

    #[test]
    fn adjustable_booster_changes_each_copy_and_fits_at_both_scales() {
        use crate::ui_scale::UiScale;
        let mut e = Editor::default();
        e.capture_tank(false).unwrap();
        let part = Part::PSOM;
        let index = (0..e.craft.count())
            .find(|&i| e.craft.part(i) == Some(part))
            .unwrap();
        e.open_part(&Canvas::new(&mut Frame::default(), &test_input()), index);
        let window = e.part_window.unwrap();
        let original = e.craft.config(index).unwrap();
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut f = Frame::default();
            let input = test_input();
            let g = Canvas::scaled(&mut f, &input, scale);
            for solid in [true, false] {
                let r = window.bounds(&g, part, Config { solid, ..original });
                assert!(r.x > LEFT && r.right() < g.w - RIGHT && r.bottom() <= g.h - FOOT);
            }
        }
        let panel = window.bounds(
            &Canvas::new(&mut Frame::default(), &test_input()),
            part,
            original,
        );
        let start = e.report.mass;
        click(&mut e, step_key(track(panel, part, 2), true));
        click(&mut e, step_key(track(panel, part, 3), true));
        assert!(e.report.mass > start);
        let copies = e.report.instances().iter().filter(|v| v.index == index);
        assert_eq!(copies.clone().count(), 2);
        for p in copies {
            assert_eq!(p.width(), 1.16);
            assert_eq!(p.height(), 5.31);
        }
        hit(&mut e, b'Z');
        hit(&mut e, b'Z');
        assert_eq!(e.craft.config(index).unwrap(), original);
    }

    #[test]
    fn solid_booster_readout_tracks_case_and_estimate_pressure() {
        use crate::{platform::measure, ui_scale::UiScale};
        let mut e = Editor::default();
        e.capture_tank(true).unwrap();
        let index = e.selected.unwrap();
        let part = Part::PSOM;
        let scaled = e.craft.config(index).unwrap();
        let stock = Config::for_part(part);
        for (config, sea_level, summary) in [
            (stock, false, "50.0 s / Peak 775.4 kN"),
            (stock, true, "50.0 s / Peak 718.0 kN"),
            (scaled, false, "25.0 s / Peak 279.2 kN"),
            (scaled, true, "25.0 s / Peak 258.5 kN"),
            (
                Config { fuel: 50, ..scaled },
                false,
                "12.5 s / Peak 279.2 kN",
            ),
            (
                Config {
                    limit: 50,
                    ..scaled
                },
                false,
                "50.0 s / Peak 139.6 kN",
            ),
            (Config { fuel: 0, ..scaled }, false, "0.0 s / Peak 0.0 kN"),
            (Config { limit: 0, ..scaled }, false, "0.0 s / Peak 0.0 kN"),
        ] {
            e.craft.set_config(index, config).unwrap();
            e.estimates.sea_level = sea_level;
            for scale in [UiScale::MIN, UiScale::MAX] {
                let mut frame = Frame::default();
                let input = test_input();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                let r = e.part_window.unwrap().bounds(&g, part, config);
                assert!(r.bottom() <= g.h - FOOT);
                e.draw_part_window(&mut g);
                let texts = &g.f.texts[..g.text_count];
                let find = |name: &str| texts.iter().find(|t| t.text == name).unwrap();
                let heading = find("Thrust profile");
                let summary = find(summary);
                let right = |t: &crate::platform::Text| t.x + measure(&t.text, t.size, t.font);
                assert!(right(heading) < summary.x);
                assert!(right(summary) <= r.right() * g.scale);
                let trace: Vec<_> =
                    g.f.vertices
                        .iter()
                        .filter(|v| {
                            v.color == AMBER
                                && v.y > heading.y + heading.size
                                && v.y < reset(r).y * g.scale
                        })
                        .collect();
                assert_eq!(trace.len(), 24, "four segments in the PSOM trace");
                assert!(trace[0].y - trace[1].y > 20. * g.scale, "ignition rise");
                assert!(trace[19].y - trace[18].y > 16. * g.scale, "tail-off");
            }
        }
    }

    #[test]
    fn frame_and_nose_fields_use_distinct_bounds_and_preserve_other_settings() {
        let nose = Part::NeedleNose;
        let mut c = Config::for_part(nose);
        let original = c.tank_shape(nose).unwrap();
        assert_eq!((original.nose_curve, original.frame_pct), (75, 100));
        assert_eq!(
            Field::fields(nose, c),
            &[NoseTip, BottomDiameter, Height, NoseCurve, Field::Frame]
        );
        NoseTip.set(&mut c, nose, i32::MAX);
        NoseCurve.set(&mut c, nose, 0);
        Field::Frame.set(&mut c, nose, i32::MAX);
        let shape = c.tank_shape(nose).unwrap();
        assert_eq!(shape.top_um, *TankShape::TIP.end());
        assert_eq!(shape.bottom_um, original.bottom_um);
        assert_eq!((shape.nose_curve, shape.frame_pct), (0, 200));
        NoseTip.set(&mut c, nose, 0);
        Field::Frame.set(&mut c, nose, 0);
        let shape = c.tank_shape(nose).unwrap();
        assert_eq!(shape.top_um, *TankShape::TIP.start());
        assert_eq!(shape.frame_pct, 50);
        assert_eq!(
            NoseTip.drag(NoseTip.position(100_000), false, Sockets::default()),
            100_000
        );

        for part in [Tank, Part::SIITaper, Part::PSOM, nose] {
            let fields = Field::fields(part, Config::for_part(part));
            assert_eq!(fields.contains(&Field::Frame), part != Part::PSOM);
        }
    }

    #[test]
    fn tip_and_base_controls_follow_the_closed_end_of_the_cone() {
        for p in [Part::VectorNose, Part::CrownNose, Part::TailSpike] {
            let mut c = Config::for_part(p);
            let base = if p == Part::TailSpike {
                TopDiameter
            } else {
                BottomDiameter
            };
            assert!(editable(p) && Field::fields(p, c).contains(&base));
            base.set(&mut c, p, 1_125_000);
            NoseTip.set(&mut c, p, 96_000);
            NoseCurve.set(&mut c, p, 82);
            let t = c.tank.unwrap();
            assert!(t.valid(p));
            assert_eq!(base.value(c, p), 1_125_000);
            assert_eq!(NoseTip.value(c, p), 96_000);
            assert_eq!(t.nose_curve, 82);
        }
    }

    #[test]
    fn adjustable_parts_in_every_category_and_live_skid_and_ballast_sizes() {
        use craft::PartCategory::*;
        for category in [
            Pods,
            FuelTanks,
            Engines,
            Control,
            Structural,
            Coupling,
            Aerodynamics,
            Ground,
            Electrical,
            Utility,
        ] {
            assert!(
                craft::parts()
                    .iter()
                    .any(|&p| p.category() == category && editable(p) && !p.robotic()),
                "{category:?}"
            );
        }
        for (part, field, label) in [
            (Part::LandingSkid, Thickness, "Reach"),
            (Part::TrimBlock, Field::Frame, "Packing"),
            (Part::BrickCell, Field::Frame, "Packing"),
            (Part::GyroPod, Field::Frame, "Packing"),
        ] {
            let mut c = Craft::empty();
            c.insert(Part::Core, 0).unwrap();
            let i = c.attach(part, 0, 0, 0, 1).unwrap();
            let mut e = Editor::with_design(c.clone(), "Mount", false);
            e.orbit.yaw = 0.;
            let mass = e.report.mass;
            let panel = open(&mut e, i);
            let row = Field::fields(part, c.config(i).unwrap())
                .iter()
                .position(|&f| f == field)
                .unwrap();
            let f = click(&mut e, step_key(track(panel, part, row), true));
            assert!(f.texts.iter().any(|t| t.text == label));
            if part == Part::BrickCell {
                assert!(f.texts.iter().any(|t| t.text.starts_with("Storage  ")));
            } else if part == Part::GyroPod {
                assert!(f.texts.iter().any(|t| t.text.ends_with(" EC/s")));
            }
            assert!(e.report.mass > mass);
            hit(&mut e, b'Z');
            assert_eq!(e.craft, c);
        }
    }

    #[test]
    fn footer_sums_the_installed_charge_of_every_battery_copy() {
        use astral_explorers::flight::Flight;
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        let part = Part::BrickCell;
        let index = c.attach(part, 0, 0, 0, 2).unwrap();
        let mut e = Editor::with_design(c, "Power", false);
        let check = |e: &mut Editor, expected: f64| {
            assert_eq!(
                Flight::try_new(&e.craft).unwrap().electricity().charge,
                expected
            );
            let f = draw(e, test_input());
            let label = format!("{expected:.0} EC");
            assert!(f.texts.iter().any(|t| t.text == label));
        };
        check(&mut e, 200.);
        e.capture_config(index).unwrap();
        let cfg = e.craft.config(index).unwrap();
        let row = Field::fields(part, cfg)
            .iter()
            .position(|&f| f == Field::Frame)
            .unwrap();
        let input = test_input();
        let panel = e
            .part_window
            .unwrap()
            .layout(input.width, input.height, part, cfg);
        click(&mut e, step_key(track(panel, part, row), true));
        check(&mut e, 202.);
        hit(&mut e, b'Z');
        check(&mut e, 200.);
    }

    #[test]
    fn skew_controls_open_only_on_request_and_support_undo() {
        let mut e = Editor::default();
        let p = Part::Spine;
        let mut craft = Craft::empty();
        craft.insert(p, 0).unwrap();
        e.replace(craft.clone());
        let basic = open(&mut e, 0);
        assert!(!e.part_window.unwrap().advanced);
        let frame = click(&mut e, advanced_key(basic));
        assert!(frame.texts.iter().any(|t| t.text == "Aft offset Z"));
        let window = e.part_window.unwrap();
        let cfg = e.craft.config(0).unwrap();
        let input = test_input();
        let panel = window.layout(input.width, input.height, p, cfg);
        let row = window
            .fields(p, cfg)
            .iter()
            .position(|f| *f == SkewX)
            .unwrap();
        click(&mut e, step_key(track(panel, p, row), false));
        assert_eq!(e.craft.config(0).unwrap().tank.unwrap().skew_cm, [-1, 0]);
        hit(&mut e, b'Z');
        assert_eq!(e.craft, craft);
        assert!(Part::SparFuselage.skewable());
        assert!(!Part::TailSpike.skewable());
    }

    #[test]
    fn resizing_across_a_weld_is_one_reversible_gesture() {
        let bare = Craft::decode("KSP7 0 BaBaBaDa 0,90,0,2,0,0,BaBaBa").unwrap();
        let craft = bare.with_welds(vec![[2, 6], [2, 9]]).unwrap();
        for cancel in [false, true] {
            let mut editor = Editor::with_design(craft.clone(), "Refit", false);
            editor.capture_config(0).unwrap();
            let part = craft.part(0).unwrap();
            let cfg = craft.config(0).unwrap();
            let row = Field::fields(part, cfg)
                .iter()
                .position(|&f| f == Height)
                .unwrap();
            let input = test_input();
            let panel = editor
                .part_window
                .unwrap()
                .layout(input.width, input.height, part, cfg);
            let bar = track(panel, part, row);
            let drag = |value, pressed, released: bool| Input {
                mx: bar.x + bar.w * Height.position(value),
                my: bar.cy(),
                pressed,
                down: !released,
                released,
                ..test_input()
            };
            // The lower pair of side tanks moves away from the third
            // central tank and alongside the first.
            draw(&mut editor, drag(10_000_000, true, false));
            assert!(editor.craft.welds().contains(&[0, 6]));
            // The middle tanks already touched the first at one rim.
            assert!(!editor.craft.welds().contains(&[0, 5]));
            assert!(!editor.craft.welds().contains(&[2, 6]));
            if cancel {
                hit(&mut editor, 27);
                assert!(editor.undo.is_empty());
            } else {
                draw(&mut editor, drag(11_000_000, false, true));
                assert_eq!(editor.undo.len(), 1);
                assert!(editor.craft.welds().contains(&[0, 9]));
                hit(&mut editor, b'Z');
            }
            assert_eq!(editor.craft, craft);
        }
    }

    #[test]
    fn frame_slider_updates_live_mass_and_undo() {
        let mut e = Editor::default();
        let initial = e.craft.clone();
        let original = e.craft.config(1).unwrap();
        let mass = e.report.mass;
        let panel = open(&mut e, 1);
        let fields = Field::fields(Tank, original);
        let row = fields.iter().position(|&f| f == Field::Frame).unwrap();
        let frame = click(&mut e, step_key(track(panel, Tank, row), true));
        assert_eq!(
            e.craft
                .config(1)
                .unwrap()
                .tank_shape(Tank)
                .unwrap()
                .frame_pct,
            101
        );
        assert!(e.report.mass > mass);
        assert!(frame.texts.iter().any(|t| t.text == "Frame"));
        assert_eq!(e.undo.len(), 1);
        hit(&mut e, b'Z');
        assert_eq!(e.craft, initial);
    }

    #[test]
    fn nose_and_frame_windows_keep_controls_separate_at_ui_scale_limits() {
        use crate::ui_scale::UiScale;
        for part in [Tank, Part::SIITaper, Part::PSOM, Part::NeedleNose] {
            let config = Config::for_part(part);
            let window = Window {
                index: 0,
                at: (318., 176.),
                drag: None,
                thrust: [0.; 2],
                travel: None,
                cutaway: true,
                templates: None,
                advanced: false,
            };
            for scale in [UiScale::MIN, UiScale::MAX] {
                let mut frame = Frame::default();
                let input = test_input();
                let g = Canvas::scaled(&mut frame, &input, scale);
                let r = window.bounds(&g, part, config);
                assert!(r.bottom() <= g.h - FOOT);
                let fields = Field::fields(part, config);
                for row in 0..fields.len() {
                    let bar = track(r, part, row);
                    assert!(bar.bottom() < reset(r).y);
                    assert!(step_key(bar, false).right() < bar.x);
                    assert!(step_key(bar, true).x > bar.right());
                    if row + 1 < fields.len() {
                        assert!(bar.bottom() < track(r, part, row + 1).y - 20.);
                    }
                }
            }
        }
    }

    #[test]
    fn touch_cancel_keeps_the_last_slider_value_and_one_undo() {
        let mut e = Editor::default();
        let bar = track(open(&mut e, 1), Tank, 0);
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
        let mut frame = Frame::default();
        let input = Input {
            mx: -1.,
            my: -1.,
            ..test_input()
        };
        let mut g = Canvas::new(&mut frame, &input);
        g.pointer = crate::controls::PointerSource::Touch(None);
        assert!(e.configure(&g));
        assert_eq!(e.craft.config(1).unwrap().fuel, 50);
        assert!(!e.part_window.unwrap().dragging());
        assert_eq!(e.undo.len(), 1);
        e.history(true);
        assert_eq!(e.craft, Craft::default());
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
        assert_eq!(e.report.mass, mass - Tank.spec().fuel * 0.45 * 0.5);
        assert!(e.undo.is_empty());
        drag(&mut e, bar.x + 12., false, false);
        let f = drag(&mut e, 40., false, true);
        assert_eq!(e.craft.config(1).unwrap().fuel, 0);
        let remaining = Tank.spec().dry + Tank.spec().fuel * 0.55;
        let label = format!("{remaining:.0} kg");
        assert!(f.texts.iter().any(|t| t.text == label));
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
    fn scenario_srb_can_switch_to_liquid_and_unlink_its_controls() {
        let mut e = Editor::default();
        let booster = e
            .report
            .instances()
            .iter()
            .find(|v| v.part == Booster)
            .unwrap()
            .index;
        let mut f = Frame::default();
        super::super::info(&mut Canvas::new(&mut f, &test_input()), Booster, TOP, 0.);
        assert!(f.texts.iter().any(|t| t.text.contains("switch to liquid")));
        let original = e.craft.config(booster).unwrap();
        assert!(original.solid);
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
        assert_eq!(e.craft.config(booster), Some(original));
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
        assert_eq!(e.craft.config(booster), Some(Config::for_part(Booster)));
        let other = e
            .report
            .instances()
            .iter()
            .find(|v| v.part == Booster && v.index != booster)
            .unwrap();
        assert_eq!(e.craft.config(other.index).unwrap(), liquid);
    }

    #[test]
    fn mount_travel_tracks_the_rail_stage_edit_and_undo_in_both_rooms() {
        use crate::{platform::measure, ui_scale::UiScale};
        let c = Craft::decode(include_str!("../../examples/mount-fit.craft")).unwrap();
        let has = |f: &Frame, s: &str| f.texts.iter().any(|t| t.text == s);
        let blocked = |f: &Frame| has(f, "Copy 2 hits PSLV rail") && has(f, "-47.63 deg");
        let input = test_input();
        for hangar in [false, true] {
            let mut e = Editor::with_design(c.clone(), "Mount fit", hangar);
            e.capture_config(3).unwrap();
            let bounds = |g: &Canvas| {
                e.part_window
                    .unwrap()
                    .bounds(g, Part::Turret, c.config(3).unwrap())
            };
            for scale in [UiScale::MIN, UiScale::default(), UiScale::MAX] {
                let mut frame = Frame::default();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                let r = bounds(&g);
                e.draw_part_window(&mut g);
                let labels = &g.f.texts[..g.text_count];
                let get = |name: &str| labels.iter().find(|t| t.text == name).unwrap();
                let end = |t: &crate::platform::Text| t.x + measure(&t.text, t.size, t.font);
                assert!(end(get("Mount travel")) < travel::button(r, false).x * g.scale);
                assert!(
                    get("1.50 m tall    0.76 m wide").y + 14. * g.scale < get("Mount travel").y
                );
                // The part panel must leave the mark and its callout visible.
                assert!(labels.iter().any(|t| t.text == "First contact"));
                let contact = get("Copy 2 hits PSLV rail");
                assert!(end(contact) <= (r.right() - 14.) * g.scale);
                for (i, name) in ["-47.63 deg", "+180.00 deg", "+90.00 deg"]
                    .iter()
                    .enumerate()
                {
                    let angle = get(name);
                    let axis = get(if i == 2 { "Pitch" } else { "Swivel" });
                    assert!(end(axis) < angle.x && end(angle) < contact.x);
                    assert!(angle.y + 14. * g.scale < r.bottom() * g.scale);
                }
                let note = get("One axis from neutral, gear stowed");
                assert!(note.y > get("+90.00 deg").y + 14. * g.scale);
                assert!(note.y + 14. * g.scale < r.bottom() * g.scale);
            }
            let panel = bounds(&Canvas::new(&mut Frame::default(), &input));
            let initial = draw(&mut e, test_input());
            assert!(has(&initial, "PAD") && blocked(&initial));
            let clear = draw(
                &mut e,
                Input {
                    mx: panel.cx(),
                    my: travel::button(panel, false).y + 73.,
                    ..test_input()
                },
            );
            assert!(!has(&clear, "First contact"));
            let released = click(&mut e, travel::button(panel, false));
            assert!(has(&released, "STAGE 00") && has(&released, "-180.00 deg"));
            assert!(!blocked(&released) && !has(&released, "First contact"));
            assert!(blocked(&click(&mut e, travel::button(panel, true))));
            assert_eq!(e.craft, c);
            assert!(e.undo.is_empty());
            e.remove(4);
            assert!(e.part_window.is_none());
            e.capture_config(3).unwrap();
            assert!(has(&draw(&mut e, test_input()), "-180.00 deg"));
            hit(&mut e, b'Z');
            assert_eq!(e.craft, c);
            e.capture_config(3).unwrap();
            assert!(blocked(&draw(&mut e, test_input())));
        }
    }

    #[test]
    fn motor_travel_marks_the_obstruction_and_fits_both_rooms() {
        use crate::{platform::measure, ui_scale::UiScale};
        let c = Craft::decode(include_str!("../../examples/elbow-fit.craft")).unwrap();
        let input = test_input();
        for hangar in [false, true] {
            let mut e = Editor::with_design(c.clone(), "Elbow fit", hangar);
            e.capture_config(1).unwrap();
            for scale in [UiScale::MIN, UiScale::MAX] {
                let mut f = Frame::default();
                let mut g = Canvas::scaled(&mut f, &input, scale);
                let r = e
                    .part_window
                    .unwrap()
                    .bounds(&g, Part::Elbow, c.config(1).unwrap());
                e.draw_part_window(&mut g);
                let labels = &g.f.texts[..g.text_count];
                let get = |text: &str| labels.iter().find(|t| t.text == text).unwrap();
                let end = |t: &crate::platform::Text| t.x + measure(&t.text, t.size, t.font);
                assert!(end(get("Motor travel")) < travel::button(r, false).x * g.scale);
                assert!(get("23.5% limit").x > (r.right() - 123.) * g.scale);
                let hit = labels.iter().find(|t| t.text.contains(" hits ")).unwrap();
                assert!(end(hit) < (r.right() - 8.) * g.scale);
                assert!(
                    get("From zero with the gear stowed").y + 14. * g.scale < r.bottom() * g.scale
                );
            }
            if !hangar {
                let f = draw(&mut e, test_input());
                assert!(f.texts.iter().any(|t| t.text == "First contact"));
            }
            assert_eq!(e.craft, c);
            assert!(e.undo.is_empty());
        }
    }

    #[test]
    fn motor_travel_steps_across_a_discarded_ram_without_editing() {
        let mut c = Craft::empty();
        for p in [
            Part::Capsule,
            Part::Split,
            Part::Ballast,
            Part::Ram,
            Part::Tank,
        ] {
            c.insert(p, c.stack_len()).unwrap();
        }
        let mut e = Editor::with_design(c.clone(), "Drop ram", false);
        let panel = open(&mut e, 3);
        let has = |f: &Frame, label: &str| f.texts.iter().any(|t| t.text == label);
        assert!(has(&draw(&mut e, test_input()), "Full stroke available"));
        let staged = click(&mut e, travel::button(panel, false));
        assert!(has(&staged, "Joint absent in this stage"));
        assert!(!has(&staged, "100.0% clear"));
        let initial = click(&mut e, travel::button(panel, true));
        assert!(has(&initial, "100.0% clear"));
        assert_eq!(e.craft, c);
        assert!(e.undo.is_empty());
    }

    fn hinge_example() -> (Editor, Rect) {
        let c = Craft::decode(include_str!("../../examples/hinge-fit.craft")).unwrap();
        let mut e = Editor::with_design(c, "Hinge fit", false);
        e.capture_config(3).unwrap();
        let input = test_input();
        let mut f = Frame::default();
        let panel = e.part_window.unwrap().bounds(
            &Canvas::new(&mut f, &input),
            Part::Wing,
            e.craft.config(3).unwrap(),
        );
        (e, panel)
    }

    #[test]
    fn hinge_preview_follows_stage_selection_edits_and_undo() {
        let (mut e, panel) = hinge_example();
        let initial = e.craft.clone();
        let has = |f: &Frame, s: &str| f.texts.iter().any(|t| t.text == s);
        let blocked = |f: &Frame| has(f, "Copy 2 hits PSLV rail");
        let first = draw(&mut e, test_input());
        assert!(blocked(&first) && has(&first, "-6.55 deg") && has(&first, "+15.00 deg"));
        assert!(has(&first, "First contact"));
        let positive = draw(
            &mut e,
            Input {
                mx: panel.cx(),
                my: travel::button(panel, false).y + 55.,
                ..test_input()
            },
        );
        assert!(!has(&positive, "First contact"));
        let released = click(&mut e, travel::button(panel, false));
        assert!(!blocked(&released) && has(&released, "-15.00 deg"));
        assert!(!has(&released, "First contact"));
        assert!(has(&released, "STAGE 00"));
        let pad = click(&mut e, travel::button(panel, true));
        assert!(has(&pad, "PAD") && blocked(&pad));
        assert_eq!(e.craft, initial);
        assert!(e.undo.is_empty());
        let aileron = click(&mut e, contents_key(panel, 2));
        assert!(!blocked(&aileron) && has(&aileron, "-15.00 deg"));
        assert_eq!(e.undo.len(), 1);
        hit(&mut e, b'Z');
        assert_eq!(e.craft, initial);
        e.capture_config(3).unwrap();
        assert!(blocked(&draw(&mut e, test_input())));
        let fixed = click(&mut e, contents_key(panel, 0));
        assert!(!has(&fixed, "Hinge travel") && !blocked(&fixed));
    }

    #[test]
    fn hinge_preview_fits_at_both_ui_scales() {
        use crate::{platform::measure, ui_scale::UiScale};
        let (e, _) = hinge_example();
        let input = test_input();
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut f = Frame::default();
            let mut g = Canvas::scaled(&mut f, &input, scale);
            let r = e
                .part_window
                .unwrap()
                .bounds(&g, Part::Wing, e.craft.config(3).unwrap());
            let stage = travel::button(r, false);
            assert!(r.bottom() <= g.h - FOOT);
            assert!(track(r, Part::Wing, 3).bottom() < stage.y);
            e.draw_part_window(&mut g);
            let label = |text: &str| g.f.texts.iter().find(|t| t.text == text).unwrap();
            let end = |t: &crate::platform::Text| t.x + measure(&t.text, t.size, t.font);
            let hit = label("Copy 2 hits PSLV rail");
            assert!(end(label("Hinge travel")) < stage.x * g.scale);
            assert!(end(label("-6.55 deg")) < hit.x);
            assert!(end(hit) <= (r.right() - 14.) * g.scale);
            assert!(label("+15.00 deg").y + 12. * g.scale < reset(r).y * g.scale);
        }
    }

    fn linked_wings() -> (Editor, usize, Rect) {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        let index = craft.attach(Part::Elevon, 0, 90, -100, 2).unwrap();
        craft.attach(Part::Fin, 0, 90, 100, 2).unwrap();
        let mut e = Editor::with_design(craft, "Wing test", false);
        let panel = open(&mut e, index);
        (e, index, panel)
    }

    #[test]
    fn wing_sliders_update_linked_panels_and_reset_to_their_preset() {
        let (mut e, i, panel) = linked_wings();
        let initial = e.craft.clone();
        let mass = e.report.mass;
        let preset = Wing::for_preset(Part::Elevon).unwrap();
        let row = |n| track(panel, Part::Wing, n);
        click(&mut e, step_key(row(0), true));
        click(&mut e, step_key(row(1), false));
        click(&mut e, rect(row(2).x - 1., row(2).y, 2., row(2).h));
        click(&mut e, step_key(row(3), false));
        let f = click(&mut e, contents_key(panel, 0));
        let wing = Wing {
            span_cm: preset.span_cm + 1,
            root_cm: preset.root_cm - 1,
            tip_cm: 0,
            sweep_deg: -1,
            control: WingControl::Fixed,
            ..preset
        };
        let mut copies = e.report.instances().iter().filter(|v| v.index == i);
        assert_eq!(copies.clone().count(), 2);
        assert!(copies.all(|v| v.wing == Some(wing)));
        assert!((e.report.mass - mass - 2. * (wing.dry() - preset.dry())).abs() < 1e-6);
        for text in [
            format!("Area {:.2} m^2 each", wing.area()),
            format!("{:.1} kg each", wing.dry()),
            "-1 deg".into(),
        ] {
            assert!(f.texts.iter().any(|t| t.text == text), "{text}");
        }
        click(&mut e, contents_key(panel, 1));
        assert_eq!(
            e.craft.config(i).unwrap().wing.unwrap().control,
            WingControl::Movable
        );
        click(&mut e, reset(panel));
        assert_eq!(e.craft, initial);
        hit(&mut e, b'Z');
        assert_eq!(e.craft.config(i).unwrap().wing.unwrap().tip_cm, 0);
    }

    #[test]
    fn wing_control_picker_updates_copies_and_supports_undo_and_reset() {
        let (mut e, i, panel) = linked_wings();
        let original = e.craft.clone();
        let frame = click(&mut e, contents_key(panel, 2));
        assert!(frame.texts.iter().any(|t| t.text == "Aileron"));
        let control = |e: &Editor| e.craft.config(i).unwrap().wing.unwrap().control;
        assert_eq!(control(&e), WingControl::Aileron);
        let copies: Vec<_> = e
            .report
            .instances()
            .iter()
            .filter(|v| v.index == i)
            .collect();
        assert_eq!(copies.len(), 2);
        assert!(
            copies
                .iter()
                .all(|v| v.wing.unwrap().control == WingControl::Aileron)
        );
        assert_eq!(e.undo.len(), 1);
        hit(&mut e, b'Z');
        assert_eq!(e.craft, original);
        hit(&mut e, b'Y');
        assert_eq!(control(&e), WingControl::Aileron);
        let panel = open(&mut e, i);
        click(&mut e, reset(panel));
        assert_eq!(e.craft, original);
        hit(&mut e, b'Z');
        assert_eq!(control(&e), WingControl::Aileron);
    }

    #[test]
    fn airfoil_editor_applies_to_linked_panels_with_cancel_undo_and_stock_reset() {
        let (mut e, i, panel) = linked_wings();
        let original = e.craft.clone();
        let button = |e: &mut Editor, label: &str| {
            let f = draw(e, test_input());
            let t = f.texts.iter().find(|t| t.text == label).unwrap();
            click(e, rect(t.x, t.y, 6., 8.));
        };
        let f = click(&mut e, airfoil_key(panel));
        assert!(f.texts.iter().any(|t| t.text == "Design airfoil"));
        assert!(!e.touch_camera_enabled());
        button(&mut e, "Cambered");
        button(&mut e, "Flip");
        hit(&mut e, 27);
        assert_eq!(e.craft, original);
        assert!(e.undo.is_empty() && e.airfoil.is_none());

        click(&mut e, airfoil_key(panel));
        button(&mut e, "Cambered");
        hit(&mut e, 13);
        let mut wing = original.config(i).unwrap().wing.unwrap();
        wing.airfoil = Some(craft::Airfoil::CAMBERED);
        let linked: Vec<_> = e
            .report
            .instances()
            .iter()
            .filter(|v| v.index == i)
            .collect();
        assert_eq!(linked.len(), 2);
        assert!(linked.iter().all(|v| v.wing == Some(wing)));
        assert_eq!(e.undo.len(), 1);
        assert!(e.part_window.is_none() && e.airfoil.is_none());
        let custom = e.craft.clone();
        hit(&mut e, b'Z');
        assert_eq!(e.craft, original);
        hit(&mut e, b'Y');
        assert_eq!(e.craft, custom);
        let panel = open(&mut e, i);
        let f = click(&mut e, airfoil_key(panel));
        assert!(f.texts.iter().any(|t| t.text == "Edit airfoil"));
        button(&mut e, "Restore stock");
        assert_eq!(e.craft, original);
        hit(&mut e, b'Z');
        assert_eq!(e.craft, custom);
    }

    #[test]
    fn blocked_wing_drag_keeps_last_valid_chord_and_one_undo() {
        let (mut e, i, panel) = linked_wings();
        let initial = e.craft.clone();
        let bar = track(panel, Part::Wing, 1);
        let drag = |e: &mut Editor, t, pressed, released| {
            draw(
                e,
                Input {
                    mx: bar.x + bar.w * t,
                    my: bar.cy(),
                    pressed,
                    released,
                    down: !released,
                    ..test_input()
                },
            )
        };
        drag(&mut e, 0.2, true, false);
        let valid = e.craft.clone();
        assert_ne!(valid, initial);
        // The longest chord would cut through the aft pair of fins.
        drag(&mut e, 1., false, false);
        assert!(e.part_window.unwrap().dragging());
        assert!(e.undo.is_empty());
        drag(&mut e, 1., false, true);
        assert!(!e.part_window.unwrap().dragging());
        assert_eq!(e.craft, valid);
        assert_eq!(e.undo.len(), 1);
        assert_eq!(e.notice.unwrap().0, "Parts overlap");
        hit(&mut e, b'Z');
        assert_eq!(e.craft, initial);
        assert_eq!(e.craft.config(i), Some(Config::for_part(Part::Elevon)));
    }

    #[test]
    fn custom_engine_apply_cancel_undo_and_restore_preserve_other_controls() {
        let mut craft = Craft::decode("KSP7 0 FaHa").unwrap();
        let mut config = craft.config(1).unwrap();
        config.gimbal_limit = 50;
        config.limit = 80;
        craft.set_config(1, config).unwrap();
        let mut e = Editor::with_design(craft.clone(), "Atlas", false);
        let panel = open(&mut e, 1);
        let f = click(&mut e, design_key(panel));
        assert!(f.texts.iter().any(|t| t.text == "Design engine"));
        assert!(e.engine.is_some());
        let button = |e: &mut Editor, label: &str| {
            let f = draw(e, test_input());
            let t = f.texts.iter().find(|t| t.text == label).unwrap();
            click(e, rect(t.x, t.y, 6., 8.));
        };
        button(&mut e, "Hydrogen");
        hit(&mut e, 27);
        assert!(e.engine.is_none() && e.undo.is_empty());
        assert_eq!(e.craft, craft);
        click(&mut e, design_key(panel));
        button(&mut e, "Methane");
        let preview = draw(&mut e, test_input());
        assert!(preview.texts.iter().any(|t| t.text == "3.40 : 1"));
        hit(&mut e, 13);
        assert!(e.engine.is_none() && e.part_window.is_none());
        let design = e.craft.config(1).unwrap().engine.unwrap();
        assert_eq!(design.propellant, craft::Propellant::Methane);
        let kg = design.dry_mass(Part::Main);
        assert!(
            preview
                .texts
                .iter()
                .any(|t| t.text == format!("Dry mass   /   {kg:.1} kg"))
        );
        assert!((e.report.mass - (craft.check().mass - Part::Main.spec().dry + kg)).abs() < 1e-7);
        let [fuel, oxygen, _] = e.report.loaded_amounts(0).unwrap();
        assert!((oxygen / fuel - 3.4).abs() < 1e-12);
        assert_eq!(
            e.craft.config(1).unwrap(),
            Config {
                engine: Some(design),
                ..config
            }
        );
        assert_eq!(e.undo.len(), 1);
        let custom = e.craft.clone();
        let thrust = design.curve(Part::Main).at_pressure(0.).thrust * 0.8;
        assert!((e.report.groups[0].stage.thrust - thrust).abs() < 1e-7);
        hit(&mut e, b'Z');
        assert_eq!(e.craft, craft);
        hit(&mut e, b'Y');
        assert_eq!(e.craft, custom);
        let panel = open(&mut e, 1);
        let f = click(&mut e, design_key(panel));
        assert!(
            f.texts
                .iter()
                .any(|t| t.text == format!("{:.1} kN", thrust * 0.001))
        );
        button(&mut e, "Apply    Enter");
        assert_eq!(e.undo.len(), 1);
        click(&mut e, design_key(panel));
        button(&mut e, "Restore stock");
        assert_eq!(e.craft, craft);
        assert_eq!(e.undo.len(), 2);
    }

    #[test]
    fn gimbal_slider_limits_the_cone_separately_from_thrust() {
        let craft = Craft::decode("KSP7 0 FaHa").unwrap();
        let mut e = Editor::with_design(craft, "Atlas", false);
        let panel = open(&mut e, 1);
        let bar = track(panel, Part::Main, 1);
        let frame = click(&mut e, bar);
        assert!(frame.texts.iter().any(|t| t.text == "2.50 deg"));
        let config = e.craft.config(1).unwrap();
        assert_eq!((config.gimbal_limit, config.limit), (50, 100));
        assert_eq!(e.report.instances()[1].gimbal_degrees(), 2.5);
        click(&mut e, rect(bar.x - 1., bar.y, 2., bar.h));
        assert_eq!(e.report.instances()[1].gimbal_degrees(), 0.);
        click(&mut e, reset(panel));
        assert_eq!(e.report.instances()[1].gimbal_degrees(), 5.);
        hit(&mut e, b'Z');
        assert_eq!(e.report.instances()[1].gimbal_degrees(), 0.);
        assert!(!Field::fields(Booster, Config::for_part(Booster)).contains(&Gimbal));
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
