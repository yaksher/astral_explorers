//! Each checkpoint precedes the inputs for its tick. A correction can create
//! contacts and change target tracking anywhere in the fleet.
use super::*;
use std::collections::VecDeque;

pub(super) const MAX_LEAD: u64 = 2 * timing::MAX_DELAY as u64 + 8;
pub(super) const MAX_PENDING: usize = 2048;
const HISTORY_BYTES: usize = 32 * 1024 * 1024;
// At most 200 ms of committed stick changes may be absent from a
// display-only pass. Give up sooner if the host reaches its tip.
const FINISH_WINDOW: u64 = 12;
// Direct samples can precede their commit by half a second. Never
// extend the same display image for more than 250 ms after receipt.
const DISPLAY_WINDOW: u64 = 15;
// Late steering samples tend to correct the same part of a long
// forecast in quick succession. Keep the next eight boundaries dense,
// then retain one in four until we catch the old tip.
const DENSE_TICKS: u64 = 8;
const CHECKPOINT_STRIDE: u64 = 4;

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
        self.id() == other.id()
    }

    fn id(&self) -> (usize, u64, u64) {
        (self.pilot, self.order.seen.lease, self.order.sequence)
    }

    fn sequence_in(&self, game: &Session) -> Option<u64> {
        game.seats
            .get(self.pilot)
            .filter(|seat| seat.term == self.order.seen.lease)
            .map(|seat| seat.sequence)
    }

    fn continuous(&self) -> bool {
        matches!(
            self.order.input,
            Input::Flight(Command::Sticks(_) | Command::Throttle(_))
        )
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
                    | Command::Jettison
                    | Command::Stage
                    | Command::Dock(_)
                    | Command::Fire
                    | Command::Joint { .. }
                    | Command::Part { .. }
                    | Command::Program { .. }
            )
    )
}

fn clock_input(order: &Order) -> bool {
    matches!(
        &order.input,
        Input::Flight(
            Command::WarpStep { .. }
                | Command::Select(..)
                | Command::CancelWarp
                | Command::Pause
                | Command::ResumeNode
                | Command::Map(MapAction::Warp(_) | MapAction::Cancel)
        )
    )
}

/// Keep the same cut in the host forecast and the ordered guest replay.
/// Capture the kind of edit before Session::submit consumes the order.
pub(super) enum Decision {
    FleetEdit,
    Clock { had_vote: bool },
    Other,
}

impl Decision {
    pub fn for_order(base: &Session, order: &Order) -> Self {
        if !relayed(order) {
            Self::FleetEdit
        } else if clock_input(order) {
            Self::Clock {
                had_vote: base.vote.is_some(),
            }
        } else {
            Self::Other
        }
    }

    pub fn accepted(self, prediction: &mut Prediction, base: &Session) {
        match self {
            // Fleet edits have no preview. An impact can advance the
            // round to the same number as a debris deletion.
            Self::FleetEdit => prediction.rebase(),
            // A proposal and its cancellation can share one publication.
            // Track both before verification. Only a clock order can
            // dismiss a vote on a held view, even if another action
            // such as a program start also clears it at 1x.
            Self::Clock { had_vote } if had_vote || base.vote.is_some() => {
                prediction.update_ballot(base);
            }
            _ => {}
        }
    }
}

struct Finishing {
    frame: Session,
    until: u64,
    // Preserve the latest completed tick if this pass expires before
    // reaching its target. Prefer the hold while it remains valid and
    // is ahead of this pass.
    shown: bool,
}

#[derive(Default)]
pub(super) struct Prediction {
    // Older, evicted images have only a digest. Retained images are hashed
    // on confirmation, so a speculative suffix can be discarded cheaply.
    hashes: VecDeque<(u64, u32)>,
    frames: VecDeque<Session>,
    spare: Vec<Session>,
    capacity: usize,
    // Display only. A repair may take multiple polls. This image can
    // move in place but can never seed a repair or verify a host clock.
    held: Option<Session>,
    // First committed tick at which that picture must stop advancing.
    extra_until: u64,
    // A host clock passed a queued continuous sample. This partial
    // image can finish once for display, never for confirmation.
    finishing: Option<Finishing>,
    // When a forecast spans polls, continuous samples must not force it
    // to repeat the first part forever.
    interrupted: bool,
    deferred: Option<u64>,
    // Allow one extra restart per held picture for a late engine
    // start or cutoff. Noisy throttle axes can cross zero every poll.
    restarted_for_throttle: Option<u64>,
    last_late_sample: Option<u64>,
    sparse: std::ops::Range<u64>,
    inputs: Vec<Scheduled>,
    // TCP decisions can precede a duplicate on the unordered peer path.
    rejected: VecDeque<(usize, u64, u64)>,
    // The input stream keeps moving while the checkpoint socket is busy.
    // Only the separate verified anchor can validate a fleet image.
    latest: Option<u64>,
    anchor: Option<(u64, u32)>,
}

impl Prediction {
    pub fn latest(&self) -> u64 {
        self.latest.unwrap_or_default()
    }

    pub fn seal_inputs(&mut self, tick: u64) {
        if self.latest.is_some_and(|latest| tick <= latest) {
            return;
        }
        self.latest = Some(tick);
        // Every older accepted control is already in the ordered journal
        // or its replacement checkpoint. Keep space for future controls.
        let expired = self.inputs.partition_point(|s| s.tick < tick);
        // Replay can receive a clock before the next prediction poll.
        // A pass that already missed an input can no longer verify this
        // suffix. Apply its retiring setpoints before losing their order.
        if expired != 0 {
            let pass = if let Some(pass) = &mut self.finishing {
                Some(&mut pass.frame)
            } else if self.deferred.is_some_and(|from| from < tick) {
                self.frames.back_mut()
            } else {
                None
            };
            if let Some(frame) = pass
                && frame.tick() > tick
            {
                Self::refresh_controls(frame, &self.inputs[..expired]);
            }
        }
        // The hint and its clock can share a read. If the display never
        // saw this input, it cannot safely advance after we retire it.
        if self.extra_until != 0
            && let Some(held) = &self.held
            && self.inputs[..expired].iter().any(|input| {
                input
                    .sequence_in(held)
                    .is_some_and(|n| n < input.order.sequence)
            })
        {
            self.extra_until = 0;
        }
        self.inputs.drain(..expired);
    }

    pub fn rebase(&mut self) {
        // Later orders may already have arrived on the control stream.
        // Old physical states can never replace a repaired world.
        self.anchor = None;
        self.hashes.clear();
        self.frames.clear();
        self.spare.clear();
        self.held = None;
        self.extra_until = 0;
        self.finishing = None;
        self.interrupted = false;
        self.deferred = None;
        self.restarted_for_throttle = None;
        self.last_late_sample = None;
        self.sparse = 0..0;
        self.capacity = 0;
    }

    pub fn view<'a>(&'a self, base: &'a Session) -> &'a Session {
        self.frames.back().unwrap_or(base)
    }

    pub fn displayed<'a>(&'a self, base: &'a Session) -> &'a Session {
        let tip = self.view(base);
        if let Some(pass) = &self.finishing
            && pass.shown
            && pass.frame.tick() > tip.tick()
            && Self::can_hold(&pass.frame, base)
        {
            return &pass.frame;
        }
        self.held
            .as_ref()
            .filter(|s| s.tick() > tip.tick() && Self::can_hold(s, base))
            .unwrap_or(tip)
    }

    fn can_hold(s: &Session, base: &Session) -> bool {
        // A peer can leave or return during a correction. A forecast can
        // also cross an impact before the confirmed fleet does. Both
        // change the round without necessarily changing pilot authority.
        // Compare actual votes and rates even when round numbers coincide.
        let changed = s.active ^ base.active;
        (s.round == base.round
            || changed != 0
            || (s.round > base.round && s.world().collision_count > base.world().collision_count))
            && s.vote == base.vote
            && s.run.warp() == base.run.warp()
            && s.next_id == base.next_id
            && s.vehicles.len() == base.vehicles.len()
            // A confirmed stage can change just the assembly revision.
            // A forecast may already have crossed the same boundary.
            && s.world().ships().zip(base.world().ships()).all(|(a, b)| {
                a.topology_revision() >= b.topology_revision()
            })
            && s.seats.len() == base.seats.len()
            && s.seats
                .iter()
                .zip(&base.seats)
                .enumerate()
                .all(|(id, (a, b))| a.term == b.term || changed & (1 << id) != 0)
    }

    fn slots(&self) -> usize {
        self.capacity - usize::from(self.held.is_some()) - usize::from(self.finishing.is_some())
    }

    /// A proposal or another yes at 1x changes no trajectory. Show the
    /// verified ballot immediately even when rebuilding the view takes
    /// several polls. Only the display copy can carry this annotation.
    pub fn verified(&mut self, base: &Session, bytes: usize) {
        self.size_history(bytes);
        if base.vote.is_some() {
            self.update_ballot(base);
        }
        // A confirmed impact can invalidate the old picture before the
        // correction reaches its tick. Show a compatible pass immediately,
        // even when replay has used the entire budget for this poll.
        if let Some(pass) = &mut self.finishing
            && !pass.shown
            && self.held.as_ref().is_some_and(|s| !Self::can_hold(s, base))
            && pass.frame.active == base.active
            && base.run.warp() == Warp::REALTIME
            && Self::can_hold(&pass.frame, base)
        {
            pass.shown = true;
            self.extra_until = 0;
        }
    }

