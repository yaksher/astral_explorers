use crate::{
    clouds::CloudQuality,
    draw::*,
    editor::{Departure, Editor},
    frame_stats::FrameStats,
    platform,
    spatial::{self, FlightCamera},
};
#[cfg(test)]
use astral_explorers::flight::Flight;
use astral_explorers::{
    flight::{
        Status, Vec3,
        astronaut::{Motion, Pace},
    },
    recording::{LunarApproach, Session, Start, StrikeSpeed},
};
use std::{sync::Arc, time::Instant};
#[path = "eva_loss.rs"]
mod eva_loss;
#[path = "flight_touch.rs"]
mod flight_touch;
#[path = "instruments.rs"]
mod instruments;
use crate::chart::{Chart, Roster};
pub(crate) use instruments::{gear_panel, maneuver_panel};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Pilot,
    Map,
}
use crate::pause::Tab as MenuTab;
pub enum Action {
    Stay,
    Revert,
    Scenarios,
    Retry,
    Return,
    ResetWorld,
    LeaveNetwork,
}
pub(crate) use astral_explorers::pilot::MapAction;
use astral_explorers::pilot::{self, Command, Run, Sticks, Warp, WarpMode};

#[path = "drive.rs"]
pub(crate) mod drive;
#[path = "network_flight.rs"]
mod network_flight;
#[cfg(test)]
mod panel_flight;
mod paused_step;
#[path = "physics_worker.rs"]
mod physics_worker;
use astral_explorers::pilot::multiplayer::Input as NetworkInput;
#[path = "pilot_file.rs"]
mod pilot_file;
use physics_worker::{Visible, Worker};

#[path = "flight_files.rs"]
mod files;
#[path = "flight_save.rs"]
mod save;
#[path = "world.rs"]
mod world;
pub(crate) use world::World;

enum Writer {
    Control(Command),
    Step,
    Slow(Arc<paused_step::Request>),
    Checkpoint(files::Reply),
    #[cfg(test)]
    Inspect(Box<dyn FnOnce(&Session) + Send>),
}

#[derive(Default)]
enum Shift {
    #[default]
    Released,
    Waiting(f32),
    Throttle,
    Modifier,
}

impl physics_worker::Simulation for Session {
    type Command = Writer;
    type View = Run;
    fn command(&mut self, command: Writer) {
        match command {
            Writer::Control(cmd) => self.command(cmd),
            Writer::Step => {
                paused_step::advance(self);
            }
            Writer::Slow(request) => request.execute(self),
            Writer::Checkpoint(reply) => files::snapshot(self, reply),
            #[cfg(test)]
            Writer::Inspect(read) => read(self),
        }
    }
    fn publish_after(command: &Writer) -> bool {
        matches!(command, Writer::Step | Writer::Slow(_))
    }
    fn running(&self) -> bool {
        self.run().running()
    }
    fn tick(&mut self) -> bool {
        let start = Instant::now();
        let stop = self.tick();
        self.account_step(start.elapsed());
        stop
    }
    fn publish(&self, into: &mut Run) {
        into.clone_from(self.run());
    }
}

pub struct Mission {
    pub run: Visible<Run>,
    pilot_skin: crate::vehicle::yaktoron::Skin,
    worker: Option<Worker<Session>>,
    network: Option<Box<network_flight::Network>>,
    files: files::Files,
    origin: Option<Arc<Session>>,
    resumed: bool,
    pub(crate) return_to_hangar: bool,
    confirm_reset: bool,
    loader: pilot_file::Loader,
    sticks: Sticks,
    touch: flight_touch::FlightTouch,
    suit_sticks: Vec3,
    suit_pace: Pace,
    suit_gripped: bool,
    suit_axes: Option<spatial::SuitAxes>,
    shift: Shift,
    // Fixed at launch. Losing a jet while holding I must never turn
    // a translation command into main throttle.
    translation_keys: bool,
    joint_selection: usize,
    pub view: View,
    menu: bool,
    menu_tab: MenuTab,
    pub(crate) camera: FlightCamera,
    pub(crate) free_cam: crate::free_cam::FreeCam,
    pub(crate) effects: spatial::Effects,
    loss: Option<eva_loss::Loss>,
    pub(crate) chart: Chart,
    burn_vector: Option<Vec3>,
    pending_ticks: f64,
    replaying: bool,
    hide_flashes: bool,
    slow: paused_step::SlowMotion,
    hud: instruments::Instruments,
}
impl Mission {
    fn pad_start(editor: &Editor) -> Start {
        if editor.manual_boarding {
            Start::Boarding
        } else {
            Start::Pad
        }
    }

