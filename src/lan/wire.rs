//! AEL v7. All integers and KMR scalars are little endian. Every frame
//! starts with a checked u32 payload length. Never allocate a claimed size.
use super::*;
use crate::recording::{self, Start};
use std::io::{Read, Write};

pub(super) const TAG: &[u8; 4] = b"AEL\x07";
pub(super) const MAX_FRAME: usize = Craft::MAX_SAVE_BYTES + 96;
const CHUNK: usize = 64 * 1024;

// A host reuses one initialized receive scratch across its peers; a
// guest owns one. Never send or append unwritten scratch bytes.
pub(super) type ReceiveBuffer = Box<[u8; CHUNK]>;

pub(super) fn receive_buffer() -> ReceiveBuffer {
    vec![0; CHUNK].into_boxed_slice().try_into().unwrap()
}

pub(super) struct Link {
    socket: TcpStream,
    incoming: Vec<u8>,
    consumed: usize,
    outgoing: Vec<u8>,
    sent: usize,
    journal_pending: bool,
    last: Option<Instant>,
}

impl Link {
    pub(super) fn into_socket(self) -> TcpStream {
        self.socket
    }

    pub fn new(socket: TcpStream) -> io::Result<Self> {
        socket.set_nonblocking(true)?;
        socket.set_nodelay(true)?;
        Ok(Self {
            socket,
            incoming: Vec::new(),
            consumed: 0,
            outgoing: Vec::new(),
            sent: 0,
            journal_pending: false,
            last: None,
        })
    }

    pub fn receive(&mut self, now: Instant, buf: &mut ReceiveBuffer) -> io::Result<()> {
        self.incoming.drain(..self.consumed);
        self.consumed = 0;
        if self.incoming.len() <= MAX_FRAME + 4 {
            match self.socket.read(&mut buf[..]) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => {
                    self.incoming.extend_from_slice(&buf[..n]);
                    // Do not retain an extra copy of the hello/ticket.
                    buf[..n].fill(0);
                    self.last = Some(now);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
        }
        // Use the caller's poll clock for the entire inactivity interval,
        // including the first poll of a newly accepted or rejoined link.
        if now.saturating_duration_since(*self.last.get_or_insert(now)) > Duration::from_secs(5) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(())
    }

    pub fn next(&mut self) -> io::Result<Option<&[u8]>> {
        let rest = &self.incoming[self.consumed..];
        let Some((word, tail)) = rest.split_first_chunk::<4>() else {
            return Ok(None);
        };
        let n = u32::from_le_bytes(*word) as usize;
        if !(1..=MAX_FRAME).contains(&n) {
            return Err(invalid());
        }
        let Some(payload) = tail.get(..n) else {
            return Ok(None);
        };
        self.consumed += 4 + n;
        Ok(Some(payload))
    }

    pub fn queue(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() > MAX_FRAME || self.outgoing.len() + bytes.len() > MAX_FRAME + CHUNK {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        frame(&mut self.outgoing, bytes);
        Ok(())
    }

    pub fn checkpoint_hint(&mut self, bytes: &[u8]) -> io::Result<bool> {
        if self.outgoing.len() + 4 + bytes.len() >= CHUNK {
            return Ok(false);
        }
        self.queue(bytes)?;
        Ok(true)
    }

    // The journal is already framed. A peer advances its cursor only
    // after the whole prefix is privately queued. A blocked socket keeps
    // one chunk, never a growing trail of stale clock anchors.
    pub fn journal(&mut self, log: &[u8], cursor: &mut usize, pulse: &[u8]) -> io::Result<()> {
        self.stage_journal(log, cursor, pulse)?;
        self.flush()
    }

    fn stage_journal(&mut self, log: &[u8], cursor: &mut usize, pulse: &[u8]) -> io::Result<()> {
        // sent == 0 alone also describes a fully stalled socket. Track
        // whether a journal prefix is already staged separately, so an
        // initial welcome can still be coalesced with the first chunk.
        if !self.journal_pending && self.sent == 0 && self.outgoing.len() < CHUNK {
            // A speculative input may be relayed between two polls. Never
            // splice that frame into the middle of a large launch record.
            let mut end = *cursor;
            while end < log.len() && end - *cursor < CHUNK {
                let mut rest = &log[end..];
                let size = u32::from_le_bytes(take(&mut rest)?) as usize;
                if size > MAX_FRAME || rest.len() < size {
                    return Err(invalid());
                }
                if end != *cursor && end + 4 + size - *cursor > CHUNK {
                    break;
                }
                end += 4 + size;
            }
            self.outgoing.extend_from_slice(&log[*cursor..end]);
            *cursor = end;
            if end == log.len() {
                self.queue(pulse)?;
            }
            self.journal_pending = true;
        }
        Ok(())
    }

    pub fn flush(&mut self) -> io::Result<()> {
        if self.outgoing.is_empty() {
            return Ok(());
        }
        match self.socket.write(&self.outgoing[self.sent..]) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => self.sent += n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(e) => return Err(e),
        }
        if self.sent == self.outgoing.len() {
            self.sent = 0;
            self.outgoing.clear();
            self.journal_pending = false;
        }
        Ok(())
    }
}

pub(super) fn frame(out: &mut Vec<u8>, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
}

pub(super) fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Incompatible LAN frame")
}