    fn update_ballot(&mut self, base: &Session) {
        let Some(s) = &mut self.held else {
            return;
        };
        if s.tick() <= base.tick()
            || s.active != base.active
            || s.run.warp() != Warp::REALTIME
            || base.run.warp() != Warp::REALTIME
            || s.world().collision_count != base.world().collision_count
            || matches!(base.vote.map(|v| v.request), Some(Request::Node(t)) if t <= s.world().time)
        {
            return;
        }
        let current = match (s.vote, base.vote) {
            (Some(_), None) | (None, Some(_)) => s.round.checked_add(1) == Some(base.round),
            (Some(old), Some(vote)) => {
                s.round == base.round
                    && old.proposer == vote.proposer
                    && old.request == vote.request
            }
            (None, None) => false,
        };
        if current {
            s.round = base.round;
            s.vote = base.vote;
        }
    }

    fn size_history(&mut self, bytes: usize) {
        self.capacity = (HISTORY_BYTES / bytes).clamp(1, MAX_LEAD as usize);
        if self.capacity == 1 {
            self.held = None;
            self.extra_until = 0;
            self.finishing = None;
        }
        while self.frames.len() > self.slots() {
            self.evict();
        }
        self.spare.truncate(self.slots() - self.frames.len());
    }

    fn evict(&mut self) -> Session {
        let oldest = self.frames.pop_front().unwrap();
        self.hashes
            .push_back((oldest.tick(), checkpoint::digest(&oldest)));
        oldest
    }

    pub fn recycle(&mut self, frame: Session) {
        if self.frames.len() + self.spare.len() < self.slots() {
            self.spare.push(frame);
        }
    }

    pub fn hint(&mut self, input: Scheduled) {
        // A delayed UDP copy can arrive after the refusal. An explicit
        // local resubmission and the ordered relay are new attempts.
        if !self.rejected.contains(&input.id()) {
            self.insert(input, false);
        }
    }

    pub fn local(&mut self, input: Scheduled) {
        self.insert(input, false);
    }

    pub fn relay(&mut self, input: Scheduled) {
        self.insert(input, true);
    }

    fn missed_throttle_change(&self, input: &Scheduled) -> bool {
        let Input::Flight(Command::Throttle(next)) = &input.order.input else {
            return false;
        };
        let Some(tip) = self
            .finishing
            .as_ref()
            .map(|p| &p.frame)
            .or_else(|| self.frames.back())
        else {
            return false;
        };
        input.tick < tip.tick()
            && tip
                .seats
                .get(input.pilot)
                .filter(|seat| seat.term == input.order.seen.lease)
                .and_then(|seat| tip.world().ship(seat.ship))
                .is_some_and(|ship| (ship.throttle == 0.) != (*next == 0.))
    }

    fn insert(&mut self, input: Scheduled, from_host: bool) {
        if input.pilot >= PILOTS || !(speculative(&input.order) || clock_input(&input.order)) {
            return;
        }
        if let Some(tick) = self.latest
            && !(tick..=tick.saturating_add(MAX_LEAD)).contains(&input.tick)
        {
            return;
        }
        if let Some(index) = self.inputs.iter().position(|s| s.same_command(&input)) {
            // Late setpoints move to the first open boundary on the host.
            // Only the ordered relay may replace an earlier timestamp.
            if !from_host || self.inputs[index].tick == input.tick {
                return;
            }
            let prior = self.inputs.remove(index);
            self.extra_until = 0;
            self.invalidate_after(prior.tick);
        } else if self.inputs.len() >= MAX_PENDING {
            return;
        }
        let index = self.inputs.partition_point(|s| s.key() < input.key());
        let continuous = input.continuous();
        if let Some(held) = &self.held
            && self.restarted_for_throttle != Some(held.tick())
            && self.missed_throttle_change(&input)
        {
            self.restarted_for_throttle = Some(held.tick());
            self.invalidate_after(self.deferred.map_or(input.tick, |t| t.min(input.tick)));
        } else if self.interrupted && continuous
            // A one-step correction costs no more than the minimum
            // advance and can correct the very last sample immediately.
            && self.frames.back().is_some_and(|s| s.tick().saturating_sub(input.tick) > 1)
        {
            // Finish the current pass, then replay every queued sample
            // from the earliest changed tick. Confirmation takes priority.
            self.deferred = Some(self.deferred.map_or(input.tick, |t| t.min(input.tick)));
        } else if !continuous || self.finishing.is_none() {
            if continuous
                && let Some(tip) = self.frames.back()
                && tip.tick().saturating_sub(input.tick) > DENSE_TICKS + 1
            {
                // A single isolated change should keep every boundary.
                let previous = self.last_late_sample.replace(input.tick);
                self.sparse = if previous.is_some_and(|t| t.abs_diff(input.tick) <= DENSE_TICKS) {
                    input.tick + DENSE_TICKS + 1..tip.tick()
                } else {
                    0..0
                };
            }
            let first_hold = self.held.is_none();
            // A direct preview may arrive long before its input tick.
            // Bound both the total extension and the time spent missing
            // a committed input, even if new samples keep arriving.
            let first = self.deferred.map_or(input.tick, |t| t.min(input.tick));
            self.invalidate_after(input.tick);
            if !continuous {
                self.extra_until = 0;
            } else if first_hold && self.held.is_some() {
                self.extra_until = self
                    .latest()
                    .saturating_add(DISPLAY_WINDOW)
                    .min(first.saturating_add(FINISH_WINDOW));
            }
        }
        // A new sample can arrive behind an already visible one on a
        // different axis. A stale sequence cannot be applied in place.
        if self.extra_until != 0
            && let Some(held) = &self.held
            && input.tick < held.tick()
            && input
                .sequence_in(held)
                .is_some_and(|n| n >= input.order.sequence)
        {
            self.extra_until = 0;
        }
        self.inputs.insert(index, input);
    }

    pub fn reject(&mut self, pilot: usize, lease: u64, sequence: u64) {
        let id = (pilot, lease, sequence);
        if self.rejected.len() == MAX_PENDING {
            self.rejected.pop_front();
        }
        self.rejected.push_back(id);
        if let Some(index) = self.inputs.iter().position(|s| s.id() == id) {
            let input = self.inputs.remove(index);
            self.extra_until = 0;
            self.invalidate_after(input.tick);
        }
    }

    fn discard_pass(&mut self) {
        if let Some(p) = self.finishing.take() {
            if !p.shown {
                self.spare.push(p.frame);
            } else if let Some(old) = self.held.replace(p.frame) {
                self.extra_until = 0;
                self.spare.push(old);
            }
        }
    }

    fn finish_display_pass(&mut self, base: &Session) {
        let Some(pass) = self.finishing.take() else {
            return;
        };
        let frame = pass.frame;
        if self
            .held
            .as_ref()
            .is_some_and(|s| s.tick() > frame.tick() && Self::can_hold(s, base))
            || !Self::can_hold(&frame, base)
        {
            self.spare.push(frame);
        } else if let Some(old) = self.held.replace(frame) {
            self.extra_until = pass.until;
            self.spare.push(old);
        }
    }

    fn invalidate_after(&mut self, tick: u64) {
        if self
            .finishing
            .as_ref()
            .is_some_and(|p| p.frame.tick() > tick)
        {
            self.discard_pass();
        }
        if self.deferred.is_some_and(|t| tick <= t) {
            self.deferred = None;
        }
        if self.capacity > 1
            && self.held.is_none()
            && self.frames.back().is_some_and(|s| s.tick() > tick)
        {
            self.held = self.frames.pop_back();
            self.extra_until = 0;
        }
        while self.frames.back().is_some_and(|s| s.tick() > tick) {
            self.spare.push(self.frames.pop_back().unwrap());
        }
        if self.frames.is_empty() {
            self.hashes.clear();
            self.interrupted = false;
            self.deferred = None;
        }
    }

    /// Reuse the prediction only after the host seals the complete prefix
    /// and its full state matches. A missed prediction is normal.
    pub fn confirm(&mut self, tick: u64, digest: u32) -> Option<Session> {
        if self.anchor == Some((tick, digest)) {
            return None;
        }
        self.anchor = Some((tick, digest));
        self.seal_inputs(tick);
        if let Some(p) = &self.finishing {
            if tick <= p.until && tick < p.frame.tick() {
                return None;
            }
            self.discard_pass();
        }
        // A queued sample may be absent from this speculative suffix.
        // Never use the suffix to verify or skip a host decision.
        if let Some(from) = self.deferred
            && from < tick
        {
            // With a long lead, starting over on every such clock can
            // starve the local controls forever. Detach just the tip and
            // let the ordered replay verify every intervening boundary.
            if self.interrupted
                && self.held.is_some()
                && tick - from <= FINISH_WINDOW
                && self.frames.back().is_some_and(|s| s.tick() > tick)
            {
                self.finishing = Some(Finishing {
                    frame: self.frames.pop_back().unwrap(),
                    until: from.saturating_add(FINISH_WINDOW),
                    shown: false,
                });
                self.spare.extend(self.frames.drain(..));
                self.hashes.clear();
                self.deferred = None;
                self.interrupted = false;
                return None;
            }
            self.invalidate_after(from);
        }
        while self.hashes.front().is_some_and(|&(t, _)| t < tick) {
            self.hashes.pop_front();
        }
        if self.hashes.front() == Some(&(tick, digest)) {
            self.hashes.pop_front();
            return None;
        }
        self.hashes.clear();
        while self.frames.front().is_some_and(|s| s.tick() < tick) {
            self.spare.push(self.frames.pop_front().unwrap());
        }
        if self.frames.front().is_some_and(|s| s.tick() == tick) {
            let candidate = self.frames.pop_front().unwrap();
            let (actual, bytes) = checkpoint::fingerprint(&candidate);
            if actual == digest {
                self.verified(&candidate, bytes);
                return Some(candidate);
            }
            self.spare.push(candidate);
        }
        // A missing checkpoint is a miss, never proof of agreement.
        // Refill ordinary history when the stream of corrections stops.
        self.sparse = 0..0;
        self.invalidate_after(tick);
        None
    }

