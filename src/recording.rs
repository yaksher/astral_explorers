//! Live flight sessions save their suspended state directly. Debugging and
//! tests may opt into KMR v18 recording to reproduce a flight from launch
//! and the exact commands consumed by the 60 Hz writer.
//!
//! This is an input recording. A replay never applies recorded impacts
//! or topology changes on top of the regenerated physical events.
use crate::{
    checkpoint::checksum,
    craft::Craft,
    flight::{Approach, Body, Flight},
    pilot::{Command, Run, WarpBudget},
};
use std::{fmt, time::Duration};

mod command;
mod snapshot;
mod strike;
mod world;
pub use crate::flight::{LunarApproach, MoonLanding};
pub use snapshot::MAX_SNAPSHOT_BYTES;
pub use strike::StrikeSpeed;
pub use world::{Edit, Vessel, cull_indices};
#[cfg(test)]
mod tests;

const TAG: &[u8; 4] = b"KMR\x12";
const UNITS: &[u8; 12] = b"m |kg|s |rad";
const RATE: u32 = 60;
// Increment both for shared physics or control changes.
/// Also namespaces desktop save families so incompatible checkpoints stay intact.
pub const STOCK_MODEL: u32 = 465;
pub(crate) const IMPORTED_MODEL: u32 = 466;
const MAX_TICKS: u32 = RATE * 60 * 60 * 24;
const MAX_DESIGN: usize = Craft::MAX_SAVE_BYTES;
pub const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_EDGES: usize = MAX_BYTES - 2 * MAX_DESIGN - 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Format,
    Model,
    Design,
    Command,
    Order,
    Stopped,
    Limit,
    Cancelled,
    Unrecorded,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Format => "Malformed flight recording",
            Self::Model => "Incompatible flight model, rate, units or part catalogue",
            Self::Design => "Invalid launch configuration",
            Self::Command => "Invalid flight command",
            Self::Order => "Command outside the recorded tick sequence",
            Self::Stopped => "Recorded tick while the writer was parked",
            Self::Limit => "Flight recording limit reached",
            Self::Cancelled => "Flight restore cancelled",
            Self::Unrecorded => "Missing flight recording",
        })
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    Pad,
    Runway,
    Boarding,
    Orbit(Body),
    Splash,
    Meteors,
    Asteroids,
    Rendezvous(Craft, Approach),
    SaturnStrike(StrikeSpeed),
    LunarImpact(LunarApproach),
    MoonLanding,
}

impl Start {
    fn practice(&self) -> bool {
        matches!(
            self,
            Self::Rendezvous(..)
                | Self::Splash
                | Self::Meteors
                | Self::Asteroids
                | Self::SaturnStrike(_)
                | Self::LunarImpact(_)
                | Self::MoonLanding
        )
    }

    pub fn run(&self, craft: &Craft) -> std::result::Result<Run, &'static str> {
        let mut sim = if *self == Self::Runway {
            Flight::runway(craft)?
        } else {
            Flight::try_new(craft)?
        };
        if *self == Self::MoonLanding {
            if *craft != MoonLanding::craft() {
                return Err("Moon landing requires the stock Eagle lander");
            }
        } else if matches!(self, Self::LunarImpact(_)) {
            if *craft != LunarApproach::craft() {
                return Err("Moon impact requires the stock dry capsule and tank");
            }
        } else {
            sim.set_autopilot(!matches!(self, Self::Runway | Self::SaturnStrike(_)));
        }
        match self {
            Self::Runway | Self::Pad => {}
            Self::Boarding => sim.disembark(true),
            Self::Orbit(body) => sim.orbit_test_at(*body),
            Self::Splash => sim.drop_offshore(),
            Self::Meteors => sim.meteor_watch(),
            Self::Asteroids => sim.asteroid_flyby(),
            Self::LunarImpact(angle) => angle.place(&mut sim),
            Self::MoonLanding => MoonLanding::place(&mut sim),
            Self::SaturnStrike(speed) => speed.place(&mut sim, craft)?,
            Self::Rendezvous(target, approach) => sim.rendezvous_test(target, *approach)?,
        }
        let mut run = Run::new(sim);
        if matches!(
            self,
            Self::SaturnStrike(_) | Self::LunarImpact(_) | Self::MoonLanding
        ) {
            run.command(Command::Pause);
        }
        Ok(run)
    }
}

/// Optional KMR command stream for replay tools and tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recording {
    craft: Craft,
    start: Start,
    ticks: u32,
    edges: Vec<u8>,
}

