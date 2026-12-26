//! Private LAN adapter. Call poll once per 60 Hz writer boundary, including
//! while parked. Every socket is nonblocking after the initial connection.
//! No network operation or replay step runs on the render thread.
use super::*;
use crate::pilot::WarpBudget;
use std::{
    collections::VecDeque,
    io,
    net::{SocketAddr, TcpListener, TcpStream},
    time::{Duration, Instant},
};
#[path = "lan/wire.rs"]
mod wire;
use wire::{Link, TAG, invalid, take};

#[path = "lan/checkpoint.rs"]
mod checkpoint;

#[path = "lan/bulk.rs"]
mod bulk;
#[path = "lan/connection.rs"]
mod connection;
#[path = "lan/direct.rs"]
mod direct;
#[path = "lan/guest.rs"]
mod guest;
#[path = "lan/host.rs"]
mod host;
#[cfg(test)]
#[path = "lan/measure.rs"]
mod measure;
#[path = "lan/prediction.rs"]
mod prediction;
#[path = "lan/timing.rs"]
mod timing;
#[path = "lan/transfer.rs"]
mod transfer;
pub use connection::Connection;
pub use guest::Guest;
pub use host::Host;
#[cfg(feature = "server")]
pub use host::Listener;
use prediction::{MAX_LEAD, MAX_PENDING, Prediction, Scheduled, speculative};

/// The desktop address picker and dedicated server share this default.
pub const PORT: u16 = 47655;

const SPAWN: u8 = 1;
const RETURN: u8 = 2;
const LEAVE: u8 = 3;
const ORDER: u8 = 4;
const CLOCK: u8 = 5;
const KEEPALIVE: u8 = 6;
const WARP_REDUCTION: u8 = 7;
const HINT: u8 = 8;
const SNAPSHOT: u8 = 9;
const REPAIR: u8 = 10;
const ENDPOINTS: u8 = 11;
const REJECT: u8 = 12;
const MAX_HISTORY: usize = 16 * 1024 * 1024;
const REPLAY_STEPS_PER_POLL: usize = 30;
const JOURNAL_FRAMES_PER_POLL: usize = 128;

// One step per poll only keeps pace with the host. Both replay and
// prediction can start a second step if the first fit comfortably in a
// 16.7 ms control tick. Subsequent steps share the normal soft limit.
fn step_budget(completed: usize) -> Duration {
    Duration::from_millis(if completed == 1 { 6 } else { 2 })
}

// Piloting orders get an immediate preview and individual cancellation.
// Fleet edits instead get a single outstanding receipt on the clock.
fn relayed(order: &Order) -> bool {
    matches!(order.input, Input::Flight(_) | Input::NextTarget)
}

// Several decisions can arrive between drawables. Keep the pilot's
// latest stick decision independent of the general HUD notification.
#[derive(Default)]
struct Refusals {
    latest: u64,
    axes: (u64, u64),
    refused_axes: u64,
}

impl Refusals {
    fn sent(&mut self, order: &Order) {
        if matches!(order.input, Input::Flight(Command::Sticks(_))) {
            self.axes = (order.seen.lease, order.sequence);
            self.refused_axes = 0;
        }
    }

    fn reject(&mut self, lease: u64, sequence: u64) {
        self.latest = sequence;
        if self.axes == (lease, sequence) {
            self.refused_axes = sequence;
        }
    }
}