    pub fn advance(&mut self, base: &Session, target: u64, started: Instant) {
        self.advance_with(
            base,
            target,
            |step| step == 0 || started.elapsed() < step_budget(step as usize),
            // Estimate only the next two steps. A single expensive
            // contact needn't make the rest of a long rewind expensive.
            |done| started.elapsed() * (done as u32 + 2) >= step_budget(2) * done as u32,
        );
    }

    #[cfg(test)]
    fn advance_while(&mut self, base: &Session, target: u64, budget: impl Fn(u64) -> bool) {
        self.advance_with(base, target, &budget, |done| !budget(done + 2));
    }

    fn advance_with(
        &mut self,
        base: &Session,
        target: u64,
        budget: impl Fn(u64) -> bool,
        nearly_spent: impl Fn(u64) -> bool,
    ) {
        if let Some(p) = &self.finishing
            && (p.frame.active != base.active
                || base.run.warp() != Warp::REALTIME
                || !Self::can_hold(&p.frame, base))
        {
            self.discard_pass();
        }
        if !self.interrupted
            && let Some(tick) = self.deferred.take()
        {
            self.invalidate_after(tick);
        }
        self.interrupted = false;
        if self.capacity == 0 {
            self.size_history(checkpoint::fingerprint(base).1);
        }
        let target = target.min(base.tick().saturating_add(MAX_LEAD));
        let mut display = base.tick() < self.extra_until && self.held.is_some();
        // One relayed input can invalidate two full legs of the trip.
        // Allow that correction to finish if it fits the time budget.
        for step in 0..MAX_LEAD {
            let tip = self
                .finishing
                .as_ref()
                .map_or_else(|| self.view(base), |p| &p.frame);
            let tick = tip.tick();
            if tick >= target {
                self.finish_display_pass(base);
                break;
            }
            // A pending rate decision can change the meaning of every
            // subsequent tick. Wait at its boundary for the host's clock.
            let first = self.inputs.partition_point(|s| s.tick < tick);
            // A node stop freezes physics. Predict only far enough to
            // apply queued controls. Idle stamps would jump backward
            // on resume while the new trajectory is being rebuilt.
            if tip.run.warp() == Warp::AtNode
                && self
                    .inputs
                    .get(first)
                    .is_none_or(|s| s.tick >= target || clock_input(&s.order))
            {
                break;
            }
            let last = first + self.inputs[first..].partition_point(|s| s.tick == tick);
            if self.inputs[first..last]
                .iter()
                .any(|s| clock_input(&s.order))
            {
                // This is the last legal forecast boundary. A completed
                // display pass can show controls from before the vote.
                self.finish_display_pass(base);
                break;
            }
            // Bound the physical horizon too. A single unconfirmed warp
            // step can otherwise put the display minutes past a brake.
            if matches!(tip.run.warp(), Warp::Manual(Some(_)) | Warp::ToNode(_))
                && tip.world().time + tip.run.warp_rate() / 60.
                    > base.world().time + MAX_LEAD as f64 / 60.
            {
                break;
            }
            if !budget(step) {
                if let Some(p) = &mut self.finishing
                    && self
                        .held
                        .as_ref()
                        .is_some_and(|s| p.frame.tick() > s.tick())
                    && Self::can_hold(&p.frame, base)
                {
                    p.shown = true;
                }
                self.interrupted = true;
                break;
            }
            // Give correction priority until at most two more advances
            // look affordable. Leave the last short stretch to finish.
            if display && step >= 2 && target - tick > 2 && nearly_spent(step) {
                display = false;
                if self.step_display(base, target) {
                    continue;
                }
            }
            if let Some(p) = &mut self.finishing {
                if step == 0 {
                    Self::refresh_controls(&mut p.frame, &self.inputs[..first]);
                }
                Self::step(&mut p.frame, &self.inputs[first..last]);
                continue;
            }
            if self.held.as_ref().is_some_and(|s| s.tick() <= tick + 1) {
                self.spare.push(self.held.take().unwrap());
            }
            // A suffix past a deferred sample cannot verify a clock.
            // Run that part in place. Sparse history alone still keeps
            // exact input times and may be used for confirmation.
            let deferred = self.deferred.is_some_and(|from| tick > from);
            if (deferred
                || (self.sparse.contains(&tick) && !tick.is_multiple_of(CHECKPOINT_STRIDE)))
                && let Some(game) = self.frames.back_mut()
            {
                if deferred && step == 0 {
                    Self::refresh_controls(game, &self.inputs[..first]);
                }
                Self::step(game, &self.inputs[first..last]);
                continue;
            }
            let mut game = if self.frames.len() == self.slots() {
                // At capacity one the evicted image is already the tip.
                let mut slot = self.evict();
                if let Some(tip) = self.frames.back() {
                    slot.clone_from(tip);
                }
                slot
            } else if let Some(mut slot) = self.spare.pop() {
                slot.clone_from(self.view(base));
                slot
            } else {
                self.view(base).clone()
            };
            Self::step(&mut game, &self.inputs[first..last]);
            self.frames.push_back(game);
        }
    }

    // Spend at most one step of a long correction on visible controls.
    // This picture cannot seed replay or confirm a host clock.
    fn step_display(&mut self, base: &Session, target: u64) -> bool {
        if base.run.warp() != Warp::REALTIME {
            return false;
        }
        let Some(held) = &mut self.held else {
            return false;
        };
        let tick = held.tick();
        if tick.saturating_add(1) != target
            || held.active != base.active
            || held.world().collision_count != base.world().collision_count
            || held.vote.is_some()
            || !Self::can_hold(held, base)
        {
            return false;
        }
        let end = self.inputs.partition_point(|s| s.tick <= tick);
        let inputs = &self.inputs[..end];
        // Never cross a pending vote or invent the consequences of a
        // discrete action at a different time.
        if !inputs.iter().all(Scheduled::continuous) {
            return false;
        }
        let first = inputs.partition_point(|s| s.tick < tick);
        if Self::refresh_controls(held, &inputs[..first]) {
            // Show the new setpoint, then wait for corrected thrust.
            self.extra_until = 0;
        }
        Self::step(held, &inputs[first..]);
        true
    }

    // Only on a display-only suffix. Steering and throttle share
    // one sequence per pilot. Taking the newest stick sample first
    // could skip a cutoff that arrived for the same tick.
    // Return whether we applied a late throttle setting.
    fn refresh_controls(game: &mut Session, past: &[Scheduled]) -> bool {
        let mut throttle = false;
        for input in past {
            if input.continuous()
                && input
                    .sequence_in(game)
                    .is_some_and(|n| n < input.order.sequence)
                && game.submit(input.pilot, input.order.clone())
            {
                throttle |= matches!(input.order.input, Input::Flight(Command::Throttle(_)));
            }
        }
        throttle
    }

    fn step(game: &mut Session, inputs: &[Scheduled]) {
        for input in inputs {
            game.submit(input.pilot, input.order.clone());
        }
        advance_timed(game);
    }
}