    #[cfg(test)]
    pub fn new(editor: &Editor) -> Result<Self, &'static str> {
        Self::depart(editor, Departure::Pad, false)
    }

    pub fn depart(
        editor: &Editor,
        departure: Departure,
        realtime: bool,
    ) -> Result<Self, &'static str> {
        let start = match departure {
            Departure::Boarding => Start::Boarding,
            Departure::Runway => Start::Runway,
            Departure::Pad => Self::pad_start(editor),
            Departure::Orbit(body) => Start::Orbit(body),
            Departure::Splash => Start::Splash,
            Departure::Meteors => Start::Meteors,
            Departure::Asteroids => Start::Asteroids,
            Departure::Rendezvous => {
                let (other, approach) = editor.rendezvous_start();
                Start::Rendezvous(other, approach)
            }
        };
        let scenario = match &start {
            Start::Splash => Some("sea-drop"),
            Start::Meteors => Some("meteor-watch"),
            Start::Asteroids => Some("asteroid-flyby"),
            Start::Rendezvous(_, approach) => Some(match approach {
                astral_explorers::flight::Approach::Dock => "docking",
                astral_explorers::flight::Approach::Station => "station",
                _ => "rendezvous",
            }),
            _ => None,
        };
        let session = Session::new(editor.craft.clone(), start)?;
        if let Some(slot) = scenario {
            return Self::practice(session, slot, realtime);
        }
        let mut mission = Self::from_session(&session);
        if realtime {
            mission.worker = Some(Worker::<Session>::start(&mission.run, session));
        }
        Ok(mission)
    }

    pub(crate) fn moon_landing(realtime: bool) -> Result<Self, &'static str> {
        let craft = astral_explorers::recording::MoonLanding::craft();
        Self::practice(
            Session::new(craft, Start::MoonLanding)?,
            "moon-landing",
            realtime,
        )
    }

    pub(crate) fn lunar_impact(angle: LunarApproach, realtime: bool) -> Result<Self, &'static str> {
        let slot = match angle {
            LunarApproach::Vertical => "lunar-vertical",
            LunarApproach::Angled => "lunar-angled",
        };
        let session = Session::new(LunarApproach::craft(), Start::LunarImpact(angle))?;
        Self::practice(session, slot, realtime)
    }

    pub(crate) fn saturn_strike(speed: StrikeSpeed, realtime: bool) -> Result<Self, &'static str> {
        let slot = match speed {
            StrikeSpeed::Mps500 => "saturn-500",
            StrikeSpeed::Mps250 => "saturn-250",
        };
        let session = Session::new(
            astral_explorers::craft::Craft::lunar(),
            Start::SaturnStrike(speed),
        )?;
        Self::practice(session, slot, realtime)
    }

    // Practice sessions keep their original craft and roster across KSS loads,
    // even if neither hull is intact. The station uses a live docking target.
    fn frame_practice(&mut self, session: &Session) {
        if let Some(angle) = session.lunar_approach() {
            self.camera.frame_lunar_impact(angle);
        } else if let Some(craft) = session.practice_craft()
            && session.vessels().len() == 2
            && session.run().sim.live_target().is_none()
        {
            self.camera.frame_strike(craft.check().size.height());
        }
    }

    pub fn practice_orbit(
        editor: &Editor,
        body: astral_explorers::flight::Body,
        realtime: bool,
    ) -> Result<Self, &'static str> {
        Self::practice(
            Session::practice_orbit(editor.craft.clone(), body)?,
            "orbit",
            realtime,
        )
    }

    fn practice(session: Session, slot: &str, realtime: bool) -> Result<Self, &'static str> {
        debug_assert!(session.practice_craft().is_some());
        let mut mission = Self::from_origin(Arc::new(session), realtime, false)?;
        if let Some(dir) = &mut mission.files.dir {
            dir.push("scenarios");
            dir.push(slot);
        }
        Ok(mission)
    }

    pub fn in_scenario(&self) -> bool {
        self.origin
            .as_ref()
            .is_some_and(|s| s.practice_craft().is_some())
    }

    pub fn retry(&self, editor: &Editor) -> Result<Self, &'static str> {
        let realtime = self.worker.is_some();
        let mut retry = if let Some(origin) = &self.origin {
            // A practice start includes its target, approach, terrain and time.
            // A manual load replaces that start with the saved instant.
            Self::from_origin(origin.clone(), realtime, self.resumed)?
        } else {
            Self::depart(editor, Departure::Pad, realtime)?
        };
        retry.files.dir.clone_from(&self.files.dir);
        Ok(retry)
    }

    fn from_session(session: &Session) -> Self {
        let mut m = Self::from_run(session.run().clone());
        m.use_session_pilot(session);
        m
    }

    fn use_session_pilot(&mut self, session: &Session) {
        if let Some(vessel) = session.vessels().first() {
            self.pilot_skin = crate::vehicle::yaktoron::Skin::for_pilot(vessel.pilot_seed);
        }
    }

    fn from_run(run: Run) -> Self {
        let eva = run.sim.eva();
        Self {
            loss: eva_loss::Loss::restored(&run.sim),
            suit_pace: run.suit_pace(),
            suit_gripped: eva.is_some_and(|eva| eva.motion == Motion::Gripping),
            translation_keys: run.sim.uses_translation_keys(),
            joint_selection: 0,
            run: Visible::new(run),
            pilot_skin: Default::default(),
            worker: None,
            network: None,
            files: files::Files::new(format!(
                "Flight/v44/model{}",
                astral_explorers::recording::STOCK_MODEL
            )),
            origin: None,
            resumed: false,
            return_to_hangar: false,
            confirm_reset: false,
            loader: Default::default(),
            sticks: Sticks::default(),
            touch: Default::default(),
            suit_sticks: Vec3::ZERO,
            suit_axes: None,
            shift: Shift::default(),
            view: View::Pilot,
            menu: false,
            menu_tab: MenuTab::default(),
            camera: FlightCamera::default(),
            free_cam: Default::default(),
            effects: Default::default(),
            chart: Chart::default(),
            burn_vector: None,
            pending_ticks: 0.,
            replaying: false,
            hide_flashes: false,
            slow: Default::default(),
            hud: Default::default(),
        }
    }

    /// Replay profiles publish one complete boundary at a time. Never
    /// advance it again from the drawable's clock.
    pub(crate) fn publish_replay(&mut self, run: &Run) {
        debug_assert!(self.worker.is_none() && self.network.is_none());
        self.replaying = true;
        let flying = self.run.sim.status == Status::Flying;
        self.run.clone_from(run);
        if flying {
            self.chart.record(&run.sim);
            self.effects.observe(&run.sim);
        }
    }

    pub fn start_live(&mut self) {
        assert!(self.worker.is_none() && self.network.is_none());
        // A prepared capture may already have a practice roster. A parked
        // second ship is independent of the pilot's docking target.
        let run = (*self.run).clone();
        let session = match &self.origin {
            Some(origin) => origin.preview(run),
            None => Session::unrecorded(run),
        };
        self.worker = Some(Worker::<Session>::start(&self.run, session));
    }
    /// Hold L across the fixed steps before a jet demonstration capture.
    pub(crate) fn preview_translation(&mut self) {
        self.sticks.translation = [1, 0, 0];
        self.command(Command::Sticks(self.sticks));
    }

    pub(crate) fn slide_program(&mut self) {
        let code = astral_explorers::control::program::Program::compile(include_str!(
            "../examples/rcs-slide.pilot"
        ))
        .expect("built-in slide program");
        self.command(Command::Program {
            revision: self.run.sim.topology_revision(),
            code: code.into(),
        });
    }

    pub fn profile_ticks(&mut self) -> (u64, std::time::Duration) {
        self.refresh(None);
        (self.run.timing.steps, self.run.timing.elapsed)
    }

    fn command(&mut self, mut command: Command) {
        // Keep the local keys and touch stick unscaled so either can
        // change independently and a held key can switch sensitivity.
        if self.hud.fine
            && let Command::Sticks(sticks) = &mut command
        {
            *sticks = sticks.fine_steering();
        }
        if matches!(
            command,
            Command::Pause | Command::Suspend(_) | Command::Select(..) | Command::WarpStep { .. }
        ) {
            self.slow.stop();
        }
        self.loader.on_input(&command);
        if let Some(network) = &mut self.network {
            match command {
                Command::Suspend(true) => {
                    network.send(NetworkInput::Flight(Command::Sticks(Sticks::default())))
                }
                Command::Suspend(false) | Command::Terrain(_) => {}
                command => network.send(NetworkInput::Flight(command)),
            }
            return;
        }
        if let Some(worker) = &self.worker {
            worker.send(Writer::Control(command));
        } else {
            self.run.command(command);
        }
    }

    pub fn release_controls(&mut self) {
        self.slow.stop();
        self.touch = Default::default();
        self.hud.dragging = false;
        self.shift = Shift::default();
        self.set_suit_input(Vec3::ZERO, Pace::Trot);
        if self.sticks != Sticks::default() {
            self.sticks = Sticks::default();
            self.command(Command::Sticks(self.sticks));
        }
        self.camera.cancel_drag();
        self.chart.camera.cancel_drag();
        self.chart.dismiss_node_controls();
        self.hud.parts.cancel_drag();
        self.hud.release_inspection();
    }

    fn set_menu(&mut self, open: bool) {
        self.touch = Default::default();
        self.shift = Shift::default();
        self.menu = open;
        self.menu_tab = MenuTab::default();
        self.confirm_reset = false;
        if !open {
            self.files.cancel_load();
        }
        self.sticks = Default::default();
        self.suit_sticks = Vec3::ZERO;
        self.suit_pace = Pace::Trot;
        self.command(Command::Suspend(open));
        self.camera.cancel_drag();
        self.chart.camera.cancel_drag();
        self.chart.dismiss_node_controls();
        self.hud.parts.cancel_drag();
        self.hud.release_inspection();
    }
    pub(crate) fn capture_graphics(&mut self) {
        self.capture_menu(true);
        self.menu_tab = MenuTab::Graphics;
    }
    pub(crate) fn capture_debug(&mut self) {
        self.capture_menu(true);
        self.menu_tab = MenuTab::Debug;
    }
    fn paused(&self) -> bool {
        self.menu || self.run.paused()
    }
    fn toggle_pause(&mut self) {
        self.cancel_touch();
        self.shift = Shift::default();
        self.set_suit_input(Vec3::ZERO, Pace::Trot);
        self.command(Command::Pause);
    }
    fn warp_selection(&self) -> (WarpMode, usize) {
        self.brief()
            .map_or_else(|| self.run.warp_selection(), |b| b.selection)
    }
    fn select_warp(&mut self, mode: WarpMode, index: usize) {
        self.command(Command::Select(mode, index));
    }
    fn warp_rate(&self) -> f64 {
        self.brief()
            .map_or_else(|| self.run.warp_rate(), |b| b.rate)
    }
    fn map_action(&mut self, action: MapAction) {
        if !matches!(action, MapAction::None) {
            self.command(Command::Map(action));
        }
    }
    fn space(&mut self) {
        self.command(match self.run.warp() {
            Warp::AtNode => Command::ResumeNode,
            Warp::ToNode(_) => Command::CancelWarp,
            Warp::Manual(_) => Command::Stage,
        });
    }

    fn toggle_view(&mut self) {
        self.slow.stop();
        self.cancel_touch();
        self.hud.parts.cancel_drag();
        self.view = match self.view {
            View::Map => {
                self.chart.camera.cancel_drag();
                self.chart.dismiss_node_controls();
                View::Pilot
            }
            View::Pilot => {
                self.camera.cancel_drag();
                View::Map
            }
        };
    }

    /// Offline previews can span several days. Stop using time warp before
    /// the requested frame and let the flight governor bracket all burns.
    pub fn advance_preview(&mut self, stop: f64) {
        let f = &mut self.run.sim;
        let rate = f.time_warp_limit().0;
        if f.autopilot && rate > 1. && stop - f.time > 1. {
            f.time_warp_to(stop.min(f.time + rate / 60.), rate);
            self.chart.record(f);
            self.effects.observe(f);
        } else {
            self.advance(0.125);
        }
    }

    /// Advance the same fixed-rate controls from an explicit duration.
    pub fn advance(&mut self, dt: f64) {
        self.advance_with_stats(dt, None);
    }
    fn advance_with_stats(&mut self, dt: f64, mut stats: Option<&mut FrameStats>) {
        assert!(self.worker.is_none() && self.network.is_none());
        if !self.run.running() {
            return;
        }
        self.pending_ticks += dt * 60.;
        // Twelve frames at 144 Hz owe five ticks. The repeated fractional
        // additions can leave the last tick a few ulps short. Clear only
        // that rounding debt, so it cannot accumulate across frames.
        while self.pending_ticks >= 1. - 8. * f64::EPSILON {
            let was_flying = self.run.sim.status == Status::Flying;
            let start = stats.as_ref().map(|_| Instant::now());
            let stop = self.run.tick();
            if let (Some(stats), Some(start)) = (stats.as_deref_mut(), start) {
                stats.record_step(start.elapsed().as_secs_f32() * 1000.);
            }
            self.pending_ticks = (self.pending_ticks - 1.).max(0.);
            if was_flying {
                self.chart.record(&self.run.sim);
                self.effects.observe(&self.run.sim);
            }
            if stop {
                self.pending_ticks = 0.;
                break;
            }
        }
    }

    fn refresh(&mut self, stats: Option<&mut FrameStats>) {
        let previous_steps = self.run.timing.steps;
        let old_time = self.run.sim.time;
        let was_flying = self.run.sim.status == Status::Flying;
        if let Some(network) = &mut self.network {
            let previous = network.brief();
            if !network.refresh(&mut self.run) {
                return;
            }
            let b = network.brief().unwrap();
            self.translation_keys = b.translation_keys;
            if previous.and_then(|p| p.target_ship) != b.target_ship {
                self.chart.change_target();
            }
        } else if let Some(worker) = &mut self.worker {
            if !worker.refresh(&mut self.run) {
                return;
            }
        } else {
            return;
        }
        if let Some(stats) = stats {
            stats.record_published(&self.run.timing, previous_steps);
        }
        if self.run.sim.time != old_time && (was_flying || self.run.sim.status == Status::Flying) {
            self.chart.record(&self.run.sim);
            self.effects.observe(&self.run.sim);
        }
    }

    fn warp_keys(&mut self, g: &Canvas) {
        if g.hit(b'.') || g.hit(b',') {
            self.command(Command::WarpStep {
                up: !g.hit(b','),
                physics: g.i.hits[platform::OPTION_PERIOD] != 0,
            });
        }
    }

    // Shift also starts camera shortcuts. Count the time spent waiting for
    // a chord so short trims and longer holds use the same throttle rate.
    fn throttle_keys(&mut self, g: &Canvas) -> (bool, bool) {
        let up = g.i.keys[platform::SHIFT] != 0;
        let down = g.i.keys[platform::CONTROL] != 0;
        if self.paused() {
            self.shift = if up { Shift::Throttle } else { Shift::Released };
            return (up, down);
        }

        let pressed = g.i.hits[platform::SHIFT] != 0;
        if pressed {
            self.shift = Shift::Released;
        }
        // A shortcut or explicit throttle command takes precedence until
        // Shift is released. In particular, a pending tap must not undo X.
        let reserved = g.hit(b'X')
            || (up || pressed) && g.hit(b'J') && self.run.sim.has_fairing()
            || g.hit(b'Z')
            || self.view == View::Map && (g.hit(b'\t') || g.held(b'\t'))
            || [b'=', b'+', b'-', b'`']
                .iter()
                .any(|&k| g.hit(k) || g.held(k));
        // A complete tap can arrive between draws. Use one physics tick
        // when the press was too short to measure.
        let tick = 1. / 60.;
        let mut trim_seconds = 0.;
        self.shift = match self.shift {
            _ if reserved => Shift::Modifier,
            Shift::Modifier => Shift::Modifier,
            _ if down => Shift::Throttle,
            Shift::Waiting(t) if !up || t + g.i.dt >= 0.1 => {
                trim_seconds = (t + g.i.dt).max(tick);
                Shift::Throttle
            }
            Shift::Waiting(t) => Shift::Waiting(t + g.i.dt),
            Shift::Released if up => Shift::Waiting(0.),
            Shift::Released if pressed => {
                trim_seconds = tick;
                Shift::Released
            }
            _ => Shift::Throttle,
        };
        if !up {
            self.shift = Shift::Released;
            if !down && g.i.hits[platform::CONTROL] != 0 {
                trim_seconds -= tick;
            }
        }
        if trim_seconds != 0. {
            let throttle = self.run.sim.throttle + f64::from(trim_seconds) * pilot::THROTTLE_RATE;
            self.command(Command::Throttle(throttle.clamp(0., 1.)));
        }
        (up && matches!(self.shift, Shift::Throttle), down)
    }

    fn keys(&mut self, g: &Canvas) {
        // Assigning a motor to RCS can add translation in flight. Keep
        // these keys reserved even after losing the last jet.
        self.translation_keys |= self.run.sim.uses_translation_keys();
        if self.confirm_reset {
            if g.hit(27) {
                self.confirm_reset = false;
            }
            return;
        }
        if !self.menu && self.run.sim.eva_lost() {
            if g.hit(27) || g.hit(13) || g.hit(b'R') && !self.translation_keys {
                self.set_menu(true);
            }
            return;
        }
        if self.free_cam.enabled() && !self.menu {
            if self.free_cam.menu_requested(g) {
                self.set_menu(true);
            } else if g.hit(b'P') {
                self.toggle_pause();
            }
            return;
        }
        if g.hit(27)
            && !self.menu
            && self.view == View::Pilot
            && !self.hud.help
            && self.run.sim.eva().is_none()
            && self.camera.mode != spatial::Follow::Cabin
            && self.hud.parts.dismiss()
        {
            return;
        }
        if g.hit(27) && !self.menu && self.view == View::Map && self.chart.dismiss_body_menu() {
            return;
        }
        if g.hit(27) || !self.translation_keys && g.hit(b'R') {
            self.set_menu(!self.menu);
            return;
        }
        if self.menu {
            if self.network.is_some() {
                if g.hit(b'P') {
                    self.toggle_pause();
                } else {
                    self.warp_keys(g);
                }
            }
            return;
        }
        if g.hit(b'/') {
            self.hud.help = !self.hud.help;
        }
        if g.hit(b'M') {
            self.toggle_view();
        }
        let space = g.hit(b' ') || g.hit(13);
        if g.hit(b'P') {
            self.toggle_pause();
            return;
        }
        if !self.paused()
            && self.network.is_none()
            && self.view == View::Pilot
            && !self.replaying
            && let Some(eva) = self.run.sim.eva()
            && !self.run.sim.blacked_out()
            && !self.run.sim.eva_lost()
        {
            if g.hit(b'F') && matches!(eva.motion, Motion::Jetpack | Motion::Falling) {
                self.command(Command::SuitChute);
                return;
            }
            if g.hit(b'L') && !self.hud.help {
                self.command(Command::LogSite);
                return;
            }
            if g.hit(b'B') {
                self.command(Command::Board);
                return;
            }
            if space && !self.run.sim.under_canopy() {
                match eva.motion {
                    Motion::Jetpack => self.command(Command::BrakeSuit),
                    Motion::Walking | Motion::AccessArm if g.hit(b' ') => {
                        self.command(Command::Jump)
                    }
                    _ => {}
                }
            }
            if g.hit(b'G') {
                self.command(Command::Grip);
            }
        }
        if space && !self.run.paused && !matches!(self.run.warp(), Warp::Manual(_)) {
            self.space();
            return;
        }
        self.warp_keys(g);
        if g.hit(b'5') {
            self.next_ship();
        }
        if self.run.sim.eva().is_some() {
            return;
        }
        let (throttle_up, throttle_down) = self.throttle_keys(g);
        let jettison = (g.i.keys[platform::SHIFT] != 0 || g.i.hits[platform::SHIFT] != 0)
            && (matches!(self.shift, Shift::Modifier) || self.run.sim.has_fairing());
        let axis = |positive: bool, negative: bool| i8::from(positive) - i8::from(negative);
        let input = Sticks {
            analog: self.touch.axes(),
            yaw: axis(g.held(b'D'), g.held(b'A')),
            pitch: axis(g.held(b'S'), g.held(b'W')),
            roll: axis(g.held(b'E'), g.held(b'Q')),
            translation: if self.translation_keys {
                [
                    axis(g.held(b'L'), g.held(b'J') && !jettison),
                    axis(g.held(b'I'), g.held(b'K')),
                    axis(g.held(b'U'), g.held(b'O')),
                ]
            } else {
                [0; 3]
            },
            throttle: axis(
                !self.translation_keys && g.held(b'I') || throttle_up,
                !self.translation_keys && g.held(b'K') || throttle_down,
            ),
        };
        let toggle =
            g.hit(b'6') || self.view == View::Pilot && self.hud.fine_clicked(g, &self.run.sim);
        if toggle {
            self.hud.fine = !self.hud.fine;
        }
        let steering = input.pitch != 0 || input.yaw != 0 || input.analog != [0; 2];
        if input != self.sticks
            || toggle && steering
            || self
                .network
                .as_deref()
                .is_some_and(network_flight::Network::resample_axes)
        {
            self.sticks = input;
            self.command(Command::Sticks(input));
        }
        if self.paused() || self.run.sim.status == Status::Crashed {
            return;
        }
        if jettison && g.hit(b'J') && self.run.sim.has_fairing() {
            self.command(Command::Jettison);
        }
        if g.hit(b'1')
            && matches!(self.run.sim.status, Status::Flying | Status::Landed)
            && self.run.sim.has_rcs()
        {
            self.slide_program();
        }
        if self.translation_keys {
            if g.hit(b'R') {
                self.command(Command::Rcs);
            }
            if g.hit(b'Y') {
                self.command(Command::Priority);
            }
        }
        for (key, command) in [
            (b'G', Command::Gear),
            (b'T', Command::Sas),
            (b'X', Command::Throttle(0.)),
            (b'Z', Command::Throttle(1.)),
        ] {
            if g.hit(key) {
                self.command(command);
            }
        }
        if space {
            self.space()
        }
    }

    fn suit_area(g: &Canvas) -> Rect {
        rect(0., 45., g.w, g.h - 175.)
    }

    // Sample changes against the last command sent, not the last published
    // physics frame. The worker can publish less often than the display.
    fn set_suit_input(&mut self, sticks: Vec3, pace: Pace) {
        if self.replaying {
            return;
        }
        if self.suit_pace != pace {
            self.suit_pace = pace;
            self.command(Command::SuitPace(pace));
        }
        if (self.suit_sticks - sticks).len() > 1e-10 {
            self.suit_sticks = sticks;
            self.command(Command::SuitSticks(sticks));
        }
    }

    fn suit_keys(g: &Canvas, motion: Motion) -> (Vec3, Pace) {
        let axis = |positive: bool, negative: bool| f64::from(positive) - f64::from(negative);
        let shift = g.i.keys[platform::SHIFT] != 0;
        let ctrl = g.i.keys[platform::CONTROL] != 0;
        let x = axis(g.held(b'D'), g.held(b'A'));
        let z = axis(g.held(b'W'), g.held(b'S'));
        let mut pace = Pace::Trot;
        let raw = match motion {
            Motion::Jetpack | Motion::Falling => Vec3::new(x, axis(shift, ctrl), z),
            Motion::Climbing => Vec3::Y * axis(shift || g.held(b'W'), ctrl || g.held(b'S')),
            Motion::Walking | Motion::AccessArm | Motion::Gripping => {
                let moving = x != 0. || z != 0.;
                if moving {
                    if g.i.keys[platform::ALT] != 0 {
                        pace = Pace::Walk;
                    } else if shift {
                        pace = Pace::Gallop;
                    }
                }
                // A sprint past the ladder must not latch onto it.
                let ladder = if motion == Motion::Gripping {
                    0.
                } else {
                    axis(shift && !moving, ctrl)
                };
                Vec3::new(x, ladder, z)
            }
        };
        (raw, pace)
    }

    fn suit_controls(&mut self, g: &Canvas) -> bool {
        self.suit_axes = None;
        let Some(eva) = self.run.sim.eva() else {
            self.suit_sticks = Vec3::ZERO;
            self.suit_pace = Pace::Trot;
            self.suit_gripped = false;
            return false;
        };
        if self.menu || self.free_cam.enabled() {
            self.set_suit_input(Vec3::ZERO, Pace::Trot);
            return false;
        }
        let gripped = eva.motion == Motion::Gripping;
        if gripped && !self.suit_gripped {
            self.camera.center_grip();
        }
        self.suit_gripped = gripped;
        self.sticks = Default::default();
        self.shift = Shift::default();
        let pilot_view = self.view == View::Pilot;
        if pilot_view {
            let cycle = g.hit(b'V') || g.clicked(instruments::camera_key(g.w));
            self.camera.update(g, cycle, self.flight_control_pressed(g));
        }
        let (raw, pace) = if self.paused()
            || self.replaying
            || self.run.sim.blacked_out()
            || self.run.sim.eva_lost()
        {
            (Vec3::ZERO, Pace::Trot)
        } else {
            Self::suit_keys(g, eva.motion)
        };
        let f = &self.run.sim;
        if f.under_canopy() {
            // Steering lines move relative to the pilot even when the
            // camera orbits. Neither modifier fires the pack in the harness.
            self.set_suit_input(Vec3::new(raw.x, 0., raw.z), pace);
            return pilot_view;
        }
        if raw != Vec3::ZERO || !pilot_view {
            let dt = if pilot_view {
                f64::from(g.i.dt.clamp(0., 0.1))
            } else {
                0.
            };
            self.suit_axes = self.camera.suit_axes(Self::suit_area(g), f, dt);
        }
        let sticks = self
            .suit_axes
            .map_or(Vec3::ZERO, |axes| axes.hatch_sticks(f, raw));
        self.set_suit_input(sticks, pace);
        pilot_view
    }

    pub fn draw(
        &mut self,
        g: &mut Canvas,
        time: f32,
        frame_stats: &mut Option<FrameStats>,
        clouds: &mut CloudQuality,
    ) -> Action {
        self.refresh(frame_stats.as_mut());
        let playing = self.slow.active();
        if playing && !self.can_play_slow(g) {
            self.slow.stop();
        }
        if !self.run.paused {
            self.hide_flashes = false;
        }
        if let Some(action) = self.connecting(g) {
            return action;
        }
        self.keys(g);
        self.sync_touch();
        if self.view != View::Pilot || self.free_cam.enabled() || self.run.sim.eva().is_some() {
            self.hud.hide_inspection();
        }
        // A click on Close or Cancel must reach the menu the pilot
        // actually saw, even if the worker just finished a replacement.
        if !g.i.pressed || self.files.notice != crate::checkpoint_jobs::Notice::Loading {
            self.poll_files();
        }
        self.pilot_files(g.i);
        g.f.model.pilot_skin = self.pilot_skin;
        let moved_suit_camera = self.suit_controls(g);
        // A click can cancel or edit the target. Let the controls handle it
        // before a high-warp frame could advance past the requested stop.
        if self.worker.is_none()
            && self.network.is_none()
            && !self.replaying
            && (self.free_cam.enabled()
                || !((g.i.pressed || g.i.right_pressed)
                    && matches!(self.run.warp(), Warp::ToNode(_))))
        {
            self.advance_with_stats(g.i.dt.clamp(0., 0.1) as f64, frame_stats.as_mut());
        }
        let viewport = rect(0., 0., g.w, g.h);
        if !self.run.sim.eva_lost() {
            self.loss = None;
        } else if !self.menu {
            self.draw_loss(g, viewport, time);
            return Action::Stay;
        }
        let terrain_view = if self.free_cam.enabled() {
            spatial::PilotTerrain::Flight
        } else {
            self.inspection_terrain(g)
        };
        let group = self.run.sim.display_group();
        self.effects.begin(
            &self.run,
            self.menu || !self.free_cam.enabled() && self.view == View::Map,
            g.i.dt,
        );
        if self.free_cam.enabled() {
            self.free_cam.draw(
                g,
                Some(&self.run.sim),
                true,
                self.menu,
                Some(&mut self.effects),
            );
            return if self.menu {
                self.flight_menu(g, frame_stats, clouds)
            } else {
                Action::Stay
            };
        }
        // While the menu owns input the camera and map cannot receive
        // clicks through it. Keep the previous view and pause state.
        if self.menu {
            g.scene(1, viewport, time);
            let mut preview = self.camera.clone();
            let (_, observer) =
                spatial::pilot_scene(g, viewport, &mut preview, group, &self.run.sim);
            // A restored flight can open directly on its pause screen.
            if !self.free_cam.available() {
                let pose = observer.pilot_pose(&self.run.sim);
                self.free_cam.remember(
                    g,
                    pose,
                    preview.distance * f64::from(g.h) / pose.focal,
                    self.run.sim.time,
                    false,
                );
            }
            self.effects.draw(g, &observer, &self.run.sim);
            return self.flight_menu(g, frame_stats, clouds);
        }
        let pointer = (g.mx, g.my);
        match self.view {
            View::Pilot => {
                g.scene(1, viewport, time);
                self.chart.dismiss_node_controls();
                let area = if self.run.sim.eva().is_some() {
                    Self::suit_area(g)
                } else {
                    rect(0., 77., g.w, g.h - 330.)
                };
                let cycle = g.hit(b'V') || g.clicked(instruments::camera_key(g.w));
                let inspect = !self.hud.help
                    && self.run.sim.eva().is_none()
                    && self.camera.mode != spatial::Follow::Cabin;
                let captured = inspect && self.hud.parts.captures(g);
                let blocked = self.over_flight_controls(g)
                    || g.over(rect(g.w * 0.5 - 170., 0., 340., 110.))
                    || self.run.sim.target_sample().is_some()
                        && g.over(rect(g.w * 0.5 - 170., 80., 340., 90.))
                    || self.run.sim.status == Status::Flying && g.over(rect(0., 100., 257., 190.));
                if captured {
                    (g.mx, g.my) = (-1., -1.);
                }
                if !moved_suit_camera {
                    self.camera.update(g, cycle, self.flight_control_pressed(g));
                }
                let sim = &self.run.sim;
                let mut prepare = || {
                    spatial::pilot_scene_with_terrain(
                        g,
                        area,
                        &mut self.camera,
                        group,
                        sim,
                        terrain_view,
                    )
                };
                let (projection, observer) = if sim.status == Status::Flying && !sim.grounded() {
                    self.chart.refresh_during(sim, true, prepare)
                } else {
                    prepare()
                };
                self.suit_axes = observer.suit_axes(sim);
                let pose = observer.pilot_pose(sim);
                self.free_cam.remember(
                    g,
                    pose,
                    self.camera.distance * f64::from(g.h) / pose.focal,
                    sim.time,
                    false,
                );
                self.effects.listen(&observer, sim);
                self.effects.draw(g, &observer, sim);
                if terrain_view.hides_flashes() {
                    g.f.hide_flashes();
                }
                if sim.eva().is_none() {
                    self.hud.draw_forces(g, &projection, group, sim);
                }
                if inspect && self.camera.mode != spatial::Follow::Cabin {
                    (g.mx, g.my) = pointer;
                    let enabled = !self.paused() && !sim.blacked_out() && sim.has_control();
                    let lan = self.network.is_some();
                    if let Some(cmd) =
                        self.hud
                            .parts
                            .draw(g, &projection, sim, blocked, enabled, lan)
                    {
                        self.command(cmd);
                    }
                    if captured {
                        (g.mx, g.my) = (-1., -1.);
                    }
                } else {
                    self.hud.parts.cancel_drag();
                }
            }
            View::Map => {
                g.scene(2, viewport, time);
                // The help card and the top of the dial can cover a
                // trajectory. Keep drags that started on the map active.
                let cursor = (g.mx, g.my);
                if (self.hud.help && g.over(instruments::HELP) || self.over_dial(g))
                    && (g.i.pressed || g.i.right_pressed || !g.i.down && !g.i.right_down)
                {
                    (g.mx, g.my) = (-1., -1.);
                }
                let roster = self
                    .network
                    .as_deref()
                    .and_then(network_flight::Network::roster)
                    .unwrap_or_else(|| Roster::local(self.origin.as_ref()));
                let action = self.chart.draw_fleet(
                    g,
                    &self.run.sim,
                    matches!(self.run.warp(), Warp::ToNode(_)),
                    roster,
                );
                if let Some((pose, span)) = self.chart.last_pose {
                    self.free_cam
                        .remember(g, pose, span, self.run.sim.time, true);
                }
                (g.mx, g.my) = cursor;
                self.map_action(action);
            }
        }
        if self.chart.selected_node().is_some() && g.clicked(instruments::remove_maneuver(g.w, g.h))
        {
            self.chart.remove_selected_node(&self.run.sim);
            self.map_action(MapAction::Cancel);
        }
        // Compare with the last command, since live physics snapshots can
        // lag a frame. Send edits before processing the SAS button click.
        let f = &self.run.sim;
        let burn = self
            .chart
            .target()
            .map(|(_, dv)| dv)
            .filter(|dv| f.status == Status::Flying && !f.grounded() && dv.len() > 1e-6);
        if self.burn_vector != burn {
            self.burn_vector = burn;
            self.command(Command::ManeuverTarget(burn));
        }
        let action = self.draw_instruments(g);
        // Give toolbar navigation, Resume and manual steps priority. Never
        // charge the frame that enabled playback to the first interval.
        if playing && self.slow.active() {
            self.play_slow(g);
        }
        self.network_hud(g);
        self.sync_touch();
        self.touch.paint(g);
        (g.mx, g.my) = pointer;
        action
    }
}

