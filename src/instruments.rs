//! Compact flight deck. The ball and all steering cues share one attitude basis.
use super::pilot::WarpStop;
use super::{Action, CloudQuality, Command, FrameStats, MenuTab, Mission, View, Warp, WarpMode};
#[cfg(test)]
use crate::editor::Editor;
use crate::{draw::*, pause};
use astral_explorers::flight::{self, Gear, Hold, Reference, Status};
use direction::radial;
use std::borrow::Cow;
use std::f32::consts::PI;
#[path = "instruments/air.rs"]
mod air;
#[path = "instruments/crew.rs"]
mod crew;
#[path = "instruments/damage.rs"]
mod damage;
#[path = "instruments/damage_focus.rs"]
mod damage_focus;
#[path = "instruments/damage_shape.rs"]
mod damage_shape;
#[path = "instruments/forces.rs"]
mod forces;
#[path = "instruments/jets.rs"]
mod jets;
#[path = "instruments/parts.rs"]
mod parts;
#[path = "instruments/sas.rs"]
mod sas;
#[path = "instruments/sight.rs"]
mod sight;
#[path = "instruments/skin.rs"]
mod skin;
#[path = "instruments/target.rs"]
mod target;
#[path = "instruments/trajectory.rs"]
mod trajectory;
use skin::{key, lamp, panel, screw, well};

pub(super) const MINT: Color = 0xa8ffd0ff;
const TELEMETRY_NAME_SIZE: f32 = 11.;

fn fitted_telemetry_name<'a>(title: &'a str, label: &'a str, width: f32) -> Cow<'a, str> {
    use crate::platform::measure;
    let fits = |text| measure(text, TELEMETRY_NAME_SIZE, NORMAL) <= width;
    if fits(title) {
        return title.into();
    }
    if fits(label) {
        return label.into();
    }
    let room = width - measure("...", TELEMETRY_NAME_SIZE, NORMAL);
    if room < 0. {
        return "".into();
    }
    let end = label
        .char_indices()
        .map(|(i, ch)| i + ch.len_utf8())
        .take_while(|&end| measure(&label[..end], TELEMETRY_NAME_SIZE, NORMAL) <= room)
        .last()
        .unwrap_or(0);
    format!("{}...", label[..end].trim_end()).into()
}

// One EC is one kilojoule. Scale both sides together for a readable battery meter.
struct ChargeReading(f64, f64);

impl std::fmt::Display for ChargeReading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (scale, unit) = if self.1 >= 1000. {
            (1000., "MJ")
        } else {
            (1., "kJ")
        };
        write!(f, "{:.1}/{:.1} {unit}", self.0 / scale, self.1 / scale)
    }
}

struct PowerReading(f64);

impl std::fmt::Display for PowerReading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let watts = self.0 * 1000.;
        let (scale, unit) = if watts.abs() >= 1_000_000. {
            (1_000_000., "MW")
        } else if watts.abs() >= 1000. {
            (1000., "kW")
        } else {
            (1., "W")
        };
        write!(f, "{:+.1} {unit}", watts / scale)
    }
}

#[cfg(test)]
#[test]
fn electricity_readings_scale_and_preserve_small_power() {
    assert_eq!(
        ChargeReading(59673.6, 189273.6).to_string(),
        "59.7/189.3 MJ"
    );
    assert_eq!(ChargeReading(12.5, 30.).to_string(), "12.5/30.0 kJ");
    assert_eq!(PowerReading(0.012).to_string(), "+12.0 W");
    assert_eq!(PowerReading(0.035).to_string(), "+35.0 W");
    assert_eq!(PowerReading(-0.035).to_string(), "-35.0 W");
    assert_eq!(PowerReading(2.5).to_string(), "+2.5 kW");
    assert_eq!(PowerReading(1200.).to_string(), "+1.2 MW");
}

fn warp_message(stop: WarpStop) -> &'static str {
    match stop {
        WarpStop::Atmosphere => "Warp stopped   /   Atmosphere entry",
        WarpStop::Contact => "Warp stopped   /   Vehicle contact",
        WarpStop::EncounterLimit => "Warp stopped   /   Encounter limit",
        WarpStop::Landed => "Warp stopped   /   Touchdown",
        WarpStop::Crashed => "Warp stopped   /   Vehicle lost",
        WarpStop::Liftoff => "Warp stopped   /   Liftoff",
        WarpStop::Terrain => "Warp stopped   /   Terrain changed",
        WarpStop::Program => "Warp stopped   /   Flight program",
        WarpStop::Pilot => "Warp stopped   /   Pilot input",
        WarpStop::Cancelled => "Warp canceled",
        WarpStop::PhysicsLoad => "Warp reduced   /   Physics load",
    }
}

fn fin_readout(g: &mut Canvas, f: &flight::Flight, x: f32, y: f32) {
    let fins = f.fin_condition();
    let mask = f.stalled_fins();
    let integral = fins.into_iter().flat_map(|state| {
        f.fin_angles()
            .into_iter()
            .enumerate()
            .map(move |(i, angle)| (angle, state.folded[i], state.locked, mask & (1 << i) != 0))
    });
    let panels = f
        .control_surfaces()
        .map(|c| (c.angle as f32, 0, c.locked, false));

    // The tapes keep their full angle range until a hinge is lost.
    // The amber edge underneath measures span loss, not control input.
    let mut peak = 0_f32;
    let mut live = 0;
    let mut stalled = f.panels_stalled();
    let mut hover = None;
    let mut count = 0;
    for (i, (angle, lost, locked, fin_stall)) in integral.chain(panels).enumerate() {
        count += 1;
        let full = lost == u8::MAX;
        if !full && !locked {
            live += 1;
            peak = peak.max(angle.abs());
            stalled |= fin_stall;
        }
        // Only four tapes fit. The summary covers every attached control.
        if i >= 4 {
            continue;
        }
        let cx = x + 75. + i as f32 * 21.;
        let cy = y + 98.;
        if lost > 0 && rect(cx - 10., cy - 8., 20., 16.).has(g.mx, g.my) {
            hover = Some(lost);
        }
        if full || locked {
            g.fill(rect(cx - 8., cy - 5., 16., 10.), alpha(RED, 32));
            g.line((cx - 5., cy + 5.), (cx + 5., cy - 5.), 2., RED);
            if full {
                g.line((cx - 5., cy - 5.), (cx + 5., cy + 5.), 2., RED);
            }
            continue;
        }
        let needle = (angle / (PI / 12.)).clamp(-1., 1.) * 7.;
        if fin_stall {
            g.fill(rect(cx - 8., cy - 5., 16., 10.), RED);
            g.fill(rect(cx + needle - 1.5, cy - 5., 3., 10.), WHITE);
        } else {
            g.fill(rect(cx - 7., cy - 2., 14., 4.), METAL);
            g.fill(rect(cx - 0.5, cy - 4., 1., 8.), SILVER);
            g.fill(rect(cx + needle - 1.5, cy - 5., 3., 10.), AMBER);
        }
        if lost > 0 {
            let width = (16. * f32::from(lost) / 255.).max(1.);
            g.fill(rect(cx - 8., cy + 6., width, 2.), AMBER);
        }
    }
    let right = x + 224.;
    if let Some(lost) = hover {
        let percent = if lost == u8::MAX {
            100
        } else {
            ((100 * u16::from(lost) + 127) / 255).clamp(1, 99)
        };
        g.right(
            right,
            y + 90.,
            12.,
            AMBER,
            BOLD,
            format_args!("{percent}% FOLD"),
        );
    } else if count == 0 && !stalled {
        g.right(right, y + 91., 11., DIM, MONO, "NOT FITTED");
    } else if count == 4 && fins.is_some_and(|state| state.folded == [u8::MAX; 4]) {
        g.right(right, y + 90., 13., RED, BOLD, "FOLDED");
    } else if live == 0 && count > 0 {
        g.right(right, y + 90., 13., RED, BOLD, "LOCKED");
    } else if stalled {
        g.right(right, y + 90., 13., RED, BOLD, "STALL");
    } else if live < count {
        g.right(
            right,
            y + 90.,
            11.,
            AMBER,
            BOLD,
            format_args!("{live}/{count} LIVE"),
        );
    } else if fins.is_some_and(|state| state.folded != [0; 4]) {
        g.right(right, y + 90., 13., AMBER, BOLD, "BENT");
    } else {
        g.right(
            right,
            y + 89.,
            14.,
            MINT,
            MONO,
            format_args!("{:.1} deg", peak.to_degrees()),
        );
    }
}

fn water_panel(g: &mut Canvas, wet: flight::Immersion, mass: f64, body: flight::Body) {
    let y = 107.;
    panel(g, rect(-7., y, 267., 133.));
    screw(g, 17., y + 16.);
    g.txt(31., y + 9., 12., WHITE, BOLD, "WATERLINE");
    g.right(
        237.,
        y + 9.,
        11.,
        BLUE,
        MONO,
        format_args!("{} / SEA", body.name().to_uppercase()),
    );
    well(g, rect(10., y + 30., 239., 92.));
    let support = wet.volume * 1000. / mass;
    for (i, (label, value, unit)) in [
        ("WATER DEPTH", wet.depth, " m"),
        ("SUBMERGED", wet.fraction * 100., "%"),
        ("BUOYANCY / WEIGHT", support * 100., "%"),
    ]
    .into_iter()
    .enumerate()
    {
        let top = y + 30. + i as f32 * 30.;
        if i > 0 {
            g.fill(rect(18., top, 221., 1.), 0x86c4ce39);
        }
        g.txt(20., top + 10., 11., SILVER, BOLD, label);
        g.right(
            238.,
            top + 7.,
            14.,
            MINT,
            MONO,
            format_args!("{value:.1}{unit}"),
        );
    }
}
const LAMP: Color = 0x58ed9cff;
const AMBER: Color = 0xffb844ff;
const METAL: Color = 0x54697bff;
const NIGHT: Color = 0x0c141bff;
const SILVER: Color = 0xd1dee7ff;
const SLATE: Color = 0x233441ff;
pub(super) const SWITCH_WIDTH: f32 = 162.;
pub(super) const HELP: Rect = rect(14., 118., 302., 532.);

#[derive(Default)]
pub(super) struct Instruments {
    pub(super) help: bool,
    pub(super) dragging: bool,
    pub(super) fine: bool,
    data: bool,
    folded: bool,
    inspection: damage::Inspection,
    forces: forces::Overlays,
    pub(super) parts: parts::Inspector,
}
impl Instruments {
    pub(super) fn release_inspection(&mut self) {
        self.inspection.cancel_drag();
    }

    pub(super) fn hide_inspection(&mut self) {
        self.inspection.hide();
    }

    pub(super) fn flags(&self) -> u8 {
        u8::from(self.help)
            | u8::from(self.data) << 1
            | u8::from(self.forces.loads) << 2
            | u8::from(self.forces.aero) << 3
            | u8::from(self.fine) << 4
    }
    pub(super) fn from_flags(bits: u8) -> Option<Self> {
        if bits > 31 {
            return None;
        }
        let mut hud = Self {
            help: bits & 1 != 0,
            data: bits & 2 != 0,
            fine: bits & 16 != 0,
            ..Self::default()
        };
        hud.forces.loads = bits & 4 != 0;
        hud.forces.aero = bits & 8 != 0;
        Some(hud)
    }
}

fn maneuver_marker(g: &mut Canvas, center: (f32, f32), r: f32, direction: flight::Vec3) {
    let (x, y) = center;
    let (dx, dy) = (direction.x as f32, -direction.y as f32);
    let length = dx.hypot(dy);
    // A rear-hemisphere target would ordinarily fold back across the ball.
    // Keep an outward arrow on the rim until the vector comes into view.
    if direction.z < 0. {
        let a = if length < 1e-6 { 0. } else { dy.atan2(dx) };
        let p = radial(x, y, r - 7., a);
        for (c, w) in [(NIGHT, 5.), (BLUE, 2.5)] {
            for side in [-1., 1.] {
                g.line(p, radial(x, y, r - 18., a + side * 0.104), w, c);
            }
        }
    } else {
        let k = (r - 12.).min(r * length) / length.max(1e-6);
        let (x, y) = (x + k * dx, y + k * dy);
        for (c, w) in [(NIGHT, 4.8), (BLUE, 2.2)] {
            direction::symbol(g, x, y, 12., Hold::Maneuver, c, w);
        }
    }
}

pub(super) fn camera_key(width: f32) -> Rect {
    rect(width - 161., 59., 151., 30.)
}

pub(crate) fn gear_panel(width: f32) -> Rect {
    rect(width * 0.5 + 172., -8., 179., 88.)
}

fn docking_panel(width: f32) -> Rect {
    rect(width * 0.5 + 172., 84., 179., 62.)
}

fn dock_status(g: &mut Canvas, info: flight::DockTelemetry) -> (bool, flight::DockState) {
    use flight::DockState;
    let card = docking_panel(g.w);
    panel(g, card);
    let (label, action) = if info.connected {
        let status = if info.passenger {
            "DOCKED / PASSIVE"
        } else {
            "DOCKED / PILOT"
        };
        g.txt(card.x + 9., card.y + 7., 10., MINT, MONO, status);
        let ink = if info.load_ratio >= 0.8 { AMBER } else { MINT };
        g.right(
            card.right() - 9.,
            card.y + 7.,
            10.,
            ink,
            MONO,
            format_args!("LOAD {:.0}%", info.load_ratio * 100.),
        );
        ("UNDOCK    H", DockState::Release)
    } else {
        let (status, ink, label, action) = if info.armed {
            (
                "ARMED  max 0.5 m/s",
                SILVER,
                "CLOSE PORT   H",
                DockState::Closed,
            )
        } else {
            let (status, ink) = if info.load_ratio > 1. {
                ("PORT OVERLOAD", RED)
            } else {
                ("DOCKING PORT", SILVER)
            };
            (status, ink, "ARM PORT    H", DockState::Armed)
        };
        g.center(card.cx(), card.y + 6., 12., ink, MONO, status);
        (label, action)
    };
    let push = key(
        g,
        rect(card.x + 8., card.y + 23., 163., 32.),
        label,
        info.armed || info.connected,
    );
    (push, action)
}