#[cfg(test)]
#[path = "accuracy.rs"]
mod accuracy;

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
    fn t10_a_correction_that_fits_needs_no_extra_display_step() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let turn = hint(
            &game,
            2,
            1,
            Command::Sticks(Sticks {
                yaw: 1,
                ..Sticks::default()
            }),
        );
        for budget in [22, 23, 64] {
            let mut branch = Prediction::default();
            branch.confirm(0, checkpoint::digest(&game));
            reach(&mut branch, &game, 24);
            branch.hint(turn.clone());
            let before = STEPS.get();
            // Replaying ticks 2 through 24 costs exactly 23 advances.
            branch.advance_while(&game, 25, |step| step < budget);
            assert_eq!(STEPS.get() - before, budget.min(23));
            assert_eq!(branch.displayed(&game).tick(), 25);
            assert_eq!(branch.displayed(&game).seats[1].sticks.yaw, 1);
            if budget >= 23 {
                assert_eq!(branch.view(&game).tick(), 25);
                assert!(branch.held.is_none());
            } else {
                assert_eq!(branch.view(&game).tick(), 23);
                assert!(branch.held.is_some());
            }
        }
    }

    #[test]
    fn t10_an_extra_display_step_cannot_seed_replay_or_verify_a_clock() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let turn = hint(
            &game,
            2,
            1,
            Command::Sticks(Sticks {
                yaw: 1,
                ..Sticks::default()
            }),
        );
        let local = Scheduled {
            tick: 24,
            pilot: 0,
            order: Order {
                seen: game.brief(0).unwrap().seen,
                sequence: 1,
                input: Input::Flight(Command::Throttle(0.2)),
            },
        };
        let mut correct = game.clone();
        while correct.tick() < 25 {
            for input in [&turn, &local] {
                if correct.tick() == input.tick {
                    assert!(correct.submit(input.pilot, input.order.clone()));
                }
            }
            correct.advance();
        }
        for seal in [false, true] {
            let mut branch = Prediction::default();
            branch.confirm(0, checkpoint::digest(&game));
            reach(&mut branch, &game, 24);
            branch.local(local.clone());
            branch.relay(turn.clone());
            branch.advance_while(&game, 25, |step| step < 3);
            // Spend two steps on the correction and one on the picture.
            assert_eq!(branch.view(&game).tick(), 4);
            let picture = branch.displayed(&game);
            assert_eq!(picture.tick(), 25);
            assert_eq!(picture.seats[0].sequence, 1);
            assert_eq!(picture.seats[1].sticks.yaw, 1);
            let provisional = checkpoint::digest(picture);
            assert_ne!(provisional, checkpoint::digest(&correct));
            if seal {
                assert!(branch.confirm(25, provisional).is_none());
            } else {
                reach(&mut branch, &game, 25);
                let promoted = branch.confirm(25, checkpoint::digest(&correct)).unwrap();
                assert!(
                    checkpoint::encode(&promoted).unwrap() == checkpoint::encode(&correct).unwrap()
                );
            }
        }
    }

    #[test]
    fn t10_display_steps_stop_at_a_vote_or_a_refusal() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        for pause in [false, true] {
            let mut branch = Prediction::default();
            branch.confirm(0, checkpoint::digest(&game));
            reach(&mut branch, &game, 24);
            let turn = hint(
                &game,
                2,
                1,
                Command::Sticks(Sticks {
                    yaw: 1,
                    ..Sticks::default()
                }),
            );
            branch.relay(turn.clone());
            branch.advance_while(&game, 25, |step| step < 3);
            assert_eq!(branch.displayed(&game).tick(), 25);
            if pause {
                branch.relay(hint(&game, 25, 2, Command::Pause));
            } else {
                branch.reject(1, turn.order.seen.lease, 1);
                branch.hint(turn);
            }
            branch.advance_while(&game, 26, |step| step < 4);
            assert_eq!(branch.displayed(&game).tick(), 25);
            branch.advance_while(&game, 26, |_| true);
            let picture = branch.displayed(&game);
            if pause {
                assert_eq!(picture.tick(), 25);
            } else {
                assert_eq!(picture.tick(), 26);
                assert_eq!(picture.seats[1].sticks, Sticks::default());
            }
        }
    }

    #[test]
    fn t10_a_display_step_can_show_a_late_burn_once_before_rebuilding() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        reach(&mut branch, &game, 24);
        let burn = hint(&game, 2, 1, Command::Throttle(0.6));
        branch.relay(burn.clone());
        branch.advance_while(&game, 25, |step| step < 3);
        let shown = branch.displayed(&game);
        assert_eq!(shown.tick(), 25);
        assert_eq!(shown.world().ship(1).unwrap().throttle, 0.6);
        let held = checkpoint::encode(shown).unwrap();
        branch.advance_while(&game, 26, |step| step < 3);
        assert!(checkpoint::encode(branch.displayed(&game)).unwrap() == held);
        reach(&mut branch, &game, 26);
        while game.tick() < 26 {
            if game.tick() == burn.tick {
                assert!(game.submit(1, burn.order.clone()));
            }
            game.advance();
        }
        assert!(
            checkpoint::encode(branch.displayed(&game)).unwrap()
                == checkpoint::encode(&game).unwrap()
        );
    }

    #[test]
    fn t10_a_sealed_cutoff_cannot_disappear_from_a_display_step() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let burn = hint(&game, 0, 1, Command::Throttle(0.6));
        assert!(game.submit(1, burn.order));
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        reach(&mut branch, &game, 24);

        // A host hint and the clock sealing it can share one TCP read.
        let cutoff = hint(&game, 0, 2, Command::Throttle(0.));
        branch.relay(cutoff.clone());
        assert!(game.submit(1, cutoff.order));
        game.advance();
        branch.seal_inputs(game.tick());
        assert!(
            branch
                .confirm(game.tick(), checkpoint::digest(&game))
                .is_none()
        );
        branch.advance_while(&game, 25, |step| step < 3);
        let shown = branch.displayed(&game);
        assert!(shown.tick() == 24 || shown.world().ship(1).unwrap().throttle == 0.);
        reach(&mut branch, &game, 25);
        assert_eq!(
            branch.displayed(&game).world().ship(1).unwrap().throttle,
            0.
        );
    }

    #[test]
    fn t10_display_steps_expire_from_both_receipt_and_input_time() {
        for (input_tick, stop) in [(2, 14), (32, 15)] {
            let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
            let mut game = Session::new(&craft, Site::Orbit).unwrap();
            game.join(&craft, Site::Orbit).unwrap();
            let mut branch = Prediction::default();
            branch.confirm(0, checkpoint::digest(&game));
            reach(&mut branch, &game, 62);
            let turn = hint(
                &game,
                input_tick,
                1,
                Command::Sticks(Sticks {
                    yaw: 1,
                    ..Sticks::default()
                }),
            );
            branch.hint(turn.clone());
            for tick in 1..=stop {
                if game.tick() == turn.tick {
                    assert!(game.submit(1, turn.order.clone()));
                }
                game.advance();
                branch.confirm(game.tick(), checkpoint::digest(&game));
                branch.advance_while(&game, 62 + tick, |step| step < 3);
                let picture = branch.displayed(&game);
                assert_eq!(
                    picture.tick(),
                    62 + tick.min(stop - 1),
                    "input {input_tick}, clock {tick}"
                );
                assert_eq!(picture.seats[1].sticks.yaw, 1);
            }
        }
    }

    #[test]
    fn t10_a_slow_display_pass_keeps_its_progress_at_expiry() {
        let (mut game, mut branch) = unfinished_pass();
        branch.advance_while(&game, 35, |step| step < 19);
        // The display pass passed the old hold at tick 24, but has
        // not reached its target. History still ends at the host tick.
        let picture = checkpoint::encode(branch.displayed(&game)).unwrap();
        assert_eq!(branch.displayed(&game).tick(), 26);
        assert_eq!(branch.view(&game).tick(), game.tick());
        while game.tick() < 3 + FINISH_WINDOW {
            game.advance();
            assert!(
                branch
                    .confirm(game.tick(), checkpoint::digest(&game))
                    .is_none()
            );
        }
        assert!(branch.finishing.is_none());
        branch.advance_while(&game, 27, |step| step < 3);
        assert_eq!(branch.view(&game).tick(), game.tick() + 3);
        assert!(checkpoint::encode(branch.displayed(&game)).unwrap() == picture);
        let digest = checkpoint::digest(branch.displayed(&game));
        assert!(branch.confirm(26, digest).is_none());
    }

    #[test]
    fn t10_back_to_back_late_samples_cannot_starve_local_controls() {
        for (budget, max_lag, throttle) in [
            (36, 0, false),
            (24, 0, false),
            (12, 0, false),
            (8, 4, false),
            (6, 10, false),
            // These corrections used to expire before the picture
            // could advance, leaving local inputs a second behind.
            (5, 13, false),
            (4, 27, false),
            (3, 40, false),
            // Cross zero on every poll. Repeated restarts would keep
            // replaying the first few ticks without showing local input.
            (8, 10, true),
        ] {
            let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
            let mut game = Session::new(&craft, Site::Orbit).unwrap();
            game.join(&craft, Site::Orbit).unwrap();
            let mut branch = Prediction::default();
            branch.confirm(0, checkpoint::digest(&game));
            reach(&mut branch, &game, 62);
            let mut scheduled = vec![Vec::new(); 90 + 62];
            let mut promotions = 0;
            let mut last = 62;
            for t in 0..90 {
                // A fresh remote sample reaches the guest two ticks ahead
                // of the verified clock, sixty ticks behind the cockpit.
                let command = if throttle {
                    Command::Throttle(if t % 2 == 0 { 0.4 } else { 0. })
                } else {
                    Command::Sticks(Sticks {
                        analog: [t as i8 - 45, 0],
                        ..Sticks::default()
                    })
                };
                let remote = hint(&game, t + 2, t + 1, command);
                let local = Scheduled {
                    pilot: 0,
                    tick: t + 62,
                    order: Order {
                        seen: branch.displayed(&game).brief(0).unwrap().seen,
                        sequence: t + 1,
                        input: Input::Flight(Command::Throttle(0.2)),
                    },
                };
                branch.hint(local.clone());
                branch.relay(remote.clone());
                // Submit the original stamps in the host's pilot order.
                scheduled[local.tick as usize].push(local);
                scheduled[remote.tick as usize].push(remote);
                for input in scheduled[t as usize].drain(..) {
                    assert!(game.submit(input.pilot, input.order));
                }
                game.advance();
                if let Some(image) = branch.confirm(game.tick(), checkpoint::digest(&game)) {
                    promotions += 1;
                    assert!(
                        checkpoint::encode(&image).unwrap() == checkpoint::encode(&game).unwrap()
                    );
                }
                branch.advance_while(&game, t + 63, |step| step < budget);
                let visible = branch.displayed(&game);
                assert!(visible.tick() >= last);
                last = visible.tick();
                assert!(
                    t + 63 - visible.tick() <= max_lag,
                    "budget {budget}, at poll {t}, visible {}",
                    visible.tick()
                );
                assert!(t + 1 - visible.seats[0].sequence <= max_lag);
            }
            assert!(promotions > 0);
        }
    }

    #[test]
    fn t10_continuous_samples_let_an_interrupted_forecast_finish_then_replay_in_order() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        reach(&mut branch, &game, 5);
        let inputs = [
            hint(&game, 1, 1, Command::Throttle(0.3)),
            hint(&game, 2, 2, Command::Throttle(0.6)),
            hint(
                &game,
                2,
                3,
                Command::Sticks(Sticks {
                    analog: [12, 0],
                    ..Sticks::default()
                }),
            ),
            hint(&game, 3, 4, Command::Throttle(0.2)),
        ];
        branch.hint(inputs[1].clone());
        branch.advance_while(&game, 5, |step| step < 2);
        assert_eq!(branch.view(&game).tick(), 4);
        branch.hint(inputs[2].clone());
        branch.hint(inputs[0].clone());
        assert_eq!(branch.deferred, Some(1));
        assert_eq!(branch.view(&game).tick(), 4);
        let retained = branch.frames.len();
        branch.advance(&game, 5, Instant::now());
        assert_eq!(branch.frames.len(), retained);
        assert!(branch.held.is_none());
        assert_eq!(branch.view(&game).tick(), 5);
        branch.hint(inputs[3].clone());
        reach(&mut branch, &game, 5);
        assert!(branch.deferred.is_none());
        for tick in 0..5 {
            for input in inputs.iter().filter(|s| s.tick == tick) {
                assert!(game.submit(input.pilot, input.order.clone()));
            }
            game.advance();
        }
        assert_eq!(
            checkpoint::encode(branch.view(&game)).unwrap(),
            checkpoint::encode(&game).unwrap()
        );
    }

    #[test]
    fn t10_a_cutoff_one_poll_after_steering_cannot_extend_stale_thrust() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let burn = hint(&game, 0, 1, Command::Throttle(0.6));
        assert!(game.submit(1, burn.order));
        let cutoff = hint(&game, 2, 2, Command::Throttle(0.));
        let turn = hint(
            &game,
            3,
            3,
            Command::Sticks(Sticks {
                yaw: 1,
                ..Sticks::default()
            }),
        );
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        reach(&mut branch, &game, 24);

        // Two correction steps and one display step. The new stick sample
        // is visible before the older throttle release reaches the guest.
        branch.hint(turn.clone());
        branch.advance_while(&game, 25, |step| step < 3);
        let shown = branch.displayed(&game);
        assert_eq!(shown.tick(), 25);
        assert_eq!(shown.seats[1].sequence, 3);
        assert_eq!(shown.seats[1].sticks.yaw, 1);
        assert_eq!(shown.world().ship(1).unwrap().throttle, 0.6);

        branch.hint(cutoff.clone());
        branch.advance_while(&game, 26, |step| step < 3);
        let shown = branch.displayed(&game);
        assert!(branch.view(&game).tick() < 25);
        assert!(shown.tick() >= 25);
        assert!(
            shown.tick() == 25 || shown.world().ship(1).unwrap().throttle == 0.,
            "display extended to tick {} with thrust after the cutoff",
            shown.tick()
        );

        branch.advance_while(&game, 26, |_| true);
        while game.tick() < 26 {
            for input in [&cutoff, &turn] {
                if input.tick == game.tick() {
                    assert!(game.submit(1, input.order.clone()));
                }
            }
            game.advance();
        }
        let corrected = branch.confirm(26, checkpoint::digest(&game)).unwrap();
        assert!(checkpoint::encode(&corrected).unwrap() == checkpoint::encode(&game).unwrap());
    }

    #[test]
    fn t10_a_newer_stick_sample_cannot_hide_a_deferred_throttle() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        for (before, after) in [(0.6, 0.), (0., 0.6), (0.2, 0.7)] {
            let mut branch = Prediction::default();
            branch.confirm(0, checkpoint::digest(&game));
            branch.relay(hint(&game, 1, 1, Command::Throttle(before)));
            branch.advance_while(&game, 24, |step| step < 6);
            assert_eq!(branch.view(&game).world().ship(1).unwrap().throttle, before);

            // Both commands targeted tick two. A UDP preview can
            // deliver the later steering sample first.
            let turn = Sticks {
                yaw: 1,
                ..Sticks::default()
            };
            branch.hint(hint(&game, 2, 3, Command::Sticks(turn)));
            branch.hint(hint(&game, 2, 2, Command::Throttle(after)));
            branch.advance_while(&game, 24, |step| step < 1);
            let shown = branch.displayed(&game);
            assert_eq!(shown.tick(), 7);
            assert_eq!(shown.seats[1].sequence, 3);
            assert_eq!(shown.seats[1].sticks, turn);
            assert_eq!(shown.world().ship(1).unwrap().throttle, after);
            let digest = checkpoint::digest(shown);
            assert!(branch.confirm(7, digest).is_none());
        }
    }

    #[test]
    fn t10_a_delayed_stick_release_updates_only_the_picture_until_replayed() {
        let craft = Craft::docking_trainer();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let turn = |yaw| {
            Command::Sticks(Sticks {
                yaw,
                ..Sticks::default()
            })
        };
        let inputs = [
            hint(&game, 1, 1, turn(1)),
            hint(&game, 2, 2, turn(-1)),
            hint(&game, 3, 3, turn(0)),
        ];
        let mut exact = game.clone();
        for tick in 0..24 {
            for input in inputs.iter().filter(|s| s.tick == tick) {
                assert!(exact.submit(1, input.order.clone()));
            }
            exact.advance();
        }
        for seal in [false, true] {
            let mut branch = Prediction::default();
            branch.confirm(0, checkpoint::digest(&game));
            reach(&mut branch, &game, 24);
            branch.relay(inputs[0].clone());
            branch.advance_while(&game, 24, |step| step < 6);
            assert_eq!(branch.view(&game).seats[1].sticks.yaw, 1);
            // UDP can deliver the release before the preceding turn.
            branch.hint(inputs[2].clone());
            branch.hint(inputs[1].clone());
            branch.advance_while(&game, 24, |_| true);
            let displayed = branch.displayed(&game);
            assert_eq!(displayed.seats[1].sticks, Sticks::default());
            assert_eq!(displayed.seats[1].sequence, 3);
            let provisional = checkpoint::digest(displayed);
            assert_ne!(provisional, checkpoint::digest(&exact));
            if seal {
                // Even a matching clock cannot promote the provisional pass.
                assert!(branch.confirm(24, provisional).is_none());
            } else {
                branch.advance_while(&game, 24, |_| true);
                let corrected = branch.confirm(24, checkpoint::digest(&exact)).unwrap();
                assert!(
                    checkpoint::encode(&corrected).unwrap() == checkpoint::encode(&exact).unwrap()
                );
            }
        }
    }

    #[test]
    fn t10_discrete_edges_interrupt_a_partial_forecast_immediately() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        branch.advance_while(&game, 50, |step| step < 5);
        branch.hint(hint(&game, 1, 2, Command::Throttle(0.7)));
        assert_eq!(branch.view(&game).tick(), 5);
        assert_eq!(branch.deferred, Some(1));
        branch.hint(hint(&game, 0, 1, Command::Stage));
        assert_eq!(branch.view(&game).tick(), 0);
        assert!(branch.deferred.is_none());
    }

    #[test]
    fn t10_confirmation_cannot_reuse_a_forecast_past_a_deferred_sample() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        branch.advance_while(&game, 50, |step| step < 5);
        branch.relay(hint(&game, 1, 1, Command::Throttle(0.7)));
        game.advance();
        assert!(branch.confirm(1, checkpoint::digest(&game)).is_some());
        assert_eq!(branch.deferred, Some(1));
        // Even if a no-op or a refused order leaves the digest unchanged,
        // the incomplete branch cannot vouch for the changed suffix.
        game.advance();
        assert!(branch.confirm(2, checkpoint::digest(&game)).is_none());
        assert!(branch.deferred.is_none());
        assert!(branch.frames.is_empty());
        assert!(branch.inputs.is_empty());
    }

    // The first correction is seven ticks into a 24-tick forecast. A
    // second sample for tick two was missing when it crossed that tick.
    fn unfinished_pass() -> (Session, Prediction) {
        let craft = Craft::lunar();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        reach(&mut branch, &game, 24);
        let first = hint(&game, 1, 1, Command::Throttle(0.3));
        let second = hint(&game, 2, 2, Command::Throttle(0.6));
        branch.relay(first.clone());
        branch.advance_while(&game, 24, |step| step < 6);
        assert_eq!(branch.view(&game).tick(), 7);
        branch.relay(second.clone());
        game.advance();
        assert!(game.submit(1, first.order));
        game.advance();
        assert!(game.submit(1, second.order));
        game.advance();
        assert!(branch.confirm(3, checkpoint::digest(&game)).is_none());
        assert!(branch.finishing.is_some());
        (game, branch)
    }

    #[test]
    fn t10_a_clock_must_not_erase_controls_before_a_display_pass_can_see_them() {
        let (mut game, mut branch) = unfinished_pass();
        let burn = hint(&game, 3, 3, Command::Throttle(0.4));
        let turn = hint(
            &game,
            3,
            4,
            Command::Sticks(Sticks {
                yaw: -1,
                ..Sticks::default()
            }),
        );
        // Newer peer steering overtakes the throttle hint. The same read
        // delivers the clock for both before prediction can run again.
        branch.hint(turn.clone());
        branch.relay(burn.clone());
        assert!(game.submit(1, burn.order));
        assert!(game.submit(1, turn.order));
        game.advance();
        branch.seal_inputs(game.tick());
        assert!(
            branch
                .confirm(game.tick(), checkpoint::digest(&game))
                .is_none()
        );
        branch.advance_while(&game, 26, |_| true);
        let shown = branch.displayed(&game);
        assert_eq!(shown.tick(), 26);
        assert_eq!(shown.world().ship(1).unwrap().throttle, 0.4);
        assert_eq!(shown.seats[1].sticks.yaw, -1);
        assert_eq!(shown.seats[1].sequence, 4);
        let provisional = checkpoint::digest(shown);
        assert_eq!(branch.view(&game).tick(), game.tick());

        reach(&mut branch, &game, 26);
        while game.tick() < 26 {
            game.advance();
        }
        assert_ne!(checkpoint::digest(&game), provisional);
        let exact = branch.confirm(26, checkpoint::digest(&game)).unwrap();
        assert!(checkpoint::encode(&exact).unwrap() == checkpoint::encode(&game).unwrap());
    }

    #[test]
    fn t10_steering_in_a_display_pass_checks_the_pilot_lease() {
        let (game, mut branch) = unfinished_pass();
        let steer = |yaw| {
            Command::Sticks(Sticks {
                yaw,
                ..Sticks::default()
            })
        };
        branch.hint(hint(&game, 4, 3, steer(1)));
        let mut expired = hint(&game, 5, 4, steer(-1));
        expired.order.seen.lease -= 1;
        branch.hint(expired);
        branch.advance_while(&game, 25, |_| true);
        let picture = branch.displayed(&game);
        assert_eq!(picture.tick(), 25);
        assert_eq!(picture.seats[1].sticks.yaw, 1);
        assert_eq!(picture.seats[1].sequence, 3);
        assert_eq!(game.seats[1].sequence, 2);
        let digest = checkpoint::digest(picture);
        assert!(branch.confirm(25, digest).is_none());
    }

    #[test]
    fn t10_refusing_displayed_steering_rebuilds_without_the_late_udp_copy() {
        let (mut game, mut branch) = unfinished_pass();
        let input = hint(
            &game,
            4,
            3,
            Command::Sticks(Sticks {
                yaw: 1,
                ..Sticks::default()
            }),
        );
        branch.relay(input.clone());
        branch.advance_while(&game, 25, |_| true);
        assert_eq!(branch.displayed(&game).seats[1].sticks.yaw, 1);
        branch.reject(1, input.order.seen.lease, 3);
        branch.hint(input);
        branch.advance_while(&game, 26, |step| step < 2);
        // Keep the last whole picture on screen, but the partial replay
        // has already crossed the refused tick without that turn.
        assert_eq!(branch.displayed(&game).tick(), 25);
        assert_eq!(branch.view(&game).tick(), 5);
        assert_eq!(branch.view(&game).seats[1].sticks, Sticks::default());
        branch.advance_while(&game, 26, |_| true);
        while game.tick() < 26 {
            game.advance();
        }
        let visible = branch.displayed(&game);
        assert_eq!(visible.seats[1].sequence, 2);
        assert!(checkpoint::encode(visible).unwrap() == checkpoint::encode(&game).unwrap());
    }

    #[test]
    fn t10_a_display_pass_never_verifies_a_clock_or_seeds_the_next_prediction() {
        let (mut game, mut branch) = unfinished_pass();
        let local = Scheduled {
            pilot: 0,
            tick: 24,
            order: Order {
                seen: branch.displayed(&game).brief(0).unwrap().seen,
                sequence: 1,
                input: Input::Flight(Command::Sas),
            },
        };
        branch.hint(local.clone());
        branch.size_history(HISTORY_BYTES / 2);
        assert_eq!(branch.slots(), 0);
        for _ in 0..3 {
            game.advance();
            assert!(
                branch
                    .confirm(game.tick(), checkpoint::digest(&game))
                    .is_none()
            );
            branch.advance_while(&game, 25, |step| step < 6);
            assert!(branch.frames.is_empty() && branch.hashes.is_empty());
            assert_eq!(branch.view(&game).tick(), game.tick());
        }
        assert!(branch.finishing.is_none());
        let picture = branch.displayed(&game);
        assert_eq!(picture.tick(), 25);
        assert_eq!(picture.seats[0].sequence, 1);
        assert_eq!(game.seats[1].sequence, 2);
        assert_eq!(picture.seats[1].sequence, 2);
        assert_eq!(picture.world().ship(1).unwrap().throttle, 0.6);
        // Even its exact digest cannot promote this image.
        let digest = checkpoint::digest(picture);
        assert!(branch.confirm(25, digest).is_none());

        let (mut game, mut branch) = unfinished_pass();
        branch.hint(local.clone());
        branch.advance_while(&game, 25, |_| true);
        assert!(branch.finishing.is_none());
        reach(&mut branch, &game, 25);
        while game.tick() < 24 {
            game.advance();
        }
        assert!(game.submit(0, local.order));
        game.advance();
        let promoted = branch.confirm(25, checkpoint::digest(&game)).unwrap();
        assert!(checkpoint::encode(&promoted).unwrap() == checkpoint::encode(&game).unwrap());
    }

    #[test]
    fn t10_a_display_pass_shows_controls_before_a_pending_pause() {
        let (game, mut branch) = unfinished_pass();
        branch.relay(hint(&game, 24, 3, Command::Sas));
        branch.relay(hint(&game, 26, 4, Command::Pause));
        branch.advance_while(&game, 30, |_| true);
        let shown = branch.displayed(&game);
        assert_eq!(shown.tick(), 26);
        assert_eq!(shown.seats[1].sequence, 3);
        assert_ne!(
            shown.world().ship(1).unwrap().sas(),
            game.world().ship(1).unwrap().sas()
        );
        assert_eq!(shown.world().ship(1).unwrap().throttle, 0.6);
        assert_eq!(game.world().ship(1).unwrap().throttle, 0.6);
        // Even the exact display digest cannot promote a pass that
        // applied the new throttle several ticks late.
        let digest = checkpoint::digest(shown);
        assert!(branch.finishing.is_none());
        assert_eq!(branch.view(&game).tick(), game.tick());
        assert!(branch.confirm(26, digest).is_none());
    }

    #[test]
    fn t10_a_late_engine_change_reaches_the_next_complete_forecast() {
        // A cutoff arrives for a tick already passed on a display-only
        // correction. Do not finish a picture with the engine still on.
        let (mut game, mut branch) = unfinished_pass();
        let cutoff = hint(&game, 4, 3, Command::Throttle(0.));
        branch.relay(cutoff.clone());
        branch.advance_while(&game, 25, |_| true);
        let view = branch.displayed(&game);
        assert_eq!(view.tick(), 25);
        assert_eq!(view.world().ship(1).unwrap().throttle, 0.);
        assert_eq!(view.seats[1].sequence, 3);
        let image = checkpoint::encode(view).unwrap();
        game.advance();
        assert!(game.submit(1, cutoff.order));
        while game.tick() < 25 {
            game.advance();
        }
        assert!(image == checkpoint::encode(&game).unwrap());
        assert!(branch.confirm(25, checkpoint::digest(&game)).is_some());

        // Ignition crosses the other way during an ordinary partial pass.
        branch.rebase();
        reach(&mut branch, &game, 49);
        branch.relay(hint(&game, 26, 4, Command::Sas));
        branch.advance_while(&game, 49, |step| step < 6);
        assert_eq!(branch.view(&game).tick(), 32);
        branch.hint(hint(&game, 28, 5, Command::Throttle(0.25)));
        branch.advance_while(&game, 50, |_| true);
        let view = branch.displayed(&game);
        assert_eq!(view.tick(), 50);
        assert_eq!(view.world().ship(1).unwrap().throttle, 0.25);
        assert_eq!(view.seats[1].sequence, 5);
    }

    #[test]
    fn t10_a_display_pass_expires_and_yields_to_host_and_pilot_changes() {
        let (mut game, mut branch) = unfinished_pass();
        while game.tick() < 3 + FINISH_WINDOW {
            game.advance();
            assert!(
                branch
                    .confirm(game.tick(), checkpoint::digest(&game))
                    .is_none()
            );
            branch.advance_while(&game, 25, |step| step < 1);
        }
        assert!(branch.finishing.is_none());
        assert_eq!(branch.view(&game).tick(), game.tick() + 1);

        let (game, mut branch) = unfinished_pass();
        branch.relay(hint(&game, 4, 3, Command::Sas));
        assert!(branch.finishing.is_none());
        let (game, mut branch) = unfinished_pass();
        let sample = hint(&game, 4, 3, Command::Throttle(0.4));
        branch.hint(sample.clone());
        assert!(branch.finishing.is_some());
        branch.reject(1, sample.order.seen.lease, 3);
        assert!(branch.finishing.is_none());
        for action in [
            Input::Return,
            Input::Flight(Command::Stage),
            Input::Flight(Command::Select(WarpMode::Time, 3)),
        ] {
            let (mut game, mut branch) = unfinished_pass();
            let seen = game.brief(1).unwrap().seen;
            assert!(game.submit(
                1,
                Order {
                    seen,
                    sequence: 3,
                    input: action
                }
            ));
            branch.advance_while(&game, 25, |step| step < 1);
            assert!(branch.finishing.is_none());
            assert_eq!(branch.view(&game).tick(), game.tick() + 1);
            assert_eq!(branch.displayed(&game).tick(), game.tick() + 1);
        }
        let (mut game, mut branch) = unfinished_pass();
        assert!(game.leave(1));
        branch.advance_while(&game, 25, |step| step < 1);
        assert!(branch.finishing.is_none());
        assert_eq!(branch.view(&game).active, game.active);
        let (_, mut branch) = unfinished_pass();
        branch.size_history(HISTORY_BYTES);
        assert!(branch.finishing.is_none() && branch.held.is_none());
        assert_eq!(branch.slots(), 1);
    }

    #[test]
    fn t10_relay_retimes_a_late_setpoint_even_if_udp_arrived_first() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        let direct = hint(&game, 2, 1, Command::Throttle(0.6));
        branch.hint(direct.clone());
        reach(&mut branch, &game, 8);
        assert_eq!(branch.view(&game).seats[1].sequence, 1);
        let mut relay = direct.clone();
        relay.tick = 6;
        branch.relay(relay.clone());
        branch.hint(direct);
        branch.relay(relay.clone());
        assert_eq!(branch.inputs.len(), 1);
        assert_eq!(branch.inputs[0].tick, 6);
        reach(&mut branch, &game, 6);
        assert_eq!(branch.view(&game).seats[1].sequence, 0);
        reach(&mut branch, &game, 8);
        for t in 0..8 {
            if t == 6 {
                assert!(game.submit(1, relay.order.clone()));
            }
            game.advance();
        }
        assert_eq!(
            checkpoint::encode(branch.view(&game)).unwrap(),
            checkpoint::encode(&game).unwrap()
        );
    }

    #[test]
    fn t10_a_rejection_outlives_reordered_peer_copies_but_not_a_new_lease() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        for sequence in 1..=2 {
            let control = hint(&game, 3, sequence, Command::Sas);
            if sequence == 1 {
                branch.hint(control.clone());
                reach(&mut branch, &game, 6);
            }
            branch.reject(1, control.order.seen.lease, sequence);
            branch.hint(control);
        }
        assert!(branch.inputs.is_empty());
        // The local pilot can explicitly resubmit a refused order
        // without waiting for a copy to return over the relay.
        let retry = hint(&game, 5, 2, Command::Sas);
        branch.local(retry.clone());
        branch.hint(hint(&game, 3, 2, Command::Sas));
        assert_eq!(branch.inputs.len(), 1);
        assert_eq!(branch.inputs[0].tick, 5);
        branch.reject(1, retry.order.seen.lease, 2);
        assert!(game.leave(1) && game.rejoin(1));
        branch.rebase();
        branch.hint(hint(&game, 3, 1, Command::Sas));
        reach(&mut branch, &game, 6);
        assert_eq!(branch.view(&game).seats[1].sequence, 1);
        for i in 0..MAX_PENDING {
            branch.reject(1, 1, i as u64);
        }
        assert_eq!(branch.rejected.len(), MAX_PENDING);
    }

    #[test]
    fn t10_a_confirmed_ballot_does_not_rewind_a_slow_cockpit() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut writer = Writer::new(&craft, Site::Orbit).unwrap();
        writer.game.join(&craft, Site::Orbit).unwrap();
        writer.game.join(&craft, Site::Orbit).unwrap();
        let mut replay = Replay {
            game: Some(writer.game.clone()),
            cursor: writer.cursor,
            ..Replay::default()
        };
        let base = replay.game.as_ref().unwrap();
        reach(&mut replay.prediction, base, 32);
        let before = replay.prediction.displayed(base).world().time;
        // The third pilot cancels the first proposal. On the next
        // round all three agree. Neither proposal changes physics.
        for (pilot, sequence) in [(0, 1), (1, 1), (2, 1), (0, 2), (1, 2), (2, 2)] {
            let cancel = pilot == 2 && sequence == 1;
            let order = Order {
                seen: writer.game.brief(pilot).unwrap().seen,
                sequence,
                input: Input::Flight(if cancel {
                    Command::CancelWarp
                } else {
                    Command::Select(WarpMode::Time, 3)
                }),
            };
            replay.prediction.relay(Scheduled {
                tick: writer.game.tick(),
                pilot,
                order: order.clone(),
            });
            assert!(writer.submit(pilot, order).unwrap());
            assert!(replay.queue(&writer.event));
            writer.game.advance();
            let clock = wire::Clock {
                tick: writer.game.tick(),
                cursor: writer.cursor,
                digest: checkpoint::digest(&writer.game),
                ..Default::default()
            };
            assert!(replay.queue(&clock.encode()));
            replay.catch_up(|_| Duration::ZERO).unwrap();
            assert!(replay.verified);
            let base = replay.game.as_ref().unwrap();
            assert!(checkpoint::encode(base).unwrap() == checkpoint::encode(&writer.game).unwrap());
            replay.prediction.advance_while(base, 32, |step| step < 2);
            let shown = replay.prediction.displayed(base);
            assert_eq!(shown.round, base.round);
            assert_eq!(shown.vote, base.vote);
            assert_eq!(shown.run.warp(), base.run.warp());
            if pilot < 2 || cancel {
                assert_eq!(shown.vote.is_none(), cancel);
                assert_eq!(shown.run.warp(), Warp::REALTIME);
                assert_eq!(shown.tick(), 32);
                assert_eq!(shown.world().time, before);
                assert_eq!(shown.seats[0].sequence, 0);
                assert!(replay.prediction.view(base).tick() < shown.tick());
            } else {
                assert!(shown.vote.is_none());
                assert_eq!(shown.run.warp_rate(), 50.);
                assert_eq!(shown.tick(), base.tick() + 1);
            }
        }
    }

    #[test]
    fn t10_a_held_forecast_cannot_show_a_vote_past_its_node() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut base = Session::new(&craft, Site::Orbit).unwrap();
        base.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        reach(&mut branch, &base, 32);
        let target = base.world().time + 0.25;
        let proposal = hint(&base, 0, 1, Command::Map(MapAction::Warp(target)));
        branch.relay(proposal.clone());
        assert!(base.submit(1, proposal.order));
        base.advance();
        let (digest, bytes) = checkpoint::fingerprint(&base);
        assert!(branch.confirm(base.tick(), digest).is_none());
        branch.verified(&base, bytes);
        assert!(branch.held.as_ref().unwrap().world().time > target);
        let shown = branch.displayed(&base);
        assert!(shown.vote.is_some() && shown.world().time < target);
        assert_eq!(shown.tick(), base.tick());
    }

    #[test]
    fn t10_a_node_stop_predicts_queued_controls_without_filling_idle_ticks() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut base = Session::new(&craft, Site::Orbit).unwrap();
        base.join(&craft, Site::Orbit).unwrap();
        let stop = base.world().time + 0.25;
        for id in 0..2 {
            let order = Order {
                seen: base.brief(id).unwrap().seen,
                sequence: 1,
                input: Input::Flight(Command::Map(MapAction::Warp(stop))),
            };
            assert!(base.submit(id, order));
        }
        while base.run.warp() != Warp::AtNode {
            assert!(base.tick() < 60);
            base.advance();
        }
        let start = base.tick();
        let target = start + 62;
        let mut branch = Prediction::default();
        branch.confirm(start, checkpoint::digest(&base));
        branch.advance_while(&base, target, |_| true);
        assert_eq!(branch.displayed(&base).tick(), start);
        assert!(branch.frames.is_empty());

        let sas = hint(&base, start + 3, 2, Command::Sas);
        branch.relay(sas.clone());
        branch.advance_while(&base, target, |_| true);
        let shown = branch.displayed(&base);
        assert_eq!(shown.world().time, stop);
        assert_eq!(shown.tick(), start + 4);
        assert_eq!(shown.seats[1].sequence, 2);
        for t in start..start + 4 {
            if t == sas.tick {
                assert!(base.submit(1, sas.order.clone()));
            }
            base.advance();
            let image = branch
                .confirm(base.tick(), checkpoint::digest(&base))
                .unwrap();
            assert!(checkpoint::encode(&base).unwrap() == checkpoint::encode(&image).unwrap());
        }

        let resume = hint(&base, start + 6, 3, Command::ResumeNode);
        branch.relay(resume.clone());
        branch.advance_while(&base, target, |_| true);
        assert_eq!(branch.displayed(&base).tick(), base.tick());
        for _ in 0..3 {
            if base.tick() == resume.tick {
                assert!(base.submit(1, resume.order.clone()));
            }
            base.advance();
            branch.confirm(base.tick(), checkpoint::digest(&base));
        }
        branch.advance_while(&base, target, |step| step < 2);
        let shown = branch.displayed(&base);
        assert_eq!(shown.tick(), base.tick() + 2);
        assert!(shown.world().time > stop);
    }

    #[test]
    fn t10_warp_votes_wait_for_authority_and_acceleration_bounds_world_time() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        let vote = hint(&game, 4, 1, Command::Select(WarpMode::Time, 3));
        branch.hint(vote.clone());
        reach(&mut branch, &game, 4);
        branch.advance(&game, 60, Instant::now());
        assert_eq!(branch.view(&game).tick(), 4);
        assert!(branch.view(&game).vote.is_none());
        branch.reject(1, vote.order.seen.lease, 1);
        reach(&mut branch, &game, 8);

        for pilot in 0..2 {
            let order = Order {
                seen: game.brief(pilot).unwrap().seen,
                sequence: 2,
                input: Input::Flight(Command::Select(WarpMode::Time, 3)),
            };
            assert!(game.submit(pilot, order));
        }
        assert_eq!(game.run.warp_rate(), 50.);
        branch.rebase();
        branch.confirm(0, checkpoint::digest(&game));
        for _ in 0..3 {
            branch.advance(&game, MAX_LEAD, Instant::now());
        }
        assert_eq!(branch.view(&game).tick(), 1);
        assert!(branch.displayed(&game).world().time <= MAX_LEAD as f64 / 60.);
        game.advance();
        let promoted = branch.confirm(1, checkpoint::digest(&game)).unwrap();
        assert_eq!(
            checkpoint::encode(&promoted).unwrap(),
            checkpoint::encode(&game).unwrap()
        );
    }

    #[test]
    fn t10_an_unfinished_correction_never_displays_a_partial_rewind() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        reach(&mut branch, &game, 62);
        let old = checkpoint::encode(branch.displayed(&game)).unwrap();
        branch.hint(hint(&game, 2, 1, Command::Throttle(0.6)));
        let spent = Instant::now() - Duration::from_millis(10);
        branch.advance(&game, 63, spent);
        assert_eq!(branch.view(&game).tick(), 3);
        assert_eq!(checkpoint::encode(branch.displayed(&game)).unwrap(), old);
        branch.hint(hint(&game, 2, 2, Command::Throttle(0.7)));
        branch.advance(&game, 64, spent);
        assert_eq!(checkpoint::encode(branch.displayed(&game)).unwrap(), old);
        reach(&mut branch, &game, 64);
        assert!(branch.held.is_none());
        assert_eq!(branch.displayed(&game).tick(), 64);
        assert_eq!(branch.displayed(&game).seats[1].sequence, 2);
        assert_eq!(
            branch.displayed(&game).world().ship(1).unwrap().throttle,
            0.7
        );

        // A dropped peer can hold the last whole frame in another cockpit.
        // A new lease on a continuously occupied station cannot.
        branch.hint(hint(&game, 0, 3, Command::Sas));
        assert!(game.leave(1));
        assert_eq!(branch.displayed(&game).tick(), 64);
        assert!(game.rejoin(1));
        assert_eq!(branch.displayed(&game).tick(), 0);
        branch.rebase();
        assert!(branch.held.is_none());
    }

    #[test]
    fn t10_a_long_correction_can_recover_every_skipped_checkpoint() {
        let craft = Craft::docking_trainer();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        branch.advance_while(&game, 62, |_| true);
        assert_eq!(branch.frames.len(), 62);

        let burn = hint(&game, 2, 1, Command::Throttle(0.5));
        branch.relay(burn.clone());
        branch.advance_while(&game, 63, |_| true);
        // A one-off input should still be able to promote every tick.
        assert_eq!(branch.frames.len(), 63);
        let trim = hint(&game, 6, 2, Command::Throttle(0.4));
        branch.relay(trim.clone());
        branch.advance_while(&game, 64, |_| true);
        assert_eq!(branch.view(&game).tick(), 64);
        assert!(
            branch.frames.len() < 32,
            "copied {} images",
            branch.frames.len()
        );
        assert!(branch.hashes.is_empty());
        // An input inside a gap must start at the preceding retained
        // checkpoint. Keep the last complete picture until it catches up.
        let control = hint(&game, 30, 3, Command::Sas);
        branch.hint(control.clone());
        assert_eq!(branch.displayed(&game).tick(), 64);
        assert_eq!(branch.view(&game).tick(), 28);
        branch.advance_while(&game, 65, |_| true);
        let expected = checkpoint::encode(branch.view(&game)).unwrap();
        let mut misses = Vec::new();
        while game.tick() < 65 {
            for s in [&burn, &trim, &control] {
                if game.tick() == s.tick {
                    assert!(game.submit(1, s.order.clone()));
                }
            }
            game.advance();
            let (digest, size) = checkpoint::fingerprint(&game);
            if let Some(image) = branch.confirm(game.tick(), digest) {
                assert!(checkpoint::encode(&image).unwrap() == checkpoint::encode(&game).unwrap());
                branch.recycle(image);
            } else {
                // A missing image cannot be promoted. Verify as usual
                // and fill the remaining quiet trajectory exactly once.
                misses.push(game.tick());
                branch.verified(&game, size);
                assert!(checkpoint::encode(branch.displayed(&game)).unwrap() == expected);
                branch.advance_while(&game, 65, |_| true);
                assert!(checkpoint::encode(branch.view(&game)).unwrap() == expected);
            }
        }
        assert_eq!(misses.len(), 1);
        assert!(misses[0] > trim.tick + DENSE_TICKS);
        assert!(checkpoint::encode(&game).unwrap() == expected);
    }

    #[test]
    fn t10_eviction_preserves_confirmation_and_recycled_images_are_independent() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        game.join(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        branch.size_history(HISTORY_BYTES / 3);
        reach(&mut branch, &game, 10);
        assert_eq!((branch.hashes.len(), branch.frames.len()), (7, 3));
        let initial = checkpoint::encode(branch.view(&game)).unwrap();
        let burn = hint(&game, 8, 1, Command::Throttle(0.8));
        branch.hint(burn.clone());
        assert_eq!(branch.view(&game).tick(), 8);
        assert_eq!(branch.spare.len(), 1);
        assert_eq!(branch.displayed(&game).tick(), 10);
        reach(&mut branch, &game, 10);
        assert!(initial != checkpoint::encode(branch.view(&game)).unwrap());
        for tick in 1..=10 {
            if tick == 9 {
                assert!(game.submit(1, burn.order.clone()));
            }
            game.advance();
            let candidate = branch.confirm(tick, checkpoint::digest(&game));
            assert_eq!(candidate.is_some(), tick > 7);
            if let Some(candidate) = candidate {
                assert_eq!(
                    checkpoint::encode(&candidate).unwrap(),
                    checkpoint::encode(&game).unwrap()
                );
            }
        }
        assert!(branch.frames.is_empty() && branch.hashes.is_empty());
    }

    #[test]
    fn t10_confirmation_checks_the_stored_image_and_discards_its_suffix_on_damage() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        reach(&mut branch, &game, MAX_LEAD);
        assert_eq!(branch.frames.len(), MAX_LEAD as usize);
        assert!(branch.hashes.is_empty());
        branch.frames[0].seats[0].term += 1;
        game.advance();
        assert!(branch.confirm(1, checkpoint::digest(&game)).is_none());
        assert_eq!(branch.view(&game).tick(), 1);
        assert!(branch.frames.is_empty());
        reach(&mut branch, &game, MAX_LEAD);
        while game.tick() < MAX_LEAD {
            game.advance();
        }
        assert_eq!(
            checkpoint::encode(branch.view(&game)).unwrap(),
            checkpoint::encode(&game).unwrap()
        );
    }

    #[test]
    fn t10_a_confirmed_impact_reveals_the_compatible_display_pass() {
        let craft = Craft::docking_trainer();
        let mut base = Session::new(&craft, Site::Orbit).unwrap();
        base.join(&craft, Site::Orbit).unwrap();
        let mut missed = base.clone();
        base.run.sim.docking_fixture();
        while base.world().collision_count == 0 {
            assert!(base.tick() < 750);
            base.advance();
        }
        let hit = base.tick();
        // The old picture missed the impact. An interrupted correction
        // already includes it but is two ticks behind that picture.
        while missed.tick() < hit + 15 {
            missed.advance();
        }
        let mut pass = base.clone();
        while pass.tick() < hit + 13 {
            pass.advance();
        }
        assert!(!Prediction::can_hold(&missed, &base));
        assert!(Prediction::can_hold(&pass, &base));
        let mut branch = Prediction {
            held: Some(missed),
            finishing: Some(Finishing {
                frame: pass,
                until: hit + 2,
                shown: false,
            }),
            ..Prediction::default()
        };
        let (digest, bytes) = checkpoint::fingerprint(&base);
        assert!(branch.confirm(hit, digest).is_none());
        branch.verified(&base, bytes);
        // Replay can use the whole budget before prediction gets a turn.
        assert_eq!(branch.displayed(&base).tick(), hit + 13);
        assert_eq!(branch.view(&base).tick(), hit);
        branch.advance_while(&base, hit + 16, |step| step < 1);
        assert_eq!(branch.displayed(&base).tick(), hit + 14);
        assert!(branch.displayed(&base).world().collision_count > 0);
        assert_eq!(branch.view(&base).tick(), hit);

        // Expiry keeps the better picture without promoting it into replay.
        for _ in 0..3 {
            base.advance();
            let (digest, bytes) = checkpoint::fingerprint(&base);
            assert!(branch.confirm(base.tick(), digest).is_none());
            branch.verified(&base, bytes);
        }
        assert!(branch.finishing.is_none());
        assert_eq!(branch.displayed(&base).tick(), hit + 14);
        assert_eq!(branch.view(&base).tick(), base.tick());
    }

    #[test]
    fn t10_an_anticipated_collision_holds_the_complete_view_but_not_over_a_vote() {
        let craft = Craft::docking_trainer();
        let mut base = Session::new(&craft, Site::Orbit).unwrap();
        base.join(&craft, Site::Orbit).unwrap();
        // Leave the ports disarmed so the approach ends in a real impact.
        base.run.sim.docking_fixture();
        let mut contact = base.clone();
        while contact.world().collision_count == 0 {
            assert!(contact.tick() < 750);
            contact.advance();
        }
        while base.tick() + 12 < contact.tick() {
            base.advance();
        }
        let target = contact.tick();
        let mut branch = Prediction::default();
        branch.confirm(base.tick(), checkpoint::digest(&base));
        reach(&mut branch, &base, target);
        let old = checkpoint::encode(branch.displayed(&base)).unwrap();
        assert!(old == checkpoint::encode(&contact).unwrap());
        assert!(contact.round > base.round);
        // An impact can be shown while steering is corrected. Wait
        // for its resolution before extending that picture further.
        let mut steering = Prediction::default();
        steering.confirm(base.tick(), checkpoint::digest(&base));
        reach(&mut steering, &base, target);
        steering.relay(hint(
            &base,
            base.tick() + 1,
            1,
            Command::Sticks(Sticks::default()),
        ));
        steering.advance_while(&base, target + 1, |step| step < 3);
        assert_eq!(steering.view(&base).tick(), base.tick() + 4);
        assert!(checkpoint::encode(steering.displayed(&base)).unwrap() == old);

        let late = hint(&base, base.tick() + 1, 1, Command::Sas);
        branch.relay(late.clone());
        branch.advance_while(&base, target, |step| step < 1);
        assert!(branch.view(&base).tick() < target);
        assert_eq!(branch.view(&base).world().collision_count, 0);
        assert_eq!(branch.displayed(&base).tick(), target);
        assert!(checkpoint::encode(branch.displayed(&base)).unwrap() == old);

        // A real proposal and the forecast impact can independently
        // advance to the same round. The ballot still takes priority.
        let mut voted = base.clone();
        let proposal = hint(&base, base.tick(), 1, Command::Select(WarpMode::Time, 3));
        assert!(voted.submit(1, proposal.order));
        assert!(voted.vote.is_some());
        assert_eq!(voted.round, contact.round);
        branch.verified(&voted, checkpoint::fingerprint(&voted).1);
        assert!(branch.displayed(&voted).tick() < target);

        reach(&mut branch, &base, target);
        while base.tick() < target {
            if base.tick() == late.tick {
                assert!(base.submit(1, late.order.clone()));
            }
            base.advance();
        }
        assert!(branch.held.is_none());
        assert!(
            checkpoint::encode(branch.displayed(&base)).unwrap()
                == checkpoint::encode(&base).unwrap()
        );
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