#[cfg(test)]
fn press_warp(mission: &mut Mission, key: u8, option: bool) {
    let mut input = platform::test_input();
    input.hits[key as usize] = 1;
    input.hits[platform::OPTION_PERIOD] = u8::from(option);
    mission.keys(&Canvas::new(&mut platform::Frame::default(), &input));
}

#[cfg(test)]
fn warp_fixture() -> Mission {
    let pod = astral_explorers::craft::Craft::decode("KSP7 0 AaBaDa").unwrap();
    let start = Start::Orbit(astral_explorers::flight::Body::Earth);
    Mission::from_run(start.run(&pod).unwrap())
}

#[test]
fn astronaut_ground_modifiers_release_on_pause_focus_loss_and_suspend() {
    let craft = astral_explorers::craft::Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut m = Mission::from_run(Start::Boarding.run(&craft).unwrap());
    let mut frame = platform::Frame::default();
    let mut controls = |m: &mut Mission, keys: &[usize]| {
        let mut input = platform::test_input();
        for &key in keys {
            input.keys[key] = 1;
        }
        m.suit_controls(&Canvas::new(&mut frame, &input));
        m.run.suit_pace()
    };
    let forward = b'W' as usize;
    let sprint = [platform::SHIFT, forward];
    assert_eq!(controls(&mut m, &[forward]), Pace::Trot);
    let heading = m.suit_sticks;
    assert!((heading.len() - 1.).abs() < 1e-10 && heading.y == 0.);
    assert_eq!(controls(&mut m, &[platform::ALT, forward]), Pace::Walk);
    assert_eq!(controls(&mut m, &sprint), Pace::Gallop);
    assert_eq!(m.suit_sticks, heading);
    m.advance(1. / 60.);
    m.toggle_pause();
    assert_eq!(controls(&mut m, &sprint), Pace::Trot);
    assert_eq!(m.run.sim.eva().unwrap().pace, Pace::Gallop);
    assert_eq!(m.suit_sticks, Vec3::ZERO);
    m.toggle_pause();
    assert_eq!(controls(&mut m, &sprint), Pace::Gallop);
    m.release_controls();
    assert_eq!(m.run.suit_pace(), Pace::Trot);
    assert_eq!(m.suit_sticks, Vec3::ZERO);
    assert_eq!(controls(&mut m, &sprint), Pace::Gallop);
    m.set_menu(true);
    assert_eq!(m.run.suit_pace(), Pace::Trot);
    m.set_menu(false);
    assert_eq!(controls(&mut m, &[platform::SHIFT]), Pace::Trot);
    assert_eq!(m.suit_sticks, Vec3::Y);
    let mut replay = (*m.run).clone();
    replay.command(Command::SuitPace(Pace::Walk));
    m.publish_replay(&replay);
    assert_eq!(controls(&mut m, &sprint), Pace::Walk);
}