fn cannon_panel(width: f32, port: bool) -> Rect {
    rect(width * 0.5 + 172., if port { 150. } else { 84. }, 179., 45.)
}

fn joint_panel(width: f32, f: &flight::Flight) -> Rect {
    let top = if f.ammunition().is_some() {
        cannon_panel(width, f.dock_telemetry().is_some()).bottom() + 4.
    } else if f.dock_telemetry().is_some() {
        docking_panel(width).bottom() + 4.
    } else {
        84.
    };
    rect(width * 0.5 + 172., top, 179., 119.)
}

fn fairing_panel(width: f32, f: &flight::Flight) -> Rect {
    let joints = joint_panel(width, f);
    let y = if f.joints().next().is_some() {
        joints.bottom() + 4.
    } else {
        joints.y
    };
    rect(joints.x, y, joints.w, 45.)
}

pub(crate) fn maneuver_panel(width: f32, height: f32) -> Rect {
    rect(width * 0.5 + 191., height - 201., 188., 159.)
}

pub(super) fn remove_maneuver(width: f32, height: f32) -> Rect {
    let panel = maneuver_panel(width, height);
    rect(panel.right() - 29., panel.y + 3., 25., 24.)
}

// A tick can end a few ulps below a whole second. Round to the
// inspection display precision once, then take MET from the same value.
fn inspection_time(time: f64) -> (f64, usize) {
    let (scale, digits) = if time < 10_000. {
        (10_000., 4)
    } else {
        (1_000., 3)
    };
    ((time * scale).round() / scale, digits)
}

#[test]
fn paused_flash_clock_keeps_met_and_fractional_seconds_together() {
    for (time, met, label) in [
        (7.99994, 7, "7.9999"),
        (7.99996, 8, "8.0000"),
        (8_f64.next_down(), 8, "8.0000"),
        (59.99999, 60, "60.0000"),
        (9999.99999, 10000, "10000.0000"),
        (10000.9994, 10000, "10000.999"),
        (10000.9996, 10001, "10001.000"),
    ] {
        let (seconds, digits) = inspection_time(time);
        assert_eq!(seconds as u64, met);
        assert_eq!(format!("{seconds:.digits$}"), label);
    }
}

impl Mission {
    /// The instruments above the right side of the scene form one stack.
    /// Its bottom depends on the vehicle's available controls.
    pub(super) fn touch_equipment(&self, width: f32) -> Rect {
        let f = &self.run.sim;
        let last = if f.joints().next().is_some() {
            joint_panel(width, f)
        } else if f.ammunition().is_some() {
            cannon_panel(width, f.dock_telemetry().is_some())
        } else if f.dock_telemetry().is_some() {
            docking_panel(width)
        } else {
            return Rect::default();
        };
        rect(last.x, 0., last.w, last.bottom())
    }

    pub(super) fn over_dial(&self, g: &Canvas) -> bool {
        let center = g.w * 0.5;
        self.network.is_some() && (g.over(Self::lan_panel(g)) || g.over(rect(0., 0., 260., 82.)))
            || self.view == View::Map && g.mx >= g.w - 244. && self.over_status(g)
            || g.over(gear_panel(g.w))
            || self.run.sim.has_fairing() && g.over(fairing_panel(g.w, &self.run.sim))
            || self.run.sim.dock_telemetry().is_some() && g.over(docking_panel(g.w))
            || self.run.sim.ammunition().is_some()
                && g.over(cannon_panel(g.w, self.run.sim.dock_telemetry().is_some()))
            || self.run.sim.joints().next().is_some() && g.over(joint_panel(g.w, &self.run.sim))
            || g.over(rect(center - 237., g.h - 253., 395., 253.))
            || self.chart.selected_node().is_some()
                && (g.over(maneuver_panel(g.w, g.h))
                    || g.over(rect(center + 158., g.h - 205., 33., 170.)))
            || self.run.sim.target_sample().is_some()
                && g.over(rect(center - 237., g.h - 288., 77., 36.))
    }

    // Only reserve left presses. Right-drag and scroll are dedicated to
    // the camera, and a drag that started in the sky can cross a panel.
    pub(super) fn flight_control_pressed(&self, g: &Canvas) -> bool {
        g.i.pressed && self.over_flight_controls(g)
    }

    pub(super) fn over_flight_controls(&self, g: &Canvas) -> bool {
        g.over(rect(0., 0., 260., 82.))
            || self.run.sim.eva().is_some() && g.over(crew::chute_key())
            || self.view == View::Pilot
                && g.over(crew::survey_bounds())
                && crew::survey_visible(&self.run.sim)
            || self.run.sim.under_canopy() && g.over(rect(0., 146., 271., 50.))
            || g.over(rect(g.w - 264., 0., 264., 52.))
            || g.over(camera_key(g.w))
            || self.hud.over_forces(g, &self.run.sim)
            || self.run.sim.has_rcs() && !self.rover_drive_active() && g.over(jets::bounds(g.w))
            || g.over(rect(0., g.h - 70., 162., 70.))
            || self.over_dial(g)
            || g.mx >= g.w - 244. && self.over_status(g)
            || self.hud.help && g.over(HELP)
    }

    fn rover_drive_active(&self) -> bool {
        let f = &self.run.sim;
        f.has_wheel_drive() && !f.rcs()
    }

    fn rover_drive_panel(&self, g: &mut Canvas) {
        let f = &self.run.sim;
        let velocity = f.surface_velocity();
        let up = f.up();
        let speed = (velocity - up * velocity.dot(up)).len() * 100.;
        let braking = f.wheel_drive_input() == [0, 0];
        let r = rect(g.w - 178., 101., 186., 58.);
        let (x, y) = (r.x + 10., r.y + 7.);
        let right = r.right() - 18.;
        panel(g, r);
        well(g, rect(x, y, right - x + 5., 44.));
        g.txt(
            x + 7.,
            y + 6.,
            11.,
            if braking { AMBER } else { MINT },
            BOLD,
            if braking { "BRAKE" } else { "DRIVE" },
        );
        g.right(
            right,
            y + 4.,
            13.,
            MINT,
            MONO,
            format_args!("{speed:.1} cm/s"),
        );
        g.txt(x + 7., y + 26., 10., SILVER, BOLD, "I/K FWD / REV");
        g.right(right, y + 26., 10., SILVER, BOLD, "J/L STEER");
    }

