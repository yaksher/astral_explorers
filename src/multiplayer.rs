//! One host clock and at most one live control lease per station. A transport
//! supplies the connection slot. Only its own ships can receive that lease.
//! The same accepted events drive headless tests and remote playback.
use super::{Command, Computer, MapAction, Run, Sticks, Warp, WarpMode, WarpStop};
use crate::{
    craft::Craft,
    flight::{Body, Flight, Site, Status},
};

#[path = "lan.rs"]
pub mod lan;

pub const PILOTS: usize = 4;
const MAX_AGE: u64 = 120;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Request {
    Rate(WarpMode, usize),
    Node(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Vote {
    pub proposer: usize,
    pub request: Request,
    pub agreed: u8,
}

/// An increase can acknowledge only the exact ballot that was displayed.
/// The lease changes on rejoin, the topology on a cut, and the round on
/// every proposal, cancellation and change to the shared clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    pub tick: u64,
    pub lease: u64,
    pub topology: u64,
    pub round: u64,
}

#[derive(Clone, Debug)]
pub enum Input {
    Flight(Command),
    NextTarget,
    Return,
    Launch(Box<Craft>, Site),
    Pilot(usize),
    Delete(usize),
    DeleteDebris(usize),
    Cull { keep: usize, oldest: bool },
}

/// A serial never refers to another vehicle, even if an earlier slot
/// was deleted by a different station.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ship {
    pub id: usize,
    pub owner: usize,
    pub active: bool,
    pub body: Body,
    pub status: Status,
    pub grounded: bool,
    pub altitude: f64,
    pub parts: usize,
    pub age: f64,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Vehicle {
    id: usize,
    owner: usize,
    launched: f64,
    translation_keys: bool,
    was_flying: bool,
}

#[derive(Clone, Debug)]
pub struct Order {
    pub seen: Stamp,
    pub sequence: u64,
    pub input: Input,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brief {
    pub seen: Stamp,
    pub pilot: usize,
    /// Serial of the view's primary hull, even when its pilot is in the bay.
    pub ship: usize,
    pub active: u8,
    pub piloting: u8,
    pub fragments: usize,
    pub translation_keys: bool,
    pub target: Option<usize>,
    pub target_ship: Option<usize>,
    pub vote: Option<Vote>,
    pub selection: (WarpMode, usize),
    pub rate: f64,
    pub limit: (f64, &'static str, usize),
}

// A live checkpoint must preserve proportional input even while it is held.
// Solo saves use Sticks' suspended format, which drops the analog axes.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "Sticks")]
struct LiveSticks {
    pitch: i8,
    yaw: i8,
    roll: i8,
    throttle: i8,
    translation: [i8; 3],
    analog: [i8; 2],
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct Station {
    ship: usize,
    in_bay: bool,
    term: u64,
    sequence: u64,
    #[serde(with = "LiveSticks")]
    sticks: Sticks,
    computer: Computer,
    target: Option<usize>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Session {
    run: Run,
    seats: Vec<Station>,
    vehicles: Vec<Vehicle>,
    next_id: usize,
    active: u8,
    tick: u64,
    round: u64,
    vote: Option<Vote>,
}

reuse_clone!(Session {
    run,
    seats,
    vehicles,
    next_id,
    active,
    tick,
    round,
    vote,
});

impl Session {
    pub fn new(craft: &Craft, site: Site) -> Result<Self, &'static str> {
        let mut session = Self {
            run: Run::new(Flight::formation(craft, site)?),
            seats: Vec::with_capacity(PILOTS),
            vehicles: Vec::new(),
            next_id: 0,
            active: 0,
            tick: 0,
            round: 0,
            vote: None,
        };
        session.enroll(0);
        Ok(session)
    }

    pub fn world(&self) -> &Flight {
        &self.run.sim
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// Manual axes held by a connected pilot at this simulation boundary.
    pub fn held_sticks(&self, pilot: usize) -> Option<Sticks> {
        let seat = self.seats.get(pilot)?;
        (self.active & (1 << pilot) != 0 && !seat.in_bay).then_some(seat.sticks)
    }

    fn piloting(&self) -> u8 {
        let mut mask = self.active;
        for (id, seat) in self.seats.iter().enumerate() {
            if seat.in_bay {
                mask &= !(1 << id);
            }
        }
        mask
    }

    pub fn ships(&self) -> impl Iterator<Item = Ship> + '_ {
        let piloting = self.piloting();
        self.world()
            .ships()
            .zip(&self.vehicles)
            .enumerate()
            .map(move |(i, (ship, record))| Ship {
                id: record.id,
                owner: record.owner,
                active: piloting & (1 << record.owner) != 0 && self.seats[record.owner].ship == i,
                body: ship.body,
                status: ship.status,
                grounded: ship.grounded(),
                altitude: ship.altitude(),
                parts: ship.display_group().instances.len(),
                age: ship.time - record.launched,
            })
    }

    pub fn brief(&self, pilot: usize) -> Option<Brief> {
        let seat = self.seats.get(pilot)?;
        if self.active & (1 << pilot) == 0 {
            return None;
        }
        let ship = self.world().ship(seat.ship)?;
        let piloting = self.piloting();
        let selection = if piloting == 0 && self.run.warp == Warp::REALTIME {
            (self.run.tracking_mode(), 0)
        } else {
            self.run.warp_selection()
        };
        let program = self.seats.iter().find(|seat| seat.computer.sampling());
        let (limit, reason, slot) = program.map_or_else(
            || self.run.limiting_ship(selection.0),
            |seat| (1., "Flight program", seat.ship),
        );
        Some(Brief {
            pilot,
            ship: self.vehicles[seat.ship].id,
            seen: Stamp {
                tick: self.tick,
                lease: seat.term,
                topology: ship.topology_revision(),
                round: self.round,
            },
            active: self.active,
            piloting,
            fragments: self.world().debris().len(),
            translation_keys: self.vehicles[seat.ship].translation_keys,
            target: seat.target,
            target_ship: seat.target.map(|i| self.vehicles[self.seats[i].ship].id),
            vote: self.vote,
            selection,
            rate: if program.is_some() {
                1.
            } else {
                self.run.warp_rate()
            },
            limit: (limit, reason, self.vehicles[slot].owner),
        })
    }

    /// The display sees the same epoch for its hull, peers and ballot.
    pub fn publish(&self, id: usize, into: &mut Run) -> Option<Brief> {
        let brief = self.brief(id)?;
        let target = brief.target.map(|i| self.seats[i].ship);
        self.world()
            .present_ship(self.seats[id].ship, target, &mut into.sim);
        into.timing = self.run.timing;
        into.warp = self.run.warp;
        into.stop = self.run.stop;
        into.sticks = self.seats[id].sticks;
        into.computer.clone_from(&self.seats[id].computer);
        Some(brief)
    }

    fn next_round(&mut self) {
        self.vote = None;
        self.round += 1;
    }

    fn reset_clock(&mut self) {
        self.run.end_warp(WarpStop::Cancelled);
        self.next_round();
    }

    fn reduce_physics_warp(&mut self, index: usize) -> bool {
        if !self.run.reduce_physics_warp(index) {
            return false;
        }
        self.next_round();
        true
    }

    fn register(&mut self, owner: usize, ship: usize) {
        debug_assert_eq!(self.vehicles.len(), ship);
        self.vehicles.push(Vehicle {
            id: self.next_id,
            owner,
            launched: self.world().time,
            translation_keys: self.world().ship(ship).unwrap().uses_translation_keys(),
            was_flying: false,
        });
        self.next_id += 1;
    }

    fn enroll(&mut self, ship: usize) -> usize {
        let id = self.seats.len();
        self.register(id, ship);
        self.seats.push(Station {
            ship,
            ..Station::default()
        });
        self.rejoin(id);
        id
    }

    pub fn join(&mut self, craft: &Craft, site: Site) -> Result<usize, &'static str> {
        if self.seats.len() == PILOTS {
            return Err("No free pilot stations");
        }
        let ship = self.run.sim.add_ship(craft, site)?;
        Ok(self.enroll(ship))
    }

    pub fn rejoin(&mut self, id: usize) -> bool {
        let Some(seat) = self.seats.get_mut(id) else {
            return false;
        };
        if self.active & (1 << id) != 0 {
            return false;
        }
        seat.term += 1;
        seat.in_bay = false;
        seat.sequence = 0;
        self.run.sim.wake_pilot(seat.ship);
        self.active |= 1 << id;
        self.reset_clock();
        self.targets();
        true
    }

    pub fn leave(&mut self, id: usize) -> bool {
        // P1 can be a remote pilot on a dedicated server.
        if id >= self.seats.len() || self.active & (1 << id) == 0 {
            return false;
        }
        self.active &= !(1 << id);
        self.release(id);
        // Departure never converts a partial vote to a unanimous one.
        self.reset_clock();
        true
    }

    fn release(&mut self, id: usize) {
        let seat = &mut self.seats[id];
        seat.sticks = Sticks::default();
        let ship = self.run.sim.ship_mut(seat.ship).unwrap();
        seat.computer.cancel(ship);
        ship.neutralize();
        ship.dock_command(crate::flight::DockState::Closed);
        ship.tracked_ship = None;
    }

    fn assign(&mut self, id: usize, slot: usize) {
        self.release(id);
        let seat = &mut self.seats[id];
        seat.ship = slot;
        seat.in_bay = false;
        seat.term += 1;
        self.reset_clock();
        self.targets();
    }

    fn owned(&self, id: usize, serial: usize) -> Option<usize> {
        self.vehicles
            .iter()
            .position(|v| v.owner == id && v.id == serial)
    }

    fn delete(&mut self, id: usize, slot: usize) -> bool {
        // Keep a valid view and reconnect destination at every station.
        let seat = &self.seats[id];
        let mut selected = seat.ship;
        if selected == slot {
            let Some((i, _)) = self
                .vehicles
                .iter()
                .enumerate()
                .find(|(i, v)| *i != slot && v.owner == id && seat.in_bay)
            else {
                return false;
            };
            selected = i;
        }
        if self.run.sim.remove_ship(slot).is_err() {
            return false;
        }
        self.vehicles.remove(slot);
        self.seats[id].ship = selected;
        for seat in &mut self.seats {
            if seat.ship > slot {
                seat.ship -= 1;
            }
        }
        self.reset_clock();
        self.targets();
        true
    }

    fn targets(&mut self) {
        for i in 0..self.seats.len() {
            if self.seats.len() > 1 && self.seats[i].target.is_none() {
                self.seats[i].target = Some((i + 1) % self.seats.len());
            }
            let seat = &self.seats[i];
            let sample = seat
                .target
                .filter(|_| !seat.in_bay && self.active & (1 << i) != 0)
                .map(|t| self.world().ship(self.seats[t].ship).unwrap().sample());
            self.run.sim.ship_mut(seat.ship).unwrap().tracked_ship = sample;
        }
    }

    // Reuse the ordinary edge and stick interpreters. Temporarily lend them
    // the selected hull, held sample and computer. The encounter workspace,
    // clock and fragment list stay with ship zero across the whole operation.
    fn control(&mut self, id: usize, apply: impl FnOnce(&mut Run)) {
        let seat = &mut self.seats[id];
        let mut others = std::mem::take(&mut self.run.sim.companions);
        if seat.ship != 0 {
            std::mem::swap(&mut self.run.sim, &mut others[seat.ship - 1]);
        }
        std::mem::swap(&mut seat.sticks, &mut self.run.sticks);
        std::mem::swap(&mut seat.computer, &mut self.run.computer);
        apply(&mut self.run);
        std::mem::swap(&mut seat.computer, &mut self.run.computer);
        std::mem::swap(&mut seat.sticks, &mut self.run.sticks);
        if seat.ship != 0 {
            std::mem::swap(&mut self.run.sim, &mut others[seat.ship - 1]);
        }
        self.run.sim.companions = others;
        self.run.sim.gather_releases();
    }

    /// Validate an order against the world at its execution boundary.
    /// Sequences suppress retries within each control lease.
    pub fn submit(&mut self, id: usize, order: Order) -> bool {
        let Some(now) = self.brief(id) else {
            return false;
        };
        let seen = order.seen;
        let seat = &self.seats[id];
        // The current lease can always release held axes, cut thrust or
        // brake the clock. Cutoff still needs the same assembly below.
        let release = match &order.input {
            Input::Return => true,
            Input::Flight(Command::Sticks(sticks)) => *sticks == Sticks::default(),
            Input::Flight(
                Command::Throttle(0.)
                | Command::WarpStep { up: false, .. }
                | Command::CancelWarp
                | Command::Pause
                | Command::Select(_, 0),
            ) => true,
            _ => false,
        };
        if seen.lease != now.seen.lease
            || order.sequence <= seat.sequence
            || seen.tick > self.tick
            || !release && self.tick - seen.tick > MAX_AGE
        {
            return false;
        }
        let before = self.run.warp;
        let old_round = self.round;
        let same_round = seen.round == self.round;
        let topology = seen.topology == now.seen.topology;
        if self
            .world()
            .ship(seat.ship)
            .is_some_and(Flight::dock_passenger)
            && let Input::Flight(cmd) = &order.input
            && !matches!(
                cmd,
                Command::Dock(crate::flight::DockState::Release)
                    | Command::Pause
                    | Command::WarpStep { .. }
                    | Command::Select(..)
                    | Command::CancelWarp
                    | Command::Sticks(_)
            )
        {
            return false;
        }
        let ship_on_pad = self.run.sim.ship(seat.ship).unwrap().status == Status::Pad;
        let (mode, index) = now.selection;
        match order.input {
            Input::Return => {
                self.release(id);
                self.seats[id].in_bay = true;
                self.seats[id].term += 1;
                self.reset_clock();
            }
            Input::Launch(craft, site) => {
                let Ok(slot) = self.run.sim.add_ship(&craft, site) else {
                    return false;
                };
                self.register(id, slot);
                self.assign(id, slot);
            }
            Input::Pilot(serial) => {
                let Some(slot) = self.owned(id, serial) else {
                    return false;
                };
                // The chosen hull may have crashed since the roster was drawn.
                if self.world().ship(slot).unwrap().status == Status::Crashed {
                    return false;
                }
                self.assign(id, slot);
                self.run.sim.wake_pilot(slot);
            }
            Input::Delete(serial) => {
                let Some(slot) = self.owned(id, serial) else {
                    return false;
                };
                if !self.delete(id, slot) {
                    return false;
                }
            }
            Input::DeleteDebris(index) => {
                // Releases only append. Every removal advances the round
                // before an old index can be applied to its replacement.
                if id != 0 || !same_round || self.run.sim.remove_debris(&[index]).is_err() {
                    return false;
                }
                self.reset_clock();
            }
            Input::Cull { keep, oldest } => {
                if id != 0 {
                    return false;
                }
                let indices = crate::recording::cull_indices(self.world().debris(), keep, oldest);
                if self.run.sim.remove_debris(&indices).is_err() {
                    return false;
                }
                self.reset_clock();
            }
            // With no active cockpit there is nobody to vote. Only the
            // host can increase the tracking rate in the current round.
            Input::Flight(Command::Select(mode, index))
                if id == 0
                    && now.piloting == 0
                    && (same_round || index == 0)
                    && index < mode.rates().len() =>
            {
                self.run.command(Command::Select(mode, index));
                self.next_round();
            }
            _ if seat.in_bay => return false,
            Input::NextTarget if self.seats.len() > 1 => {
                let mut next = (self.seats[id].target.unwrap() + 1) % self.seats.len();
                if next == id {
                    next = (next + 1) % self.seats.len();
                }
                self.seats[id].target = Some(next);
                self.targets();
            }
            Input::NextTarget => return false,
            Input::Flight(cmd) => match cmd {
                // Always interpret a brake against the current host rate.
                Command::WarpStep { up: false, .. } => {
                    if matches!(before, Warp::Manual(_)) {
                        let lower = mode.rates().partition_point(|&r| r < now.rate);
                        self.run
                            .command(Command::Select(mode, lower.saturating_sub(1)));
                        self.next_round();
                    } else {
                        self.reset_clock();
                    }
                }
                Command::CancelWarp | Command::Pause => self.reset_clock(),
                Command::Map(MapAction::Cancel) => {
                    if matches!(before, Warp::ToNode(_))
                        || matches!(
                            self.vote,
                            Some(Vote {
                                request: Request::Node(_),
                                ..
                            })
                        )
                    {
                        self.reset_clock();
                    }
                }
                Command::Select(m, n)
                    if n == 0 || (m == mode && n <= index && matches!(before, Warp::Manual(_))) =>
                {
                    self.run.command(cmd);
                    self.next_round();
                }
                Command::WarpStep { up: true, physics } if same_round => {
                    if let Some(v) = self.vote {
                        self.agree(id, v.request);
                    } else if matches!(before, Warp::Manual(_)) {
                        let m = if physics {
                            WarpMode::Physics
                        } else {
                            self.run.default_warp_mode()
                        };
                        let next = if m == mode { index + 1 } else { 1 };
                        if next >= m.rates().len() {
                            return false;
                        }
                        self.agree(id, Request::Rate(m, next));
                    } else {
                        self.reset_clock();
                    }
                }
                Command::Select(m, n) if same_round && n < m.rates().len() => {
                    self.agree(id, Request::Rate(m, n));
                }
                Command::Map(MapAction::Warp(t))
                    if same_round && topology && t.is_finite() && t > self.world().time =>
                {
                    self.agree(id, Request::Node(t));
                }
                Command::ResumeNode if same_round && self.run.warp == Warp::AtNode => {
                    self.reset_clock()
                }
                Command::Map(_)
                | Command::WarpStep { .. }
                | Command::Select(..)
                | Command::ReducePhysics(_)
                | Command::ResumeNode
                | Command::Board
                | Command::Eva
                | Command::BrakeSuit
                | Command::Jump
                | Command::SuitChute
                | Command::LogSite
                | Command::Grip
                | Command::SuitSticks(_)
                | Command::SuitPace(_)
                | Command::Suspend(_)
                | Command::Terrain(_) => return false,
                Command::Program { revision, .. } => {
                    if !topology || revision != now.seen.topology {
                        return false;
                    }
                    self.control(id, |run| run.command(cmd));
                    if self.seats[id].computer.sampling() {
                        self.next_round();
                    }
                }
                Command::Stage | Command::Part { .. } if topology && ship_on_pad => {
                    self.control(id, |run| run.command(cmd));
                    if self.world().ship(self.seats[id].ship).unwrap().status != Status::Pad {
                        self.run.end_warp(WarpStop::Liftoff);
                        self.next_round();
                    }
                }
                _ if !topology && !matches!(cmd, Command::Sticks(s) if s == Sticks::default()) => {
                    return false;
                }
                _ => self.control(id, |run| run.command(cmd)),
            },
        }
        self.seats[id].sequence = order.sequence;
        if self.round == old_round && self.run.warp != before {
            self.next_round();
        }
        true
    }

    fn agree(&mut self, id: usize, request: Request) {
        let piloting = self.piloting();
        if self.vote.is_none() {
            self.next_round();
            self.vote = Some(Vote {
                proposer: id,
                request,
                agreed: 0,
            });
        }
        let vote = self.vote.as_mut().unwrap();
        if vote.request != request {
            return;
        }
        vote.agreed |= 1 << id;
        if vote.agreed == piloting {
            let proposer = vote.proposer;
            self.next_round();
            match request {
                Request::Rate(mode, n) => self.run.command(Command::Select(mode, n)),
                Request::Node(t) => {
                    self.control(proposer, |r| r.command(Command::Map(MapAction::Warp(t))))
                }
            }
        }
    }

    /// Return whether this shared clock tick ran a physics step.
    pub fn advance(&mut self) -> bool {
        let before = self.run.warp;
        let impacts = self.world().collision_count;
        let mut joined = [false; PILOTS];
        for (i, seat) in self.seats.iter().enumerate() {
            joined[i] = self.run.sim.ship(seat.ship).is_some_and(Flight::docked);
        }
        for (v, ship) in self.vehicles.iter_mut().zip(self.run.sim.ships()) {
            v.was_flying = ship.status == Status::Flying;
        }
        let mut primary = None;
        let mut sampling = false;
        let mut program_target = f64::INFINITY;
        let mut wake = f64::INFINITY;
        if !self.run.paused() {
            for i in 0..self.seats.len() {
                let seat = &self.seats[i];
                if seat.in_bay || self.active & (1 << i) == 0 {
                    continue;
                }
                if seat.ship == 0 {
                    self.run.sticks = seat.sticks;
                    primary = Some(i);
                } else {
                    self.control(i, Run::sample_pilot);
                    let computer = &self.seats[i].computer;
                    if let Computer::Active(program) = computer {
                        program_target = program_target.min(program.boundary());
                        sampling |= computer.sampling();
                        if program.sleeping() {
                            wake = wake.min(program.boundary());
                        }
                    }
                }
            }
        }
        let stepped = self.run.running() || !self.run.paused() && self.vehicles.len() > 1;
        if stepped {
            // The ordinary step samples the primary computer exactly once.
            if let Some(id) = primary {
                std::mem::swap(&mut self.seats[id].computer, &mut self.run.computer);
            }
            self.run.tick_with_program_constraints::<true>(
                sampling.then_some(1.),
                program_target,
                wake,
            );
            if let Some(id) = primary {
                std::mem::swap(&mut self.seats[id].computer, &mut self.run.computer);
            }
        }
        // Neither old stick samples nor queued commands may cross a
        // change of docking authority. Owners retain their original hull.
        let mut changed = false;
        for (i, seat) in self.seats.iter_mut().enumerate() {
            let ship = self.run.sim.ship_mut(seat.ship).unwrap();
            if joined[i] != ship.docked() {
                seat.computer.cancel(ship);
                seat.term += 1;
                seat.sticks = Sticks::default();
                changed = true;
            } else if stepped && Some(i) != primary && seat.computer.finish_step(ship) {
                self.run.end_warp(WarpStop::Program);
            }
        }
        if changed {
            self.reset_clock();
        }
        self.run.sticks = Sticks::default();
        self.tick += 1;
        self.targets();
        let mut stop = None;
        for (s, vehicle) in self.world().ships().zip(&self.vehicles) {
            if vehicle.was_flying && s.status != Status::Flying {
                stop = Some(if s.status == Status::Crashed {
                    WarpStop::Crashed
                } else {
                    WarpStop::Landed
                });
            }
        }
        if let Some(reason) = stop
            && self.run.warp.manual_physics().is_none()
        {
            self.run.end_warp(reason);
        }
        if before != self.run.warp
            || impacts != self.world().collision_count
            || stop.is_some()
            || self.world().encounters.limited
            || self
                .vote
                .is_some_and(|v| matches!(v.request, Request::Node(t) if t <= self.world().time))
        {
            self.next_round();
        }
        stepped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn craft() -> Craft {
        Craft::decode(include_str!("../examples/vernier.craft")).unwrap()
    }

    fn start(players: usize) -> Session {
        let mut game = Session::new(&craft(), Site::Orbit).unwrap();
        for _ in 1..players {
            game.join(&craft(), Site::Orbit).unwrap();
        }
        game
    }

    fn order(s: &Session, i: usize, cmd: Command) -> Order {
        Order {
            seen: s.brief(i).unwrap().seen,
            sequence: s.seats[i].sequence + 1,
            input: Input::Flight(cmd),
        }
    }

    fn press(s: &mut Session, i: usize, cmd: Command) {
        assert!(s.submit(i, order(s, i, cmd)));
    }

    fn program(s: &Session, i: usize, text: &str) -> Command {
        Command::Program {
            revision: s.brief(i).unwrap().seen.topology,
            code: crate::control::program::Program::compile(text)
                .unwrap()
                .into(),
        }
    }

    #[test]
    fn t10_pilots_run_independent_computers_and_release_their_own_authority() {
        let mut session = start(2);
        let host = program(&session, 0, "throttle = 0.25");
        let guest = program(&session, 1, "throttle = 0.75");
        let mut bytes = Vec::new();
        crate::recording::write_input(&mut bytes, &guest).unwrap();
        for n in 0..bytes.len() {
            assert!(crate::recording::read_input(&bytes[..n]).is_err());
        }
        let guest = crate::recording::read_input(&bytes).unwrap();
        let len = crate::control::program::SOURCE_LIMIT as u32 + 1;
        bytes[9..13].copy_from_slice(&len.to_le_bytes());
        assert!(matches!(
            crate::recording::read_input(&bytes),
            Err(crate::recording::Error::Limit)
        ));
        press(&mut session, 0, host);
        press(&mut session, 1, guest);
        assert!(session.advance());
        assert_eq!(session.world().throttle, 0.25);
        assert_eq!(session.world().ship(1).unwrap().throttle, 0.75);

        press(&mut session, 0, Command::Throttle(0.5));
        assert!(session.advance());
        let mut view = Run::new(Flight::formation(&craft(), Site::Orbit).unwrap());
        session.publish(0, &mut view).unwrap();
        assert_eq!(view.sim.throttle, 0.5);
        assert!(!view.computer().active());
        session.publish(1, &mut view).unwrap();
        assert_eq!(view.sim.throttle, 0.75);
        assert!(view.computer().active());

        assert!(session.leave(1));
        assert!(session.advance());
        assert_eq!(session.world().ship(1).unwrap().throttle, 0.);
        assert!(session.rejoin(1));
        session.publish(1, &mut view).unwrap();
        assert!(!view.computer().active());
    }

    #[test]
    fn t10_fleet_warp_stops_at_the_guest_program_wake() {
        let mut session = start(2);
        let wake = session.world().time + 0.2;
        let guest = program(&session, 1, "wait until 0.2\nthrottle = 0.3");
        press(&mut session, 1, guest);
        session.advance();
        assert!(!session.seats[1].computer.sampling());

        for i in 0..2 {
            press(&mut session, i, Command::Select(WarpMode::Time, 3));
        }
        assert!(session.brief(0).unwrap().rate > 1.);
        session.advance();
        assert_eq!(session.world().time, wake);
        assert_eq!(session.world().ship(1).unwrap().time, wake);
        assert_eq!(session.run.warp_stop(), Some(WarpStop::Program));
        assert_eq!(session.brief(0).unwrap().rate, 1.);

        session.advance();
        assert!(session.seats[1].computer.sampling());
        assert_eq!(session.world().ship(1).unwrap().throttle, 0.3);
        assert_eq!(session.brief(0).unwrap().limit, (1., "Flight program", 1));
    }

    #[test]
    fn docking_changes_authority_and_both_pilots_can_release() {
        use crate::flight::DockState;
        let craft = Craft::docking_trainer();
        let mut s = Session::new(&craft, Site::Orbit).unwrap();
        s.join(&craft, Site::Orbit).unwrap();
        s.run.sim.docking_fixture();
        for i in 0..2 {
            press(&mut s, i, Command::Dock(DockState::Armed));
        }
        let stale = order(&s, 1, Command::Throttle(0.6));
        for _ in 0..420 {
            s.advance();
        }
        assert!(s.world().docked());
        assert!(s.world().ship(1).unwrap().dock_passenger());
        assert_ne!(stale.seen.lease, s.brief(1).unwrap().seen.lease);
        assert!(!s.submit(1, stale));
        assert!(!s.submit(1, order(&s, 1, Command::Throttle(0.5))));
        press(&mut s, 0, Command::Throttle(0.2));
        for _ in 0..60 {
            s.advance();
        }
        assert_eq!(s.world().ship(1).unwrap().throttle, 0.);
        assert!(s.world().docked());
        let stale = order(&s, 0, Command::Throttle(0.9));
        press(&mut s, 1, Command::Dock(DockState::Release));
        s.advance();
        assert!(!s.world().docked() && !s.world().ship(1).unwrap().docked());
        assert!(!s.submit(0, stale));
        press(&mut s, 1, Command::Throttle(0.6));
        assert_eq!(s.world().ship(1).unwrap().throttle, 0.6);
    }

    fn period() -> Command {
        Command::WarpStep {
            up: true,
            physics: false,
        }
    }

    fn comma() -> Command {
        Command::WarpStep {
            up: false,
            physics: false,
        }
    }

    fn issue(s: &mut Session, id: usize, input: Input) -> bool {
        let mut request = order(s, id, Command::Pause);
        request.input = input;
        s.submit(id, request)
    }

    #[test]
    fn t10_tracking_warp_requires_an_empty_cockpit_and_a_current_host_order() {
        let mut s = start(2);
        let rate = || Command::Select(WarpMode::Time, 1);
        assert!(issue(&mut s, 0, Input::Return));
        assert!(!issue(&mut s, 0, Input::Flight(rate())));
        let stale = order(&s, 0, rate());
        assert!(issue(&mut s, 1, Input::Return));
        assert!(!s.submit(0, stale));
        assert!(!issue(&mut s, 1, Input::Flight(rate())));
        assert!(!issue(&mut s, 0, Input::Flight(Command::Stage)));
        assert!(!issue(&mut s, 0, Input::Flight(Command::Throttle(1.))));
        assert_eq!(s.brief(0).unwrap().rate, 1.);
        press(&mut s, 0, rate());
        let before = s.world().time;
        s.advance();
        assert!((s.world().time - before - 5. / 60.).abs() < 1e-8);
        assert_eq!(s.brief(1).unwrap().rate, 5.);
        press(&mut s, 0, Command::Select(WarpMode::Time, 0));
        assert_eq!(s.brief(1).unwrap().rate, 1.);
        press(&mut s, 0, rate());
        assert!(issue(&mut s, 1, Input::Pilot(1)));
        assert_eq!(s.brief(1).unwrap().rate, 1.);
        assert!(!issue(&mut s, 0, Input::Flight(rate())));
    }

    #[test]
    fn t10_tracking_hosts_can_advance_a_clamped_ship_without_launching_it() {
        let mut s = Session::new(&Craft::default(), Site::Apron).unwrap();
        assert!(issue(&mut s, 0, Input::Return));
        assert_eq!(s.brief(0).unwrap().selection, (WarpMode::Time, 0));
        press(&mut s, 0, Command::Select(WarpMode::Time, 2));
        s.advance();
        assert_eq!(s.world().status, Status::Pad);
        assert!((s.world().time - 10. / 60.).abs() < 1e-8);
        assert!(issue(&mut s, 0, Input::Pilot(0)));
        assert_eq!(s.brief(0).unwrap().selection, (WarpMode::Physics, 0));
    }

    #[test]
    fn t10_pilot_selection_and_rejoin_wake_once_then_allow_sleep() {
        let mut s = start(1);
        let id = s
            .join(&Craft::decode("KSP7 0 AaBa").unwrap(), Site::Apron)
            .unwrap();
        press(&mut s, id, Command::Stage);
        let ship = s.run.sim.ship_mut(1).unwrap();
        ship.set_throttle(0.);
        let up = ship.up();
        ship.pos = ship.pos + up * 0.05;
        ship.vel = ship.body.surface_velocity(ship.pos) - up * 0.3;
        for reconnect in [false, true] {
            for _ in 0..120 {
                s.advance();
            }
            let ship = s.world().ship(1).unwrap();
            assert_eq!(ship.status, Status::Landed);
            assert_eq!(s.brief(0).unwrap().selection, (WarpMode::Time, 0));
            let pose = (ship.pos, ship.vel);
            if reconnect {
                assert!(s.leave(id));
                assert!(s.rejoin(id));
            } else {
                assert!(issue(&mut s, id, Input::Return));
                assert!(issue(&mut s, id, Input::Pilot(1)));
            }
            let ship = s.world().ship(1).unwrap();
            assert!(!ship.grounded());
            assert_eq!(s.brief(0).unwrap().selection, (WarpMode::Physics, 0));
            assert_eq!((ship.pos, ship.vel), pose);
        }
    }

    #[test]
    fn t10_pilot_refuses_a_ship_that_crashed_after_selection() {
        let mut s = start(2);
        assert!(issue(&mut s, 1, Input::Launch(Box::default(), Site::Apron)));
        assert!(issue(&mut s, 1, Input::Return));
        let mut request = order(&s, 1, Command::Pause);
        request.input = Input::Pilot(1);
        let before = s.brief(1).unwrap();
        s.run.sim.ship_mut(1).unwrap().status = Status::Crashed;
        assert!(!s.submit(1, request));
        assert_eq!(s.brief(1).unwrap().seen.lease, before.seen.lease);
        assert!(s.seats[1].in_bay);
        assert_eq!(s.seats[1].ship, 2);
        assert!(issue(&mut s, 1, Input::Pilot(2)));
    }

    #[test]
    fn t10_relaunch_separates_pilot_count_from_ship_slots_and_renews_leases() {
        let mut s = start(PILOTS);
        assert!(s.join(&craft(), Site::Orbit).is_err());
        press(&mut s, 0, Command::Throttle(1.));
        let mut delayed = order(&s, 0, Command::Throttle(1.));
        delayed.sequence += 100;
        assert!(issue(&mut s, 0, Input::Return));
        assert_eq!(s.world().throttle, 0.);
        assert_eq!(s.active, 15);
        assert_eq!(s.piloting(), 14);
        assert!(!issue(&mut s, 0, Input::Flight(Command::Stage)));
        for i in 1..PILOTS {
            press(&mut s, i, period());
        }
        assert_eq!(s.brief(1).unwrap().rate, 5.);
        s.advance();
        let original = s.world().sample();
        assert!(!issue(
            &mut s,
            0,
            Input::Launch(Box::new(Craft::empty()), Site::Apron)
        ));
        assert_eq!(s.ships().count(), 4);
        assert!(issue(&mut s, 0, Input::Launch(Box::default(), Site::Apron)));
        assert_eq!(s.ships().count(), 5);
        assert_eq!(s.piloting(), 15);
        assert_eq!(s.brief(0).unwrap().rate, 1.);
        assert!(!s.brief(0).unwrap().translation_keys);
        assert!(!s.submit(0, delayed));
        assert_eq!(s.world().sample(), original);
        assert_eq!(s.brief(3).unwrap().target_ship, Some(4));
        assert!(!issue(&mut s, 1, Input::Pilot(0)));
        assert!(!issue(&mut s, 1, Input::Delete(0)));
        assert!(!issue(&mut s, 0, Input::Delete(4)));
        assert!(issue(&mut s, 0, Input::Delete(0)));
        assert!(!issue(&mut s, 0, Input::Pilot(0)));
        assert_eq!(s.ships().map(|v| v.id).collect::<Vec<_>>(), [1, 2, 3, 4]);
        // P2 now owns the root. P1's continuous input belongs on slot 3.
        press(
            &mut s,
            0,
            Command::Sticks(Sticks {
                throttle: 1,
                ..Default::default()
            }),
        );
        s.advance();
        assert_eq!(s.world().throttle, 0.);
        assert_eq!(s.world().ship(3).unwrap().throttle, 0.63 / 60.);
        assert!(issue(&mut s, 1, Input::Return));
        assert!(issue(
            &mut s,
            1,
            Input::Launch(Box::new(craft()), Site::Orbit)
        ));
        assert_eq!(s.ships().last().unwrap().id, 5);
        assert!(issue(&mut s, 1, Input::Pilot(1)));
        assert_eq!(s.seats[1].ship, 0);
        assert!(issue(&mut s, 1, Input::Delete(5)));
        assert!(issue(&mut s, 1, Input::Return));
        assert!(!issue(&mut s, 1, Input::Delete(1)));
    }

    #[test]
    fn t10_host_removes_real_fragments_without_reusing_a_displayed_index() {
        let mut s = Session::new(&Craft::default(), Site::Apron).unwrap();
        s.join(&Craft::default(), Site::Orbit).unwrap();
        press(&mut s, 0, Command::Stage);
        s.advance();
        press(&mut s, 0, Command::Stage);
        press(&mut s, 1, Command::Stage);
        let count = s.world().debris().len();
        assert!(count >= 2);
        let cull = || Input::Cull {
            keep: 0,
            oldest: false,
        };
        assert!(!issue(&mut s, 1, Input::DeleteDebris(0)));
        assert!(!issue(&mut s, 1, cull()));
        let mut delayed = order(&s, 0, Command::Pause);
        delayed.sequence += 100;
        delayed.input = Input::DeleteDebris(0);
        assert!(issue(&mut s, 0, Input::DeleteDebris(0)));
        assert!(!s.submit(0, delayed));
        assert_eq!(s.world().debris().len(), count - 1);
        assert!(issue(&mut s, 0, cull()));
        s.advance();
        assert_eq!(s.ships().count(), 2);
        assert!(s.world().debris().is_empty());
    }

    #[test]
    fn t10_views_follow_the_selected_ship_through_ignition_and_separation() {
        let mut s = Session::new(&craft(), Site::Apron).unwrap();
        s.join(&Craft::default(), Site::Apron).unwrap();
        s.join(&craft(), Site::Orbit).unwrap();
        let mut view = Run::new(Flight::formation(&craft(), Site::Apron).unwrap());
        for step in 0..3 {
            if step > 0 {
                press(&mut s, 1, Command::Stage);
                s.advance();
            }
            for id in 0..3 {
                let b = s.publish(id, &mut view).unwrap();
                let ship = s.world().ship(id).unwrap();
                let peer = s.world().ship(b.target.unwrap()).unwrap();
                assert_eq!(view.sim.sample(), ship.sample());
                assert_eq!(view.sim.has_rcs(), id != 1);
                assert_eq!(view.sim.debris().len(), s.world().debris().len() + 2);
                let target = view.sim.target().unwrap();
                assert_eq!(target.sample(), peer.sample());
                assert_eq!(
                    target.instances().len(),
                    peer.display_group().instances.len()
                );
                assert_eq!(target.parked(), peer.status == Status::Pad);
                assert!(view.sim.debris().iter().all(|p| p.time == ship.time));
            }
        }
        assert!(!s.world().debris().is_empty());
        let mut cycle = order(&s, 0, Command::Reference);
        cycle.input = Input::NextTarget;
        assert!(s.submit(0, cycle));
        assert_eq!(s.publish(0, &mut view).unwrap().target, Some(2));
        assert_eq!(
            view.sim.target().unwrap().sample(),
            s.world().ship(2).unwrap().sample()
        );
        assert_eq!(s.world().ships().count(), 3);
    }

    #[test]
    fn t10_a_waiting_ship_allows_time_warp_and_launch_brakes_the_fleet() {
        let mut s = Session::new(&craft(), Site::Apron).unwrap();
        assert_eq!(s.brief(0).unwrap().selection, (WarpMode::Physics, 0));
        s.join(&craft(), Site::Orbit).unwrap();
        assert_eq!(s.brief(0).unwrap().selection, (WarpMode::Time, 0));
        press(&mut s, 0, period());
        press(&mut s, 1, period());
        s.advance();
        assert_eq!(s.world().time, 5. / 60.);
        assert_eq!(s.world().ship(1).unwrap().time, s.world().time);
        assert_eq!(s.brief(1).unwrap().rate, 5.);
        press(&mut s, 1, period());
        press(&mut s, 0, Command::Stage);
        assert!(s.vote.is_none());
        assert_eq!(s.run.warp(), Warp::REALTIME);
        assert_eq!(s.run.warp_stop(), Some(WarpStop::Liftoff));
        assert_eq!(s.brief(1).unwrap().selection, (WarpMode::Physics, 0));

        let mut s = start(1);
        s.join(&craft(), Site::Apron).unwrap();
        s.leave(1);
        press(&mut s, 0, period());
        assert_eq!(s.brief(0).unwrap().rate, 5.);
        s.advance();
        assert!(s.world().ships().all(|f| f.time == 5. / 60.));
        press(&mut s, 0, Command::Select(WarpMode::Physics, 1));
        assert_eq!(s.brief(0).unwrap().rate, 2.);
    }

    #[test]
    fn t10_guest_touchdown_keeps_physics_warp_and_clears_the_vote() {
        let mut s = start(1);
        let id = s
            .join(&Craft::decode("KSP7 0 AaBa").unwrap(), Site::Apron)
            .unwrap();
        press(&mut s, id, Command::Stage);
        press(&mut s, id, Command::Throttle(0.));
        press(&mut s, 0, Command::Select(WarpMode::Physics, 3));
        press(&mut s, id, period());
        press(&mut s, id, period());
        assert!(s.vote.is_some());
        for _ in 0..24 {
            s.advance();
        }
        assert_eq!(s.world().ship(1).unwrap().status, Status::Landed);
        assert!(s.vote.is_none());
        assert_eq!(s.brief(0).unwrap().rate, 8.);
        assert_eq!(s.brief(id).unwrap().rate, 8.);
    }

    #[test]
    fn t10_a_delayed_cutoff_still_requires_the_same_hull_and_pilot() {
        let mut s = start(2);
        press(&mut s, 1, Command::Throttle(0.5));
        let cutoff = order(&s, 1, Command::Throttle(0.));
        let increase = order(&s, 1, Command::Throttle(1.));
        for _ in 0..=MAX_AGE {
            s.advance();
        }
        let mut wrong_hull = cutoff.clone();
        wrong_hull.seen.topology += 1;
        assert!(!s.submit(1, wrong_hull));
        assert!(!s.submit(1, increase));
        assert_eq!(s.world().ship(1).unwrap().throttle, 0.5);
        assert!(s.submit(1, cutoff.clone()));
        assert_eq!(s.world().ship(1).unwrap().throttle, 0.);
        assert!(!s.submit(1, cutoff.clone()));
        assert!(s.leave(1) && s.rejoin(1));
        press(&mut s, 1, Command::Throttle(0.5));
        assert!(!s.submit(1, cutoff));
        assert_eq!(s.world().ship(1).unwrap().throttle, 0.5);
    }

    #[test]
    fn t10_a_delayed_brake_reduces_the_effective_rate() {
        let mut s = start(2);
        press(&mut s, 0, Command::Select(WarpMode::Time, 7));
        press(&mut s, 1, period());
        let late_increase = order(&s, 1, period());
        let brake = order(&s, 1, comma());
        for _ in 0..=MAX_AGE {
            s.advance();
        }
        assert_eq!(s.brief(0).unwrap().rate, 50.);
        assert!(!s.submit(1, late_increase));
        assert!(s.submit(1, brake));
        assert_eq!(s.brief(0).unwrap().rate, 10.);
    }

    #[test]
    fn t10_only_the_displayed_vote_counts_and_any_pilot_can_brake() {
        for count in 2..=PILOTS {
            let mut s = start(count);
            let old = order(&s, 0, period());
            press(&mut s, 1, Command::Select(WarpMode::Time, 3));
            assert!(!s.submit(0, old));
            let vote = s.brief(0).unwrap().vote.unwrap();
            assert_eq!(vote.agreed, 2);
            assert_eq!(vote.request, Request::Rate(WarpMode::Time, 3));
            press(&mut s, 1, period());
            for i in 2..count {
                press(&mut s, i, period());
            }
            s.advance();
            assert_eq!(s.world().time, 1. / 60.);
            assert_eq!(s.brief(0).unwrap().rate, 1.);
            press(
                &mut s,
                0,
                Command::WarpStep {
                    up: true,
                    physics: true,
                },
            );
            assert!(s.vote.is_none());
            assert_eq!(s.brief(0).unwrap().rate, 50.);
            s.advance();
            assert_eq!(s.world().time, 1. / 60. + 50. / 60.);
            press(&mut s, count - 1, comma());
            assert_eq!(s.brief(1).unwrap().rate, 10.);
            press(&mut s, 0, period());
            press(&mut s, 1, Command::Select(WarpMode::Time, 0));
            assert!(s.vote.is_none());
            assert_eq!(s.run.warp(), Warp::REALTIME);
        }
    }

    #[test]
    fn t10_impaired_link_cannot_reuse_a_vote_or_a_lease() {
        for delay_ms in [20, 80, 180, 500] {
            let mut s = start(3);
            press(&mut s, 2, Command::Throttle(1.));
            let delayed_throttle = order(&s, 2, Command::Throttle(1.));
            press(&mut s, 0, period());
            let old = order(&s, 1, period());
            press(&mut s, 2, comma());
            press(&mut s, 0, period());
            for _ in 0..(delay_ms * 60 + 999) / 1000 {
                s.advance();
            }
            assert!(!s.submit(1, old));
            press(&mut s, 1, period());
            assert_eq!(s.vote.unwrap().agreed, 3);
            assert!(s.leave(2));
            assert!(s.vote.is_none());
            assert_eq!(s.run.warp(), Warp::REALTIME);
            assert!(s.rejoin(2));
            assert!(!s.submit(2, delayed_throttle));
            assert_eq!(s.world().ship(2).unwrap().throttle, 0.);
            assert!(!s.world().ship(2).unwrap().rcs());
            let retry = order(&s, 2, Command::Rcs);
            press(&mut s, 2, Command::Rcs);
            assert!(!s.submit(2, retry));
            assert!(s.world().ship(2).unwrap().rcs());
            assert!(s.world().ship(0).unwrap().rcs());
        }
    }

    #[test]
    fn t10_map_deadline_and_physics_mode_require_every_pilot() {
        let mut s = start(2);
        press(
            &mut s,
            0,
            Command::WarpStep {
                up: true,
                physics: true,
            },
        );
        assert!(s.vote.is_some());
        press(&mut s, 1, period());
        assert_eq!(s.brief(1).unwrap().rate, 2.);
        press(&mut s, 0, comma());
        press(&mut s, 1, Command::Map(MapAction::Warp(0.75)));
        assert!(s.world().ship(1).unwrap().rcs());
        assert_eq!(s.run.warp(), Warp::REALTIME);
        press(&mut s, 0, period());
        assert!(!s.world().ship(1).unwrap().rcs());
        assert!(s.world().rcs());
        s.advance();
        assert_eq!(s.run.warp(), Warp::AtNode);
        assert!(s.world().ships().all(|f| f.time == 0.75));
        press(&mut s, 0, Command::ResumeNode);
        assert_eq!(s.run.warp(), Warp::REALTIME);
        press(&mut s, 1, Command::Select(WarpMode::Time, 4));
        press(&mut s, 0, period());
        assert_eq!(s.brief(0).unwrap().rate, 50.);
        press(
            &mut s,
            0,
            Command::Sticks(Sticks {
                pitch: 1,
                ..Sticks::default()
            }),
        );
        s.advance();
        assert_eq!(s.brief(1).unwrap().rate, 1.);
    }
}