#[test]
fn astronaut_chute_uses_independent_lines_and_ignores_jetpack_controls() {
    let craft = astral_explorers::craft::Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut m = Mission::from_run(Start::Splash.run(&craft).unwrap());
    let f = &mut m.run.sim;
    f.pos = f.up() * (astral_explorers::flight::EARTH_RADIUS + 600.);
    f.vel = f.body.surface_velocity(f.pos) - f.up() * 18.;
    m.command(Command::Eva);
    m.command(Command::SuitChute);
    m.advance(0.5);
    assert!(m.run.sim.under_canopy());
    let mut frame = platform::Frame::default();
    for (turn, pitch, modifier, expected) in [
        (b'D', b'W', platform::SHIFT, Vec3::new(1., 0., 1.)),
        (b'A', b'S', platform::CONTROL, Vec3::new(-1., 0., -1.)),
    ] {
        let mut input = platform::test_input();
        input.keys[turn as usize] = 1;
        input.keys[pitch as usize] = 1;
        input.keys[modifier] = 1;
        input.hits[b' ' as usize] = 1;
        let g = Canvas::new(&mut frame, &input);
        m.keys(&g);
        m.suit_controls(&g);
        assert_eq!(m.suit_sticks, expected);
        m.advance(1. / 60.);
        assert_eq!(m.run.sim.eva().unwrap().thrust, Vec3::ZERO);
    }
}

