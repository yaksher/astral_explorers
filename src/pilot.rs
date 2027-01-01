//! Authoritative flight controls and fixed-rate stepping. No rendering or
//! wall-clock dependencies. Live flight and headless missions use this path.
#[path = "flight_program.rs"]
mod flight_program;
#[path = "multiplayer.rs"]
pub mod multiplayer;
mod warp_budget;
use crate::{
    control,
    flight::{Collision, Flight, Hold, Status, TIME_WARP_RATES, Vec3, astronaut::Pace},
};
pub use flight_program::Computer;
use std::time::Duration;
pub(crate) use warp_budget::WarpBudget;

/// Fraction of full throttle per second of manual input.
pub const THROTTLE_RATE: f64 = 0.63;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WarpMode {
    Physics,
    Time,
}
impl WarpMode {
    pub fn rates(self) -> &'static [f64] {
        match self {
            Self::Physics => &[1., 2., 4., 8., 16.],
            Self::Time => &TIME_WARP_RATES,
        }
    }
    pub fn limit(self, flight: &Flight) -> (f64, &'static str) {
        match self {
            Self::Physics => flight.physics_warp_limit(),
            Self::Time => flight.time_warp_limit(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Warp {
    Manual(Option<(WarpMode, usize)>),
    ToNode(f64),
    AtNode,
}
impl Warp {
    pub const REALTIME: Self = Self::Manual(None);

    // An automatic maneuver deadline can also use the physics ladder in
    // atmosphere. It still needs to stop at the first contact.
    fn manual_physics(self) -> Option<usize> {
        match self {
            Self::Manual(Some((WarpMode::Physics, index))) => Some(index),
            _ => None,
        }
    }
}

/// Retain the event on the writer. Several ticks may complete before the
/// renderer sees a snapshot and the original contact can already be gone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum WarpStop {
    Atmosphere,
    Contact,
    EncounterLimit,
    Landed,
    Crashed,
    Liftoff,
    Terrain,
    Program,
    Pilot,
    Cancelled,
    PhysicsLoad,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Sticks {
    pub pitch: i8,
    pub yaw: i8,
    pub roll: i8,
    pub throttle: i8,
    pub translation: [i8; 3],
    /// Proportional `[yaw, pitch]` in `-127..=127`. Suspension releases the
    /// stick before a checkpoint. Recordings and LAN retain both axes.
    #[serde(skip)]
    pub analog: [i8; 2],
}

impl Sticks {
    /// Combine keyboard and stick input before reducing pitch and yaw to
    /// one eighth of full travel. The result uses the normal analogue axes,
    /// so the recorded command carries the exact demand on every platform.
    pub fn fine_steering(mut self) -> Self {
        let fine = |key: i8, stick: i8| {
            let axis = (127 * i16::from(key) + i16::from(stick)).clamp(-127, 127);
            ((axis + 4 * axis.signum()) / 8) as i8
        };
        self.analog = [
            fine(self.yaw, self.analog[0]),
            fine(self.pitch, self.analog[1]),
        ];
        self.yaw = 0;
        self.pitch = 0;
        self
    }
}

/// The map only supplies a requested epoch. The flight writer owns
/// validation, engine cutoff, warp limits and the final stop.
#[derive(Clone, Copy, Debug)]
pub enum MapAction {
    None,
    Warp(f64),
    Cancel,
}

/// Edge commands are interpreted once, against the writer's current state.
/// In particular a delayed "cancel warp" cannot accidentally stage the ship.
#[derive(Clone, Debug)]
pub enum Command {
    Terrain(crate::terrain::Terrain),
    Program {
        revision: u64,
        code: std::sync::Arc<control::program::Program>,
    },
    Sticks(Sticks),
    /// Resolved into hatch axes or the current climbing plane by the desktop.
    SuitSticks(Vec3),
    SuitPace(Pace),
    Board,
    Eva,
    BrakeSuit,
    SuitChute,
    LogSite,
    Grip,
    Jump,
    /// Explicit intent makes retries harmless across a change of topology.
    Dock(crate::flight::DockState),
    Fire,
    Part {
        id: u32,
        action: crate::flight::PartAction,
    },
    Joint {
        id: u32,
        goal: Option<u8>,
    },
    Stage,
    CancelWarp,
    ResumeNode,
    Pause,
    Suspend(bool),
    WarpStep {
        up: bool,
        physics: bool,
    },
    Select(WarpMode, usize),
    /// A live writer decision, replayed at the same completed tick.
    ReducePhysics(usize),
    Map(MapAction),
    Gear,
    Jettison,
    Sas,
    Rcs,
    Priority,
    Autopilot,
    Hold(Hold),
    ManeuverTarget(Option<Vec3>),
    Reference,
    Throttle(f64),
}

pub(crate) fn valid_suit_sticks(input: Vec3) -> bool {
    input.dot(input) <= 3. + 1e-12
}

/// The renderer can skip publications, so carry a bounded history of
/// individual step costs as well as the cumulative profiling counters.
#[derive(Clone, Copy)]
pub struct Timing {
    pub steps: u64,
    pub elapsed: Duration,
    recent_ms: [f32; Self::WINDOW],
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            steps: 0,
            elapsed: Duration::ZERO,
            recent_ms: [0.; Self::WINDOW],
        }
    }
}

impl Timing {
    pub const WINDOW: usize = 120;

    pub(crate) fn record(&mut self, elapsed: Duration) {
        self.recent_ms[self.steps as usize % Self::WINDOW] = elapsed.as_secs_f32() * 1000.;
        self.steps += 1;
        self.elapsed += elapsed;
    }

    /// New samples in tick order, limited to the latest full window.
    pub fn steps_since(&self, previous: u64) -> impl Iterator<Item = f32> + '_ {
        let start = previous.max(self.steps.saturating_sub(Self::WINDOW as u64));
        (start..self.steps).map(|i| self.recent_ms[i as usize % Self::WINDOW])
    }
}