    fn camera_panel(&self, g: &mut Canvas) {
        use crate::spatial::Follow;
        let r = camera_key(g.w);
        let camera = &self.camera;

        let d = camera.distance;
        let (distance, unit) = if d < 1000. {
            (d, "m")
        } else if d < 1_000_000. {
            (d / 1000., "km")
        } else {
            (d / 1e6, "Mm")
        };
        g.rounded(rect(r.x - 93., r.y, 89., r.h), 4., 0x11171cbb);
        g.right(
            r.x - 12.,
            r.y + 7.,
            13.,
            MINT,
            MONO,
            format_args!("{distance:.1} {unit}"),
        );
        let active = camera.active();
        let watching = camera.meteor_subject(&self.run.sim).is_some();
        if watching {
            key(g, r, "V   AUTO / METEOR", false);
        } else if camera.mode == Follow::Auto {
            key(g, r, format_args!("V   AUTO / {}", active.label()), false);
        } else {
            key(g, r, format_args!("V   {}", active.label()), false);
        }
        if g.over(r) {
            let hint = match camera.mode {
                Follow::Auto if watching => "Follow entry. V returns to craft",
                Follow::Auto | Follow::Pair if active == Follow::Pair => {
                    "Frame both nearby vehicles"
                }
                Follow::Auto | Follow::Pair => "Auto switches with periapsis",
                Follow::Free => "Level with the local horizon",
                Follow::Orbital => "Fixed in space, north up",
                Follow::Chase => "Follow the target or velocity",
                Follow::Locked => "Follow craft pitch, yaw and roll",
                Follow::Cabin => "Focus on the pilot window",
            };
            g.rounded(rect(r.right() - 244., 100., 244., 24.), 5., NIGHT);
            g.right(r.right() - 10., 104., 13., WHITE, NORMAL, hint);
        }
    }
    fn clock(&mut self, g: &mut Canvas) {
        panel(g, rect(-7., -10., 267., 92.));
        let secs = if self.inspecting_pause() {
            inspection_time(self.run.sim.time).0 as u64
        } else {
            self.run.sim.time as u64
        };
        well(g, rect(10., 7., 165., 29.));
        g.txt(21., 14., 11., AMBER, MONO, "MET");
        g.right(
            166.,
            10.,
            clock_size(secs, 112., 18.),
            MINT,
            MONO,
            format_args!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60),
        );
        self.warp_strip(g, false);
    }

    fn warp_strip(&mut self, g: &mut Canvas, gliding: bool) {
        let y = if gliding { 153. } else { 39. };
        let strip = rect(56., y, 194., 36.);
        let cell =
            |mode: WarpMode| ((g.mx - strip.x) / strip.w * mode.rates().len() as f32) as usize;
        if g.clicked(strip) {
            let (mode, _) = self.warp_selection();
            self.select_warp(mode, cell(mode));
        }
        let (mode, index) = self.warp_selection();
        let rates = mode.rates();
        let hovered = g.over(strip).then(|| cell(mode));
        let effective_rate = self.warp_rate();
        let rate = if self.paused() { 0. } else { effective_rate };
        let show_limit =
            effective_rate < rates[index] || mode == WarpMode::Time && self.run.sim.under_thrust();
        let (limit, reason) = if hovered.is_some() || show_limit || gliding {
            self.brief()
                .map_or_else(|| self.run.warp_limit(mode), |b| (b.limit.0, b.limit.1))
        } else {
            (f64::INFINITY, "")
        };
        let show_limit = show_limit || gliding && limit == 1.;
        let color = if rate < rates[index] { AMBER } else { MINT };
        if gliding {
            panel(g, rect(-7., y - 7., 278., 50.));
            g.center(
                30.,
                y + 2.,
                14.,
                color,
                MONO,
                format_args!("{}x", WarpLabel(rate)),
            );
        } else {
            well(g, rect(179., 7., 70., 29.));
            g.center(
                214.,
                12.,
                15.,
                color,
                MONO,
                format_args!("{}x", WarpLabel(rate)),
            );
            let label = match mode {
                WarpMode::Physics => "PHYSICS",
                WarpMode::Time => "TIME",
            };
            g.center(30., y + 5., 10., SILVER, BOLD, label);
        }
        g.center(30., y + 18., 10., SILVER, BOLD, "WARP");
        bevel(g, strip, 5., NIGHT, 0x14202aff);
        let width = strip.w / rates.len() as f32;
        for (i, &speed) in rates.iter().enumerate() {
            let x = strip.x + (i as f32 + 0.5) * width;
            let c = if hovered == Some(i) {
                if speed > limit { AMBER } else { WHITE }
            } else if i <= index {
                if speed <= rate { LAMP } else { AMBER }
            } else {
                0x8296a6ff
            };
            let a = (x - 7., y + 4.);
            let b = (x + 8., y + 12.);
            let d = (x - 7., y + 20.);
            let apex = (x - 3., y + 12.);
            g.triangle(a, b, apex, mix(c, WHITE, 0.32));
            g.triangle(b, d, apex, mix(c, NIGHT, 0.34));
            g.triangle(d, a, apex, c);
            // Leave a gap around the only four-character label in a 21.6 pt cell.
            let size = if speed == 100_000. { 8. } else { 9. };
            g.center(x, y + 21., size, c, MONO, WarpLabel(speed));
        }
        let stopped = self.run.warp_stop();
        let countdown = self.run.sim.charge_remaining();
        if hovered.is_some() || show_limit || stopped.is_some() || countdown.is_some() {
            let label;
            let reason = if let Some(b) = self.brief() {
                label = format!("P{}  {reason}", b.limit.2 + 1);
                &label
            } else {
                reason
            };
            g.rounded(rect(9., y + 43., 244., 19.), 4., 0x101719ed);
            if let Some(i) = hovered {
                let speed = rates[i];
                if speed > limit {
                    g.center(
                        131.,
                        y + 45.,
                        12.,
                        AMBER,
                        NORMAL,
                        format_args!("{}x   /   {reason}", WarpLabel(speed)),
                    );
                } else {
                    g.center(
                        131.,
                        y + 45.,
                        12.,
                        WHITE,
                        NORMAL,
                        format_args!("Select {speed:.0}x"),
                    );
                }
            } else if gliding && show_limit {
                g.center(131., y + 45., 12., AMBER, NORMAL, reason);
            } else if let Some(left) = countdown {
                g.center(
                    131.,
                    y + 45.,
                    12.,
                    AMBER,
                    MONO,
                    format_args!("BURST IN  {left:.2} s"),
                );
            } else if let Some(stop) = stopped {
                g.center(131., y + 45., 12., AMBER, NORMAL, warp_message(stop));
            } else {
                g.center(131., y + 45., 12., AMBER, NORMAL, reason);
            }
        }
    }
    fn altimeter(&self, g: &mut Canvas) {
        let f = &self.run.sim;
        let x = g.w * 0.5 - 169.;
        let water = f.immersion().filter(|_| self.view == View::Pilot);
        let air = if self.view == View::Pilot
            && water.is_none()
            && !f.grounded()
            && f.status == Status::Flying
        {
            f.air_data()
        } else {
            None
        };
        panel(
            g,
            rect(
                x,
                -14.,
                338.,
                if air.is_some() || water.is_some() {
                    121.
                } else {
                    94.
                },
            ),
        );
        if let Some(w) = water {
            well(g, rect(x + 15., 76., 308., 24.));
            g.fill(rect(x + 167., 80., 1., 16.), METAL);
            g.txt(x + 22., 82., 10., SILVER, BOLD, "DISPL.");
            g.right(
                x + 158.,
                80.,
                13.,
                BLUE,
                MONO,
                format_args!("{:.0} L", w.volume * 1000.),
            );
            g.txt(x + 176., 82., 10., SILVER, BOLD, "BUOY.");
            g.right(
                x + 316.,
                80.,
                13.,
                BLUE,
                MONO,
                format_args!("{:.2} kN", w.buoyancy * 0.001),
            );
        } else if let Some(a) = air {
            well(g, rect(x + 15., 76., 308., 24.));
            for dx in [111., 219.] {
                g.fill(rect(x + dx, 80., 1., 16.), METAL);
            }
            g.txt(x + 22., 82., 10., SILVER, BOLD, "MACH");
            g.right(
                x + 104.,
                80.,
                13.,
                MINT,
                MONO,
                format_args!("{:.2}", a.mach),
            );
            g.txt(x + 119., 82., 10., SILVER, BOLD, "Q");
            g.right(
                x + 211.,
                80.,
                13.,
                MINT,
                MONO,
                format_args!("{:.1} kPa", a.pressure * 0.001),
            );
            g.txt(x + 226., 82., 10., SILVER, BOLD, "AOA");
            g.right(
                x + 316.,
                80.,
                12.,
                MINT,
                MONO,
                format_args!("{:.1} deg", a.incidence.to_degrees()),
            );
        }
        for dx in [11., 326.] {
            screw(g, x + dx, 11.);
            screw(g, x + dx, 63.);
        }
        let h = f.altitude();
        let top = f.body.atmosphere();
        let is_km = h >= 99_999_999.5;
        let mut digits = (if is_km { h / 1000. } else { h }).round() as u64;
        let body = f.body.name().to_uppercase();
        if f.status == Status::Landed {
            g.txt(x + 22., 5., 11., SILVER, BOLD, body);
            g.rounded(rect(x + 87., 3., 59., 15.), 3., 0x143530ff);
            g.center(x + 116.5, 4., 11., MINT, BOLD, "LANDED");
        } else {
            g.txt(
                x + 22.,
                5.,
                11.,
                SILVER,
                BOLD,
                format_args!("{body}   /   ALT"),
            );
        }
        g.right(
            x + 213.,
            4.,
            11.,
            if f.vertical_speed() < -6. && h < 100. {
                RED
            } else {
                MINT
            },
            MONO,
            format_args!("{:+.1} m/s", f.vertical_speed()),
        );
        well(g, rect(x + 20., 20., 198., 35.));
        for i in (0..8).rev() {
            let a = x + 23. + i as f32 * 21.;
            g.gradient(rect(a, 23., 19.5, 14.), 0x0b161cff, 0x354650ff);
            g.gradient(rect(a, 38., 19.5, 14.), 0x253640ff, 0x0b141cff);
            g.center(
                a + 9.75,
                23.,
                23.,
                if i == 7 { AMBER } else { WHITE },
                MONO,
                digits % 10,
            );
            digits /= 10;
        }
        g.center(
            x + 204.,
            29.,
            13.,
            WHITE,
            BOLD,
            if is_km { "km" } else { "m" },
        );
        g.txt(x + 23., 56., 10., SILVER, MONO, "ATM");
        let fill = if top == 0. {
            0.
        } else {
            (1. - f.center_altitude() / top).clamp(0., 1.) as f32
        };
        bevel(g, rect(x + 47., 57., 169., 13.), 3., NIGHT, 0x526371ff);
        g.fill(rect(x + 49., 59., 165., 9.), NIGHT);
        for j in 0..24 {
            g.fill(
                rect(x + 50. + j as f32 * 6.8, 60., 5.8, 7.),
                if (j as f32) < fill * 24. {
                    mix(0x429adeff, WHITE, j as f32 / 32.)
                } else {
                    SLATE
                },
            );
        }
        let (cx, cy) = (x + 272., 37.);
        skin::dial(g, cx, cy);
        for i in -10..=10 {
            let theta = PI + i as f32 * 0.203;
            g.line(
                radial(cx, cy, 31., theta),
                radial(cx, cy, if i % 5 == 0 { 24. } else { 28. }, theta),
                1.45,
                if i < -6 { RED } else { SILVER },
            );
        }
        g.txt(cx + 10., cy - 20., 9., LAMP, BOLD, "UP");
        g.txt(cx + 10., cy + 10., 9., AMBER, BOLD, "DN");
        let angle = PI + 1.33 * (f.vertical_speed() as f32 / 22.).atan();
        let tip = radial(cx, cy, 29., angle);
        let right = radial(cx, cy, 3., angle - PI / 2.);
        let left = radial(cx, cy, 3., angle + PI / 2.);
        g.triangle(right, tip, left, AMBER);
        g.triangle(right, tip, (cx, cy), 0xffe09bff);
        g.line(radial(cx, cy, -6., angle), (cx, cy), 3., AMBER);
        screw(g, cx, cy);
    }
    fn toolbar(&mut self, g: &mut Canvas) {
        let x = g.w - 264.;
        panel(g, rect(x, -9., 272., 61.));
        if key(
            g,
            rect(x + 10., 8., 82., 34.),
            if self.view == View::Map {
                "FLIGHT  M"
            } else {
                "MAP  M"
            },
            self.view == View::Map,
        ) {
            self.toggle_view();
        }
        if key(g, rect(x + 96., 8., 56., 34.), "MENU", false) {
            self.set_menu(true);
        }
        if key(g, rect(x + 156., 8., 35., 34.), "?", self.hud.help) {
            self.hud.help = !self.hud.help;
        }
        if key(
            g,
            rect(x + 195., 8., 59., 34.),
            if self.paused() {
                "PLAY"
            } else if self.network.is_some() {
                "1x  P"
            } else {
                "PAUSE"
            },
            self.paused(),
        ) {
            self.toggle_pause();
        }
    }

    pub(super) fn flight_menu(
        &mut self,
        g: &mut Canvas,
        frame_stats: &mut Option<FrameStats>,
        clouds: &mut CloudQuality,
    ) -> Action {
        if self.confirm_reset {
            g.fill(rect(0., 0., g.w, g.h), 0x040c15bb);
            let r = rect(g.w * 0.5 - 230., g.h * 0.5 - 110., 460., 220.);
            panel(g, r);
            g.center(r.cx(), r.y + 22., 18., AMBER, BOLD, "RESET WORLD?");
            g.center(
                r.cx(),
                r.y + 64.,
                14.,
                WHITE,
                NORMAL,
                "Discard this flight and clear all craft, debris,",
            );
            g.center(
                r.cx(),
                r.y + 86.,
                14.,
                WHITE,
                NORMAL,
                "terrain edits, elapsed time and mission records.",
            );
            g.center(
                r.cx(),
                r.y + 118.,
                13.,
                SILVER,
                NORMAL,
                "Saved designs and the manual flight save will remain.",
            );
            if key(
                g,
                rect(r.x + 20., r.y + 156., 202., 44.),
                "CANCEL    ESC",
                true,
            ) {
                self.confirm_reset = false;
            }
            if key(
                g,
                rect(r.right() - 222., r.y + 156., 202., 44.),
                "CONFIRM RESET",
                false,
            ) {
                self.confirm_reset = false;
                return Action::ResetWorld;
            }
            return Action::Stay;
        }
        let network = self.brief();
        let location = if network.is_some() {
            pause::Location::NetworkFlight
        } else {
            pause::Location::Flight
        };
        let mut overlays = self.overlays();
        let Some(area) = pause::draw(
            g,
            &mut self.menu_tab,
            location,
            clouds,
            &mut overlays,
            &mut self.free_cam,
            frame_stats,
        ) else {
            self.set_menu(false);
            return Action::Stay;
        };
        self.set_overlays(overlays);
        let (x, body, w) = (area.x, area.y, area.w);
        if network.is_some() {
            self.network_menu(g, rect(x, body - 80., w, 72.));
        }
        if self.menu_tab != MenuTab::Session {
            return Action::Stay;
        }
        let row = |y| rect(x, body + y, w, 44.);
        if network.is_some() {
            let host = self.hosting_lan();
            g.center(
                area.cx(),
                body,
                13.,
                SILVER,
                NORMAL,
                "Period to agree to warp    /    Comma to decline",
            );
            if key(g, row(26.), "RETURN TO SPACE CENTER", true) {
                return Action::Return;
            }
            g.center(
                area.cx(),
                body + 114.,
                13.,
                AMBER,
                NORMAL,
                if host {
                    "Ending the session disconnects all pilots."
                } else {
                    "Leave and rejoin to reclaim your ship."
                },
            );
            if key(
                g,
                row(138.),
                if host {
                    "END HOSTED FLIGHT"
                } else {
                    "LEAVE FLIGHT"
                },
                false,
            ) {
                return Action::LeaveNetwork;
            }
        } else {
            self.save_menu(g, row(0.));
            let half = (w - 8.) * 0.5;
            let retry = if self.resumed {
                "REVERT TO START"
            } else if self.in_scenario() {
                "RESTART SCENARIO"
            } else {
                "REVERT TO LAUNCH"
            };
            if key(g, rect(x, body + 73., half, 44.), retry, false) {
                return Action::Retry;
            }
            if key(
                g,
                rect(x + w - half, body + 73., half, 44.),
                if self.in_scenario() {
                    "BACK TO SCENARIOS"
                } else if self.return_to_hangar {
                    "REVERT TO HANGAR"
                } else {
                    "REVERT TO VAB"
                },
                false,
            ) {
                return if self.in_scenario() {
                    Action::Scenarios
                } else {
                    Action::Revert
                };
            }
            if self.origin.is_none() || self.in_scenario() {
                g.center(
                    area.cx(),
                    body + 138.,
                    13.,
                    SILVER,
                    NORMAL,
                    "Practice flight   /   Solo world unchanged",
                );
            } else if self.run.sim.can_edit_fleet() {
                if key(g, row(125.), "RETURN TO SPACE CENTER", true) && !self.files.notice.busy() {
                    return Action::Return;
                }
            } else {
                let hint = if self.run.sim.eva_lost() {
                    "Pilot lost. Revert to retry the flight."
                } else if self.run.sim.eva().is_some() {
                    "Board before returning to the space center"
                } else {
                    "Finish contact before returning to the center"
                };
                g.center(area.cx(), body + 138., 13., AMBER, NORMAL, hint);
            }
        }
        Action::Stay
    }

    fn save_menu(&mut self, g: &mut Canvas, slot: Rect) {
        use crate::checkpoint_jobs::Notice;
        let practice = self.in_scenario();
        let w = if practice {
            (slot.w - 5.) / 2.
        } else {
            (slot.w - 10.) / 3.
        };
        if self.files.notice.busy() {
            well(g, slot);
            if self.files.notice == Notice::Saving {
                g.center(slot.cx(), slot.y + 14., 14., AMBER, BOLD, "SAVING FLIGHT");
            } else {
                let cancel = rect(slot.right() - w, slot.y, w, slot.h);
                g.center(
                    (slot.x + cancel.x) * 0.5,
                    slot.y + 14.,
                    14.,
                    AMBER,
                    BOLD,
                    "LOADING FLIGHT",
                );
                if key(g, cancel, "CANCEL LOAD", false) {
                    self.files.cancel_load();
                }
            }
        } else {
            if key(g, rect(slot.x, slot.y, w, slot.h), "SAVE FLIGHT", false) {
                self.save_run();
            }
            if key(
                g,
                rect(slot.x + w + 5., slot.y, w, slot.h),
                "LOAD FLIGHT",
                false,
            ) {
                self.load_run();
            }
            if !practice
                && key(
                    g,
                    rect(slot.right() - w, slot.y, w, slot.h),
                    "RESET WORLD",
                    false,
                )
                && !self.files.notice.busy()
            {
                self.confirm_reset = true;
            }
        }
        let y = slot.bottom() + 9.;
        match self.files.notice {
            Notice::Saved(n) => g.center(
                slot.cx(),
                y,
                13.,
                MINT,
                MONO,
                format_args!("Flight saved   #{n}"),
            ),
            Notice::Loaded(n) => g.center(
                slot.cx(),
                y,
                13.,
                MINT,
                MONO,
                format_args!("Flight loaded   #{n}"),
            ),
            Notice::Error(message) => g.center(slot.cx(), y, 13., AMBER, BOLD, message),
            Notice::Loading => g.center(slot.cx(), y, 13., SILVER, NORMAL, "Cancel to stay paused"),
            _ => g.center(
                slot.cx(),
                y,
                13.,
                SILVER,
                NORMAL,
                if practice {
                    "Manual save for this scenario"
                } else {
                    "Manual save includes the whole fleet"
                },
            ),
        }
    }

    fn landing_instruments(&mut self, g: &mut Canvas, enabled: bool) {
        let f = &self.run.sim;
        let r = gear_panel(g.w);
        let x = r.x;
        panel(g, r);
        let deployed = f.gear().extending();
        // A fixed undercarriage has no actuator. Leave powered rover
        // wheels out, and retain the actuator status for mixed gear.
        let fixed = f.gear() == Gear::Missing
            && f.display_group().instances.iter().any(|p| {
                let spec = p.part.spec();
                spec.runway_wheel && spec.hub_nm == 0. && !p.part.deployable_gear()
            });
        let gear = match f.gear() {
            _ if f.gear_jammed() => "JAM",
            gear if gear.blocked() => "BLOCK",
            gear if gear.stalled() => "HOLD",
            Gear::Missing if fixed => "FIXED",
            Gear::Missing => "NONE",
            Gear::Deployed => "DOWN",
            Gear::Stowed => "UP",
            Gear::Travel(_) if deployed => "EXT",
            Gear::Travel(_) => "RET",
        };
        let toggle = if fixed {
            g.center(x + 47., 15., 12., SILVER, BOLD, "GEAR");
            false
        } else {
            key(g, rect(x + 8., 7., 78., 31.), "GEAR  G", deployed)
        };
        let ink = match f.gear() {
            _ if f.gear_jammed() => RED,
            Gear::Missing if fixed => SILVER,
            Gear::Deployed => LAMP,
            Gear::Travel(_) => AMBER,
            _ => MUTED,
        };
        well(g, rect(x + 90., 7., 81., 31.));
        lamp(g, x + 102., 22., ink);
        g.right(x + 162., 14., 13., ink, MONO, gear);
        if let Gear::Travel(_) = f.gear() {
            g.fill(
                rect(x + 94., 33., 73. * f.gear().fraction() as f32, 2.),
                ink,
            );
        }
        for (cx, label, value) in [
            (x + 47., "TILT  deg", f.tilt()),
            (x + 131., "LAT  m/s", f.horizontal_speed()),
        ] {
            g.center(cx, 42., 10., SILVER, BOLD, label);
            g.center(cx, 55., 14., MINT, MONO, format_args!("{value:.1}"));
        }
        if let Some(info) = f.dock_telemetry() {
            let (push, action) = dock_status(g, info);
            if enabled && (push || g.hit(b'H')) && !info.releasing {
                self.command(Command::Dock(action));
            }
        }
        if let Some((rounds, ready)) = self.run.sim.ammunition() {
            let r = cannon_panel(g.w, self.run.sim.dock_telemetry().is_some());
            panel(g, r);
            let caption = if ready {
                "FIRE  B"
            } else if rounds == 0 {
                "EMPTY"
            } else {
                "HOLD"
            };
            let fire = key(g, rect(r.x + 8., r.y + 7., 78., 31.), caption, ready);
            g.center(r.x + 128., r.y + 7., 10., SILVER, BOLD, "ROUNDS");
            g.center(
                r.x + 128.,
                r.y + 19.,
                14.,
                if rounds > 0 { MINT } else { AMBER },
                MONO,
                format_args!("{rounds}"),
            );
            if enabled && ready && (fire || g.hit(b'B')) {
                self.command(Command::Fire);
            }
        }
        if self.run.sim.has_fairing() && self.run.sim.status == flight::Status::Flying {
            let card = fairing_panel(g.w, &self.run.sim);
            panel(g, card);
            if key(
                g,
                rect(card.x + 8., card.y + 7., 163., 31.),
                "JETTISON   Shift+J",
                false,
            ) && enabled
            {
                self.command(Command::Jettison);
            }
        }
        self.robot_instruments(g, enabled);
        if enabled && toggle {
            self.command(Command::Gear);
        }
    }

    fn robot_instruments(&mut self, g: &mut Canvas, enabled: bool) {
        use flight::DriveStatus::*;
        let f = &self.run.sim;
        let count = f.joints().count();
        if count == 0 {
            return;
        }
        let r = joint_panel(g.w, f);
        panel(g, r);
        self.joint_selection %= count;
        let (x, y) = (r.x + 8., r.y + 6.);
        if key(g, rect(x, y, 27., 24.), "<", false) {
            self.joint_selection = (self.joint_selection + count - 1) % count;
        }
        if key(g, rect(x + 136., y, 27., 24.), ">", false) {
            self.joint_selection = (self.joint_selection + 1) % count;
        }
        let d = f.joints().nth(self.joint_selection).unwrap();
        g.center(
            r.cx(),
            y + 4.,
            12.,
            SILVER,
            BOLD,
            format_args!("{} {}/{}", d.label(), self.joint_selection + 1, count),
        );
        let (label, color) = match d.status {
            Locked if f.status == Status::Pad => ("ON PAD", MUTED),
            Locked => ("LOCKED", MINT),
            Moving => ("MOVING", AMBER),
            NoPower => ("NO EC", RED),
            Blocked => ("BLOCKED", RED),
            Disabled => ("OFFLINE", RED),
        };
        g.txt(x + 2., y + 30., 11., color, MONO, label);
        if d.part == astral_explorers::craft::Part::Ram {
            g.right(
                x + 161.,
                y + 28.,
                13.,
                MINT,
                MONO,
                format_args!("{:.2} m", d.travel()),
            );
        } else {
            g.right(
                x + 161.,
                y + 28.,
                13.,
                MINT,
                MONO,
                format_args!("{:.1} deg", d.travel().to_degrees()),
            );
        }
        let rail = rect(x, y + 45., 163., 22.);
        well(g, rail);
        g.fill(rect(x + 5., rail.y + 10., 153., 2.), MUTED);
        g.fill(
            rect(x + 5., rail.y + 10., 153. * d.position as f32, 2.),
            MINT,
        );
        g.fill(
            rect(x + 4. + 153. * d.target as f32, rail.y + 3., 2., 16.),
            AMBER,
        );
        g.circle(x + 5. + 153. * d.position as f32, rail.y + 11., 4., MINT);
        let home = key(g, rect(x, y + 73., 48., 31.), "0%", false);
        let stop = key(g, rect(x + 52., y + 73., 58., 31.), "STOP", false);
        let full = key(g, rect(x + 114., y + 73., 49., 31.), "100%", false);
        if enabled && (home || stop || full || g.clicked(rail)) {
            let goal = if home {
                Some(0)
            } else if full {
                Some(100)
            } else if stop {
                None
            } else {
                Some((((g.mx - x - 5.) / 153.).clamp(0., 1.) * 100.).round() as u8)
            };
            self.command(Command::Joint {
                id: d.id as u32,
                goal,
            });
        }
    }

    fn navball(&mut self, g: &mut Canvas, enabled: bool) {
        let mut input = None;
        let f = &self.run.sim;
        let (x, y, r) = (g.w * 0.5, g.h - 119., 91.);
        let forward = f.direction();
        let right = f.right();
        let top = right.cross(forward);
        let east = f.east();
        let zenith = f.up();
        let north = zenith.cross(east);
        // The spherical dial is painted in east, up, north coordinates.
        // Reflection of the south axis turns right × top into the nose.
        for (slot, axis) in [(74, right), (77, top)] {
            g.f.scene[slot..slot + 3].copy_from_slice(&[
                axis.dot(east) as f32,
                axis.dot(zenith) as f32,
                axis.dot(north) as f32,
            ]);
        }
        g.f.scene[80..83].copy_from_slice(&[x, y, r + 1.]);
        skin::ball_rim(g, x, y);
        // Show the visible end of the velocity axis, plus the selected
        // plane or radial axis when the pilot asks to track one.
        let bearing = f
            .target_sample()
            .map(|_| (Hold::Target, Hold::AntiTarget, target::VIOLET));
        for (positive, negative, color) in direction::AXES.into_iter().chain(bearing) {
            if !matches!(positive, Hold::Prograde | Hold::Target)
                && ![positive, negative].contains(&f.hold())
            {
                continue;
            }
            let Some(v) = f.hold_direction(positive) else {
                continue;
            };
            let (mode, v) = if v.dot(forward) < 0. {
                (negative, v * -1.)
            } else {
                (positive, v)
            };
            let (vx, vy) = (v.dot(right) as f32, v.dot(top) as f32);
            let size = if positive == Hold::Target { 19. } else { 13. };
            let k = (r + 1.).min((r + 5. - size) / vx.hypot(vy));
            let (mx, my) = (x + vx * k, y - vy * k);
            direction::symbol(g, mx, my, size, mode, 0x10151aff, 4.);
            direction::symbol(g, mx, my, size, mode, color, 2.);
        }
        if let Some(dv) = self.burn_vector {
            let v = dv.normalized();
            maneuver_marker(
                g,
                (x, y),
                r,
                flight::Vec3::new(v.dot(right), v.dot(top), v.dot(forward)),
            );
        }
        // Fixed boresight.
        for (color, w) in [(NIGHT, 5.), (AMBER, 2.7)] {
            for d in [-1., 1.] {
                g.line((x + d * 30., y), (x + d * 13., y), w, color);
                g.line((x + d * 13., y), (x + d * 6., y + 7.), w, color);
            }
            g.circle(x, y, w * 0.72, color);
        }
        let velocity = f.reference_velocity();
        let speed = rect(x - 89., y - 132., 178., 34.);
        panel(g, speed.inset(-2.));
        well(g, speed.inset(4.));
        let relative = f.reference == Reference::Target && f.target_sample().is_some();
        let label = if relative {
            "TARGET"
        } else if f.orbital_reference() {
            "ORBIT"
        } else {
            "SURFACE"
        };
        if f.reference == Reference::Auto {
            lamp(g, speed.x + 15., speed.cy(), LAMP);
        }
        g.txt(
            speed.x + 24.,
            speed.y + 10.,
            11.,
            if g.over(speed) { AMBER } else { SILVER },
            BOLD,
            label,
        );
        g.right(
            speed.right() - 12.,
            speed.y + 7.,
            if velocity.len() >= 1000. && label != "ORBIT" {
                13.
            } else {
                15.
            },
            MINT,
            MONO,
            format_args!(
                "{:.*} m/s",
                if relative && (0.0005..0.1).contains(&velocity.len()) {
                    3
                } else if relative && velocity.len() < 100. {
                    2
                } else {
                    1
                },
                velocity.len()
            ),
        );
        if g.clicked(speed) {
            input = Some(Command::Reference);
        }
        let hdg = rect(x - 62., y + 88., 124., 31.);

        well(g, hdg.inset(4.));
        g.txt(x - 49., y + 97., 11., SILVER, BOLD, "HDG");
        let a = forward.dot(east);
        let b = forward.dot(north);
        if a.hypot(b) < 0.001 {
            g.right(x + 44., y + 94., 16., MINT, MONO, "---");
        } else {
            g.right(
                x + 44.,
                y + 94.,
                16.,
                MINT,
                MONO,
                format_args!(
                    "{:03}",
                    (a.atan2(b).to_degrees().round() as i32).rem_euclid(360)
                ),
            );
        }
        // The flanking analog scales follow the navball housing.
        for (side, amount) in [
            (-1., f.throttle as f32),
            (1., (f.load_g as f32 / 7.).min(1.)),
        ] {
            skin::quadrant(g, x, y, side, amount);
            let cx = x + side * 125.;

            well(g, rect(cx - 33., y + 85., 66., 23.));
            if side < 0. {
                g.center(
                    cx,
                    y + 89.,
                    12.,
                    AMBER,
                    MONO,
                    format_args!("{:.0}%", amount * 100.),
                );
            } else {
                g.center(
                    cx,
                    y + 89.,
                    12.,
                    if f.blacked_out() {
                        RED
                    } else if f.load_g > flight::SAFE_G {
                        AMBER
                    } else {
                        MINT
                    },
                    MONO,
                    format_args!("{:.1}g", f.load_g),
                );
            }
            let cap = rect(cx - 33., y - 109., 66., 26.);
            g.rounded(cap, 5., 0x1d2429df);
            g.center(
                cx,
                cap.y + 6.,
                11.,
                WHITE,
                BOLD,
                if side < 0. { "THR" } else { "LOAD" },
            );
        }
        if g.clicked(rect(x - 148., y - 74., 45., 148.)) && enabled {
            self.hud.dragging = true;
        }
        if self.hud.dragging && enabled && (g.i.down || g.i.pressed) {
            input = Some(Command::Throttle(
                0.5 + f64::from(((y - g.my) / 126.).clamp(-1., 1.).asin()) / 1.26,
            ));
        }
        if !g.i.down || f.blacked_out() {
            self.hud.dragging = false;
        }
        if let Some(command) = sas::controls(g, x, y, f, self.burn_vector.is_some())
            && enabled
        {
            input = Some(command);
        }
        if let Some(command) = input {
            self.command(command);
        }
    }

    fn stages(&mut self, g: &mut Canvas, enabled: bool) {
        let f = &self.run.sim;
        let count = f.stages().len();
        let base = g.h - 70.;
        let remaining = f.stage_delta_v();
        let dv: f64 = remaining.iter().sum();
        let height = count.min(3) as f32 * 42.;
        panel(g, rect(-6., base - height, 168., height + 76.));
        for (i, stage) in f.stages().iter().rev().take(3).enumerate() {
            let y = base - 42. * (i + 1) as f32;
            let index = count - i - 1;
            let group = f.group(index);
            let ink = if i == 0 { AMBER } else { MUTED };
            let amount = stage.remaining_fraction() as f32;
            if i == 0 {
                g.fill(rect(0., y + 4., 3., 34.), ink);
            }
            g.center(19., y + 4., 13., ink, MONO, index);
            if stage.radial {
                for side in [-1., 1.] {
                    let center = (19. + side * 3., y + 29.);
                    g.triangle(
                        (center.0, center.1 - 6.),
                        (center.0 + side * 5., center.1),
                        (center.0, center.1 + 6.),
                        ink,
                    );
                }
            } else if stage.thrust > 0. {
                g.fill(rect(16., y + 22., 6., 4.), ink);
                g.quad(
                    [
                        (16., y + 27.),
                        (22., y + 27.),
                        (25., y + 35.),
                        (13., y + 35.),
                    ],
                    [ink; 4],
                );
            } else {
                for dy in [23., 28., 33.] {
                    g.fill(rect(13., y + dy, 12., 2.), ink);
                }
            }
            if f.arms_chutes(index) && stage.thrust == 0. {
                g.txt(34., y + 12., 12., ink, BOLD, "PARACHUTE");
                continue;
            }
            let tank = rect(34., y + 8., 119., 9.);
            g.fill(tank, NIGHT);
            if stage.fuel > 0. || group.stage.fuel > 0. {
                let color = if amount < 0.1 { AMBER } else { 0x82d65bff };
                g.gradient(
                    rect(tank.x + 1., tank.y + 1., (tank.w - 2.) * amount, 7.),
                    color,
                    mix(color, NIGHT, 0.34),
                );
                g.txt(
                    34.,
                    y + 22.,
                    12.,
                    SILVER,
                    MONO,
                    format_args!("{:.0}%", 100. * amount),
                );
            }
            g.right(
                153.,
                y + 21.,
                13.,
                WHITE,
                MONO,
                format_args!("{:.0} m/s", remaining[index].max(0.)),
            );
        }
        let pad = f.status == Status::Pad;
        well(g, rect(7., base, 147., 25.));
        g.txt(14., base + 6., 11., MUTED, BOLD, "TOTAL");
        g.right(
            147.,
            base + 4.,
            14.,
            MINT,
            MONO,
            format_args!("{dv:.0} m/s"),
        );
        let r = rect(7., base + 29., 147., 34.);
        if !matches!(self.run.warp(), Warp::Manual(_)) {
            let label = if self.run.warp() == Warp::AtNode {
                "RESUME   SPACE"
            } else {
                "CANCEL WARP   SPACE"
            };
            if key(g, r, label, !self.run.paused) && !self.run.paused {
                self.space();
            }
            return;
        }
        let can = enabled && (pad || count > 1);
        if key(
            g,
            r,
            if pad {
                "IGNITE   SPACE"
            } else if count > 1 && f.arms_chutes(count - 2) {
                "ARM CHUTE   SPACE"
            } else if count > 1 {
                "STAGE   SPACE"
            } else {
                "FINAL STAGE"
            },
            can,
        ) && can
        {
            self.space();
        }
    }

    pub(crate) fn show_data(&mut self) {
        self.hud.data = true;
    }

    fn attitude(&mut self, g: &mut Canvas) {
        let (x, y) = (g.w - 244., g.h - 46.);
        panel(g, rect(x, y, 252., 51.));
        let button = rect(x + 7., y + 7., 55., 32.);
        if g.clicked(button) || self.instrument_shortcuts(g) && g.hit(b'0') {
            self.hud.data = !self.hud.data;
        }
        key(g, button, "DATA", self.hud.data);
        let f = &self.run.sim;
        let mode = if f.pressure_loss() {
            "CRUSHED BY PRESSURE"
        } else if f.status == Status::Crashed {
            "OFFLINE"
        } else if f.autopilot {
            "PILOT ACTIVE"
        } else {
            match f.hold() {
                Hold::Inertial if f.sas() => "RATE DAMPING",
                Hold::Inertial => "MANUAL",
                mode => sas::name(mode),
            }
        };
        g.center(x + 153., y + 15., 12., SILVER, BOLD, mode);
    }

    fn instrument_shortcuts(&self, g: &Canvas) -> bool {
        use crate::platform::{ALT, CONTROL, SHIFT};
        self.view == View::Pilot
            && !self.free_cam.enabled()
            && !self.hud.help
            && !self.menu
            && !self.confirm_reset
            && !g.i.focus_lost
            && ![ALT, CONTROL, SHIFT].iter().any(|&key| g.i.keys[key] != 0)
    }

    fn telemetry(&self, g: &mut Canvas, r: Rect, readings: &damage::Readings) {
        let f = &self.run.sim;
        let x = r.x;
        let compact = r.h < 120.;
        let y = r.y + if compact { 49. } else { 57. };
        panel(g, r);
        well(g, r.inset(if compact { 4. } else { 7. }));
        self.heat_row(g, x, y - 46., readings);
        self.joint_row(g, x, y - if compact { 28. } else { 19. });
        let y = if compact { r.y - 12. } else { r.y + 16. };
        for dy in [46., 67., 87.].into_iter().filter(|_| !compact) {
            g.fill(rect(x + 17., y + dy, 210., 1.), 0x86c4ce39);
        }
        for (i, label) in ["TURN RATE", "AIR DRAG", "FINS"].iter().enumerate() {
            g.txt(
                x + 20.,
                y + 51. + i as f32 * 20. + if compact { (2 - i) as f32 * 3. } else { 0. },
                11.,
                SILVER,
                BOLD,
                label,
            );
        }
        let rate = f.angular_velocity().len().to_degrees();
        g.right(
            x + 224.,
            y + if compact { 55. } else { 49. },
            if compact { 12. } else { 14. },
            MINT,
            MONO,
            format_args!("{rate:.1} deg/s"),
        );
        g.right(
            x + 224.,
            y + if compact { 72. } else { 69. },
            if compact { 12. } else { 14. },
            MINT,
            MONO,
            format_args!("{:.2} kN", f.drag() * 0.001),
        );
        fin_readout(g, f, x, y);
    }

    fn warning_rows(&self, g: &mut Canvas, area: Rect, r: &damage::Readings) {
        if area.h == 0. {
            return;
        }
        g.rounded(area, 4., 0x10161def);
        let mut y = area.y + 3.;
        if r.hot {
            self.heat_row(g, area.x, y, r);
            y += damage::ALERT;
        }
        if r.joint {
            self.joint_row(g, area.x, y);
            y += damage::ALERT;
        }
        if r.fins {
            g.txt(area.x + 19., y + 2., 10., SILVER, BOLD, "FINS");
            fin_readout(g, &self.run.sim, area.x, y - 90.);
        }
    }

    fn heat_row(&self, g: &mut Canvas, x: f32, top: f32, readings: &damage::Readings) {
        let f = &self.run.sim;
        let (slot, peak, heat) = (readings.hottest, readings.peak, readings.heat);
        let hot_part =
            (peak >= 450. || readings.hot).then(|| f.display_group().instances[slot].part.spec());
        let color = match hot_part {
            Some(_) if f.overheated(slot) => RED,
            Some(spec) if peak >= 0.8 * spec.heat_limit => AMBER,
            Some(_) => WHITE,
            None => MINT,
        };
        let temperature = g.text_count;
        g.right(x + 224., top, 13., color, MONO, format_args!("{peak:.0} K"));
        if let Some(spec) = hot_part {
            let name_x = x + 60.;
            let width = g.f.texts[temperature].x / g.scale - name_x - 6.;
            let name = fitted_telemetry_name(&spec.title, &spec.label, width);
            g.txt(x + 19., top + 2., 10., SILVER, BOLD, "HEAT");
            g.txt(name_x, top + 1., TELEMETRY_NAME_SIZE, WHITE, NORMAL, name);
        } else {
            g.txt(x + 19., top + 2., 10., SILVER, BOLD, "HOTTEST PART");
        }
        if heat > 0. {
            g.fill(rect(x + 12., top + 17., 220. * heat as f32, 3.), RED);
        }
    }
    fn joint_row(&self, g: &mut Canvas, x: f32, top: f32) {
        let f = &self.run.sim;
        let stress = &f.stress;
        let c = if stress.utilization >= 1. {
            RED
        } else if stress.utilization >= damage::WARNING {
            AMBER
        } else {
            MINT
        };
        g.txt(x + 19., top + 2., 10., SILVER, BOLD, "JOINT");
        let percent = g.text_count;
        g.right(
            x + 224.,
            top,
            13.,
            c,
            MONO,
            format_args!("{:.0}%", stress.utilization * 100.),
        );
        if let Some(part) = stress.part {
            let spec = part.spec();
            let name_x = x + 64.;
            let width = g.f.texts[percent].x / g.scale - name_x - 6.;
            let name = fitted_telemetry_name(&spec.title, &spec.label, width);
            g.txt(name_x, top + 1., TELEMETRY_NAME_SIZE, WHITE, NORMAL, name);
        }
        if stress.damage > 0. {
            g.fill(
                rect(x + 12., top + 17., 220. * stress.damage as f32, 3.),
                RED,
            );
        }
    }

    fn run_file<'a>(&self, g: &Canvas<'a>) -> Option<&'a std::path::Path> {
        let f = &self.run.sim;
        g.i.pilot_file().filter(|_| {
            !self.paused()
                && matches!(f.status, Status::Flying | Status::Landed)
                && !f.blacked_out()
        })
    }

    fn quiet_guidance(&self) -> bool {
        let f = &self.run.sim;
        f.immersion().is_none()
            && (f.status == Status::Landed
                || f.status == Status::Flying && !f.autopilot && !f.grounded())
    }

    // Shared with scene input. No reservation for idle manual flight.
    fn status_height(&self, g: &Canvas) -> f32 {
        use super::pilot::Computer;
        let f = &self.run.sim;
        if self.view == View::Pilot && self.hud.data {
            129.
        } else if self.inspecting_pause() {
            91.
        } else if self.run.paused {
            38.
        } else if self.loader.notice.is_some()
            && matches!(f.status, Status::Flying | Status::Landed)
            || f.blacked_out()
            || f.crew_strain() >= 0.005
            || !matches!(self.run.computer(), Computer::Idle | Computer::Finished)
        {
            73.
        } else if !matches!(self.run.warp(), Warp::Manual(_)) || f.status == Status::Crashed {
            53.
        } else if self.run_file(g).is_some()
            || matches!(self.run.computer(), Computer::Finished)
            || !self.quiet_guidance()
        {
            35.
        } else {
            0.
        }
    }

    fn armed_parachute(&self) -> Option<flight::Parachute> {
        let f = &self.run.sim;
        (0..f.display_group().instances.len())
            .filter_map(|i| f.parachute(i))
            .find(|p| p.armed)
    }

    fn power_reading(&self) -> Option<flight::Electricity> {
        let e = self.run.sim.electricity();
        (e.capacity > 0. || e.seats > 0 || e.probes > 0 || e.generation > 0. || !e.control)
            .then_some(e)
    }

    fn over_status(&self, g: &Canvas) -> bool {
        let f = &self.run.sim;
        if f.eva().is_some() {
            return false;
        }
        let pilot = self.view == View::Pilot;
        let bottom = if pilot { crew::pilot_top(g.h, f) } else { g.h };
        let top = bottom
            - self.status_height(g)
            - if self.armed_parachute().is_some() {
                28.
            } else {
                0.
            }
            - if self.power_reading().is_some() {
                48.
            } else {
                0.
            };
        g.my >= top
            || pilot
                && self
                    .instrument_stack(g, top)
                    .is_some_and(|(_, layout)| g.over(layout.bounds))
    }

    fn instrument_stack(
        &self,
        g: &Canvas,
        bottom: f32,
    ) -> Option<(damage::Readings, damage::Layout)> {
        let f = &self.run.sim;
        let readings = damage::Readings::sample(f, self.hud.data, self.hud.folded)?;
        let limit = if self.rover_drive_active() {
            163.
        } else if f.has_rcs() {
            jets::bounds(g.w).bottom() + 4.
        } else {
            128.
        };
        let layout = damage::Layout::new(g.w, bottom, limit, &readings, f.last_break.is_some());
        Some((readings, layout))
    }

    fn status_panel(&mut self, g: &mut Canvas) {
        let f = &self.run.sim;
        let pilot = self.view == View::Pilot;
        let bottom = if pilot { crew::pilot_top(g.h, f) } else { g.h };
        let height = self.status_height(g);
        let top = bottom - height;
        let file = self.run_file(g);
        if height > 0. {
            self.readout(
                g,
                rect(g.w - 244., top + 2., 244., height - 2.),
                file.is_some(),
            );
        }
        let f = &self.run.sim;
        if let Some(path) = file {
            let run = if pilot && self.hud.data {
                rect(g.w - 111., top + 5., 74., 23.)
            } else {
                rect(g.w - 84., top + 5., 74., 26.)
            };
            if key(g, run, "RUN FILE", false)
                && !g.i.pilot_changed
                && !g.hit(b'X')
                && self.sticks == Default::default()
            {
                self.loader
                    .start(path, f.topology_revision(), self.pilot_file_lease());
            }
        }
        let top = if let Some(p) = self.armed_parachute() {
            let r = rect(g.w - 244., top - 26., 252., 26.);
            g.rounded(r, 4., 0x10161def);
            g.txt(r.x + 12., r.y + 5., 12., WHITE, BOLD, "PARACHUTE");
            if p.spent {
                g.right(g.w - 10., r.y + 5., 12., AMBER, BOLD, "SPENT");
            } else if p.opening == 0. {
                g.right(g.w - 10., r.y + 5., 12., AMBER, BOLD, "ARMED");
            } else {
                g.right(
                    g.w - 10.,
                    r.y + 5.,
                    12.,
                    MINT,
                    MONO,
                    format_args!("{:.0}% OPEN", p.opening * 100.),
                );
            }
            top - 28.
        } else {
            top
        };
        let top = if let Some(e) = self.power_reading() {
            let r = rect(g.w - 244., top - 46., 252., 46.);
            g.rounded(r, 4., 0x10161def);
            let color = if !e.control {
                RED
            } else if e.charge < 0.1 * e.capacity {
                AMBER
            } else {
                MINT
            };
            g.txt(
                r.x + 12.,
                r.y + 5.,
                12.,
                color,
                MONO,
                format_args!("BAT {}", ChargeReading(e.charge, e.capacity)),
            );
            g.right(
                g.w - 10.,
                r.y + 5.,
                12.,
                WHITE,
                MONO,
                format_args!("{} NET", PowerReading(e.generation - e.demand)),
            );
            if e.control {
                g.txt(
                    r.x + 12.,
                    r.y + 23.,
                    11.,
                    MUTED,
                    MONO,
                    format_args!("SEATS {}   PROBES {}", e.seats, e.probes),
                );
                if e.sunlight {
                    g.right(g.w - 10., r.y + 23., 11., AMBER, BOLD, "SOLAR");
                }
            } else {
                g.txt(
                    r.x + 12.,
                    r.y + 23.,
                    11.,
                    RED,
                    BOLD,
                    if e.probes > 0 {
                        "PROBE OFFLINE"
                    } else {
                        "NO COMMAND MODULE"
                    },
                );
            }
            top - 48.
        } else {
            top
        };
        if pilot {
            if let Some((readings, layout)) = self.instrument_stack(g, top) {
                let shortcuts = self.instrument_shortcuts(g);
                let lease = self.pilot_file_lease();
                let fold = self
                    .hud
                    .inspection
                    .draw(g, f, &readings, layout, shortcuts, lease);
                if readings.foldable && (fold || shortcuts && g.hit(b';')) {
                    self.hud.folded = !self.hud.folded;
                }
                if self.hud.data {
                    self.telemetry(g, layout.telemetry, &readings);
                } else {
                    self.warning_rows(g, layout.telemetry, &readings);
                }
            } else {
                self.hud.inspection = Default::default();
            }
            if f.pilot_slot().is_some() {
                crew::pilot(g, self, bottom);
            }
        }
    }

    pub(super) fn flight_computer_status(&self, g: &Canvas) -> Rect {
        let bottom = crew::pilot_top(g.h, &self.run.sim);
        if self.hud.data {
            rect(g.w - 233., bottom - 98., 222., 43.)
        } else {
            rect(g.w - 233., bottom - 66., 222., 29.)
        }
    }

    fn readout(&mut self, g: &mut Canvas, r: Rect, file: bool) {
        use super::pilot::Computer;
        let f = &self.run.sim;
        let (warp_mode, warp_index) = self.warp_selection();
        let (x, y) = (r.x, r.y);
        let full = self.view == View::Pilot && self.hud.data;
        let inspecting = self.inspecting_pause();
        if full {
            panel(g, rect(x, y, 252., r.h));
            if !inspecting {
                g.txt(x + 18., y + 9., 11., MUTED, BOLD, "FLIGHT COMPUTER");
            }
            lamp(
                g,
                x + 222.,
                y + 15.,
                if f.autopilot || self.run.computer().active() {
                    LAMP
                } else if matches!(self.run.computer(), Computer::Failed(_)) {
                    RED
                } else {
                    AMBER
                },
            );
        } else {
            g.rounded(r, 4., 0x10161def);
        }
        let action = rect(x + 11., y + 79., 222., 38.);
        if inspecting {
            if !self.hud.help && self.run.can_step_paused() {
                g.txt(x + 13., y + 6., 11., MINT, BOLD, "PAUSED");
            }
            let (time, digits) = inspection_time(f.time);
            let elapsed = format!("{time:.digits$} s");
            if crate::platform::measure(&elapsed, 11., MONO) <= 125. {
                g.right(x + 207., y + 6., 11., MINT, MONO, elapsed);
            }
            let status = self.flight_computer_status(g);
            let action = if full {
                action
            } else {
                rect(status.x, status.bottom() + 4., status.w, 29.)
            };
            self.paused_actions(g, status, action);
            return;
        }
        if full {
            well(g, rect(x + 11., y + 29., 222., 43.));
        }
        let (title_x, title_y, size, hint_y, footer_y) = if full {
            (x + 122., y + 40., 16., y + 79., y + 101.)
        } else {
            (
                x + if file || self.run.paused { 79. } else { 122. },
                y + 8.,
                13.,
                y + 30.,
                y + 50.,
            )
        };
        let blackout = f.blacked_out() && f.status != Status::Crashed;
        if let Some(notice) = self.loader.notice
            && !blackout
            && !self.paused()
            && matches!(f.status, Status::Flying | Status::Landed)
        {
            use super::pilot_file::Notice;
            let continuing = if self.run.computer().active() {
                "PROGRAM LIVE"
            } else if f.autopilot {
                "PILOT LIVE"
            } else {
                "MANUAL"
            };
            let (title, text, color) = match notice {
                Notice::Reading => ("Loading pilot", "X   Cancel request", MINT),
                Notice::Selected => ("File selected", continuing, MINT),
                Notice::Busy => ("Loader busy", "Wait for the previous read", AMBER),
                Notice::File => ("Load failed", "Could not read this file", RED),
                Notice::Invalid(e) => ("File rejected", e.fault.message(), RED),
            };
            g.center(title_x, title_y, size, color, MONO, title);
            g.center(x + 122., hint_y, 12., WHITE, BOLD, text);
            if let Notice::Invalid(e) = notice
                && e.line != 0
            {
                g.center(
                    x + 122.,
                    footer_y,
                    11.,
                    AMBER,
                    MONO,
                    format_args!("LINE {}    {continuing}", e.line),
                );
            } else if let Some(name) =
                g.i.pilot_file()
                    .and_then(|p| p.file_name())
                    .and_then(|v| v.to_str())
            {
                g.center(
                    x + 122.,
                    footer_y,
                    11.,
                    SILVER,
                    MONO,
                    format_args!("{name:.27}"),
                );
            } else {
                g.center(x + 122., footer_y, 11., SILVER, MONO, continuing);
            }
            return;
        }
        // A shared warp has only an epoch. Another pilot's plan, a changed
        // estimate or a deleted node may no longer identify that instant.
        let destination = |time, node, burn, other| {
            if self.chart.burn_start() == Some(time) {
                burn
            } else if self
                .chart
                .selected_node()
                .is_some_and(|(_, n)| n.time == time)
            {
                node
            } else {
                other
            }
        };
        let status = if self.run.warp() == Warp::AtNode {
            destination(f.time, "Node reached", "Burn start", "Time reached")
        } else if self.run.paused {
            "Flight paused"
        } else if blackout {
            "Crew blackout"
        } else if let Warp::ToNode(time) = self.run.warp() {
            destination(time, "Warp to node", "Warp to burn", "Warp to time")
        } else if let Computer::Active(p) = self.run.computer() {
            if p.sleeping() {
                "Program waiting"
            } else {
                "Program running"
            }
        } else if matches!(self.run.computer(), Computer::Finished) {
            "Program complete"
        } else if matches!(self.run.computer(), Computer::Failed(_)) {
            "Program stopped"
        } else if f.grounded() && matches!(f.status, Status::Pad | Status::Flying) {
            "On the pad"
        } else if !full && self.quiet_guidance() {
            if file {
                "Pilot file"
            } else {
                "High acceleration"
            }
        } else {
            f.guidance()
        };
        g.center(
            title_x,
            title_y,
            size,
            if blackout || matches!(self.run.computer(), Computer::Failed(_)) {
                RED
            } else {
                MINT
            },
            MONO,
            status,
        );
        if self.run.paused {
            let action = if full {
                action
            } else {
                rect(x + 148., y + 3., 91., 30.)
            };
            if key(g, action, "RESUME    P", true) {
                self.toggle_pause();
            }
            return;
        }
        if !full && r.h < 40. {
            return;
        }
        let hint = if self.run.warp() == Warp::AtNode {
            "Paused     P or Space to resume"
        } else if matches!(self.run.warp(), Warp::ToNode(_)) {
            "SPACE   Cancel warp"
        } else if blackout {
            "Emergency cutoff available"
        } else if let Computer::Failed(e) = self.run.computer() {
            e.fault.message()
        } else if self.run.computer().active() {
            "Steer to take control"
        } else if f.status == Status::Crashed {
            "Esc   Flight menu"
        } else if f.status == Status::Pad {
            "SPACE   Ignite"
        } else if f.status == Status::Flying && f.grounded() && f.stages().len() > 1 {
            "SPACE   Separate"
        } else if f.autopilot && warp_index < warp_mode.rates().len() - 1 {
            "Warp    ,  slower    .  faster"
        } else if f.autopilot {
            "Click PILOT to take control"
        } else if !full && f.crew_strain() >= 0.005 {
            "Reduce acceleration"
        } else if self.hud.fine {
            "Fine pitch and yaw    6 for full"
        } else {
            "S Up   W Down   A/D Yaw   Q/E Roll"
        };
        g.center(x + 122., hint_y, 12., WHITE, BOLD, hint);
        if f.crew_strain() >= 0.005 && f.status != Status::Crashed {
            let color = if blackout { RED } else { AMBER };
            g.txt(x + 15., footer_y, 11., color, BOLD, "CREW STRAIN");
            g.right(
                x + 228.,
                footer_y,
                12.,
                color,
                MONO,
                format_args!("{:.0}%", f.crew_strain() * 100.),
            );
            g.fill(rect(x + 15., footer_y + 15., 213., 3.), NIGHT);
            g.fill(
                rect(x + 15., footer_y + 15., 213. * f.crew_strain() as f32, 3.),
                color,
            );
            return;
        }
        match self.run.computer() {
            Computer::Active(p) if p.sleeping() => {
                g.center(
                    x + 122.,
                    footer_y,
                    11.,
                    AMBER,
                    MONO,
                    format_args!("WAKE IN {:.2} s", (p.boundary() - f.time).max(0.)),
                );
                return;
            }
            Computer::Active(p) => {
                g.center(
                    x + 122.,
                    footer_y,
                    11.,
                    MINT,
                    MONO,
                    format_args!("WORK {:4}/1024   READS {}", p.work.units, p.work.queries),
                );
                return;
            }
            Computer::Failed(e) if e.line != 0 => {
                g.center(
                    x + 122.,
                    footer_y,
                    11.,
                    AMBER,
                    MONO,
                    format_args!("LINE {}    X TO CLEAR", e.line),
                );
                return;
            }
            _ => {}
        }
        if !full {
            return;
        }
        if f.status == Status::Landed {
            g.center(
                x + 122.,
                footer_y,
                11.,
                SILVER,
                MONO,
                format_args!(
                    "Touchdown {:.2} m/s   Peak {:.2} g",
                    f.touchdown_speed, f.peak_g
                ),
            );
            return;
        }
        let footer = if self.run.warp() == Warp::AtNode {
            "Blue diamond    Maneuver direction"
        } else if self.network.is_some() {
            "5   Next ship      P   1x"
        } else if matches!(f.status, Status::Flying | Status::Landed) {
            if !f.has_rcs() {
                return;
            }
            "1   Slide"
        } else if self.view == View::Map {
            "Drag  Orbit     Scroll  Zoom"
        } else {
            "Drag  Orbit     Scroll  Zoom     C  Reset"
        };
        g.center(x + 122., footer_y, 11., SILVER, NORMAL, footer);
    }
    fn overlay(&mut self, g: &mut Canvas) -> Action {
        let f = &self.run.sim;
        if self.hud.help {
            let r = HELP;
            panel(g, r);
            screw(g, r.right() - 18., r.y + 20.);
            well(g, rect(r.x + 8., r.y + 35., r.w - 16., r.h - 43.));
            let outside = f.eva().is_some();
            let title = if self.view == View::Map {
                "MAP CONTROLS"
            } else if f.under_canopy() {
                "PARACHUTE CONTROLS"
            } else if outside {
                "ASTRONAUT CONTROLS"
            } else {
                "FLIGHT CONTROLS"
            };
            g.txt(r.x + 18., r.y + 12., 14., WHITE, BOLD, title);
            let lan = self.network.is_some();
            let rcs = f.has_rcs();
            let rover = self.translation_keys && self.rover_drive_active();
            let throttle = if self.translation_keys {
                "Shift / Ctrl"
            } else {
                "Shift / Ctrl, I / K"
            };
            let menu = if self.translation_keys {
                "Esc"
            } else {
                "Esc / R"
            };
            let physics_warp = if cfg!(target_os = "macos") {
                "Option + ."
            } else {
                "Alt + ."
            };
            let omitted = ("", "");
            let keys: &[(&str, &str)] = if self.view == View::Map {
                &[
                    ("Drag / arrows", "Orbit the focus"),
                    if f.under_canopy() {
                        ("A / D, W / S", "Turn, drive / brake")
                    } else if outside {
                        ("Shift / Ctrl", "Jetpack camera up / down")
                    } else {
                        (throttle, "Throttle up / down")
                    },
                    ("Scroll / + / -", "Zoom"),
                    ("Double-click", "Focus an object"),
                    ("Tab / Shift-Tab", "Next / previous focus"),
                    ("Backtick", "Follow your craft"),
                    ("Reset", "Reset view to craft"),
                    ("Self", "Center your craft"),
                    ("Trajectory", "Fit the flight path"),
                    ("System", "Fit all planets"),
                    ("[ / ]", "Previous / next world"),
                    ("Right-click world", "Open Focus View"),
                    ("Click path", "Add maneuver"),
                    ("N", "Focus node / return"),
                    ("Right-click node", "Shift orbit / delete"),
                    ("Right-click path", "Pin readout"),
                    (", / .", "Warp down / up"),
                    (physics_warp, "Physics warp in space"),
                    ("M", "Return to flight"),
                    ("P", if lan { "Return to 1x" } else { "Pause" }),
                    (menu, "Flight menu"),
                ]
            } else if f.under_canopy() {
                &[
                    ("A / D", "Turn left / right"),
                    ("W", "Drive forward"),
                    ("S", "Brake"),
                    ("Release S", "Recover the glide"),
                    ("Press S at cue", "Flare before landing"),
                    (", / .", "Warp down / up"),
                    ("Drag / C", "Orbit / reset view"),
                    ("Scroll", "Zoom"),
                    ("M / P", "Map / pause"),
                    ("Esc", "Flight menu / reset"),
                ]
            } else if outside {
                &[
                    ("W / S", "Camera forward / back"),
                    ("A / D", "Camera left / right"),
                    ("B", "Board at the hatch"),
                    ("Shift / Ctrl", "Pad ladder up / down"),
                    (
                        if cfg!(target_os = "macos") {
                            "Shift / Option"
                        } else {
                            "Shift / Alt"
                        },
                        "Sprint / walk",
                    ),
                    ("Shift / Ctrl", "Jetpack camera up / down"),
                    ("Space", "Jump / brake jetpack"),
                    ("G", "Grip / release surface"),
                    ("F", "Arm personal parachute"),
                    ("A / D, W / S", "Chute turn, drive / brake"),
                    ("Press S at cue", "Flare before landing"),
                    ("Drag / C", "Orbit / reset view"),
                    ("Scroll", "Zoom"),
                    ("M / P", "Map / pause"),
                    ("Esc", "Flight menu / reset"),
                ]
            } else {
                &[
                    ("Space", "Ignite / separate"),
                    if self.run.sim.has_fairing() {
                        ("Shift+J", "Jettison fairing")
                    } else {
                        omitted
                    },
                    ("S Up  W Down", "A/D yaw    Q/E roll"),
                    (throttle, "Throttle up / down"),
                    ("Z / X", "Full / cut thrust"),
                    ("Pilot", "Toggle mission pilot"),
                    ("G", "Toggle landing gear"),
                    ("T", "Toggle SAS rate damping"),
                    if rover {
                        ("I / K", "Drive forward / reverse")
                    } else if self.translation_keys && rcs {
                        ("R / Y", "Arm RCS / change priority")
                    } else {
                        omitted
                    },
                    if rover {
                        ("J / L", "Steer / pivot")
                    } else if self.translation_keys && rcs {
                        ("I K   J L   U O", "Fore / lateral / vertical")
                    } else {
                        omitted
                    },
                    (", / .", "Warp down / up"),
                    (physics_warp, "Physics warp in space"),
                    (
                        "M / P",
                        if lan {
                            "Map / return to 1x"
                        } else {
                            "Map / pause"
                        },
                    ),
                    (
                        menu,
                        if lan {
                            "Flight menu / leave"
                        } else {
                            "Flight menu / reset"
                        },
                    ),
                    ("V / C", "Cycle / reset camera"),
                    ("Drag / arrows", "Orbit    Scroll or + / − zoom"),
                    (
                        "Pilot portrait",
                        if lan {
                            "Cabin view"
                        } else {
                            "Cabin view / EVA"
                        },
                    ),
                    ("6", "Fine pitch and yaw"),
                    if lan {
                        ("Speed display", "Change reference")
                    } else {
                        ("B", "Board at the hatch")
                    },
                    ("SAS symbols", "Direction hold"),
                    ("Click path", "Add maneuver in map"),
                    ("Right-click node", "Shift orbit / delete"),
                    ("Right-click part", "Inspect in flight"),
                    if lan && rcs {
                        ("1 / 5", "Slide program / next ship")
                    } else if lan {
                        ("5", "Next ship")
                    } else if rcs {
                        ("1", "Run slide program")
                    } else {
                        omitted
                    },
                    ("Run File", "Run selected program"),
                ]
            };
            for (i, (key, name)) in keys.iter().filter(|(key, _)| !key.is_empty()).enumerate() {
                let y = r.y + 42. + i as f32 * 21.5;
                if i % 2 != 0 {
                    g.fill(rect(r.x + 12., y - 4., r.w - 24., 21.5), 0xa8d7e911);
                }
                g.txt(r.x + 16., y, 12., MINT, MONO, key);
                g.right(r.right() - 16., y, 12., WHITE, NORMAL, name);
            }
        }
        Action::Stay
    }
    pub(super) fn draw_instruments(&mut self, g: &mut Canvas) -> Action {
        if self.run.sim.eva().is_some() {
            crew::outside(g, self);
            if self.run.sim.under_canopy() && !self.run.sim.eva_lost() {
                self.warp_strip(g, true);
            }
            self.toolbar(g);
            return self.overlay(g);
        }
        let enabled = !self.paused() && !self.run.sim.blacked_out() && self.run.sim.has_control();
        if self.view == View::Pilot {
            let f = &self.run.sim;
            if let Some(w) = f.immersion() {
                if !self.hud.help {
                    water_panel(g, w, f.mass(), f.body);
                }
            } else if f.status == Status::Flying && !f.grounded() {
                self.trajectory(g);
            }
        }
        self.clock(g);
        self.altimeter(g);
        if self.view == View::Pilot {
            target::draw(g, self);
        }
        self.landing_instruments(g, enabled);
        self.stages(g, enabled);
        self.navball(g, enabled);
        self.maneuver(g);
        if self.view == View::Pilot {
            self.camera_panel(g);
            if self.rover_drive_active() {
                self.rover_drive_panel(g);
            } else if self.run.sim.has_rcs() {
                self.jets(g, enabled);
            }
            self.attitude(g);
        }
        self.status_panel(g);
        self.toolbar(g);
        self.overlay(g)
    }
}