#[test]
fn astronaut_ladder_grip_and_jetpack_have_distinct_vertical_controls() {
    let mut frame = platform::Frame::default();
    let mut sample = |motion, key: usize| {
        let mut input = platform::test_input();
        input.keys[key] = 1;
        Mission::suit_keys(&Canvas::new(&mut frame, &input), motion)
    };
    for (key, direction) in [(b'W', 1.), (b'S', -1.)] {
        let key = key as usize;
        assert_eq!(
            sample(Motion::Climbing, key),
            (Vec3::Y * direction, Pace::Trot)
        );
        assert_eq!(
            sample(Motion::Gripping, key),
            (Vec3::Z * direction, Pace::Trot)
        );
        assert_eq!(
            sample(Motion::Falling, key),
            (Vec3::Z * direction, Pace::Trot)
        );
    }
    for (key, direction) in [(platform::SHIFT, 1.), (platform::CONTROL, -1.)] {
        assert_eq!(
            sample(Motion::Climbing, key),
            (Vec3::Y * direction, Pace::Trot)
        );
        assert_eq!(
            sample(Motion::Jetpack, key),
            (Vec3::Y * direction, Pace::Trot)
        );
        assert_eq!(
            sample(Motion::Falling, key),
            (Vec3::Y * direction, Pace::Trot)
        );
        assert_eq!(sample(Motion::Gripping, key), (Vec3::ZERO, Pace::Trot));
    }
    for (key, pace) in [(platform::ALT, Pace::Walk), (platform::SHIFT, Pace::Gallop)] {
        let mut input = platform::test_input();
        input.keys[key] = 1;
        input.keys[b'W' as usize] = 1;
        let g = Canvas::new(&mut frame, &input);
        for motion in [Motion::Walking, Motion::Gripping] {
            assert_eq!(Mission::suit_keys(&g, motion), (Vec3::Z, pace));
        }
    }
}

#[test]
fn fine_steering_rescales_held_keys_without_overwriting_the_touch_stick() {
    let combined = Sticks {
        pitch: -1,
        yaw: 1,
        analog: [22, 63],
        roll: -1,
        throttle: 1,
        translation: [0, 1, 0],
    };
    assert_eq!(
        combined.fine_steering(),
        Sticks {
            pitch: 0,
            yaw: 0,
            analog: [16, -8],
            ..combined
        }
    );
    let mut m = warp_fixture();
    let mut reference = warp_fixture();
    m.run.sim.set_sas(false);
    reference.run.sim.set_sas(false);
    let mut input = platform::test_input();
    let mut frame = platform::Frame::default();
    input.keys[b'W' as usize] = 1;
    input.keys[b'D' as usize] = 1;
    for (toggle, fine) in [(false, false), (true, true), (false, true), (true, false)] {
        input.hits[b'6' as usize] = u8::from(toggle);
        m.keys(&Canvas::new(&mut frame, &input));
        m.sync_touch();
        assert_eq!(m.hud.fine, fine);
        let sticks = if fine {
            Sticks {
                analog: [16, -16],
                ..Default::default()
            }
        } else {
            Sticks {
                yaw: 1,
                pitch: -1,
                ..Default::default()
            }
        };
        reference.run.command(Command::Sticks(sticks));
        m.advance(0.25);
        reference.advance(0.25);
        assert_ne!(m.run.sim.angular_velocity(), Vec3::ZERO);
        assert_eq!(
            m.run.sim.angular_velocity(),
            reference.run.sim.angular_velocity()
        );
    }
    m.release_controls();
    assert_eq!(m.sticks, Sticks::default());
}

#[test]
fn t30_pilot_and_chart_agree_at_the_same_instant_on_both_bodies() {
    use astral_explorers::flight::Body;
    let vector =
        |s: &platform::Scene, i: usize| Vec3::new(s[i] as f64, s[i + 1] as f64, s[i + 2] as f64);
    let mut game = crate::Game {
        editor: Editor::lunar(),
        ..Default::default()
    };
    game.launch();
    game.mission().run.sim.launch();
    let mut frame = platform::Frame::default();
    let mut input = platform::test_input();
    [input.width, input.height] = [1728., 1117.];
    input.dt = 0.;
    for (time, body) in [
        (45.25, Body::Earth),
        (540.375, Body::Earth),
        (442_000.625, Body::Moon),
        (460_000.75, Body::Moon),
    ] {
        let f = &mut game.mission().run.sim;
        f.step_to(time);
        assert_eq!((f.time, f.body, f.status), (time, body, Status::Flying));
        let mut reference = f.clone();
        let local = reference.pos - body.position(time);
        let mut draw = |game: &mut crate::Game, key: u8| {
            input.hits.fill(0);
            input.hits[key as usize] = 1;
            frame.vertices.clear();
            game.render(&input, &mut frame);
            let s = frame.scene;
            if s[2] == 2. {
                // The marker's filled disc is a fan at the tracked center.
                // Check the vertices sent to the host as well as the 3D view.
                let x = s[16] * input.width / s[0];
                let y = s[17] * input.height / s[1];
                let spokes = frame
                    .vertices
                    .chunks_exact(3)
                    .filter(|t| (t[0].x - x).hypot(t[0].y - y) < 0.001);
                assert!(spokes.count() >= 12, "ship marker missing at T+{time}");
            }
            s
        };
        let pilot = draw(&mut game, b'V');
        assert_eq!(pilot[2], 1.);
        // Recover the craft center from the pilot's local vertical and
        // radius. Do not reuse the reference transform of either camera.
        let displayed = vector(&pilot, 46) * (pilot[8] as f64 + pilot[9] as f64);
        let error = (displayed - local).len();
        let ulp = f64::from(f32::EPSILON) * local.len();
        assert!(error < 0.5 * ulp, "T+{time} pilot error {error} m");
        game.mission().chart.camera.set_view(71., 38., 12.);
        let map = draw(&mut game, b'M');
        assert_eq!(map[2], 2.);
        // In craft focus the ship marker sits on the optical axis. Project
        // the pilot position using the map's actual Metal uniforms.
        let origin = vector(&map, if body == Body::Earth { 8 } else { 12 });
        let view = |i| vector(&map, i).dot(displayed);
        let ship = origin + Vec3::new(view(19), view(22), view(25));
        assert!(ship.z > 0.);
        let px = ship.x.hypot(ship.y) * map[18] as f64 / ship.z * 3456. / map[0] as f64;
        assert!(px < 0.01, "T+{time} map error {px} pixels");
        eprintln!("T+{time} {body:?} center error {error:.5} m, map error {px:.6} px");
        assert_eq!(draw(&mut game, b'M')[2], 1.);
        let _ = draw(&mut game, b'C');
        let sim = &mut game.mission().run.sim;
        let check = |sim: &Flight, reference: &Flight| {
            assert_eq!((sim.time, sim.body), (reference.time, reference.body));
            assert_eq!((sim.pos, sim.vel), (reference.pos, reference.vel));
            assert_eq!(sim.coast_epoch(), reference.coast_epoch());
            assert_eq!(sim.mass(), reference.mass());
            assert_eq!(sim.direction(), reference.direction());
            assert_eq!(sim.angular_velocity(), reference.angular_velocity());
        };
        check(sim, &reference);
        sim.step(1. / 60.);
        reference.step(1. / 60.);
        check(sim, &reference);
    }
}

