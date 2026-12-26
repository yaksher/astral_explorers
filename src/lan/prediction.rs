//! Each checkpoint precedes the inputs for its tick. A correction can create
//! contacts and change target tracking anywhere in the fleet.
use super::*;
use std::collections::VecDeque;

pub(super) const MAX_LEAD: u64 = 2 * timing::MAX_DELAY as u64 + 8;
pub(super) const MAX_PENDING: usize = 2048;
const MAX_FRAMES: usize = 16;
const HISTORY_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone)]
pub(super) struct Scheduled {
    pub tick: u64,
    pub pilot: usize,
    pub order: Order,
}

impl Scheduled {
    pub fn key(&self) -> (u64, usize, u64) {
        (self.tick, self.pilot, self.order.sequence)
    }

    pub fn same_command(&self, other: &Self) -> bool {
        self.pilot == other.pilot
            && self.order.seen.lease == other.order.seen.lease
            && self.order.sequence == other.order.sequence
    }
}

pub(super) fn speculative(order: &Order) -> bool {
    // Fleet edits and collective decisions stay on the confirmed clock.
    matches!(
        &order.input,
        Input::NextTarget
            | Input::Flight(
                Command::Sticks(_)
                    | Command::Throttle(_)
                    | Command::Sas
                    | Command::Hold(_)
                    | Command::ManeuverTarget(_)
                    | Command::Rcs
                    | Command::Priority
                    | Command::Autopilot
                    | Command::Reference
                    | Command::Gear
                    | Command::Stage
                    | Command::Dock(_)
                    | Command::Fire
                    | Command::Joint { .. }
                    | Command::Program { .. }
            )
    )
}

#[derive(Default)]
pub(super) struct Prediction {
    // Digests outlive the expensive copies. Even a high-latency player can
    // validate the prefix while retaining only a few recent fleet images.
    hashes: VecDeque<(u64, u32)>,
    frames: VecDeque<Session>,
    inputs: Vec<Scheduled>,
    anchor: Option<(u64, u32)>,
}

impl Prediction {
    pub fn rebase(&mut self) {
        // Later orders may already have arrived on the control stream.
        // Old physical states can never replace a repaired world.
        self.anchor = None;
        self.hashes.clear();
        self.frames.clear();
    }

    pub fn view<'a>(&'a self, base: &'a Session) -> &'a Session {
        self.frames.back().unwrap_or(base)
    }

    pub fn hint(&mut self, input: Scheduled) {
        if !speculative(&input.order) || input.pilot >= PILOTS {
            return;
        }
        if let Some((tick, _)) = self.anchor
            && !(tick..=tick.saturating_add(MAX_LEAD)).contains(&input.tick)
        {
            return;
        }
        if self.inputs.len() >= MAX_PENDING || self.inputs.iter().any(|s| s.same_command(&input)) {
            return;
        }
        let index = self.inputs.partition_point(|s| s.key() < input.key());
        self.invalidate_after(input.tick);
        self.inputs.insert(index, input);
    }

    pub fn reject(&mut self, pilot: usize, lease: u64, sequence: u64) {
        if let Some(index) = self.inputs.iter().position(|s| {
            s.pilot == pilot && s.order.seen.lease == lease && s.order.sequence == sequence
        }) {
            let input = self.inputs.remove(index);
            self.invalidate_after(input.tick);
        }
    }

    fn invalidate_after(&mut self, tick: u64) {
        self.frames.retain(|s| s.tick() <= tick);
        self.hashes.retain(|&(t, _)| t <= tick);
        if self.frames.is_empty() {
            self.hashes.clear();
        }
    }

    /// Reuse the prediction only after the host seals the complete prefix
    /// and its full state matches. A missed prediction is normal.
    pub fn confirm(&mut self, tick: u64, digest: u32) -> Option<Session> {
        if self.anchor == Some((tick, digest)) {
            return None;
        }
        self.anchor = Some((tick, digest));
        self.inputs.retain(|s| s.tick >= tick);
        let matched = self.hashes.contains(&(tick, digest));
        if !matched {
            self.hashes.clear();
            self.frames.clear();
            return None;
        }
        self.hashes.retain(|&(t, _)| t > tick);
        while self.frames.front().is_some_and(|s| s.tick() < tick) {
            self.frames.pop_front();
        }
        if self.frames.front().is_some_and(|s| s.tick() == tick) {
            return self.frames.pop_front();
        }
        None
    }

