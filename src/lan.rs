//! Private LAN adapter. Call poll once per 60 Hz writer boundary, including
//! while parked. Every socket is nonblocking after the initial connection.
//! No network operation or replay step runs on the render thread.
use super::*;
use crate::pilot::WarpBudget;
use std::{
    io,
    net::{SocketAddr, TcpListener, TcpStream},
    time::{Duration, Instant},
};
#[path = "lan/wire.rs"]
mod wire;
use wire::{Link, TAG, invalid, take};

#[path = "lan/checkpoint.rs"]
mod checkpoint;

const SPAWN: u8 = 1;
const RETURN: u8 = 2;
const LEAVE: u8 = 3;
const ORDER: u8 = 4;
const CLOCK: u8 = 5;
const KEEPALIVE: u8 = 6;
const WARP_REDUCTION: u8 = 7;
const MAX_HISTORY: usize = 16 * 1024 * 1024;

// Time each local simulation step separately, outside socket and replay
// processing. Only the host uses its own elapsed time for warp decisions.
fn advance_timed(game: &mut Session) -> Duration {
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

struct Peer {
    link: Link,
    pilot: Option<usize>,
    cursor: usize,
    connected: Instant,
}

struct Writer {
    game: Session,
    warp_budget: WarpBudget,
    tickets: Vec<Ticket>,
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
            tickets: Vec::new(),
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
        self.event.extend(self.game.tick().to_le_bytes());
        self.event.push(id as u8);
    }

    fn commit(&mut self) {
        wire::frame(&mut self.history, &self.event);
    }

    fn join(&mut self, mut bytes: &[u8]) -> io::Result<usize> {
        if &take(&mut bytes)? != TAG {
            return Err(invalid());
        }
        let ticket = Ticket(take(&mut bytes)?);
        let (craft, site) = wire::design(bytes)?;
        let id = if let Some(i) = self.tickets.iter().position(|t| *t == ticket) {
            let id = i + 1;
            if !self.game.rejoin(id) {
                return Err(invalid());
            }
            self.begin(RETURN, id);
            id
        } else {
            let id = self.game.join(&craft, site).map_err(io::Error::other)?;
            self.tickets.push(ticket);
            self.begin(SPAWN, id);
            wire::craft(&mut self.event, &craft, site);
            id
        };
        self.receipts[id] = (0, false);
        self.commit();
        Ok(id)
    }

    fn submit(&mut self, id: usize, order: Order) -> io::Result<()> {
        self.begin(ORDER, id);
        wire::encode(&mut self.event, &order)?;
        let sequence = order.sequence;
        let flight = matches!(order.input, Input::Flight(_) | Input::NextTarget);
        let accepted = self.game.submit(id, order);
        if !flight {
            self.receipts[id] = (sequence, accepted);
        }
        if accepted {
            self.commit();
        }
        Ok(())
    }

    fn leave(&mut self, id: usize) {
        if self.game.leave(id) {
            self.begin(LEAVE, id);
            self.commit();
        }
    }

    fn receive(
        &mut self,
        peer: &mut Peer,
        now: Instant,
        scratch: &mut wire::ReceiveBuffer,
    ) -> io::Result<()> {
        if peer.pilot.is_none()
            && now.saturating_duration_since(peer.connected) > Duration::from_secs(5)
        {
            return Err(io::ErrorKind::TimedOut.into());
        }
        peer.link.receive(now, scratch)?;
        for _ in 0..64 {
            let Some(bytes) = peer.link.next()? else {
                break;
            };
            if let Some(id) = peer.pilot {
                match bytes {
                    [KEEPALIVE] => {}
                    [ORDER, data @ ..] => self.submit(id, wire::decode(data)?)?,
                    _ => return Err(invalid()),
                }
            } else {
                let id = self.join(bytes)?;
                peer.pilot = Some(id);
                let mut welcome = TAG.to_vec();
                welcome.push(id as u8);
                peer.link.queue(&welcome)?;
            }
        }
        Ok(())
    }
}

pub struct Host {
    listener: TcpListener,
    writer: Writer,
    peers: Vec<Peer>,
    scratch: wire::ReceiveBuffer,
}