/// The live writer. Ordinary flights retain only the current simulation,
/// roster and any design needed to retry a practice scenario.
#[derive(Clone)]
pub struct Session {
    run: Run,
    warp_budget: WarpBudget,
    log: Result<Recording>,
    vessels: Vec<Vessel>,
    practice_craft: Option<Craft>,
}

impl LunarApproach {
    fn vessel_name(self) -> &'static str {
        match self {
            Self::Vertical => "Moon impact - vertical",
            Self::Angled => "Moon impact - angled",
        }
    }
}

fn initial_roster(f: &Flight, start: Option<&Start>) -> Vec<Vessel> {
    if let Some(Start::MoonLanding) = start {
        return vec![Vessel {
            name: "Eagle".into(),
            ..Vessel::default()
        }];
    }
    if let Some(Start::LunarImpact(angle)) = start {
        return vec![Vessel {
            name: angle.vessel_name().into(),
            ..Vessel::default()
        }];
    }
    if let Some(Start::SaturnStrike(speed)) = start {
        return vec![
            Vessel {
                name: format!("Saturn V - {} m/s", speed.metres_per_second()),
                launched: f.time,
                ..Vessel::default()
            },
            Vessel {
                name: "Saturn V - deck".into(),
                ..Vessel::default()
            },
        ];
    }
    let mut roster = vec![Vessel::default()];
    if f.live_target().is_some() {
        roster.push(Vessel {
            name: "Station".into(),
            ..Vessel::default()
        });
    }
    roster
}

impl Session {
    // Live launches use independent cosmetic seeds. Input-only KMR sessions
    // keep their deterministic initial roster and never draw from this source.
    fn with_pilots(mut self) -> Self {
        self.vessels.iter_mut().for_each(Vessel::assign_pilot);
        self
    }

    pub fn new(craft: Craft, start: Start) -> std::result::Result<Self, &'static str> {
        let run = start.run(&craft)?;
        Ok(Self {
            practice_craft: start.practice().then_some(craft),
            ..Self::from_run(run, Some(&start))
        }
        .with_pilots())
    }

    /// Free orbit uses the ordinary orbital start but owns a private roster,
    /// just like the other practice flights. A fleet launch remains editable.
    pub fn practice_orbit(craft: Craft, body: Body) -> std::result::Result<Self, &'static str> {
        let run = Start::Orbit(body).run(&craft)?;
        Ok(Self {
            practice_craft: Some(craft),
            ..Self::unrecorded(run)
        }
        .with_pilots())
    }

    /// Opt into KMR recording from launch. Checkpoints never include this log.
    pub fn recorded(craft: Craft, start: Start) -> std::result::Result<Self, &'static str> {
        let run = start.run(&craft)?;
        let session = Self::from_run(run, Some(&start));
        Ok(Self {
            practice_craft: start.practice().then(|| craft.clone()),
            log: Ok(Recording {
                craft,
                start,
                ticks: 0,
                edges: Vec::new(),
            }),
            ..session
        })
    }

    pub fn run(&self) -> &Run {
        &self.run
    }

    /// The practice roster survives a snapshot and pilot loss. The same
    /// design can also be taken into ordinary orbit without this identity.
    pub fn lunar_approach(&self) -> Option<LunarApproach> {
        let [pilot] = &self.vessels[..] else {
            return None;
        };
        let angle = [LunarApproach::Vertical, LunarApproach::Angled]
            .into_iter()
            .find(|a| pilot.name == a.vessel_name())?;
        (self.run.sim.body == Body::Moon && *self.practice_craft()? == LunarApproach::craft())
            .then_some(angle)
    }

    pub fn practice_craft(&self) -> Option<&Craft> {
        self.practice_craft.as_ref()
    }

    /// Profiling may start from a prepared state without a launch log.
    pub fn unrecorded(run: Run) -> Self {
        Self::from_run(run, None)
    }

    fn from_run(run: Run, start: Option<&Start>) -> Self {
        Self {
            vessels: initial_roster(&run.sim, start),
            run,
            warp_budget: WarpBudget::default(),
            log: Err(Error::Unrecorded),
            practice_craft: None,
        }
    }

    /// Start a new writer without a replay prefix or host scheduling debt.
    pub fn checkpoint(&self) -> Self {
        let mut run = self.run.clone();
        run.timing = Default::default();
        self.preview(run)
    }

    pub fn recording(&self) -> Result<&Recording> {
        self.log.as_ref().map_err(|e| *e)
    }

    /// Record at dispatch, including edges later ignored by pilot policy.
    /// A full log stops recording and never changes the flight controls.
    pub fn command(&mut self, cmd: Command) {
        if let Ok(log) = &mut self.log
            && let Err(error) = log.push(&cmd)
        {
            self.log = Err(error);
        }
        let before = self.run.warp();
        self.run.command(cmd);
        if self.run.paused() || self.run.warp() != before {
            self.warp_budget = WarpBudget::default();
        }
    }

    /// Advance one running step. A true return value tells a real-time
    /// driver to end catch-up. A parked session consumes no tick.
    pub fn tick(&mut self) -> bool {
        if !self.run.running() {
            return true;
        }
        if let Ok(log) = &mut self.log {
            if log.ticks == MAX_TICKS {
                self.log = Err(Error::Limit);
            } else {
                log.ticks += 1;
            }
        }
        self.run.tick()
    }

    /// In recorded sessions only rate decisions enter the log, never the timing samples.
    pub fn account_step(&mut self, elapsed: Duration) {
        self.run.timing.record(elapsed);
        if let Some(index) = self.warp_budget.observe(&self.run, elapsed) {
            self.command(Command::ReducePhysics(index));
        }
    }
}

