//! One host clock and one control lease per ship. A transport supplies the
//! authenticated connection slot, never a ship number from the input body.
//! The same accepted events drive headless tests and remote playback.
use super::{Command, MapAction, Run, Sticks, Warp, WarpMode, WarpStop};
use crate::{
    craft::Craft,
    flight::{Flight, Site, Status},
};

#[path = "lan.rs"]
pub mod lan;

pub const PILOTS: usize = 4;
const MAX_AGE: u64 = 120;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    Rate(WarpMode, usize),
    Node(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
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

#[derive(Debug)]
pub enum Input {
    Flight(Command),
    NextTarget,
}

#[derive(Debug)]
pub struct Order {
    pub seen: Stamp,
    pub sequence: u64,
    pub input: Input,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brief {
    pub seen: Stamp,
    pub pilot: usize,
    pub active: u8,
    pub translation_keys: bool,
    pub target: Option<usize>,
    pub vote: Option<Vote>,
    pub selection: (WarpMode, usize),
    pub rate: f64,
    pub limit: (f64, &'static str, usize),
}

#[derive(Default)]
struct Station {
    ship: usize,
    translation_keys: bool,
    term: u64,
    sequence: u64,
    sticks: Sticks,
    target: Option<usize>,
}

pub struct Session {
    run: Run,
    seats: Vec<Station>,
    active: u8,
    tick: u64,
    round: u64,
    vote: Option<Vote>,
}

impl Session {
    pub fn new(craft: &Craft, site: Site) -> Result<Self, &'static str> {
        let mut session = Self {
            run: Run::new(Flight::formation(craft, site)?),
            seats: Vec::with_capacity(PILOTS),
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

    pub fn brief(&self, pilot: usize) -> Option<Brief> {
        let seat = self.seats.get(pilot)?;
        if self.active & (1 << pilot) == 0 {
            return None;
        }
        let ship = self.world().ship(seat.ship)?;
        let selection = self.run.warp_selection();
        let limit = self.run.limiting_ship(selection.0);
        Some(Brief {
            pilot,
            seen: Stamp {
                tick: self.tick,
                lease: seat.term,
                topology: ship.topology_revision(),
                round: self.round,
            },
            active: self.active,
            translation_keys: seat.translation_keys,
            target: seat.target,
            vote: self.vote,
            selection,
            rate: self.run.warp_rate(),
            limit,
        })
    }

    /// The display sees the same epoch for its hull, peers and ballot.
    pub fn publish(&self, id: usize, into: &mut Run) -> Option<Brief> {
        let brief = self.brief(id)?;
        let target = brief.target.map(|i| self.seats[i].ship);
        self.world()
            .present_ship(self.seats[id].ship, target, &mut into.sim);
        into.warp = self.run.warp;
        into.stop = self.run.stop;
        into.sticks = self.seats[id].sticks;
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

    fn enroll(&mut self, ship: usize) -> usize {
        let id = self.seats.len();
        self.seats.push(Station {
            ship,
            translation_keys: self.world().ship(ship).unwrap().has_rcs(),
            ..Station::default()
        });
        self.rejoin(id);
        id
    }

    pub fn join(&mut self, craft: &Craft, site: Site) -> Result<usize, &'static str> {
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
        seat.sequence = 0;
        self.active |= 1 << id;
        self.reset_clock();
        self.targets();
        true
    }

    pub fn leave(&mut self, id: usize) -> bool {
        if id == 0 || id >= self.seats.len() || self.active & (1 << id) == 0 {
            return false;
        }
        self.active &= !(1 << id);
        let seat = &mut self.seats[id];
        seat.sticks = Sticks::default();
        self.run.sim.ship_mut(seat.ship).unwrap().neutralize();
        // Departure never converts a partial vote to a unanimous one.
        self.reset_clock();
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
                .map(|t| self.world().ship(self.seats[t].ship).unwrap().sample());
            self.run.sim.ship_mut(seat.ship).unwrap().tracked_ship = sample;
        }
    }

    // Reuse the ordinary edge and stick interpreters. Temporarily lend them
    // the selected hull and its held sample. The encounter workspace, clock
    // and fragment list stay with ship zero across the whole operation.
    fn control(&mut self, id: usize, apply: impl FnOnce(&mut Run)) {
        let seat = &mut self.seats[id];
        let mut others = std::mem::take(&mut self.run.sim.companions);
        if seat.ship != 0 {
            std::mem::swap(&mut self.run.sim, &mut others[seat.ship - 1]);
        }
        std::mem::swap(&mut seat.sticks, &mut self.run.sticks);
        apply(&mut self.run);
        std::mem::swap(&mut seat.sticks, &mut self.run.sticks);
        if seat.ship != 0 {
            std::mem::swap(&mut self.run.sim, &mut others[seat.ship - 1]);
        }
        self.run.sim.companions = others;
        self.run.sim.gather_releases();
    }

    /// Host assigns the next uncommitted boundary. No retiming of an
    /// already committed tick. TCP orders edges, sequences suppress retries.
    pub fn submit(&mut self, id: usize, order: Order) -> bool {
        let Some(now) = self.brief(id) else {
            return false;
        };
        let seen = order.seen;
        let seat = &self.seats[id];
        // Even after a slow replay, the current lease can still release
        // held axes or brake the clock. A late increase stays invalid.
        let release = match &order.input {
            Input::Flight(Command::Sticks(sticks)) => *sticks == Sticks::default(),
            Input::Flight(
                Command::WarpStep { up: false, .. }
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
        let ship_on_pad = self.run.sim.ship(seat.ship).unwrap().status == Status::Pad;
        let (mode, index) = now.selection;
        match order.input {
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
                | Command::ResumeNode
                | Command::Program { .. }
                | Command::Board
                | Command::Eva
                | Command::BrakeSuit
                | Command::Grip
                | Command::Suspend(_)
                | Command::Terrain(_) => return false,
                Command::Stage if topology && ship_on_pad => {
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
        if vote.agreed == self.active {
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

    pub fn advance(&mut self) {
        let before = self.run.warp;
        let impacts = self.world().collision_count;
        let mut flying = [false; PILOTS];
        for (i, flag) in flying.iter_mut().enumerate().take(self.seats.len()) {
            *flag = self.world().ship(i).unwrap().status == Status::Flying;
            if i != 0 && !self.run.paused() {
                self.control(i, Run::sample_sticks);
            }
        }
        self.run.sticks = self.seats[0].sticks;
        if self.run.running() || !self.run.paused() && self.seats.len() > 1 {
            self.run.tick();
        }
        self.run.sticks = Sticks::default();
        self.tick += 1;
        self.targets();
        let mut stop = None;
        for (s, was_flying) in self.world().ships().zip(flying) {
            if was_flying && s.status != Status::Flying {
                stop = Some(if s.status == Status::Crashed {
                    WarpStop::Crashed
                } else {
                    WarpStop::Landed
                });
            }
        }
        if let Some(reason) = stop {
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
    fn t10_a_waiting_ship_allows_physics_warp_and_launch_brakes_the_fleet() {
        let mut s = Session::new(&craft(), Site::Apron).unwrap();
        s.join(&craft(), Site::Orbit).unwrap();
        press(&mut s, 0, period());
        press(&mut s, 1, period());
        s.advance();
        assert_eq!(s.world().time, 2. / 60.);
        assert_eq!(s.world().ship(1).unwrap().time, s.world().time);
        assert_eq!(s.brief(1).unwrap().rate, 2.);
        press(&mut s, 1, period());
        press(&mut s, 0, Command::Stage);
        assert!(s.vote.is_none());
        assert_eq!(s.run.warp(), Warp::REALTIME);
        assert_eq!(s.run.warp_stop(), Some(WarpStop::Liftoff));

        let mut s = start(1);
        s.join(&craft(), Site::Apron).unwrap();
        s.leave(1);
        press(&mut s, 0, period());
        assert_eq!(s.brief(0).unwrap().rate, 2.);
        s.advance();
        assert!(s.world().ships().all(|f| f.time == 2. / 60.));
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