#[test]
fn camera_keys_do_not_steer_throttle_or_cancel_warp_in_either_view() {
    let mut m = warp_fixture();
    m.map_action(MapAction::Warp(m.run.sim.time + 60.));
    let mut frame = platform::Frame::default();
    let mut input = platform::test_input();
    let mut keys = |m: &mut Mission, held: usize, edge: Option<u8>| {
        input.keys.fill(0);
        if held != 0 {
            input.keys[held] = 1;
        }
        input.hits.fill(0);
        if let Some(k) = edge {
            input.hits[k as usize] = 1;
            input.hits[platform::SHIFT_TAB] = u8::from(k == b'\t');
        }
        m.keys(&Canvas::new(&mut frame, &input));
        m.sticks
    };
    assert_eq!(keys(&mut m, platform::UP, Some(b'M')), Sticks::default());
    for arrow in [platform::LEFT, platform::RIGHT, platform::DOWN] {
        assert_eq!(keys(&mut m, arrow, None), Sticks::default());
    }
    // Shift precedes Tab by a few frames and outlives it.
    for i in 0..24 {
        let tab = (i == 5).then_some(b'\t');
        assert_eq!(keys(&mut m, platform::SHIFT, tab), Sticks::default());
    }
    keys(&mut m, 0, None);
    for key in [b'=', b'+', b'-', b'`'] {
        keys(&mut m, platform::SHIFT, None);
        keys(&mut m, platform::SHIFT, Some(key));
        keys(&mut m, 0, None);
    }
    assert!(matches!(m.run.warp(), Warp::ToNode(_)));
    assert_eq!(m.run.sim.throttle, 0.);
    assert_eq!(keys(&mut m, platform::RIGHT, Some(b'M')), Sticks::default());
    for arrow in [platform::LEFT, platform::UP, platform::DOWN] {
        assert_eq!(keys(&mut m, arrow, None), Sticks::default());
    }
    for key in [b'=', b'+', b'-', b'`'] {
        keys(&mut m, platform::SHIFT, None);
        keys(&mut m, platform::SHIFT, Some(key));
        keys(&mut m, 0, None);
    }
    assert!(matches!(m.run.warp(), Warp::ToNode(_)));
    assert_eq!(m.run.sim.throttle, 0.);
    for _ in 0..12 {
        keys(&mut m, platform::SHIFT, None);
    }
    assert_eq!(m.sticks.throttle, 1);
    assert_eq!(keys(&mut m, 0, None), Sticks::default());
    assert_eq!(keys(&mut m, b'D' as usize, None).yaw, 1);
    assert_eq!(keys(&mut m, b'A' as usize, None).yaw, -1);
}

#[test]
fn fairing_shortcut_consumes_shift_and_the_lateral_translation_key() {
    let craft =
        astral_explorers::craft::Craft::decode(include_str!("../examples/payload-fairing.craft"))
            .unwrap();
    let start = Start::Orbit(astral_explorers::flight::Body::Earth);
    let mut mission = Mission::from_run(start.run(&craft).unwrap());
    mission.translation_keys = true;
    let mut frame = platform::Frame::default();
    for tick in 0..12 {
        let mut input = platform::test_input();
        input.keys[platform::SHIFT] = u8::from(tick < 10);
        input.hits[platform::SHIFT] = u8::from(tick == 0);
        input.keys[b'J' as usize] = u8::from((2..=5).contains(&tick));
        input.hits[b'J' as usize] = u8::from(tick == 2);
        mission.keys(&Canvas::new(&mut frame, &input));
        mission.advance(1. / 60.);
        assert_eq!(mission.run.sim.has_fairing(), tick < 2);
        assert_eq!(mission.sticks, Sticks::default());
        assert_eq!(mission.run.sim.throttle, 0.);
    }
    // Once the shortcut has been released, a bare rocket can use J
    // and Shift simultaneously for translation and throttle again.
    let mut input = platform::test_input();
    input.keys[platform::SHIFT] = 1;
    input.keys[b'J' as usize] = 1;
    input.hits[b'J' as usize] = 1;
    mission.keys(&Canvas::new(&mut frame, &input));
    assert_eq!(mission.sticks.translation, [-1, 0, 0]);
}

#[test]
fn map_throttle_taps_and_holds_change_engine_power_without_changing_view() {
    let mut m = warp_fixture();
    m.toggle_view();
    let mut frame = platform::Frame::default();
    let mut step = |m: &mut Mission, up: bool, down: bool, hit: Option<usize>| {
        let mut input = platform::test_input();
        input.keys[platform::SHIFT] = up.into();
        input.keys[platform::CONTROL] = down.into();
        if let Some(key) = hit {
            input.hits[key] = 1;
        }
        m.keys(&Canvas::new(&mut frame, &input));
        m.advance(1. / 60.);
        assert!(m.view == View::Map);
        m.run.sim.throttle
    };
    // A short trim must survive the window for Shift+Tab.
    for _ in 0..3 {
        step(&mut m, true, false, None);
    }
    let up = step(&mut m, false, false, None);
    assert!((up - 0.0315).abs() < 1e-6, "short Shift press gave {up}");
    for _ in 0..3 {
        step(&mut m, false, true, None);
    }
    assert!(step(&mut m, false, false, None) < 1e-6);

    // The native host can report a complete tap between two draws.
    assert!(step(&mut m, false, false, Some(platform::SHIFT)) > 0.);
    assert!(step(&mut m, false, false, Some(platform::CONTROL)) < 1e-6);
    for _ in 0..30 {
        step(&mut m, true, false, None);
    }
    let power = step(&mut m, false, false, None);
    assert!((power - 0.315).abs() < 1e-6, "held Shift gave {power}");
    assert!(m.run.sim.under_thrust());
    assert_eq!(step(&mut m, true, true, None), power);
    assert_eq!(step(&mut m, false, false, None), power);
    assert!(step(&mut m, false, true, None) < power);
    let hold = step(&mut m, false, false, None);
    assert_eq!(step(&mut m, false, false, None), hold);
    assert_eq!(m.sticks, Sticks::default());

    // A pending tap must not fire after cutoff, pause, or focus loss.
    step(&mut m, true, false, None);
    step(&mut m, true, false, Some(b'X' as usize));
    assert_eq!(step(&mut m, false, false, None), 0.);
    step(&mut m, true, false, None);
    m.toggle_pause();
    m.toggle_pause();
    assert_eq!(step(&mut m, false, false, None), 0.);
    step(&mut m, true, false, None);
    m.release_controls();
    assert_eq!(step(&mut m, false, false, None), 0.);
}

#[test]
fn reopening_map_preserves_focus_and_camera_pose() {
    let mut m = Mission::new(&Editor::default()).unwrap();
    m.toggle_view();
    m.chart.focus_body(astral_explorers::flight::Body::Moon);
    m.chart.camera.set_view(22., 81., 3.);
    let pose = |m: &Mission| {
        let mut bytes = crate::view_bytes::Output::default();
        m.chart.save_pose(&mut bytes);
        bytes.0
    };
    let before = pose(&m);
    m.toggle_view();
    m.toggle_view();
    assert_eq!(pose(&m), before);
}

#[test]
fn flight_pitch_keys_move_the_nose_up_and_down() {
    for (key, sign) in [(b'S', 1.), (b'W', -1.)] {
        let mut m = Mission::new(&Editor::default()).unwrap();
        m.run.sim.orbit_test();
        // The solids ignite in orbit but only Atlas can vector its thrust.
        m.run.sim.set_throttle(1.);
        let up = m.run.sim.right().cross(m.run.sim.direction());
        let mut input = platform::test_input();
        input.keys[key as usize] = 1;
        m.keys(&Canvas::new(&mut platform::Frame::default(), &input));
        m.advance(0.125);
        assert!(m.run.sim.direction().dot(up) * sign > 1e-5);

        input.keys[b'W' as usize] = 1;
        input.keys[b'S' as usize] = 1;
        m.keys(&Canvas::new(&mut platform::Frame::default(), &input));
        assert_eq!(m.sticks.pitch, 0);
    }
}

#[test]
fn orbit_test_from_the_bay_keeps_the_edited_vehicle_and_pilot_controls() {
    use astral_explorers::flight::EARTH_RADIUS;
    let mut game = crate::Game {
        ui_scale: crate::ui_scale::UiScale::MAX,
        ..Default::default()
    };
    let original = game.editor.craft.encode();
    let mut frame = platform::Frame::default();
    let mut input = platform::test_input();
    let click = |frame: &platform::Frame, label: &str| {
        let text = frame.texts[..frame.active_labels]
            .iter()
            .find(|t| t.text == label)
            .unwrap();
        platform::Input {
            mx: text.x + platform::measure(label, text.size, text.font) * 0.5,
            my: text.y + text.size * 0.5,
            pressed: true,
            ..platform::test_input()
        }
    };
    game.render(&input, &mut frame);
    for label in ["Load", "Examples"] {
        game.render(&click(&frame, label), &mut frame);
        game.render(&input, &mut frame);
    }
    input.text_edits[..11].copy_from_slice(b"Mercury RCS");
    input.hits[13] = 1;
    game.render(&input, &mut frame);
    assert_eq!(game.editor.craft.count(), 19);
    for key in [b'Z', b'Y'] {
        input = platform::test_input();
        input.hits[key as usize] = 1;
        game.render(&input, &mut frame);
        assert_eq!(game.editor.craft.encode() == original, key == b'Z');
    }
    game.render(&click(&frame, "Debug"), &mut frame);
    game.render(&platform::test_input(), &mut frame);
    game.render(&click(&frame, "Earth orbit    I"), &mut frame);
    let m = game.mission();
    m.advance(0.125);
    let sim = &m.run.sim;
    assert!(sim.rcs() && !sim.under_thrust());
    assert_eq!(sim.coast_epoch(), Some(0.));
    assert!((sim.pos.len() - EARTH_RADIUS - 180_000.).abs() < 1e-6);
    assert!(sim.vel.x > 2240.);
    input = platform::test_input();
    input.keys[b'L' as usize] = 1;
    game.render(&input, &mut frame);
    let sim = &game.mission().run.sim;
    let allocation = sim.rcs_allocation().unwrap();
    let output = (3..19).map(|i| sim.engine_output(i)).sum::<f64>();
    assert!(allocation.achieved.force.x > 500.);
    assert!(allocation.achieved.torque.len() < 0.01);
    assert!((allocation.flow - output / (289. * astral_explorers::flight::G0)).abs() < 1e-8);
    assert_eq!(sim.engine_output(2), 0.);
    assert!(
        frame
            .effects
            .iter()
            .any(|e| e.kind == astral_explorers::render::Effect::EXHAUST)
    );
    assert!(
        frame.texts[..frame.active_labels]
            .iter()
            .any(|t| t.text == "JET LIMIT")
    );
}