#[cfg(test)]
#[path = "instruments/damage_review.rs"]
mod damage_review;

#[test]
fn astronaut_glide_warp_clock_and_keys_follow_the_suit() {
    use crate::platform::{Frame, test_input};
    use astral_explorers::{craft::Craft, recording::Start};
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut m = Mission::from_run(Start::Splash.run(&craft).unwrap());
    let f = &mut m.run.sim;
    let up = f.up();
    f.pos = up * (flight::EARTH_RADIUS + 160.);
    f.vel = f.body.surface_velocity(f.pos) - up * 24.;
    m.command(Command::Eva);
    m.command(Command::SuitChute);
    m.advance(8.);
    let mut frame = Frame::default();
    let mut input = test_input();
    for (key, rate) in [(b'.', 2.), (b'.', 4.), (b',', 2.), (b',', 1.)] {
        input.hits[key as usize] = 1;
        m.keys(&Canvas::new(&mut frame, &input));
        input.hits[key as usize] = 0;
        assert_eq!(m.warp_rate(), rate);
    }
    input.mx = 225.;
    input.my = 170.;
    input.pressed = true;
    let mut g = Canvas::new(&mut frame, &input);
    assert!(m.flight_control_pressed(&g));
    m.draw_instruments(&mut g);
    assert_eq!(m.warp_rate(), 16.);
    assert!(g.f.texts[..g.text_count].iter().any(|t| t.text == "16x"));
    m.advance(2.);
    assert_eq!(m.warp_rate(), 1.);
    let input = test_input();
    let mut g = Canvas::new(&mut frame, &input);
    m.draw_instruments(&mut g);
    assert!(
        g.f.texts[..g.text_count]
            .iter()
            .any(|t| t.text == "Landing approach")
    );
}