impl Host {
    pub fn bind(address: SocketAddr, craft: &Craft, site: Site) -> io::Result<Self> {
        let writer = Writer::new(craft, site)?;
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            writer,
            peers: Vec::with_capacity(PILOTS),
            scratch: wire::receive_buffer(),
        })
    }

    pub fn address(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    pub fn session(&self) -> &Session {
        &self.writer.game
    }

    pub fn send(&mut self, order: Order) -> io::Result<()> {
        self.writer.submit(0, order)
    }

    pub fn receipt(&self) -> (u64, bool) {
        self.writer.receipts[0]
    }

    pub fn poll(&mut self, now: Instant) -> io::Result<()> {
        for _ in 0..PILOTS {
            match self.listener.accept() {
                Ok((socket, _)) => {
                    // Reserve a small handshake allowance so an idle
                    // connection cannot displace an established station.
                    if self.peers.len() < PILOTS * 2
                        && let Ok(link) = Link::new(socket)
                    {
                        self.peers.push(Peer {
                            link,
                            pilot: None,
                            cursor: 0,
                            connected: now,
                        });
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        let w = &mut self.writer;
        let scratch = &mut self.scratch;
        self.peers.retain_mut(|p| {
            if w.receive(p, now, scratch).is_ok() {
                return true;
            }
            if let Some(id) = p.pilot {
                w.leave(id);
            }
            false
        });
        if w.history.len() > MAX_HISTORY {
            return Err(io::Error::other("LAN replay limit reached"));
        }
        let elapsed = advance_timed(&mut w.game);
        w.observe_physics(elapsed);
        let mut clock = [CLOCK; 22];
        clock[1..9].copy_from_slice(&w.game.tick().to_le_bytes());
        clock[9..13].copy_from_slice(&wire::digest(&w.game).to_le_bytes());
        // A failed write is a new boundary event. Do not append it
        // between two peers receiving the same clock/checksum pair.
        let mut lost = 0u8;
        self.peers.retain_mut(|p| {
            let Some(id) = p.pilot else { return true };
            let (sequence, accepted) = w.receipts[id];
            clock[13..21].copy_from_slice(&sequence.to_le_bytes());
            clock[21] = u8::from(accepted);
            if p.link.journal(&w.history, &mut p.cursor, &clock).is_ok() {
                return true;
            }
            lost |= 1 << id;
            false
        });
        for id in 1..PILOTS {
            if lost & (1 << id) != 0 {
                w.leave(id);
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Replay {
    game: Option<Session>,
    // Hold at most one decoded frame while catching up to its boundary.
    pending: Vec<u8>,
    verified: bool,
    receipt: (u64, bool),
}

impl Replay {
    fn apply(&mut self, budget: &mut usize, started: Instant) -> io::Result<bool> {
        let mut data = self.pending.as_slice();
        let [kind] = take(&mut data)?;
        let tick = u64::from_le_bytes(take(&mut data)?);
        if let Some(s) = &mut self.game {
            if tick < s.tick() || tick - s.tick() > 60 * 60 * 24 * 60 {
                return Err(invalid());
            }
            while s.tick() < tick {
                if *budget == 0 || started.elapsed() >= Duration::from_millis(2) {
                    self.verified = false;
                    return Ok(false);
                }
                advance_timed(s);
                *budget -= 1;
            }
        } else if kind != SPAWN || tick != 0 {
            return Err(invalid());
        }
        if kind == CLOCK {
            let expected = u32::from_le_bytes(take(&mut data)?);
            let sequence = u64::from_le_bytes(take(&mut data)?);
            let [accepted @ 0..=1] = data else {
                return Err(invalid());
            };
            if wire::digest(self.game.as_ref().unwrap()) != expected {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "LAN flight diverged",
                ));
            }
            self.receipt = (sequence, *accepted != 0);
            self.verified = true;
        } else {
            self.verified = false;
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
                    ORDER => s.submit(id, wire::decode(data)?),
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
        self.pending.clear();
        Ok(true)
    }
}

pub struct Guest {
    link: Link,
    replay: Replay,
    pilot: Option<usize>,
    last_ping: Instant,
    scratch: wire::ReceiveBuffer,
}

impl Guest {
    pub fn connect(
        address: SocketAddr,
        ticket: Ticket,
        craft: &Craft,
        site: Site,
    ) -> io::Result<Self> {
        let socket = TcpStream::connect_timeout(&address, Duration::from_secs(4))?;
        let mut link = Link::new(socket)?;
        let mut hello = TAG.to_vec();
        hello.extend(ticket.0);
        wire::craft(&mut hello, craft, site);
        link.queue(&hello)?;
        link.flush()?;
        Ok(Self {
            link,
            replay: Replay::default(),
            pilot: None,
            last_ping: Instant::now(),
            scratch: wire::receive_buffer(),
        })
    }

    pub fn current(&self) -> Option<(&Session, usize)> {
        if !self.replay.verified {
            return None;
        }
        Some((self.replay.game.as_ref()?, self.pilot?))
    }

    pub fn receipt(&self) -> (u64, bool) {
        self.replay.receipt
    }

    pub fn send(&mut self, order: Order) -> io::Result<()> {
        let mut bytes = vec![ORDER];
        wire::encode(&mut bytes, &order)?;
        self.link.queue(&bytes)?;
        self.link.flush()
    }

    pub fn poll(&mut self, now: Instant) -> io::Result<()> {
        if now.saturating_duration_since(self.last_ping) >= Duration::from_secs(1) {
            self.link.queue(&[KEEPALIVE])?;
            self.last_ping = now;
        }
        self.link.flush()?;
        self.link.receive(now, &mut self.scratch)?;
        let started = Instant::now();
        let mut budget = 30;
        for _ in 0..128 {
            if self.replay.pending.is_empty() {
                let Some(mut frame) = self.link.next()? else {
                    break;
                };
                if self.pilot.is_none() {
                    if &take(&mut frame)? != TAG
                        || frame.len() != 1
                        || !(1..PILOTS).contains(&(frame[0] as usize))
                    {
                        return Err(invalid());
                    }
                    self.pilot = Some(frame[0] as usize);
                    continue;
                }
                self.replay.pending.extend_from_slice(frame);
            }
            if !self.replay.apply(&mut budget, started)? {
                break;
            }
            if self.replay.verified && started.elapsed() >= Duration::from_millis(2) {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "lan/tests.rs"]
mod tests;