#[cfg(test)]
thread_local! {
    // Count Session advances, including work discarded by rollback.
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

// Time each local simulation step separately, outside socket and replay
// processing. Only the host uses its own elapsed time for warp decisions.
fn advance_timed(game: &mut Session) -> Duration {
    #[cfg(test)]
    STEPS.set(STEPS.get() + 1);
    let started = Instant::now();
    let stepped = game.advance();
    let elapsed = started.elapsed();
    if stepped {
        game.run.timing.record(elapsed);
    }
    elapsed
}

/// A private reconnect ticket for the lifetime of this game process.
/// A ticket reclaims a station and its fleet, never another pilot's lease.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Ticket([u8; 16]);

impl Ticket {
    pub fn new() -> io::Result<Self> {
        let mut bytes = [0; 16];
        #[cfg(not(windows))]
        {
            use std::io::Read;
            std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::Security::Cryptography::{
                BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
            };
            // SAFETY: the system provider takes a null handle and the buffer
            // is writable for exactly the requested 16 bytes.
            let status = unsafe {
                BCryptGenRandom(
                    std::ptr::null_mut(),
                    bytes.as_mut_ptr(),
                    bytes.len() as u32,
                    BCRYPT_USE_SYSTEM_PREFERRED_RNG,
                )
            };
            if status < 0 {
                return Err(io::Error::other(format!("BCryptGenRandom: {status:#x}")));
            }
        }
        Ok(Self(bytes))
    }
}

struct Writer {
    game: Session,
    warp_budget: WarpBudget,
    // Indexed by station. A locally hosted P1 has no reconnect ticket.
    tickets: [Option<Ticket>; PILOTS],
    cursor: u64,
    history: Vec<u8>,
    event: Vec<u8>,
    // One outstanding fleet action per desktop. Include its receipt in
    // each verified clock so a refusal never needs a replay event.
    receipts: [(u64, bool); PILOTS],
}

impl Writer {
    fn new(craft: &Craft, site: Site) -> io::Result<Self> {
        let mut writer = Self {
            game: Session::new(craft, site).map_err(io::Error::other)?,
            warp_budget: WarpBudget::default(),
            tickets: [None; PILOTS],
            cursor: 0,
            history: Vec::new(),
            event: Vec::new(),
            receipts: [(0, false); PILOTS],
        };
        writer.begin(SPAWN, 0);
        wire::craft(&mut writer.event, craft, site);
        writer.commit();
        Ok(writer)
    }

    // Log the decision at the completed tick, before its clock is sent.
    // Guests replay this boundary regardless of their local step costs.
    fn observe_physics(&mut self, elapsed: Duration) {
        if let Some(index) = self.warp_budget.observe(&self.game.run, elapsed)
            && self.game.reduce_physics_warp(index)
        {
            self.begin(WARP_REDUCTION, 0);
            self.event.push(index as u8);
            self.commit();
        }
    }

    fn begin(&mut self, kind: u8, id: usize) {
        self.event.clear();
        self.event.push(kind);
        wire::put_number(&mut self.event, self.game.tick());
        self.event.push(id as u8);
    }

    fn commit(&mut self) {
        wire::frame(&mut self.history, &self.event);
        self.cursor += 1;
    }

    fn hello(mut bytes: &[u8]) -> io::Result<(Ticket, Craft, Site)> {
        if &take(&mut bytes)? != TAG {
            return Err(invalid());
        }
        let ticket = Ticket(take(&mut bytes)?);
        let (craft, site) = wire::design(bytes)?;
        Ok((ticket, craft, site))
    }

    fn join(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let (ticket, craft, site) = Self::hello(bytes)?;
        let id = if let Some(id) = self.tickets.iter().position(|t| *t == Some(ticket)) {
            if !self.game.rejoin(id) {
                return Err(invalid());
            }
            self.begin(RETURN, id);
            id
        } else {
            let id = self.game.join(&craft, site).map_err(io::Error::other)?;
            self.tickets[id] = Some(ticket);
            self.begin(SPAWN, id);
            wire::craft(&mut self.event, &craft, site);
            id
        };
        self.receipts[id] = (0, false);
        self.commit();
        Ok(id)
    }

    fn submit(&mut self, id: usize, order: Order) -> io::Result<bool> {
        self.begin(ORDER, id);
        wire::encode(&mut self.event, &order)?;
        let sequence = order.sequence;
        let flight = relayed(&order);
        let accepted = self.game.submit(id, order);
        if !flight {
            self.receipts[id] = (sequence, accepted);
        }
        if accepted {
            self.commit();
        }
        Ok(accepted)
    }

    fn leave(&mut self, id: usize) {
        if self.game.leave(id) {
            self.begin(LEAVE, id);
            self.commit();
        }
    }
}

/// A checkpoint can match its own clock while every subsequent simulation
/// step diverges. Only a verified later tick proves replay works again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Recovery {
    #[default]
    Healthy,
    AwaitingProgress,
    RetryingFull,
}

#[derive(Default)]
struct Replay {
    // Tests can reproduce a fixed replay rate regardless of machine load.
    #[cfg(test)]
    steps_per_poll: Option<usize>,
    game: Option<Session>,
    cursor: u64,
    prediction: Prediction,
    // One byte ring holds the entire ordered suffix, including a frame
    // whose simulation boundary takes more than one poll to reach.
    pending: VecDeque<u8>,
    // A TCP read can end after the first event of the next publication.
    // Leave those events in the ring until their clock has also arrived.
    queued_clocks: usize,
    publish_next_clock: bool,
    verified: bool,
    recovery: Recovery,
    restored_at: u64,
    receipt: (u64, bool),
}

impl Replay {
    fn abandon_suffix(&mut self) {
        self.verified = false;
        self.pending = VecDeque::new();
        self.queued_clocks = 0;
        self.publish_next_clock = false;
    }

    fn queue(&mut self, frame: &[u8]) -> bool {
        // Link::next has already stripped and checked the TCP header.
        // The private replay ring always counts a four-byte length word.
        let needed = self.pending.len() + 4 + frame.len();
        if needed > MAX_HISTORY {
            return false;
        }
        if needed > self.pending.capacity() {
            let capacity = needed.next_power_of_two().min(MAX_HISTORY);
            self.pending.reserve_exact(capacity - self.pending.len());
        }
        self.pending.extend((frame.len() as u32).to_le_bytes());
        self.pending.extend(frame);
        self.queued_clocks += usize::from(frame.first() == Some(&CLOCK));
        true
    }

    fn verified_clock(&mut self, clock: wire::Clock) {
        self.queued_clocks -= 1;
        self.receipt = clock.receipt;
        self.verified = true;
        if clock.tick > self.restored_at {
            self.recovery = Recovery::Healthy;
        }
    }