#[test]
fn rover_runway_keys_preserve_idle_throttle_and_brake_on_release() {
    let mut editor = Editor::default();
    editor.replace(
        astral_explorers::craft::Craft::decode(include_str!("../examples/survey-rover.craft"))
            .unwrap(),
    );
    let mut m = Mission::depart(&editor, Departure::Runway, false).unwrap();
    let mut frame = platform::Frame::default();
    for (keys, target) in [("I", [0, 1]), ("KJ", [-1, -1]), ("L", [1, 0]), ("", [0, 0])] {
        let mut input = platform::test_input();
        for key in keys.bytes() {
            input.keys[key as usize] = 1;
        }
        m.keys(&Canvas::new(&mut frame, &input));
        m.advance(0.1);
        assert_eq!(m.run.sim.wheel_drive_input(), target);
        assert_eq!(m.run.sim.throttle, 0.);
        assert_eq!(
            m.run.sim.translation(),
            astral_explorers::flight::Vec3::ZERO
        );
    }
}

#[test]
fn rcs_flight_deck_releases_keys_and_never_maps_a_held_jet_to_throttle() {
    use astral_explorers::{
        control::Priority,
        craft::{Craft, EngineRole},
        flight::{EARTH_RADIUS, Vec3},
    };
    let mut game = crate::Game::default();
    let mut craft = Craft::decode("KSP7 0 AaEaBaDa").unwrap();
    let mut engine = craft.config(3).unwrap();
    engine.role = EngineRole::Reaction;
    craft.set_config(3, engine).unwrap();
    game.editor.report = craft.check();
    game.editor.craft = craft;
    game.launch();
    let m = game.mission();
    m.space();
    m.run.sim.set_throttle(0.);
    m.run.sim.pos = Vec3::Y * (EARTH_RADIUS + 180_000.);
    m.run.sim.vel = Vec3::X * 2246.;
    m.advance(0.2);
    m.map_action(MapAction::Warp(60.));
    assert!(matches!(m.run.warp(), Warp::ToNode(_)));
    let mut frame = platform::Frame::default();
    let mut input = platform::test_input();
    input.hits[b'R' as usize] = 1;
    input.keys[b'L' as usize] = 1;
    game.render(&input, &mut frame);
    let m = game.mission();
    assert!(m.run.sim.rcs() && !m.menu);
    assert_eq!(m.run.warp(), Warp::REALTIME);
    assert!(
        frame.texts[..frame.active_labels]
            .iter()
            .any(|t| t.text == "JET LIMIT")
    );
    input.hits.fill(0);
    input.hits[b'Y' as usize] = 1;
    input.keys.fill(0);
    input.keys[b'I' as usize] = 1;
    game.render(&input, &mut frame);
    assert_eq!(game.mission().run.sim.rcs_priority(), Priority::Translation);
    assert!(game.mission().run.sim.engine_output(3) > 0.);
    assert!(
        frame
            .effects
            .iter()
            .any(|e| e.kind == astral_explorers::render::Effect::EXHAUST)
    );
    input.hits.fill(0);
    input.keys.fill(0);
    input.focus_lost = true;
    game.render(&input, &mut frame);
    let m = game.mission();
    m.advance(0.05);
    assert!(!m.run.sim.under_thrust());
    assert_eq!(m.run.sim.translation(), Vec3::ZERO);
    m.map_action(MapAction::Warp(60.));
    assert!(!m.run.sim.rcs());
    m.map_action(MapAction::Cancel);
    input.focus_lost = false;
    input.hits[b'R' as usize] = 1;
    input.keys[b'I' as usize] = 1;
    game.render(&input, &mut frame);
    game.mission().space();
    input.hits.fill(0);
    game.render(&input, &mut frame);
    assert!(!game.mission().run.sim.has_rcs());
    assert_eq!(game.mission().sticks.throttle, 0);
    assert_eq!(game.mission().run.sim.throttle, 0.);
}

#[cfg(test)]
mod burn_warp;

#[cfg(test)]
#[path = "warp_controls.rs"]
mod warp_controls;

#[test]
fn warp_keys_follow_atmosphere_and_option_with_distinct_ladders() {
    use astral_explorers::flight::{ATMOSPHERE, EARTH_G, EARTH_RADIUS, Vec3};

    // Start with one ship so detached stages cannot interrupt the warp.
    let pod = astral_explorers::craft::Craft::decode("KSP7 0 AaBaDa").unwrap();
    let start = Start::Orbit(astral_explorers::flight::Body::Earth);
    let mut mission = Mission::from_run(start.run(&pod).unwrap());
    // Invalidate the parking coast before prescribing a new orbit.
    mission.run.sim.set_throttle(1.);
    mission.run.sim.step(1. / 60.);
    mission.run.sim.set_throttle(0.);
    mission.run.sim.pos = Vec3::Y * (EARTH_RADIUS + ATMOSPHERE - 10.);
    for rate in [2., 4., 8., 16., 16.] {
        press_warp(&mut mission, b'.', false);
        assert_eq!(mission.warp_rate(), rate);
    }
    let radius = EARTH_RADIUS + 21_210_000.;
    mission.run.sim.pos = Vec3::Y * radius;
    mission.run.sim.vel = Vec3::X * (EARTH_G * EARTH_RADIUS.powi(2) / radius).sqrt();
    for rate in [
        5., 10., 50., 100., 1000., 10_000., 100_000., 1_000_000., 1_000_000.,
    ] {
        press_warp(&mut mission, b'.', false);
        assert_eq!(mission.warp_rate(), rate);
    }
    let start = mission.run.sim.time;
    mission.advance(1. / 60.);
    assert!((mission.run.sim.time - start - 1_000_000. / 60.).abs() < 1e-9);
    for view in [View::Pilot, View::Map] {
        mission.view = view;
        press_warp(&mut mission, b',', false);
        assert_eq!(mission.warp_rate(), 100_000.);
        warp_controls::click_ladder(&mut mission);
    }
    // Click Warp to Node for a target more than one maximum tick away.
    let stop = mission.run.sim.time + 20_000.123;
    mission.chart.add_node(astral_explorers::flight::Maneuver {
        time: stop,
        prograde: 2.,
        ..Default::default()
    });
    let click = platform::Input {
        mx: 87.,
        my: 458.,
        pressed: true,
        dt: 0.,
        ..platform::test_input()
    };
    let mut frame = platform::Frame::default();
    let mut g = Canvas::new(&mut frame, &click);
    mission.draw(&mut g, 0., &mut None, &mut Default::default());
    assert_eq!(mission.run.warp(), Warp::ToNode(stop));
    assert_eq!(mission.warp_rate(), 1_000_000.);
    mission.advance(1. / 60.);
    assert!(mission.run.sim.time < stop);
    mission.advance(0.1);
    assert_eq!(mission.run.sim.time, stop);
    assert_eq!(mission.run.warp(), Warp::AtNode);
    mission.space();
    for rate in [2., 4., 8., 16.] {
        press_warp(&mut mission, b'.', true);
        assert_eq!(mission.warp_rate(), rate);
    }
    for rate in [8., 4., 2., 1.] {
        press_warp(&mut mission, b',', false);
        assert_eq!(mission.warp_rate(), rate);
    }
    assert_eq!(mission.warp_selection(), (WarpMode::Time, 0));
}

#[test]
fn saturn_v_manual_burn_survives_booster_impact_on_the_map() {
    // The original failure was at tick 3410, without any new commands.
    assert!(saturn_v_map_burn(151..160, 1140, 1581, 3300..3420) > 0);
}

#[test]
fn saturn_v_manual_burn_survives_dense_skid_troughs_on_the_map() {
    // A later pitch and staging send debris across its own grooves.
    // Require more new cuts than control ticks over this part of the burn.
    let window = 3440..3533;
    let ticks = window.len();
    assert!(saturn_v_map_burn(166..176, 1163, 1655, window) > ticks);
}

#[cfg(test)]
fn saturn_v_map_burn(
    pitch: std::ops::Range<usize>,
    stage: usize,
    stability: usize,
    window: std::ops::Range<usize>,
) -> usize {
    use astral_explorers::flight::Hold;

    let mut mission = Mission::new(&Editor::lunar()).unwrap();
    mission.command(Command::Autopilot);
    mission.command(Command::Sas);
    mission.space();
    mission.select_warp(WarpMode::Physics, 3);
    // Pitch down (W) so the S-IC comes down on land during the S-II burn.
    // Commands are indexed by the number of completed control ticks.
    for tick in 0..window.start {
        if tick == pitch.start {
            mission.command(Command::Sticks(Sticks {
                pitch: -1,
                ..Default::default()
            }));
        } else if tick == pitch.end {
            mission.command(Command::Sticks(Sticks::default()));
            mission.command(Command::Hold(Hold::Prograde));
        } else if tick == stage {
            mission.space();
            mission.command(Command::Throttle(1.));
        } else if tick == stability {
            mission.command(Command::Hold(Hold::Stability));
        }
        mission.advance(1. / 60.);
    }
    let initial_revision = mission.run.sim.terrain().revision();
    mission.toggle_view();
    let mut game = crate::Game {
        screen: crate::Screen::Flight(Box::new(mission)),
        ..Default::default()
    };
    let mut frame = platform::Frame::default();
    let input = platform::test_input();
    let mut slowest = (std::time::Duration::ZERO, 0);
    for tick in window.start + 1..=window.end {
        frame.vertices.clear();
        let start = Instant::now();
        game.render(&input, &mut frame);
        slowest = slowest.max((start.elapsed(), tick));
        assert_eq!(frame.scene[2], 2.);
        let m = game.mission();
        let f = &m.run.sim;
        assert!(m.view == View::Map && m.warp_rate() == 8.);
        assert!(!f.autopilot && f.status == Status::Flying && f.under_thrust());
        assert_eq!(f.stages().len(), 3);
        assert!(
            (f.time - tick as f64 * 8. / 60.).abs() < 1e-8,
            "tick {tick}"
        );
        assert!(f.debris().iter().all(|d| d.time == f.time));
    }
    let f = &game.mission().run.sim;
    assert!(!f.debris().is_empty());
    let edits = f.terrain().revision() - initial_revision;
    eprintln!(
        "{edits} new cuts, slowest map tick {} took {:?}",
        slowest.1, slowest.0
    );
    edits
}