#[test]
fn t06_contact_stop_survives_publication_hover_and_camera_changes() {
    use crate::platform::{Frame, test_input};
    let mut editor = Editor::default();
    editor.load_jets();
    let mut m = Mission::new(&editor).unwrap();
    m.run
        .sim
        .rendezvous_test(&editor.craft, flight::Approach::Closing)
        .unwrap();
    let mut snapshot = (*m.run).clone();
    m.select_warp(WarpMode::Time, 3);
    assert_eq!(m.warp_rate(), 50.);
    for _ in 0..100 {
        if m.run.tick() {
            break;
        }
    }
    assert!(m.run.sim.collision_count > 0);
    assert_eq!(m.run.warp(), Warp::REALTIME);
    // The live writer can advance through separation before the next draw.
    for _ in 0..12 {
        m.run.tick();
    }
    snapshot.clone_from(&m.run);
    assert_eq!(snapshot.warp_stop(), Some(WarpStop::Contact));
    let notice = "Warp stopped   /   Vehicle contact";
    for view in [View::Pilot, View::Map] {
        m.view = view;
        for hover in [false, true, false] {
            let mut input = test_input();
            input.dt = 0.;
            if hover {
                input.mx = 66.;
                input.my = 50.;
            }
            let mut frame = Frame::default();
            let mut g = Canvas::new(&mut frame, &input);
            m.draw(&mut g, 0., &mut None, &mut CloudQuality::default());
            let labels = &g.f.texts[..g.text_count];
            assert_eq!(labels.iter().any(|t| t.text == notice), !hover);
            assert_eq!(labels.iter().any(|t| t.text == "Select 1x"), hover);
        }
    }
    for _ in 12..239 {
        m.run.tick();
    }
    assert_eq!(m.run.warp_stop(), Some(WarpStop::Contact));
    m.run.tick();
    snapshot.clone_from(&m.run);
    assert_eq!(snapshot.warp_stop(), None);
}