    fn catch_up(&mut self, elapsed: impl Fn(usize) -> Duration) -> io::Result<usize> {
        let clocks = self.queued_clocks;
        let mut budget = REPLAY_STEPS_PER_POLL;
        #[cfg(test)]
        let limit = self.steps_per_poll;
        let time_left = |left| {
            let steps = REPLAY_STEPS_PER_POLL - left;
            #[cfg(test)]
            if let Some(limit) = limit {
                return steps < limit;
            }
            elapsed(steps) < step_budget(steps)
        };
        for _ in 0..JOURNAL_FRAMES_PER_POLL {
            if self.queued_clocks == 0 || !self.apply_while(&mut budget, time_left)? {
                break;
            }
            if self.verified && (self.publish_next_clock || budget == 0 || !time_left(budget)) {
                break;
            }
        }
        // A frame or time limit can repeatedly interrupt the same part
        // of each publication. If we passed a clock but cannot show it,
        // yield on the next verified one, even if it takes several polls.
        if self.verified {
            self.publish_next_clock = false;
        } else if self.queued_clocks < clocks {
            self.publish_next_clock = true;
        }
        Ok(REPLAY_STEPS_PER_POLL - budget)
    }

    #[cfg(test)]
    fn apply(&mut self, budget: &mut usize, started: Instant) -> io::Result<bool> {
        self.apply_while(budget, |left| {
            started.elapsed() < step_budget(REPLAY_STEPS_PER_POLL - left)
        })
    }

    fn apply_while(
        &mut self,
        budget: &mut usize,
        time_left: impl Fn(usize) -> bool,
    ) -> io::Result<bool> {
        if self.pending.is_empty() {
            return Ok(false);
        }
        // Only queue() writes the ring, always in complete frames. Leave
        // the head in place on a partial replay. Rotate only if this frame
        // itself straddles the end of the allocation.
        let len = u32::from_le_bytes(std::array::from_fn(|i| self.pending[i])) as usize;
        let end = 4 + len;
        if self.pending.as_slices().0.len() < end {
            self.pending.make_contiguous();
        }
        self.verified = false;
        let mut data = &self.pending.as_slices().0[4..end];
        let [kind] = take(&mut data)?;
        let tick = wire::number(&mut data)?;
        let clock = if kind == CLOCK {
            let clock = wire::Clock::read(tick, data)?;
            if clock.cursor != self.cursor || self.game.as_ref().is_none_or(|s| s.tick() > tick) {
                return Err(invalid());
            }
            if let Some(predicted) = self.prediction.confirm(tick, clock.digest) {
                // confirm checked this exact image against the host's full
                // checksum. The ordered events and cursor were checked above.
                let old = self.game.replace(predicted).unwrap();
                self.prediction.recycle(old);
                self.verified_clock(clock);
                self.pending.drain(..end);
                return Ok(true);
            }
            Some(clock)
        } else {
            None
        };
        if let Some(s) = &mut self.game {
            if tick < s.tick() || tick - s.tick() > 60 * 60 * 24 * 60 {
                return Err(invalid());
            }
            while s.tick() < tick {
                if *budget == 0 || !time_left(*budget) {
                    return Ok(false);
                }
                advance_timed(s);
                *budget -= 1;
            }
        } else if kind != SPAWN || tick != 0 {
            return Err(invalid());
        }
        if let Some(clock) = clock {
            let base = self.game.as_ref().unwrap();
            let (actual, bytes) = checkpoint::fingerprint(base);
            if actual != clock.digest {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "LAN flight diverged",
                ));
            }
            self.prediction.verified(base, bytes);
            self.verified_clock(clock);
        } else {
            self.cursor += 1;
            let id = usize::from(take::<1>(&mut data)?[0]);
            if kind == SPAWN {
                let (craft, site) = wire::design(data)?;
                match &mut self.game {
                    Some(s) => {
                        if s.join(&craft, site).map_err(io::Error::other)? != id {
                            return Err(invalid());
                        }
                    }
                    None if id == 0 => {
                        self.game = Some(Session::new(&craft, site).map_err(io::Error::other)?)
                    }
                    None => return Err(invalid()),
                }
            } else {
                let s = self.game.as_mut().ok_or_else(invalid)?;
                let accepted = match kind {
                    RETURN if data.is_empty() => s.rejoin(id),
                    LEAVE if data.is_empty() => s.leave(id),
                    ORDER => {
                        let order = wire::decode(data)?;
                        let decision = prediction::Decision::for_order(s, &order);
                        let accepted = s.submit(id, order);
                        if accepted {
                            decision.accepted(&mut self.prediction, s);
                        }
                        accepted
                    }
                    WARP_REDUCTION if id == 0 && data.len() == 1 => {
                        s.reduce_physics_warp(usize::from(data[0]))
                    }
                    _ => false,
                };
                if !accepted {
                    return Err(invalid());
                }
            }
        }
        self.pending.drain(..end);
        Ok(true)
    }
}

#[cfg(test)]
#[path = "lan/tests.rs"]
mod tests;