fn bytes(out: &mut Vec<u8>, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
}

#[derive(Clone)]
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn is_edit(&self) -> bool {
        matches!(self.0.first(), Some(world::FIRST_EDIT..=world::LAST_EDIT))
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (first, rest) = self.0.split_at_checked(n).ok_or(Error::Format)?;
        self.0 = rest;
        Ok(first)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into().unwrap())
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }
    fn flag(&mut self) -> Result<bool> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::Command),
        }
    }
    fn number(&mut self) -> Result<f64> {
        Ok(f64::from_le_bytes(self.array()?))
    }
    fn count(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn bytes(&mut self, limit: usize) -> Result<&'a [u8]> {
        let n = self.count()? as usize;
        if n > limit {
            return Err(Error::Limit);
        }
        self.take(n)
    }
    fn text(&mut self, limit: usize) -> Result<&'a str> {
        std::str::from_utf8(self.bytes(limit)?).map_err(|_| Error::Format)
    }
    fn craft(&mut self) -> Result<Craft> {
        Craft::decode(self.text(MAX_DESIGN)?).map_err(|_| Error::Design)
    }
}

fn uses_imported_parts(c: &Craft) -> bool {
    (0..c.logical_len()).any(|i| c.part(i).is_some_and(|p| p.spec().imported))
}

pub(crate) fn model_and_catalogue(craft: &Craft, start: &Start) -> (u32, u32) {
    // A local catalogue should not invalidate stock-only mission tapes.
    let local = uses_imported_parts(craft)
        || matches!(start, Start::Rendezvous(other, _) if uses_imported_parts(other));
    let model = if local { IMPORTED_MODEL } else { STOCK_MODEL };
    (model, crate::craft::catalogue_stamp(local))
}

impl Recording {
    pub fn craft(&self) -> &Craft {
        &self.craft
    }
    pub fn start(&self) -> &Start {
        &self.start
    }
    pub fn ticks(&self) -> u32 {
        self.ticks
    }