#[test]
fn flight_computer_keeps_slide_and_cut_without_file_prompts() {
    use crate::platform::{Frame, test_input};
    for jets in [false, true] {
        let mut editor = Editor::default();
        if jets {
            editor.load_jets();
        }
        let mut m = Mission::new(&editor).unwrap();
        m.run.sim.orbit_test();
        m.hud.data = true;
        let mut frame = Frame::default();
        let mut input = test_input();
        input.hits[b'2' as usize] = 1;
        m.pilot_files(&input);
        assert!(m.loader.notice.is_none());
        let mut g = Canvas::new(&mut frame, &input);
        m.status_panel(&mut g);
        let labels = &g.f.texts[..g.text_count];
        assert!(labels.iter().any(|t| t.text == "FLIGHT COMPUTER"));
        assert_eq!(labels.iter().any(|t| t.text == "1   Slide"), jets);
        assert!(!labels.iter().any(|t| {
            let text = t.text.to_ascii_lowercase();
            text.contains("file") || text.contains("cut")
        }));
        if jets {
            input.hits.fill(0);
            input.hits[b'1' as usize] = 1;
            m.keys(&Canvas::new(&mut frame, &input));
            assert!(m.run.computer().active());
        } else {
            m.command(Command::Throttle(1.));
            assert_eq!(m.run.sim.throttle, 1.);
        }
        input.hits.fill(0);
        input.hits[b'X' as usize] = 1;
        m.keys(&Canvas::new(&mut frame, &input));
        assert_eq!(m.run.sim.throttle, 0.);
        assert!(!m.run.computer().active());
    }
}