pub(super) fn take<const N: usize>(bytes: &mut &[u8]) -> io::Result<[u8; N]> {
    let (v, rest) = bytes.split_first_chunk().ok_or_else(invalid)?;
    *bytes = rest;
    Ok(*v)
}

pub(super) fn craft(out: &mut Vec<u8>, c: &Craft, site: Site) {
    let (model, catalogue) = recording::model_and_catalogue(c, &Start::Pad);
    out.extend(model.to_le_bytes());
    out.extend(catalogue.to_le_bytes());
    out.push(u8::from(site == Site::Orbit));
    out.extend(c.encode().as_bytes());
}

pub(super) fn design(mut bytes: &[u8]) -> io::Result<(Craft, Site)> {
    let model = u32::from_le_bytes(take(&mut bytes)?);
    let catalogue = u32::from_le_bytes(take(&mut bytes)?);
    let site = match take(&mut bytes)? {
        [0] => Site::Apron,
        [1] => Site::Orbit,
        _ => return Err(invalid()),
    };
    let c = Craft::decode(std::str::from_utf8(bytes).map_err(|_| invalid())?)
        .map_err(io::Error::other)?;
    if (model, catalogue) != recording::model_and_catalogue(&c, &Start::Pad) {
        return Err(invalid());
    }
    Ok((c, site))
}

pub(super) fn encode(out: &mut Vec<u8>, order: &Order) -> io::Result<()> {
    let Stamp {
        tick,
        lease,
        topology,
        round,
    } = order.seen;
    for n in [tick, lease, topology, round, order.sequence] {
        out.extend(n.to_le_bytes());
    }
    match &order.input {
        Input::Launch(c, site) => {
            out.push(249);
            craft(out, c, *site);
        }
        Input::Pilot(id) | Input::Delete(id) | Input::DeleteDebris(id) => {
            out.push(match order.input {
                Input::Pilot(_) => 250,
                Input::Delete(_) => 251,
                _ => 252,
            });
            out.extend((*id as u64).to_le_bytes());
        }
        Input::Cull { keep, oldest } => {
            out.extend([253, u8::from(*oldest)]);
            out.extend((*keep as u64).to_le_bytes());
        }
        Input::Return => out.push(254),
        Input::NextTarget => out.push(255),
        Input::Flight(cmd) => recording::write_input(out, cmd).map_err(io::Error::other)?,
    }
    Ok(())
}