    fn push(&mut self, cmd: &Command) -> Result<()> {
        self.edges.extend(self.ticks.to_le_bytes());
        command::encode(&mut self.edges, cmd)?;
        if self.edges.len() > MAX_EDGES {
            return Err(Error::Limit);
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(self.edges.len() + 512);
        out.extend(TAG);
        out.extend(UNITS);
        let (model, stamp) = model_and_catalogue(&self.craft, &self.start);
        for word in [RATE, model, stamp, self.ticks] {
            out.extend(word.to_le_bytes());
        }
        let mut write = |c: &Craft| -> Result<()> {
            let design = c.encode();
            if design.len() > MAX_DESIGN {
                return Err(Error::Limit);
            }
            bytes(&mut out, design.as_bytes());
            Ok(())
        };
        write(&self.craft)?;
        let origin = match &self.start {
            Start::Pad => 0,
            Start::Boarding => 6,
            Start::Runway => 7,
            Start::Orbit(_) => 1,
            Start::Splash => 2,
            Start::Meteors => 9,
            Start::Asteroids => 10,
            Start::Rendezvous(_, Approach::Formation) => 3,
            Start::Rendezvous(_, Approach::Closing) => 4,
            Start::Rendezvous(_, Approach::Impact) => 5,
            Start::Rendezvous(_, Approach::Dock) => 8,
            Start::Rendezvous(_, Approach::Station) => 11,
            Start::Rendezvous(_, Approach::Hypervelocity) => 12,
            Start::SaturnStrike(StrikeSpeed::Mps500) => 13,
            Start::SaturnStrike(StrikeSpeed::Mps250) => 14,
            Start::LunarImpact(LunarApproach::Vertical) => 15,
            Start::LunarImpact(LunarApproach::Angled) => 16,
            Start::MoonLanding => 17,
        };
        if let Start::Rendezvous(target, _) = &self.start {
            write(target)?;
        } else {
            bytes(&mut out, &[]);
        }
        out.push(origin);
        if let Start::Orbit(body) = self.start {
            out.push(body as u8);
        }
        bytes(&mut out, &self.edges);
        out.extend(checksum(&out).to_le_bytes());
        Ok(out)
    }

    /// Check the envelope, launch records and every command. Building
    /// a playable vehicle and checking that each step can run happen at
    /// playback, before a restored session can take over the controls.
    pub fn decode(raw: &[u8]) -> Result<Self> {
        if raw.len() > MAX_BYTES {
            return Err(Error::Limit);
        }
        let (payload, trailer) = raw.split_last_chunk::<4>().ok_or(Error::Format)?;
        if checksum(payload) != u32::from_le_bytes(*trailer) {
            return Err(Error::Format);
        }
        let mut data = Reader(payload);
        if data.take(TAG.len())? != TAG {
            return Err(Error::Format);
        }
        if data.take(UNITS.len())? != UNITS || data.count()? != RATE {
            return Err(Error::Model);
        }
        let model = data.count()?;
        let stamp = data.count()?;
        let ticks = data.count()?;
        if ticks > MAX_TICKS {
            return Err(Error::Limit);
        }
        let craft = data.craft()?;
        let other = data.text(MAX_DESIGN)?;
        let start = match data.byte()? {
            0 if other.is_empty() => Start::Pad,
            7 if other.is_empty() => Start::Runway,
            6 if other.is_empty() => Start::Boarding,
            1 if other.is_empty() => {
                Start::Orbit(Body::from_id(data.byte()?).ok_or(Error::Design)?)
            }
            2 if other.is_empty() => Start::Splash,
            9 if other.is_empty() => Start::Meteors,
            10 if other.is_empty() => Start::Asteroids,
            13 if other.is_empty() => Start::SaturnStrike(StrikeSpeed::Mps500),
            14 if other.is_empty() => Start::SaturnStrike(StrikeSpeed::Mps250),
            n @ (15 | 16) if other.is_empty() && craft == LunarApproach::craft() => {
                Start::LunarImpact(if n == 15 {
                    LunarApproach::Vertical
                } else {
                    LunarApproach::Angled
                })
            }
            17 if other.is_empty() && craft == MoonLanding::craft() => Start::MoonLanding,
            12 => Start::Rendezvous(
                Craft::decode(other).map_err(|_| Error::Design)?,
                Approach::Hypervelocity,
            ),
            11 => Start::Rendezvous(
                Craft::decode(other).map_err(|_| Error::Design)?,
                Approach::Station,
            ),
            8 => Start::Rendezvous(
                Craft::decode(other).map_err(|_| Error::Design)?,
                Approach::Dock,
            ),
            n @ 3..=5 => Start::Rendezvous(
                Craft::decode(other).map_err(|_| Error::Design)?,
                [Approach::Formation, Approach::Closing, Approach::Impact][(n - 3) as usize],
            ),
            _ => return Err(Error::Design),
        };
        if (model, stamp) != model_and_catalogue(&craft, &start) {
            return Err(Error::Model);
        }
        let stream = data.bytes(MAX_EDGES)?;
        if !data.0.is_empty() {
            return Err(Error::Format);
        }
        // Validate the entire stream before executing any control ticks.
        // Decode one edge at a time, including large terrain snapshots.
        let mut r = Reader(stream);
        let mut earliest = 0;
        while !r.0.is_empty() {
            let at = r.count()?;
            if !(earliest..=ticks).contains(&at) {
                return Err(Error::Order);
            }
            earliest = at;
            if r.is_edit() {
                Edit::decode(&mut r)?;
            } else {
                command::decode(&mut r)?;
            }
        }
        Ok(Self {
            craft,
            start,
            ticks,
            edges: stream.to_vec(),
        })
    }

    pub fn playback(&self) -> Result<Playback<'_>> {
        let run = self.start.run(&self.craft).map_err(|_| Error::Design)?;
        let mut player = Playback {
            vessels: initial_roster(&run.sim, Some(&self.start)),
            run,
            remaining: Reader(&self.edges),
            tape: self,
            next: None,
            tick: 0,
        };
        player.dispatch()?;
        Ok(player)
    }