#[test]
fn joint_name_leaves_space_for_the_measured_stress_percentage() {
    use crate::{
        platform::{Frame, measure, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::craft::Part;

    let mut mission = Mission::new(&Editor::default()).unwrap();
    mission.run.sim.stress.part = Some(Part::LunarDescentPlatformTank);
    let input = test_input();
    for scale in [UiScale::MIN, UiScale::default(), UiScale::MAX] {
        for percent in [85, 100, 1234] {
            mission.run.sim.stress.utilization = f64::from(percent) / 100.;
            let mut frame = Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            mission.draw_instruments(&mut g);
            let labels = &g.f.texts[..g.text_count];
            let joint = labels.iter().position(|t| t.text == "JOINT").unwrap();
            let value = &labels[joint + 1];
            let name = &labels[joint + 2];
            assert_eq!(value.text, format!("{percent}%"));
            assert!(name.text.starts_with("LM descent"));
            assert!(name.x + measure(&name.text, name.size, name.font) + 5. * g.scale <= value.x);
        }
    }
}

#[test]
fn data_switch_hides_routine_telemetry_but_never_joint_warnings() {
    use crate::platform::{Frame, test_input};
    let mut mission = Mission::new(&Editor::default()).unwrap();
    let mut input = test_input();
    let mut frame = Frame::default();
    let draw = |mission: &mut Mission, frame: &mut Frame, input: &crate::platform::Input| {
        let mut g = Canvas::new(frame, input);
        mission.draw_instruments(&mut g);
        g.f.active_labels = g.text_count;
    };
    let has = |frame: &Frame, s: &str| {
        frame.texts[..frame.active_labels]
            .iter()
            .any(|t| t.text == s)
    };
    draw(&mut mission, &mut frame, &input);
    assert!(has(&frame, "On the pad") && !has(&frame, "JOINT"));
    let button = frame.texts[..frame.active_labels]
        .iter()
        .find(|t| t.text == "DATA")
        .unwrap();
    input.mx = button.x + 4.;
    input.my = button.y + 4.;
    input.pressed = true;
    for show in [true, false] {
        draw(&mut mission, &mut frame, &input);
        assert_eq!(has(&frame, "FLIGHT COMPUTER"), show);
        assert_eq!(has(&frame, "TURN RATE"), show);
        assert_eq!(has(&frame, "0.0 deg"), show);
        assert!(!has(&frame, "NOT FITTED"));
        assert_eq!(has(&frame, "JOINT"), show);
    }
    input.pressed = false;
    mission.run.sim.stress.utilization = 0.85;
    draw(&mut mission, &mut frame, &input);
    assert!(has(&frame, "JOINT") && has(&frame, "85%"));
    assert!(!mission.hud.data);

    let mut editor = Editor::default();
    editor.replace(astral_explorers::craft::Craft::decode("KSP7 0 AaBaCaDaEaIaFaHa").unwrap());
    let mut mission = Mission::new(&editor).unwrap();
    let f = &mut mission.run.sim;
    f.launch();
    f.set_throttle(0.);
    f.pos = f.pos + flight::Vec3::Y * 0.001;
    f.vel = f.body.surface_velocity(f.pos) - flight::Vec3::Y;
    for _ in 0..180 {
        mission.advance(1. / 60.);
    }
    assert_eq!(mission.run.sim.status, Status::Landed);
    mission.hud.data = true;
    draw(&mut mission, &mut frame, &input);
    assert!(has(&frame, "NOT FITTED"));
    assert!(!has(&frame, "STALL"));
}

#[test]
fn desktop_help_matches_flight_key_assignments() {
    use crate::platform::{Frame, measure, test_input};
    let input = test_input();
    let mut editor = Editor::lunar();
    for rcs in [false, true] {
        if rcs {
            editor.load_jets();
        }
        let mut m = Mission::new(&editor).unwrap();
        assert_eq!(m.translation_keys, rcs);
        assert_eq!(m.run.sim.has_rcs(), rcs);
        m.hud.help = true;
        for view in [View::Pilot, View::Map] {
            m.view = view;
            let mut frame = Frame::default();
            let mut g = Canvas::new(&mut frame, &input);
            m.overlay(&mut g);
            let labels = &g.f.texts[..g.text_count];
            let find = |text| labels.iter().find(|t| t.text == text);
            let key = find(if rcs {
                "Shift / Ctrl"
            } else {
                "Shift / Ctrl, I / K"
            })
            .unwrap();
            let description = find("Throttle up / down").unwrap();
            assert!(key.x + measure(&key.text, key.size, key.font) < description.x);
            assert!(find(if rcs { "Esc" } else { "Esc / R" }).is_some());
            assert!(
                find(if cfg!(target_os = "macos") {
                    "Option + ."
                } else {
                    "Alt + ."
                })
                .is_some()
            );
            let jet_controls = rcs && view == View::Pilot;
            assert_eq!(find("R / Y").is_some(), jet_controls);
            assert_eq!(find("Fore / lateral / vertical").is_some(), jet_controls);
            assert_eq!(find("Run slide program").is_some(), jet_controls);
        }
    }
}

#[test]
fn rover_hud_shows_tangent_speed_and_drive_controls() {
    use crate::{
        editor::Departure,
        platform::{Frame, measure, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::{craft::Craft, pilot::Sticks};
    let mut editor = Editor::default();
    editor.replace(Craft::decode(include_str!("../examples/survey-rover.craft")).unwrap());
    let input = test_input();
    for scale in [UiScale::MIN, UiScale::MAX] {
        for drive in [0, 1] {
            let mut m = Mission::depart(&editor, Departure::Runway, false).unwrap();
            m.hud.help = true;
            m.run.command(Command::Sticks(Sticks {
                translation: [0, drive, 0],
                ..Sticks::default()
            }));
            m.run.tick();
            let f = &mut m.run.sim;
            assert!(f.has_wheel_drive() && !f.rcs());
            assert_eq!(f.wheel_drive_input(), [0, drive]);
            f.vel = f.body.surface_velocity(f.pos) + f.east() * 0.041 + f.up() * 12.;
            let mut frame = Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            m.draw_instruments(&mut g);
            let labels = &g.f.texts[..g.text_count];
            let find = |text| labels.iter().find(|t| t.text == text).unwrap();
            let state = find(if drive == 0 { "BRAKE" } else { "DRIVE" });
            let speed = find("4.1 cm/s");
            let throttle = find("I/K FWD / REV");
            let steer = find("J/L STEER");
            let right = |t: &crate::platform::Text| t.x + measure(&t.text, t.size, t.font);
            assert!(right(state) < speed.x);
            assert!(right(throttle) < steer.x);
            assert!(HELP.right() * g.scale < throttle.x);
            assert!(find("Drive forward / reverse").x > right(find("I / K")));
            assert!(find("Steer / pivot").x > right(find("J / L")));
            assert!(!labels.iter().any(|t| t.text == "Fore / lateral / vertical"));
        }
    }
}

#[test]
fn last_break_names_fit_beside_all_three_statuses() {
    use crate::{
        platform::{Frame, measure, test_input},
        ui_scale::UiScale,
    };
    use flight::Fracture;
    let mut editor = Editor::default();
    editor.load_jets();
    let mut mission = Mission::new(&editor).unwrap();
    let input = test_input();
    let tank = editor
        .craft
        .check()
        .instances()
        .iter()
        .find(|v| v.part.tank())
        .unwrap()
        .part;
    for (failure, status) in [
        (Fracture::Detached(tank), "DETACHED"),
        (Fracture::Seam(tank), "SEAM LOST"),
        (Fracture::Torn(tank), "WALL TORN"),
    ] {
        mission.run.sim.last_break = Some(failure);
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut frame = Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            mission.status_panel(&mut g);
            let labels = &g.f.texts[..g.text_count];
            let badge = labels.iter().find(|t| t.text == status).unwrap();
            let name = labels
                .iter()
                .find(|t| t.y == badge.y && t.x < badge.x)
                .unwrap();
            assert!(
                name.x + measure(&name.text, name.size, name.font) + 6. * g.scale <= badge.x,
                "{} beside {status}",
                name.text
            );
            assert_eq!(name.text, tank.spec().label.as_ref());
        }
    }
}

#[test]
fn heat_readout_fits_friendship_name_beside_temperature() {
    use crate::{
        platform::{Frame, measure, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::craft::{Craft, Part};
    let mut craft = Craft::empty();
    craft.insert(Part::FriendshipCommand, 0).unwrap();
    let mut editor = Editor::default();
    editor.replace(craft);
    let mut mission = Mission::new(&editor).unwrap();
    let f = &mut mission.run.sim;
    f.launch();
    f.set_throttle(0.);
    f.pos = flight::Vec3::Y * (flight::EARTH_RADIUS + 86_000.);
    f.vel = f.body.surface_velocity(f.pos) + flight::Vec3::new(7600., -660., 0.);
    f.set_hold(Hold::Retrograde);
    for _ in 0..420 {
        if mission.run.sim.time >= 52. {
            break;
        }
        mission.advance_preview(52.);
    }
    let peak = mission.run.sim.part_heat(0).unwrap().kelvin;
    assert!(mission.run.sim.time >= 52. && peak >= 450.);
    let expected_temperature = format!("{peak:.0} K");
    let input = test_input();
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut frame = Frame::default();
        let mut g = Canvas::scaled(&mut frame, &input, scale);
        mission.status_panel(&mut g);
        let labels = &g.f.texts[..g.text_count];
        let heat = labels.iter().find(|t| t.text == "HEAT").unwrap();
        let name = labels
            .iter()
            .find(|t| t.text == "Friendship 7" && (t.y - heat.y).abs() <= 2. * g.scale)
            .unwrap();
        let temp = labels
            .iter()
            .find(|t| t.text == expected_temperature)
            .unwrap();
        let right = |t: &crate::platform::Text| t.x + measure(&t.text, t.size, t.font);
        assert!(right(heat) < name.x);
        assert!(right(name) + 5. * g.scale <= temp.x);
        let warning = labels.iter().find(|t| t.text == "BURNED OUT").unwrap();
        let name = labels
            .iter()
            .find(|t| t.y == warning.y && t.text == "Friendship 7")
            .unwrap();
        assert!(right(name) + 5. * g.scale <= warning.x);
    }
    let short = fitted_telemetry_name("Long title", "Label", 33.);
    assert_eq!(short, "Label");
    let clipped = fitted_telemetry_name("Long title", "Longer label", 33.);
    assert!(clipped.starts_with("Lon") && clipped.ends_with("..."));
    assert!(measure(&clipped, TELEMETRY_NAME_SIZE, NORMAL) <= 33.);
}

#[test]
fn touchdown_keeps_the_dial_live_and_the_view_unobstructed() {
    use crate::{
        platform::{Frame, Input, measure, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::craft::{Craft, Part};
    let mut craft = Craft::empty();
    for part in [Part::Capsule, Part::Tank, Part::Engine] {
        craft.insert(part, craft.stack_len()).unwrap();
    }
    let mut f = flight::Flight::try_new(&craft).unwrap();
    f.launch();
    f.set_throttle(0.);
    f.pos = f.pos + flight::Vec3::Y * 0.001;
    f.vel = f.body.surface_velocity(f.pos) - flight::Vec3::Y;
    f.step(3.);
    assert_eq!(f.status, Status::Landed);
    for view in [View::Pilot, View::Map] {
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mission = || {
                let mut m = Mission::from_run(super::Run::new(f.clone()));
                m.view = view;
                m
            };
            let input = test_input();
            let click = |dx: f32, y: f32| Input {
                mx: input.width * 0.5 + dx * scale.factor(),
                my: y * scale.factor(),
                pressed: true,
                ..test_input()
            };
            let mut m = mission();
            let mut frame = Frame::default();
            // The former full-thrust button must leave the scene to the camera.
            let sky = click(135., 118.);
            let mut g = Canvas::scaled(&mut frame, &sky, scale);
            assert!(!m.flight_control_pressed(&g));
            m.draw_instruments(&mut g);
            assert_eq!(m.run.sim.throttle, 0.);
            let labels = &g.f.texts[..g.text_count];
            let badge = labels.iter().find(|t| t.text == "LANDED").unwrap();
            assert!(badge.y < 8. && badge.size <= 11.);
            for label in labels
                .iter()
                .filter(|t| t.y < 18. * g.scale && t.text != "LANDED")
            {
                assert!(
                    label.x + measure(&label.text, label.size, label.font) <= badge.x
                        || badge.x + measure(&badge.text, badge.size, badge.font) <= label.x
                );
            }
            assert!(!labels.iter().any(|t| matches!(
                t.text.as_str(),
                "FULL THRUST  Z" | "OFFLINE" | "FLIGHT COMPUTER"
            ) || t.text.starts_with("Touchdown")));
            if view == View::Pilot {
                let data = labels.iter().find(|t| t.text == "DATA").unwrap();
                let input = Input {
                    mx: data.x + 2.,
                    my: data.y + 2.,
                    pressed: true,
                    ..test_input()
                };
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                m.draw_instruments(&mut g);
                assert!(
                    g.f.texts[..g.text_count]
                        .iter()
                        .any(|t| t.text.starts_with("Touchdown ") && t.text.contains("Peak"))
                );
            }
            let press = |dx, dy| {
                let mut m = mission();
                let input = click(dx, input.height / scale.factor() - 119. + dy);
                m.draw_instruments(&mut Canvas::scaled(&mut Frame::default(), &input, scale));
                m
            };
            assert_ne!(press(-198., -83.).run.sim.sas(), f.sas());
            assert_eq!(press(-198., 89.).run.sim.hold(), Hold::Upright);
            assert!(press(-198., -114.).run.sim.autopilot);
            assert!(press(-125., -45.).run.sim.throttle > 0.5);
            assert_ne!(press(0., -115.).run.sim.reference, f.reference);
        }
    }
}

#[test]
fn docking_card_fits_mated_load_and_keeps_port_actions() {
    use crate::{
        platform::{Frame, measure, test_input},
        ui_scale::UiScale,
    };
    use flight::{DockState, DockTelemetry};

    let port = flight::Flight::try_new(&astral_explorers::craft::Craft::docking_trainer())
        .unwrap()
        .dock_telemetry()
        .unwrap();
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut input = test_input();
        let card = docking_panel(input.width / scale.factor());
        input.mx = card.cx() * scale.factor();
        input.my = (card.y + 39.) * scale.factor();
        input.pressed = true;
        let draw = |info: DockTelemetry| {
            let mut frame = Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            let (push, action) = dock_status(&mut g, info);
            assert!(push);
            g.f.active_labels = g.text_count;
            (frame, action)
        };
        for (passenger, load_ratio, percent, ink) in [
            (false, 0.35, "LOAD 35%", MINT),
            (false, 0.8, "LOAD 80%", AMBER),
            (true, 1., "LOAD 100%", AMBER),
        ] {
            let (frame, action) = draw(DockTelemetry {
                connected: true,
                passenger,
                load_ratio,
                ..port
            });
            assert_eq!(action, DockState::Release);
            let find = |text| {
                frame.texts[..frame.active_labels]
                    .iter()
                    .find(|t| t.text == text)
                    .unwrap()
            };
            let status = find(if passenger {
                "DOCKED / PASSIVE"
            } else {
                "DOCKED / PILOT"
            });
            let load = find(percent);
            let right = |t: &crate::platform::Text| t.x + measure(&t.text, t.size, t.font);
            assert!(right(status) < load.x);
            assert!(right(load) < card.right() * scale.factor());
            assert_eq!(load.color, ink);
            assert!(load.y + load.size < find("UNDOCK    H").y);
        }
        for (load_ratio, armed, status, ink, button, expected) in [
            (
                1.12,
                false,
                "PORT OVERLOAD",
                RED,
                "ARM PORT    H",
                DockState::Armed,
            ),
            (
                0.,
                false,
                "DOCKING PORT",
                SILVER,
                "ARM PORT    H",
                DockState::Armed,
            ),
            (
                0.,
                true,
                "ARMED  max 0.5 m/s",
                SILVER,
                "CLOSE PORT   H",
                DockState::Closed,
            ),
        ] {
            let (frame, action) = draw(DockTelemetry {
                armed,
                load_ratio,
                ..port
            });
            assert_eq!(action, expected);
            let labels = &frame.texts[..frame.active_labels];
            assert!(labels.iter().any(|t| t.text == status && t.color == ink));
            assert!(labels.iter().any(|t| t.text == button));
            assert!(!labels.iter().any(|t| t.text.starts_with("LOAD")));
        }
    }
}

#[test]
fn robot_panel_selects_and_drives_the_requested_physical_mount_at_both_scales() {
    use crate::{
        platform::{Frame, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::craft::{Craft, Part};
    let set_goals = |scale: UiScale, craft: Craft, clicks: &[(f32, f32)]| {
        let mut editor = Editor::default();
        editor.replace(craft);
        let mut mission = Mission::new(&editor).unwrap();
        mission.run.sim.orbit_test();
        let mut frame = Frame::default();
        for &(x, y) in clicks {
            let mut input = test_input();
            let r = joint_panel(input.width / scale.factor(), &mission.run.sim);
            input.mx = (r.x + x) * scale.factor();
            input.my = (r.y + y) * scale.factor();
            input.pressed = true;
            input.dt = 0.;
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            assert!(mission.flight_control_pressed(&g));
            mission.draw(&mut g, 0., &mut None, &mut Default::default());
        }
        mission
            .run
            .sim
            .joints()
            .map(|d| d.target)
            .collect::<Vec<_>>()
    };
    for scale in [UiScale::MIN, UiScale::MAX] {
        let arm = Craft::decode(include_str!("../examples/inspection-arm.craft")).unwrap();
        assert_eq!(
            set_goals(scale, arm, &[(153., 16.), (141., 93.)]),
            [0., 1., 0.]
        );
        // With a magazine the panel moves below FIRE. Aim both axes
        // independently using the travel bar and the next-joint button.
        let mut cannon = Craft::decode("KSP7 0 AaBa").unwrap();
        cannon.attach(Part::Turret, 1, 90, 0, 1).unwrap();
        assert_eq!(
            set_goals(scale, cannon, &[(112., 62.), (153., 16.), (74., 62.)]),
            [0.65, 0.40]
        );
    }
}

#[test]
fn gear_panel_moves_with_the_altimeter_and_captures_clicks_at_both_scales() {
    use crate::{
        platform::{Frame, test_input},
        ui_scale::UiScale,
    };
    for view in [View::Pilot, View::Map] {
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut mission = Mission::new(&Editor::default()).unwrap();
            mission.view = view;
            mission.run.sim.orbit_test();
            let mut input = test_input();
            let r = gear_panel(input.width / scale.factor());
            input.mx = (r.x + 47.) * scale.factor();
            input.my = 22. * scale.factor();
            input.pressed = true;
            input.dt = 0.;
            let mut frame = Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            assert!(mission.flight_control_pressed(&g));
            assert_eq!(mission.run.sim.gear(), Gear::Stowed);
            mission.draw(&mut g, 0., &mut None, &mut Default::default());
            assert!(mission.run.sim.gear().extending());
            let labels = &g.f.texts[..g.text_count];
            for name in ["GEAR  G", "TILT  deg", "LAT  m/s"] {
                assert!(
                    labels
                        .iter()
                        .any(|t| t.text == name && r.has(t.x / g.scale, t.y / g.scale))
                );
            }
        }
    }
}