/// Everything the renderer must observe at the same committed epoch.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Run {
    #[serde(with = "crate::flight::fleet_snapshot")]
    pub sim: Flight,
    computer: Computer,
    warp: Warp,
    stop: Option<(WarpStop, u8)>,
    pub paused: bool,
    pub suspended: bool,
    sticks: Sticks,
    // Input is released before taking a suspended checkpoint.
    #[serde(skip)]
    suit_sticks: Option<Vec3>,
    #[serde(skip)]
    suit_pace: Pace,
    #[serde(skip)]
    pub timing: Timing,
}

impl Clone for Run {
    fn clone(&self) -> Self {
        Self {
            sim: self.sim.clone(),
            computer: self.computer.clone(),
            ..*self
        }
    }
    fn clone_from(&mut self, other: &Self) {
        self.sim.clone_from(&other.sim);
        self.computer.clone_from(&other.computer);
        self.warp = other.warp;
        self.stop = other.stop;
        self.paused = other.paused;
        self.suspended = other.suspended;
        self.sticks = other.sticks;
        self.suit_sticks = other.suit_sticks;
        self.suit_pace = other.suit_pace;
        self.timing = other.timing;
    }
}

// A spent stage can push at the end of every control tick. The first
// impact interrupts catch-up. Compare the body IDs, part types and
// impulses at consecutive tick boundaries to recognize a steady push.
fn continuing_push(previous: Option<Collision>, start: f64, f: &Flight) -> bool {
    let (Some(old), [hit]) = (previous, f.collision_starts()) else {
        return false;
    };
    let delta = hit.impulse - old.impulse;
    old.time == start
        && hit.time == f.time
        && old.bodies == hit.bodies
        && old.parts == hit.parts
        && old.closing_speed < 1.
        && hit.closing_speed < 1.
        // A change of 10% or more, including a turn, interrupts again.
        && delta.dot(delta) < 0.01 * old.impulse.dot(old.impulse)
}

impl Run {
    pub fn new(sim: Flight) -> Self {
        Self {
            sim,
            computer: Computer::default(),
            warp: Warp::REALTIME,
            stop: None,
            paused: false,
            suspended: false,
            sticks: Sticks::default(),
            suit_sticks: None,
            suit_pace: Pace::Trot,
            timing: Timing::default(),
        }
    }
    // Input, programs and a private warp deadline belong to the previous
    // cockpit. Fleet edits never release the menu suspension themselves.
    pub(crate) fn reset_pilot(&mut self) {
        self.computer = Computer::default();
        self.warp = Warp::REALTIME;
        self.stop = None;
        self.paused = false;
        self.sticks = Sticks::default();
        self.suit_sticks = None;
        self.suit_pace = Pace::Trot;
    }