pub(super) fn decode(mut bytes: &[u8]) -> io::Result<Order> {
    let mut number = || Ok::<_, io::Error>(u64::from_le_bytes(take(&mut bytes)?));
    let seen = Stamp {
        tick: number()?,
        lease: number()?,
        topology: number()?,
        round: number()?,
    };
    let sequence = number()?;
    let index = |data: &[u8]| -> io::Result<usize> {
        let n = u64::from_le_bytes(data.try_into().map_err(|_| invalid())?);
        n.try_into().map_err(|_| invalid())
    };
    let input = match bytes {
        [249, data @ ..] => {
            let (c, site) = design(data)?;
            Input::Launch(Box::new(c), site)
        }
        [250, data @ ..] => Input::Pilot(index(data)?),
        [251, data @ ..] => Input::Delete(index(data)?),
        [252, data @ ..] => Input::DeleteDebris(index(data)?),
        [253, oldest @ 0..=1, data @ ..] => Input::Cull {
            keep: index(data)?,
            oldest: *oldest != 0,
        },
        [254] => Input::Return,
        [255] => Input::NextTarget,
        _ => Input::Flight(recording::read_input(bytes).map_err(|_| invalid())?),
    };
    Ok(Order {
        seen,
        sequence,
        input,
    })
}

/// A seal covers all orders up to the cursor, including an interval
/// with no new orders. Its last fields only synchronize the input clock.
#[derive(Clone, Copy, Default)]
pub(super) struct Clock {
    pub tick: u64,
    pub digest: u32,
    pub cursor: u64,
    pub receipt: (u64, bool),
    pub delay: u8,
    pub rtt: u8,
    pub probe: u64,
}

impl Clock {
    pub fn encode(self) -> [u8; 40] {
        let mut bytes = [CLOCK; 40];
        bytes[1..9].copy_from_slice(&self.tick.to_le_bytes());
        bytes[9..13].copy_from_slice(&self.digest.to_le_bytes());
        bytes[13..21].copy_from_slice(&self.cursor.to_le_bytes());
        bytes[21..29].copy_from_slice(&self.receipt.0.to_le_bytes());
        bytes[29] = u8::from(self.receipt.1);
        bytes[30] = self.delay;
        bytes[31] = self.rtt;
        bytes[32..].copy_from_slice(&self.probe.to_le_bytes());
        bytes
    }

    pub fn decode(mut data: &[u8]) -> io::Result<Self> {
        let [CLOCK] = take(&mut data)? else {
            return Err(invalid());
        };
        let tick = u64::from_le_bytes(take(&mut data)?);
        let digest = u32::from_le_bytes(take(&mut data)?);
        let cursor = u64::from_le_bytes(take(&mut data)?);
        let sequence = u64::from_le_bytes(take(&mut data)?);
        let [accepted @ 0..=1, delay, rtt] = take(&mut data)? else {
            return Err(invalid());
        };
        let probe = u64::from_le_bytes(take(&mut data)?);
        if !data.is_empty() || delay > timing::MAX_DELAY || rtt > 2 * timing::MAX_DELAY {
            return Err(invalid());
        }
        Ok(Self {
            tick,
            digest,
            cursor,
            receipt: (sequence, accepted == 1),
            delay,
            rtt,
            probe,
        })
    }
}

#[cfg(test)]
pub(super) use super::checkpoint::digest;