#[test]
fn warp_thrust_interlock_allows_powered_physics_warp() {
    let mut mission = warp_fixture();
    mission.run.sim.set_throttle(1.);
    assert!(mission.run.sim.under_thrust());
    press_warp(&mut mission, b'.', false);
    mission.select_warp(WarpMode::Time, 3);
    assert_eq!(mission.run.warp(), Warp::REALTIME);
    press_warp(&mut mission, b'.', true);
    assert_eq!(mission.warp_rate(), 2.);
    let start = mission.run.sim.time;
    let mass = mission.run.sim.mass();
    mission.advance(1. / 60.);
    assert!((mission.run.sim.time - start - 2. / 60.).abs() < 1e-10);
    assert!(mission.run.sim.mass() < mass);

    mission.run.sim.set_throttle(0.);
    press_warp(&mut mission, b'.', false);
    assert_eq!(mission.warp_rate(), 5.);
    mission.run.sim.set_throttle(1.);
    assert_eq!(mission.warp_rate(), 1.);
}

#[test]
fn warp_stops_time_warp_at_atmosphere_entry() {
    use astral_explorers::flight::{ATMOSPHERE, EARTH_RADIUS, Vec3};
    let mut mission = warp_fixture();
    // A finite burn invalidates the old coast before placing the entry fixture.
    mission.run.sim.set_throttle(1.);
    mission.run.sim.step(1. / 60.);
    mission.run.sim.set_throttle(0.);
    mission.run.sim.pos = Vec3::Y * (EARTH_RADIUS + ATMOSPHERE + 50.);
    mission.run.sim.vel = Vec3::Y * -500.;
    mission.select_warp(WarpMode::Time, 3);
    let start = mission.run.sim.time;
    mission.advance(1. / 60.);
    assert!((mission.run.sim.time - start - 0.1).abs() < 0.001);
    assert!(mission.run.sim.in_atmosphere());
    assert_eq!(mission.run.warp(), Warp::REALTIME);
    assert_eq!(mission.run.warp_stop(), Some(pilot::WarpStop::Atmosphere));
    press_warp(&mut mission, b'.', false);
    assert_eq!(mission.warp_selection(), (WarpMode::Physics, 1));
    assert_eq!(mission.run.warp_stop(), None);
}

#[test]
fn warp_blocks_time_warp_for_lit_solids_with_throttle_cut() {
    let mut mission = Mission::new(&Editor::default()).unwrap();
    mission.run.sim.launch();
    mission.run.sim.set_throttle(0.);
    mission.run.sim.pos =
        astral_explorers::flight::Vec3::Y * (astral_explorers::flight::EARTH_RADIUS + 180_000.);
    assert!(mission.run.sim.under_thrust());
    press_warp(&mut mission, b'.', false);
    assert_eq!(mission.run.warp(), Warp::REALTIME);
    mission.map_action(MapAction::Warp(100.));
    assert_eq!(mission.run.warp(), Warp::REALTIME);
    press_warp(&mut mission, b'.', true);
    assert_eq!(mission.warp_rate(), 2.);
}

#[test]
fn node_warp_holds_exact_epoch_and_discards_unused_ticks() {
    let mut mission = warp_fixture();
    let mass = mission.run.sim.mass();
    let stop = mission.run.sim.time + 75.123;
    mission.map_action(MapAction::Warp(stop));
    assert_eq!(mission.warp_rate(), 50.);
    mission.advance(0.023);
    assert!(mission.run.sim.time < stop);
    mission.map_action(MapAction::Cancel);
    assert_eq!(mission.run.warp_stop(), Some(pilot::WarpStop::Cancelled));
    let canceled = mission.run.sim.time;
    mission.advance(1. / 60.);
    assert!((mission.run.sim.time - canceled - 1. / 60.).abs() < 1e-10);
    mission.map_action(MapAction::Warp(stop));
    assert_eq!(mission.run.warp_stop(), None);
    mission.advance(0.018);
    mission.advance(0.093);
    for _ in 0..20 {
        mission.advance(0.1);
    }
    assert_eq!(mission.run.sim.time, stop);
    assert!(mission.paused());
    assert_eq!(mission.run.warp_stop(), None);
    mission.space();
    mission.advance(1. / 60.);
    assert!((mission.run.sim.time - stop - 1. / 60.).abs() < 1e-10);
    assert_eq!(mission.run.sim.mass(), mass);
}

#[test]
fn t06_pilot_input_ends_node_warp_and_new_selection_clears_the_reason() {
    let mut m = warp_fixture();
    m.map_action(MapAction::Warp(m.run.sim.time + 60.));
    m.command(Command::Throttle(0.));
    assert_eq!(m.run.warp(), Warp::REALTIME);
    assert_eq!(m.run.warp_stop(), Some(pilot::WarpStop::Pilot));
    m.select_warp(WarpMode::Time, 0);
    assert_eq!(m.run.warp_stop(), None);
    m.command(Command::Throttle(0.));
    assert_eq!(m.run.warp_stop(), None);
}

#[test]
fn t01_display_cadence_does_not_move_cutoff() {
    let mut bay = Editor::default();
    // Replace the solid charge so a throttle cut stops every motor.
    bay.craft
        .set_config(9, astral_explorers::craft::Config::default())
        .unwrap();
    let replay = |hz| {
        let mut mission = Mission::new(&bay).unwrap();
        mission.run.sim.orbit_test();
        let mut map = astral_explorers::flight::Forecast::default();
        for throttle in [1., 0.] {
            mission.command(Command::Throttle(throttle));
            for frame in 0..hz {
                mission.advance(1. / f64::from(hz));
                if hz > 1 && frame % 17 == 0 {
                    mission.run.sim.forecast_into(&mut map, &[]);
                }
            }
            assert_eq!(mission.run.sim.under_thrust(), throttle > 0.);
        }
        let f = &mission.run.sim;
        let cutoff = f.coast_epoch().unwrap();
        eprintln!("{hz} Hz cutoff={cutoff:.12} now={:.12}", f.time);
        (cutoff, f.time, f.pos, f.vel, f.mass())
    };
    let direct = replay(1);
    assert!((direct.0 - 1.).abs() < 1e-12 && (direct.1 - 2.).abs() < 1e-12);
    for hz in [30, 60, 120, 144] {
        assert_eq!(replay(hz), direct, "{hz} Hz");
    }
    let mut partial = Mission::new(&bay).unwrap();
    partial.run.sim.orbit_test();
    partial.advance(1. / 60. - 1e-9);
    assert_eq!(partial.run.sim.time, 0.);
    partial.advance(1e-9);
    assert_eq!(partial.run.sim.time, 1. / 60.);
}

#[test]
fn t06_control_replay_through_starvation_and_a_moving_center() {
    use astral_explorers::control::program::Program;
    let mut bay = Editor::default();
    bay.load_jets();
    let trial = |fps: u32| {
        let mut m = Mission::new(&bay).unwrap();
        m.run.sim.orbit_test();
        let code = Program::compile(
            "if elapsed == 0
                m0 = cy
             end
             if elapsed >= 182 && abs(cy - m0) < 0.001
                stop
             end
             fx = mass * 0.08",
        )
        .unwrap();
        m.command(Command::Program {
            revision: m.run.sim.topology_revision(),
            code: code.into(),
        });
        let before = m.run.sim.mass();
        let center = m.run.sim.center_and_spin().0;
        let mut err = 0.0_f64;
        for (cap, duration) in [(Some(0.), 1), (Some(0.04), 2), (None, 180)] {
            m.run.sim.set_rcs_supply(cap).unwrap();
            for _ in 0..duration * fps {
                let last = m.run.sim.time;
                m.advance(1. / fps as f64);
                if m.run.sim.time != last {
                    let alloc = m.run.sim.rcs_allocation().unwrap();
                    assert!(!alloc.exhausted && alloc.flow <= cap.unwrap_or(2.));
                    err = err.max(alloc.achieved.torque.len());
                    if cap.is_none() {
                        assert!(alloc.residual.force.len() < 0.01);
                    }
                }
            }
            let f = &m.run.sim;
            if cap == Some(0.) {
                assert_eq!(f.coast_epoch(), Some(0.));
                assert_eq!(f.mass(), before);
                assert_eq!(f.rcs_allocation().unwrap().residual.force.x, -before * 0.08);
            } else if cap.is_some() {
                assert!((before - f.mass() - 0.08).abs() < 1e-8);
            }
        }
        let f = &m.run.sim;
        let (com, spin) = f.center_and_spin();
        eprintln!(
            "{fps} Hz, T+{:.4} shift {:.8} m, {:.6} kg, residual {err:.8} N m, spin {:.9}",
            f.time,
            (com - center).len(),
            before - f.mass(),
            spin.len()
        );
        assert_eq!(f.time, 183.);
        assert!((com - center).len() > 0.001 && err < 0.01 && spin.len() < 1e-4);
        (
            f.pos,
            f.vel,
            com,
            spin,
            f.mass(),
            f.rcs_allocation().unwrap().achieved,
        )
    };
    assert_eq!(trial(30), trial(120));
}