    pub fn resume(self) -> Result<Session> {
        self.resume_while(|_| true)
    }

    /// Discard a private reconstruction if its owner has gone away.
    /// Progress is measured in control ticks, even during time warp.
    pub fn resume_while(self, mut proceed: impl FnMut(u32) -> bool) -> Result<Session> {
        let mut player = self.playback()?;
        loop {
            if !proceed(player.tick()) {
                return Err(Error::Cancelled);
            }
            let end = (player.tick() + 64).min(self.ticks);
            if end == player.tick() {
                break;
            }
            while player.tick() < end {
                player.advance()?;
            }
        }
        Ok(Session {
            run: player.run,
            warp_budget: WarpBudget::default(),
            vessels: player.vessels,
            practice_craft: self.start.practice().then(|| self.craft.clone()),
            log: Ok(self),
        })
    }
}

/// Clone only at a chosen checkpoint. The input bytes remain shared and
/// a resumed copy has its own physical world and command cursor.
#[derive(Clone)]
pub struct Playback<'a> {
    run: Run,
    vessels: Vec<Vessel>,
    remaining: Reader<'a>,
    tape: &'a Recording,
    next: Option<u32>,
    tick: u32,
}

impl Playback<'_> {
    pub fn run(&self) -> &Run {
        &self.run
    }

    pub fn tick(&self) -> u32 {
        self.tick
    }

    /// Take control at this boundary. Keep the consumed input prefix and
    /// discard every later command, including the next timestamp read ahead.
    pub fn branch(&self) -> Session {
        let read = self.tape.edges.len() - self.remaining.0.len();
        let consumed = read - usize::from(self.next.is_some()) * size_of::<u32>();
        Session {
            run: self.run.clone(),
            warp_budget: WarpBudget::default(),
            vessels: self.vessels.clone(),
            practice_craft: self.tape.start.practice().then(|| self.tape.craft.clone()),
            log: Ok(Recording {
                craft: self.tape.craft.clone(),
                start: self.tape.start.clone(),
                ticks: self.tick,
                edges: self.tape.edges[..consumed].to_vec(),
            }),
        }
    }

    fn dispatch(&mut self) -> Result<()> {
        loop {
            if self.next.is_none() && !self.remaining.0.is_empty() {
                self.next = Some(self.remaining.count()?);
            }
            if self.next != Some(self.tick) {
                return Ok(());
            }
            if self.remaining.is_edit() {
                Edit::decode(&mut self.remaining)?
                    .apply(&mut self.run, &mut self.vessels)
                    .map_err(|_| Error::Command)?;
            } else {
                let cmd = command::decode(&mut self.remaining)?;
                if self.vessels.is_empty() {
                    return Err(Error::Command);
                }
                self.run.command(cmd);
            }
            self.next = None;
        }
    }

    /// Boundary zero includes every command before the first tick.
    /// Commands at the final tick can park or change the saved run.
    pub fn advance(&mut self) -> Result<bool> {
        if self.tick == self.tape.ticks {
            return Ok(false);
        }
        if !self.run.running() {
            return Err(Error::Stopped);
        }
        self.run.tick();
        self.tick += 1;
        if self.next == Some(self.tick) {
            self.dispatch()?;
        }
        Ok(true)
    }
}

// LAN input reuses KMR's checked pilot edges and bounded program source.
// Terrain replacement and local player controls are not flight orders.
pub(crate) fn write_input(out: &mut Vec<u8>, cmd: &Command) -> Result<()> {
    if matches!(
        cmd,
        Command::Terrain(_)
            | Command::Suspend(_)
            | Command::ReducePhysics(_)
            | Command::SuitSticks(_)
            | Command::SuitPace(_)
            | Command::Jump
            | Command::SuitChute
            | Command::LogSite
    ) {
        return Err(Error::Command);
    }
    command::encode(out, cmd)
}

pub(crate) fn read_input(data: &[u8]) -> Result<Command> {
    if !matches!(data.first(), Some(0..=3 | 5..=20 | 22 | 35..=39)) {
        return Err(Error::Command);
    }
    let mut r = Reader(data);
    let cmd = command::decode(&mut r)?;
    if !r.0.is_empty() {
        return Err(Error::Format);
    }
    Ok(cmd)
}