#[test]
#[ignore = "opens a loopback TCP socket"]
fn t10_stalled_journal_does_not_accumulate_stale_clocks() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (peer, _) = listener.accept().unwrap();
    let mut link = Link::new(socket).unwrap();
    let mut log = Vec::new();
    frame(&mut log, b"first");
    let mut cursor = 0;
    // The initial welcome remains coalesced with the first journal chunk
    // so joining still delivers a verified clock on the accepting poll.
    link.queue(b"welcome").unwrap();
    assert!(link.checkpoint_hint(b"control").unwrap());
    let would_fill = vec![0; CHUNK - link.outgoing.len() - 4];
    assert!(!link.checkpoint_hint(&would_fill).unwrap());
    link.stage_journal(&log, &mut cursor, b"clock 1").unwrap();
    let pending = link.outgoing.clone();
    let mut expected = Vec::new();
    frame(&mut expected, b"welcome");
    frame(&mut expected, b"control");
    expected.extend_from_slice(&log);
    frame(&mut expected, b"clock 1");
    assert_eq!(pending, expected);
    let initial_cursor = log.len();
    assert_eq!(cursor, initial_cursor);

    // Model WouldBlock before the first byte, leaving sent at zero and
    // the exact framed journal/clock queued for a retry.
    for _ in 0..64 {
        link.stage_journal(&log, &mut cursor, b"clock 2").unwrap();
        assert_eq!(link.outgoing, pending);
    }
    frame(&mut log, b"second");
    link.stage_journal(&log, &mut cursor, b"clock 3").unwrap();
    assert_eq!(link.outgoing, pending);
    assert_eq!(cursor, initial_cursor);

    // Also exercise a partially sent prefix: the queued bytes and
    // cursor cannot change until the remainder is sent.
    link.socket.write_all(&pending[..1]).unwrap();
    link.sent = 1;
    link.stage_journal(&log, &mut cursor, b"clock 3b").unwrap();
    assert_eq!(link.outgoing, pending);
    assert_eq!(cursor, initial_cursor);

    // Exercise the real socket flush and verify the old chunk exactly,
    // then queue the newly appended journal and the newest clock.
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut peer = peer;
    let mut received = vec![0; pending.len()];
    link.flush().unwrap();
    peer.read_exact(&mut received).unwrap();
    assert_eq!(received, pending);
    assert!(link.outgoing.is_empty());
    let previous = cursor;
    link.journal(&log, &mut cursor, b"clock 4").unwrap();
    assert_eq!(cursor, log.len());
    let mut expected = log[previous..].to_vec();
    frame(&mut expected, b"clock 4");
    let mut received = vec![0; expected.len()];
    peer.read_exact(&mut received).unwrap();
    assert_eq!(received, expected);
}

#[test]
#[ignore = "opens a loopback TCP socket"]
fn t10_receive_scratch_preserves_fragments_and_never_reuses_bytes() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (mut peer, _) = listener.accept().unwrap();
    peer.set_nodelay(true).unwrap();
    let mut link = Link::new(socket).unwrap();
    let mut scratch = receive_buffer();
    let started = Instant::now();
    let pump = |link: &mut Link, scratch: &mut ReceiveBuffer, count| {
        while link.incoming.len() - link.consumed < count {
            assert!(started.elapsed() < Duration::from_secs(2));
            link.receive(Instant::now(), scratch).unwrap();
        }
        assert!(scratch.iter().all(|&byte| byte == 0));
    };
    let mut frame_bytes = Vec::new();
    frame(&mut frame_bytes, &[0xA5; 64]);
    frame(&mut frame_bytes, b"next");
    peer.write_all(&frame_bytes[..2]).unwrap();
    pump(&mut link, &mut scratch, 2);
    assert_eq!(link.next().unwrap(), None);
    peer.write_all(&frame_bytes[2..15]).unwrap();
    pump(&mut link, &mut scratch, 15);
    assert_eq!(link.next().unwrap(), None);
    peer.write_all(&frame_bytes[15..]).unwrap();
    pump(&mut link, &mut scratch, frame_bytes.len());
    assert_eq!(link.next().unwrap(), Some(&[0xA5; 64][..]));
    assert_eq!(link.next().unwrap(), Some(&b"next"[..]));
    assert_eq!(link.next().unwrap(), None);
    // A poll with no bytes must not append stale data. The next invalid
    // length still fails with the same error, without allocating it.
    link.receive(Instant::now(), &mut scratch).unwrap();
    assert!(link.incoming.is_empty());
    assert_eq!(link.next().unwrap(), None);
    peer.write_all(&((MAX_FRAME + 1) as u32).to_le_bytes())
        .unwrap();
    pump(&mut link, &mut scratch, 4);
    assert_eq!(link.next().unwrap_err().kind(), io::ErrorKind::InvalidData);
}