    pub fn advance(&mut self, base: &Session, target: u64, started: Instant) {
        let target = target.min(base.tick().saturating_add(MAX_LEAD));
        for step in 0..30 {
            let current = self.view(base);
            if current.tick() >= target {
                break;
            }
            // At one step per poll a correction would leave the cockpit
            // permanently behind. Admit one extra step if the first fit
            // comfortably within a 16.7 ms worker tick.
            let budget_ms = if step == 1 { 6 } else { 2 };
            if step != 0 && started.elapsed() >= Duration::from_millis(budget_ms) {
                break;
            }
            let mut game = current.clone();
            let tick = game.tick();
            for input in self.inputs.iter().filter(|s| s.tick == tick) {
                game.submit(input.pilot, input.order.clone());
            }
            advance_timed(&mut game);
            let (digest, bytes) = checkpoint::fingerprint(&game);
            let capacity = (HISTORY_BYTES / bytes).clamp(1, MAX_FRAMES);
            self.hashes.push_back((game.tick(), digest));
            self.frames.push_back(game);
            while self.frames.len() > capacity {
                self.frames.pop_front();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::DockState;

    fn hint(game: &Session, tick: u64, sequence: u64, command: Command) -> Scheduled {
        Scheduled {
            pilot: 1,
            tick,
            order: Order {
                seen: game.brief(1).unwrap().seen,
                sequence,
                input: Input::Flight(command),
            },
        }
    }

    fn reach(prediction: &mut Prediction, base: &Session, target: u64) {
        while prediction.view(base).tick() < target {
            prediction.advance(base, target, Instant::now());
        }
    }

    #[test]
    fn t10_reordered_hints_keep_the_entire_unconfirmed_suffix() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        let burn = hint(&game, 1, 1, Command::Throttle(0.8));
        let cut = hint(&game, 5, 2, Command::Throttle(0.));
        branch.hint(cut.clone());
        reach(&mut branch, &game, 8);
        let before = checkpoint::digest(branch.view(&game));
        branch.hint(burn.clone());
        branch.hint(burn.clone());
        assert_eq!(branch.view(&game).tick(), 1);
        reach(&mut branch, &game, 8);
        assert_ne!(checkpoint::digest(branch.view(&game)), before);
        assert_eq!(game.tick(), 0);
        assert_eq!(game.seats[1].sequence, 0);
        for t in 0..8 {
            if t == 1 {
                assert!(game.submit(1, burn.order.clone()));
            } else if t == 5 {
                assert!(game.submit(1, cut.order.clone()));
            }
            game.advance();
            let promoted = branch.confirm(t + 1, checkpoint::digest(&game)).unwrap();
            assert_eq!(
                checkpoint::encode(&promoted).unwrap(),
                checkpoint::encode(&game).unwrap()
            );
        }
        branch.hint(burn);
        assert!(branch.inputs.is_empty());
    }

    #[test]
    fn t10_correction_undoes_a_predicted_dock_and_both_lease_changes() {
        let craft = Craft::docking_trainer();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        game.run.sim.docking_fixture();
        let arm = Command::Dock(DockState::Armed);
        assert!(game.submit(
            0,
            Order {
                seen: game.brief(0).unwrap().seen,
                sequence: 1,
                input: Input::Flight(arm.clone()),
            }
        ));
        let mut approach = game.clone();
        assert!(approach.submit(1, hint(&game, 0, 1, arm.clone()).order));
        while !approach.world().docked() {
            assert!(approach.tick() < 420);
            approach.advance();
        }
        let contact = approach.tick();
        while game.tick() + 6 < contact {
            game.advance();
        }
        let mut branch = Prediction::default();
        branch.confirm(game.tick(), checkpoint::digest(&game));
        let proposal = hint(&game, game.tick(), 1, arm);
        branch.hint(proposal.clone());
        reach(&mut branch, &game, contact);
        assert!(branch.view(&game).world().docked());
        assert!(!game.world().docked());
        // The remote pilot's direct packet missed the host deadline.
        branch.reject(1, proposal.order.seen.lease, 1);
        reach(&mut branch, &game, contact);
        let predicted = checkpoint::encode(branch.view(&game)).unwrap();
        while game.tick() < contact {
            game.advance();
        }
        assert!(!game.world().docked());
        assert_eq!(predicted, checkpoint::encode(&game).unwrap());
    }
}