    /// Held modifier. The last completed step keeps its own gait while paused.
    pub fn suit_pace(&self) -> Pace {
        self.suit_pace
    }

    pub fn warp(&self) -> Warp {
        self.warp
    }
    pub fn computer(&self) -> &Computer {
        &self.computer
    }
    pub fn paused(&self) -> bool {
        self.suspended || self.paused || self.warp == Warp::AtNode
    }
    pub fn warp_stop(&self) -> Option<WarpStop> {
        self.stop.map(|(reason, _)| reason)
    }
    fn end_warp(&mut self, reason: WarpStop) {
        if matches!(self.warp, Warp::ToNode(_) | Warp::Manual(Some(_))) {
            self.stop = Some((reason, 4 * 60));
        }
        self.warp = Warp::REALTIME;
    }
    fn cancel_node(&mut self, reason: WarpStop) {
        if matches!(self.warp, Warp::ToNode(_)) {
            self.end_warp(reason);
        }
    }
    fn time_selected(&self) -> bool {
        matches!(self.warp, Warp::Manual(Some((WarpMode::Time, _))))
    }
    fn all_clamped(&self) -> bool {
        self.sim.status == Status::Pad
            && self.sim.debris().is_empty()
            && self.sim.companions.iter().all(|s| s.status == Status::Pad)
    }
    /// A station can run the world clock even before the first ignition.
    pub fn tracking_mode(&self) -> WarpMode {
        if self.sim.ships().any(Flight::atmosphere_limits_warp) {
            WarpMode::Physics
        } else {
            WarpMode::Time
        }
    }
    fn default_warp_mode(&self) -> WarpMode {
        // Keep the cockpit on the physics ladder while everyone is clamped.
        if self.sim.under_canopy() || self.all_clamped() && !self.time_selected() {
            WarpMode::Physics
        } else {
            self.tracking_mode()
        }
    }
    pub fn warp_selection(&self) -> (WarpMode, usize) {
        let default = self.default_warp_mode();
        match self.warp {
            Warp::Manual(Some((WarpMode::Time, _))) if default == WarpMode::Physics => (default, 0),
            Warp::Manual(Some(selection)) => selection,
            // The shared governor limits this request and the tick clips
            // the last advance to the exact node epoch.
            Warp::ToNode(_) => (default, default.rates().len() - 1),
            _ => (default, 0),
        }
    }
    fn select_warp(&mut self, mode: WarpMode, index: usize) {
        self.stop = None;
        let index = index.min(mode.rates().len() - 1);
        let (current_mode, current_index) = self.warp_selection();
        // Explicit time selection (including 1×) advances a resting world.
        // CancelWarp restores the usual parked launch clock.
        if mode == WarpMode::Time
            && (self.all_clamped()
                || self.sim.status == Status::Crashed
                    && self.sim.grounded()
                    && self.sim.companions.is_empty())
        {
            self.warp = Warp::Manual(Some((mode, index)));
        } else if index == 0 {
            self.warp = Warp::REALTIME;
        } else if mode == WarpMode::Physics
            || (mode == current_mode && index < current_index)
            || (self.default_warp_mode() == WarpMode::Time
                && !self.sim.ships().any(Flight::under_thrust))
        {
            self.warp = Warp::Manual(Some((mode, index)));
        }
    }
    fn reduce_physics_warp(&mut self, index: usize) -> bool {
        if self.warp.manual_physics().is_none_or(|i| index >= i) {
            return false;
        }
        self.select_warp(WarpMode::Physics, index);
        self.stop = Some((WarpStop::PhysicsLoad, 4 * 60));
        true
    }
    fn limiting_ship(&self, mode: WarpMode) -> (f64, &'static str, usize) {
        // A pilot descending from a handhold uses a supported suit, even
        // while the launch vehicle itself is still clamped to the pad.
        let formation = !self.sim.companions.is_empty() || self.sim.eva().is_some();
        self.sim
            .ships()
            .enumerate()
            .map(|(i, s)| {
                let (rate, reason) = match mode {
                    WarpMode::Physics => s.physics_limit(formation),
                    WarpMode::Time => s.time_warp_limit(),
                };
                (rate, reason, i)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap()
    }

    pub fn warp_limit(&self, mode: WarpMode) -> (f64, &'static str) {
        if self.sim.eva().is_some() {
            if mode != WarpMode::Physics || !self.sim.under_canopy() {
                return (1., "Astronaut outside");
            }
            if !self.sim.eva_controllable() {
                return (1., "Pilot incapacitated");
            }
            // Give the pilot time at 1× to line up and flare. Use the
            // suit's ground clearance even after the capsule has crashed.
            let suit = self.sim.suit().unwrap();
            if suit.altitude() <= 20_f64.max(-4. * suit.vertical_speed()) {
                return (1., "Landing approach");
            }
        }
        if self.computer.sampling() {
            (1., "Flight program")
        } else {
            let (rate, reason, _) = self.limiting_ship(mode);
            (rate, reason)
        }
    }
    pub fn warp_rate(&self) -> f64 {
        let (mode, index) = self.warp_selection();
        if index == 0 {
            return 1.;
        }
        let limit = self.warp_limit(mode).0;
        mode.rates()[..=index]
            .iter()
            .rev()
            .copied()
            .find(|&rate| rate <= limit)
            .unwrap_or(1.)
    }
    fn toggle_pause(&mut self) {
        if self.warp == Warp::AtNode {
            self.warp = Warp::REALTIME;
        } else {
            self.paused = !self.paused;
        }
    }
    fn map_action(&mut self, action: MapAction) {
        match action {
            MapAction::Warp(time)
                if matches!(self.sim.status, Status::Flying | Status::Landed)
                    && time.is_finite()
                    && time > self.sim.time =>
            {
                self.computer.cancel(&mut self.sim);
                // Match the engines-off forecast. Keep manual wheel
                // damping but disarm jets that could deflect the orbit.
                if self.sim.autopilot {
                    self.sim.set_sas(true);
                }
                self.sim.set_rcs(false);
                self.sim.set_throttle(0.);
                if !self.sim.under_thrust() {
                    self.stop = None;
                    self.warp = Warp::ToNode(time);
                    self.paused = false;
                }
            }
            MapAction::Cancel => self.cancel_node(WarpStop::Cancelled),
            _ => {}
        }
    }
    fn space(&mut self) {
        match self.warp {
            Warp::AtNode => self.toggle_pause(),
            Warp::ToNode(_) => self.end_warp(WarpStop::Cancelled),
            Warp::Manual(_) if self.sim.status == Status::Pad => self.sim.launch(),
            Warp::Manual(_) => {
                self.sim.stage();
            }
        }
    }

    pub fn command(&mut self, command: Command) {
        use Command::*;
        if self.sim.eva().is_some() {
            match command {
                // Keep pause and save controls alive while the pilot is unconscious.
                _ if !self.sim.eva_controllable()
                    && !matches!(command, Suspend(_) | Pause | Terrain(_)) =>
                {
                    return;
                }
                SuitChute if !self.paused() => return self.sim.pull_chute(),
                LogSite if !self.paused() => return self.sim.log_site(),
                Board if !self.paused() && self.sim.can_board() => {
                    self.end_warp(WarpStop::Pilot);
                    self.sim.board();
                    self.sticks = Default::default();
                    self.suit_sticks = None;
                    self.suit_pace = Pace::Trot;
                    return;
                }
                BrakeSuit if !self.paused() => return self.sim.brake_suit(),
                Jump if !self.paused() => return self.sim.jump(),
                Grip if !self.paused() => return self.sim.grip(),
                SuitPace(pace) if !self.suspended => {
                    self.suit_pace = pace;
                    return;
                }
                SuitSticks(input) => {
                    if !self.suspended && valid_suit_sticks(input) {
                        self.suit_sticks = Some(input);
                    }
                    return;
                }
                WarpStep { .. } | Select(WarpMode::Physics, _) | CancelWarp | ReducePhysics(_)
                    if self.warp_limit(WarpMode::Physics).0 > 1. => {}
                Sticks(_) | Suspend(_) | Pause | Terrain(_) => {}
                _ => return,
            }
        }
        let parked = self.sim.status == Status::Landed;
        // Direct pilot input takes authority back in FIFO order. Stage
        // releases need the existing valve positions up to the actual cut.
        if !self.paused()
            && (matches!(
                command,
                Sas | Rcs | Priority | Autopilot | Hold(_) | Throttle(_)
            ) || matches!(command,Sticks(s) if s!=Default::default()))
        {
            self.computer.cancel(&mut self.sim);
        }
        match command {
            Terrain(next) => {
                if self.suspended && self.sim.set_terrain(next) > 0 {
                    self.end_warp(WarpStop::Terrain);
                }
            }
            Suspend(on) => {
                self.suspended = on;
                if on {
                    self.sticks = Default::default();
                    self.suit_sticks = None;
                    self.suit_pace = Pace::Trot;
                    self.sim.steer(0., 0., 0.);
                    self.sim.translate(Vec3::ZERO);
                }
            }
            Pause => self.toggle_pause(),
            ResumeNode if self.warp == Warp::AtNode => self.toggle_pause(),
            ResumeNode => {}
            CancelWarp => self.end_warp(WarpStop::Cancelled),
            Select(mode, index) => self.select_warp(mode, index),
            ReducePhysics(index) => {
                self.reduce_physics_warp(index);
            }
            WarpStep { up, physics } => {
                let (selected, index) = self.warp_selection();
                if !matches!(self.warp, Warp::Manual(_)) {
                    self.end_warp(WarpStop::Cancelled);
                } else if up {
                    let mode = if physics {
                        WarpMode::Physics
                    } else {
                        self.default_warp_mode()
                    };
                    let next = if mode == selected { index + 1 } else { 1 };
                    self.select_warp(mode, next.min(mode.rates().len() - 1));
                } else {
                    self.select_warp(selected, index.saturating_sub(1));
                }
            }
            Map(action) => self.map_action(action),
            ManeuverTarget(dv) => self.sim.set_maneuver_target(dv),
            Reference => {
                self.sim.reference = match self.sim.reference {
                    crate::flight::Reference::Auto => crate::flight::Reference::Orbit,
                    crate::flight::Reference::Orbit => crate::flight::Reference::Surface,
                    crate::flight::Reference::Surface if self.sim.target_sample().is_some() => {
                        crate::flight::Reference::Target
                    }
                    crate::flight::Reference::Surface | crate::flight::Reference::Target => {
                        crate::flight::Reference::Auto
                    }
                }
            }
            Sticks(input) => {
                self.sticks = input;
                self.suit_sticks = None;
                if input != Default::default() && !self.paused() && !self.sim.blacked_out() {
                    self.cancel_node(WarpStop::Pilot);
                }
                if input == Default::default() {
                    self.sim.steer(0., 0., 0.);
                    self.sim.translate(Vec3::ZERO);
                }
            }
            SuitSticks(_) | SuitPace(_) => {}
            Eva => {
                if !self.paused() && self.sim.eva_available() {
                    self.computer.cancel(&mut self.sim);
                    self.end_warp(WarpStop::Pilot);
                    self.sticks = Default::default();
                    self.suit_sticks = None;
                    self.sim.disembark(false);
                }
            }
            Board | BrakeSuit | Grip | Jump | SuitChute | LogSite => {}
            _ if self.paused() || !self.sim.has_control() => return,
            Throttle(0.) => {
                self.cancel_node(WarpStop::Pilot);
                self.sim.set_throttle(0.);
            }
            _ if self.sim.blacked_out() => return,
            Dock(action) => {
                self.cancel_node(WarpStop::Pilot);
                self.sim.dock_command(action);
            }
            _ if self.sim.dock_passenger() => return,
            Part { id, action } => {
                use crate::flight::PartAction;
                if self.sim.command_part(id as usize, action) {
                    self.end_warp(WarpStop::Pilot);
                    self.computer.finish_step(&mut self.sim);
                    if matches!(
                        action,
                        PartAction::Engine(_)
                            | PartAction::Decouple
                            | PartAction::Thrust(_)
                            | PartAction::Role(_)
                    ) {
                        self.sim.autopilot = false;
                    }
                }
            }
            Joint { id, goal } => {
                if self.sim.command_joint(id as usize, goal) {
                    self.end_warp(WarpStop::Pilot);
                }
            }
            Fire => {
                if self.sim.fire_cannons() {
                    self.end_warp(WarpStop::Pilot);
                }
            }
            Stage => {
                self.space();
                self.computer.finish_step(&mut self.sim);
            }
            Program { revision, code } => {
                if self.sticks == Default::default() {
                    self.computer.install(&mut self.sim, revision, code);
                    if self.computer.active() && revision == self.sim.topology_revision() {
                        self.end_warp(WarpStop::Program);
                    }
                }
            }
            Jettison => {
                if self.sim.jettison_fairing() {
                    self.cancel_node(WarpStop::Pilot);
                    self.end_warp(WarpStop::Pilot);
                    self.computer.finish_step(&mut self.sim);
                }
            }
            Gear => {
                self.cancel_node(WarpStop::Pilot);
                self.sim.toggle_gear();
            }
            Sas => {
                self.cancel_node(WarpStop::Pilot);
                self.sim.set_sas(!self.sim.sas());
            }
            Rcs => {
                self.cancel_node(WarpStop::Pilot);
                self.sim.set_rcs(!self.sim.rcs() && self.sim.has_rcs());
            }
            Priority => {
                let next = match self.sim.rcs_priority() {
                    control::Priority::Attitude => control::Priority::Translation,
                    control::Priority::Translation => control::Priority::Attitude,
                };
                self.sim.set_rcs_priority(next);
            }
            Autopilot => {
                self.cancel_node(WarpStop::Pilot);
                self.sim.set_autopilot(!self.sim.autopilot);
            }
            Hold(mode) => {
                self.cancel_node(WarpStop::Pilot);
                self.sim.set_hold(if self.sim.hold() == mode {
                    crate::flight::Hold::Inertial
                } else {
                    mode
                });
            }
            Throttle(value) => {
                self.cancel_node(WarpStop::Pilot);
                self.sim.set_throttle(value);
            }
        }
        if parked && self.sim.status == Status::Flying {
            self.end_warp(WarpStop::Liftoff);
        }
    }

    pub fn running(&self) -> bool {
        !self.paused() && self.clock_active()
    }

    /// An explicit solo flight pause, with no requested acceleration or
    /// node target. A governor temporarily clamping warp to 1× is not enough.
    pub fn can_step_paused(&self) -> bool {
        self.paused
            && !self.suspended
            && self.warp == Warp::REALTIME
            && self.sim.eva().is_none()
            && self.clock_active()
    }

    // A wreck may still have a flying companion, loose pieces or a leak.
    // An inspection tick follows the same terminal boundary as live flight.
    fn clock_active(&self) -> bool {
        if self.sim.eva().is_some() || !self.sim.companions.is_empty() || self.time_selected() {
            return true;
        }
        (!self.sim.waiting_on_pad() || self.sticks.throttle != 0 || self.sim.gear().moving())
            && (self.sim.status != Status::Crashed
                || !self.sim.grounded()
                || self.sim.rupturing()
                || self.sim.leaking()
                || self.sim.debris().iter().any(|piece| !piece.parked()))
    }

    fn sample_sticks(&mut self) {
        let [turn, travel, _] = self.sticks.translation;
        let parked = self.sim.status == Status::Landed;
        self.sim.drive_wheels([turn, travel]);
        if !self.sim.blacked_out() && self.sim.has_control() && !self.sim.dock_passenger() {
            let input = self.sticks;
            if input != Sticks::default() {
                self.cancel_node(WarpStop::Pilot);
            }
            let [yaw, pitch] = input.analog.map(|axis| f64::from(axis) / 127.);
            // Flight::steer clamps each combined demand to full deflection.
            self.sim.steer(
                f64::from(input.pitch) + pitch,
                f64::from(input.yaw) + yaw,
                input.roll.into(),
            );
            if self.sim.rcs() {
                let [x, y, z] = input.translation.map(f64::from);
                let axes = Vec3::new(x, y, z);
                if axes != self.sim.translation() {
                    self.sim.translate(axes);
                    if axes != Vec3::ZERO {
                        self.end_warp(WarpStop::Pilot);
                    }
                }
            }
            if input.throttle != 0 {
                let next = self.sim.throttle + f64::from(input.throttle) * (THROTTLE_RATE / 60.);
                self.sim.set_throttle(next.clamp(0., 1.));
            }
            if parked && self.sim.status == Status::Flying {
                self.end_warp(WarpStop::Liftoff);
            }
        }
    }

    #[inline]
    fn sample_pilot(&mut self) {
        if self.computer.active() && self.sticks != Sticks::default() {
            self.computer.cancel(&mut self.sim);
        }
        if self.computer.active() {
            self.sim.drive_wheels([0; 2]);
            self.computer.sample(&mut self.sim);
            if !self.computer.active() {
                self.end_warp(WarpStop::Program);
            }
        } else {
            self.sample_sticks();
        }
    }

    /// One fixed 60 Hz tick, including a possible fractional stop at a
    /// maneuver. Return whether a queued catch-up interval must end here.
    #[inline]
    pub fn tick(&mut self) -> bool {
        self.tick_with_program_constraints::<false>(None, f64::INFINITY, f64::INFINITY)
    }

    // Calls without additional controllers compile without checking these bounds.
    fn tick_with_program_constraints<const ADDITIONAL: bool>(
        &mut self,
        rate_override: Option<f64>,
        step_limit: f64,
        wake: f64,
    ) -> bool {
        if let Some((_, ticks)) = &mut self.stop {
            *ticks -= 1;
            if *ticks == 0 {
                self.stop = None;
            }
        }
        if self.sim.eva().is_some() {
            if !self.sim.eva_controllable() {
                self.suit_sticks = None;
                self.sticks = Default::default();
                self.suit_pace = Pace::Trot;
            }
            let s = self.sticks;
            self.sim.suit_pace(self.suit_pace);
            let input = self
                .suit_sticks
                .unwrap_or_else(|| Vec3::new(s.yaw.into(), s.throttle.into(), s.pitch.into()));
            // Each accelerated step is a normal 60 Hz suit and fleet step.
            // Stop the batch as soon as the wing, pilot or approach requires it.
            let warping = self.warp.manual_physics().is_some();
            let steps = if warping {
                self.warp_rate() as usize
            } else {
                1
            };
            for _ in 0..steps {
                self.sim.step_suit(input);
                if warping && self.warp_limit(WarpMode::Physics).0 == 1. {
                    self.warp = Warp::REALTIME;
                    return true;
                }
            }
            return false;
        }
        // A pilot command can cancel warp here. Only relax catch-up
        // for ordinary solo ticks that already started at real time.
        let realtime = !ADDITIONAL && self.warp == Warp::REALTIME && !self.computer.active();
        self.sample_pilot();
        if self.sim.waiting_on_pad() {
            if self.time_selected() {
                self.sim.advance_clamped(self.warp_rate() / 60.);
            } else {
                self.sim.step(1. / 60.);
            }
            return false;
        }
        if self
            .sim
            .ships()
            .any(|s| s.under_thrust() || s.autopilot && s.status != Status::Pad)
        {
            self.cancel_node(WarpStop::Pilot);
        }
        let mode = self.warp_selection().0;
        let rate = if ADDITIONAL && let Some(rate) = rate_override {
            rate
        } else {
            self.warp_rate()
        };
        let f = &mut self.sim;
        let was_flying = f.status == Status::Flying;
        let impacts = f.collision_count;
        let previous = f.last_collision;
        let start = f.time;
        let topology = f.topology_revision();
        let target = self.computer.target(f.time + rate / 60.);
        let target = if ADDITIONAL {
            target.min(step_limit)
        } else {
            target
        };
        let stop = match self.warp {
            Warp::ToNode(time) => target.min(time),
            _ => target,
        };
        if mode == WarpMode::Time && rate > 1. {
            f.time_warp_to(stop, rate);
        } else {
            f.step_to(stop);
        }
        let boundary = self.computer.finish_step(f) || ADDITIONAL && f.time >= wake;
        let reason = if f.encounters.limited {
            Some(WarpStop::EncounterLimit)
        } else if self.warp.manual_physics().is_some() {
            None
        } else if was_flying && f.status == Status::Crashed {
            Some(WarpStop::Crashed)
        } else if was_flying && f.status != Status::Flying {
            Some(WarpStop::Landed)
        } else if impacts != f.collision_count
            && !(mode == WarpMode::Time
                && rate > 1.
                && f.remote_settling(previous.map(|hit| hit.bodies)))
        {
            Some(WarpStop::Contact)
        } else {
            None
        };
        if let Some(reason) = reason {
            let keep_clock = realtime
                && reason == WarpStop::Contact
                && !boundary
                && was_flying
                && topology == f.topology_revision()
                && continuing_push(previous, start, f);
            self.end_warp(reason);
            return !keep_clock;
        }
        if boundary {
            self.end_warp(WarpStop::Program);
            return rate > 1.;
        }
        if let Warp::ToNode(time) = self.warp
            && f.time >= time
        {
            self.warp = Warp::AtNode;
            return true;
        }
        if matches!(self.warp, Warp::Manual(Some((WarpMode::Time, _))))
            && f.ships().any(Flight::atmosphere_limits_warp)
        {
            self.end_warp(WarpStop::Atmosphere);
        }
        false
    }
}
