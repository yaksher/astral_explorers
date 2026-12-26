//! AEL v11. Each frame starts with a checked payload length. Hot path
//! counters use unsigned LEB128. Other integers and KMR scalars stay
//! little endian. Never allocate a claimed size.
use super::*;
use crate::recording::{self, Start};
use std::io::{Read, Write};

pub(super) const TAG: &[u8; 4] = b"AEL\x0b";
pub(super) const MAX_FRAME: usize = Craft::MAX_SAVE_BYTES + 96;
const _: () = assert!(MAX_FRAME < 1 << 24);
const CHUNK: usize = 64 * 1024;
// A maximum framed order plus a chunk of pending control traffic.
const MAX_QUEUED: usize = 4 + MAX_FRAME + CHUNK;

// A host reuses one initialized receive scratch across its peers; a
// guest owns one. Never send or append unwritten scratch bytes.
pub(super) type ReceiveBuffer = Box<[u8; CHUNK]>;

pub(super) fn receive_buffer() -> ReceiveBuffer {
    vec![0; CHUNK].into_boxed_slice().try_into().unwrap()
}

// Both TCP channels retry on a later poll. An interrupt transfers no
// bytes and does not reset the inactivity timer. A zero byte count is
// still EOF on read or a failed write.
pub(super) fn poll_io(result: io::Result<usize>) -> io::Result<Option<usize>> {
    use io::ErrorKind::{Interrupted, WouldBlock};
    match result {
        Err(e) if matches!(e.kind(), WouldBlock | Interrupted) => Ok(None),
        other => other.map(Some),
    }
}

pub(super) struct Link {
    #[cfg(test)]
    pub(super) writes: usize,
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
            #[cfg(test)]
            writes: 0,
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
            match poll_io(self.socket.read(&mut buf[..]))? {
                Some(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Some(n) => {
                    self.incoming.extend_from_slice(&buf[..n]);
                    // Do not retain an extra copy of the hello/ticket.
                    buf[..n].fill(0);
                    self.last = Some(now);
                }
                None => {}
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
        let mut rest = &self.incoming[self.consumed..];
        let payload = next_frame(&mut rest)?;
        self.consumed = self.incoming.len() - rest.len();
        Ok(payload)
    }

    pub fn queue(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Err(invalid());
        }
        if bytes.len() > MAX_FRAME {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        let end = self.outgoing.len() + framed_size(bytes.len());
        if end > MAX_QUEUED {
            if end - self.sent > MAX_QUEUED {
                return Err(io::ErrorKind::OutOfMemory.into());
            }
            // A partial write can leave a short suffix behind a large
            // launch. Compact only under pressure. The queued journal
            // stays pending until that suffix has actually been sent.
            self.outgoing.drain(..self.sent);
            self.sent = 0;
        }
        frame(&mut self.outgoing, bytes);
        Ok(())
    }

    pub fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.queue(bytes)?;
        self.flush()
    }

    pub fn queue_preview(&mut self, bytes: &[u8]) -> io::Result<()> {
        // Give large orders and backlogged sockets an early write
        // opportunity before testing the queue limit.
        if !self.try_preview(bytes)? {
            self.flush()?;
            self.queue(bytes)?;
        }
        Ok(())
    }

    pub fn try_preview(&mut self, bytes: &[u8]) -> io::Result<bool> {
        if self.outgoing.len() - self.sent + framed_size(bytes.len()) >= CHUNK {
            return Ok(false);
        }
        self.queue(bytes)?;
        Ok(true)
    }

    // The journal is already framed. A peer advances its cursor only
    // after the whole prefix is privately queued. A blocked socket keeps
    // one chunk, never a growing trail of stale clock anchors.
    pub fn journal(&mut self, log: &[u8], cursor: &mut usize, pulse: Clock) -> io::Result<()> {
        self.stage_journal(log, cursor, pulse)?;
        self.flush()
    }

    fn stage_journal(&mut self, log: &[u8], cursor: &mut usize, pulse: Clock) -> io::Result<()> {
        // sent == 0 alone also describes a fully stalled socket. Track
        // whether a journal prefix is already staged separately, so an
        // initial welcome can still be coalesced with the first chunk.
        if !self.journal_pending && self.sent == 0 && self.outgoing.len() < CHUNK {
            // A speculative input may be relayed between two polls. Never
            // splice that frame into the middle of a large launch record.
            let mut end = *cursor;
            while end < log.len() && end - *cursor < CHUNK {
                let mut rest = &log[end..];
                next_frame(&mut rest)?.ok_or_else(invalid)?;
                let next = log.len() - rest.len();
                if end != *cursor && next - *cursor > CHUNK {
                    break;
                }
                end = next;
            }
            self.outgoing.extend_from_slice(&log[*cursor..end]);
            *cursor = end;
            if end == log.len() {
                pulse.frame(&mut self.outgoing);
            }
            self.journal_pending = true;
        }
        Ok(())
    }

    pub fn flush(&mut self) -> io::Result<()> {
        if self.outgoing.is_empty() {
            return Ok(());
        }
        #[cfg(test)]
        {
            self.writes += 1;
        }
        match poll_io(self.socket.write(&self.outgoing[self.sent..]))? {
            Some(0) => return Err(io::ErrorKind::WriteZero.into()),
            Some(n) => self.sent += n,
            None => return Ok(()),
        }
        if self.sent == self.outgoing.len() {
            self.sent = 0;
            self.outgoing.clear();
            self.journal_pending = false;
        }
        Ok(())
    }
}

// Controls and clocks usually fit in one length byte. Zero introduces a
// little-endian 24-bit length for larger messages such as launch designs.
fn framed_size(len: usize) -> usize {
    len + if len <= u8::MAX as usize { 1 } else { 4 }
}

pub(super) fn frame(out: &mut Vec<u8>, data: &[u8]) {
    debug_assert!((1..=MAX_FRAME).contains(&data.len()));
    if let Ok(short) = u8::try_from(data.len()) {
        out.push(short);
    } else {
        out.extend(((data.len() as u32) << 8).to_le_bytes());
    }
    out.extend(data);
}

// The TCP stream can end partway through either the header or the body.
// Consume a frame only once the entire payload is available.
pub(super) fn next_frame<'a>(rest: &mut &'a [u8]) -> io::Result<Option<&'a [u8]>> {
    let Some((&short, mut body)) = rest.split_first() else {
        return Ok(None);
    };
    let len = if short == 0 {
        let Some((&[lo, mid, hi], tail)) = body.split_first_chunk::<3>() else {
            return Ok(None);
        };
        let len = u32::from_le_bytes([lo, mid, hi, 0]) as usize;
        if !(256..=MAX_FRAME).contains(&len) {
            return Err(invalid());
        }
        body = tail;
        len
    } else {
        short as usize
    };
    let Some((payload, tail)) = body.split_at_checked(len) else {
        return Ok(None);
    };
    *rest = tail;
    Ok(Some(payload))
}

pub(super) fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Incompatible LAN frame")
}

pub(super) fn take<const N: usize>(bytes: &mut &[u8]) -> io::Result<[u8; N]> {
    let (v, rest) = bytes.split_first_chunk().ok_or_else(invalid)?;
    *bytes = rest;
    Ok(*v)
}

// Each order is self-contained even after a dropped datagram or checkpoint.
pub(super) fn put_number(out: &mut Vec<u8>, mut n: u64) {
    while n >= 128 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

pub(super) fn number(data: &mut &[u8]) -> io::Result<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let [b] = take(data)?;
        // The tenth byte has one bit left. Reject overflow, continuation
        // past the tenth byte and redundant terminal groups of zero.
        if (shift == 63 && b > 1) || (shift != 0 && b == 0) {
            return Err(invalid());
        }
        value |= u64::from(b & 127) << shift;
        if b < 128 {
            return Ok(value);
        }
    }
    Err(invalid())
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

// The seven digital axes each have three states. The remaining two
// bits tell which signed analog bytes follow. Zero is always implicit,
// so each received sample fully replaces the previous demand.
fn write_sticks(out: &mut Vec<u8>, sticks: Sticks) -> io::Result<()> {
    let [x, y, z] = sticks.translation;
    let keys = [
        sticks.pitch,
        sticks.yaw,
        sticks.roll,
        sticks.throttle,
        x,
        y,
        z,
    ];
    let mut word = 0u16;
    for (i, key) in keys.into_iter().enumerate() {
        let code = match key {
            0 => 0u16,
            1 => 1,
            -1 => 2,
            _ => return Err(invalid()),
        };
        word |= code << (2 * i);
    }
    if sticks.analog.contains(&i8::MIN) {
        return Err(invalid());
    }
    let [yaw, pitch] = sticks.analog;
    word |= (u16::from(yaw != 0) << 14) | (u16::from(pitch != 0) << 15);
    out.push(248);
    out.extend(word.to_le_bytes());
    for axis in sticks.analog {
        if axis != 0 {
            out.push(axis as u8);
        }
    }
    Ok(())
}

fn read_sticks(mut bytes: &[u8]) -> io::Result<Sticks> {
    let word = u16::from_le_bytes(take(&mut bytes)?);
    let mut keys = [0; 7];
    for (i, key) in keys.iter_mut().enumerate() {
        *key = match (word >> (2 * i)) & 3 {
            0 => 0,
            1 => 1,
            2 => -1,
            _ => return Err(invalid()),
        };
    }
    let mut analog = [0; 2];
    for (i, axis) in analog.iter_mut().enumerate() {
        if word & (1 << (14 + i)) != 0 {
            *axis = take::<1>(&mut bytes)?[0] as i8;
            if matches!(*axis, 0 | i8::MIN) {
                return Err(invalid());
            }
        }
    }
    if !bytes.is_empty() {
        return Err(invalid());
    }
    let [pitch, yaw, roll, throttle, x, y, z] = keys;
    Ok(Sticks {
        pitch,
        yaw,
        roll,
        throttle,
        translation: [x, y, z],
        analog,
    })
}

pub(super) fn encode(out: &mut Vec<u8>, order: &Order) -> io::Result<()> {
    let Stamp {
        tick,
        lease,
        topology,
        round,
    } = order.seen;
    for n in [tick, lease, topology, round, order.sequence] {
        put_number(out, n);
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
        Input::Flight(Command::Sticks(sticks)) => write_sticks(out, *sticks)?,
        Input::Flight(cmd) => recording::write_input(out, cmd).map_err(io::Error::other)?,
    }
    Ok(())
}

pub(super) fn header(bytes: &mut &[u8]) -> io::Result<(Stamp, u64)> {
    let seen = Stamp {
        tick: number(bytes)?,
        lease: number(bytes)?,
        topology: number(bytes)?,
        round: number(bytes)?,
    };
    Ok((seen, number(bytes)?))
}

pub(super) fn decode(mut bytes: &[u8]) -> io::Result<Order> {
    let (seen, sequence) = header(&mut bytes)?;
    decode_action(seen, sequence, bytes)
}

pub(super) fn decode_direct(mut bytes: &[u8]) -> io::Result<Order> {
    let (seen, sequence) = header(&mut bytes)?;
    // Never parse programs or fleet operations from best-effort datagrams.
    if matches!(bytes.first(), Some(22 | 249..=254)) {
        return Err(invalid());
    }
    decode_action(seen, sequence, bytes)
}

fn decode_action(seen: Stamp, sequence: u64, bytes: &[u8]) -> io::Result<Order> {
    let index = |data: &[u8]| -> io::Result<usize> {
        let n = u64::from_le_bytes(data.try_into().map_err(|_| invalid())?);
        n.try_into().map_err(|_| invalid())
    };
    let input = match bytes {
        [248, data @ ..] => Input::Flight(Command::Sticks(read_sticks(data)?)),
        [20, ..] => return Err(invalid()), // Unpacked KMR sticks.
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
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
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
    fn write(self, out: &mut Vec<u8>) {
        out.push(CLOCK);
        put_number(out, self.tick);
        out.extend(self.digest.to_le_bytes());
        put_number(out, self.cursor);
        put_number(out, self.receipt.0);
        out.extend([u8::from(self.receipt.1), self.delay, self.rtt]);
        out.extend(self.probe.to_le_bytes());
    }

    // Append directly to the existing output buffer, once per peer per tick.
    pub fn frame(self, out: &mut Vec<u8>) {
        let start = out.len();
        out.push(0);
        self.write(out);
        out[start] = u8::try_from(out.len() - start - 1).expect("clock fits a short frame");
    }

    #[cfg(test)]
    pub fn encode(self) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.write(&mut bytes);
        bytes
    }

    pub fn decode(mut data: &[u8]) -> io::Result<Self> {
        let [CLOCK] = take(&mut data)? else {
            return Err(invalid());
        };
        let tick = number(&mut data)?;
        Self::read(tick, data)
    }

    pub fn read(tick: u64, mut data: &[u8]) -> io::Result<Self> {
        let digest = u32::from_le_bytes(take(&mut data)?);
        let cursor = number(&mut data)?;
        let sequence = number(&mut data)?;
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
fn t10_short_and_long_frame_lengths_are_exact_and_mix_on_one_stream() {
    let [lo, mid, hi, _] = (MAX_FRAME as u32).to_le_bytes();
    let max = [0, lo, mid, hi];
    let cases = [
        (1, &[1][..]),
        (255, &[255]),
        (256, &[0, 0, 1, 0]),
        (65_536, &[0, 0, 0, 1]),
        (MAX_FRAME, &max),
        (2, &[2]),
    ];
    let mut stream = Vec::new();
    for (i, &(size, prefix)) in cases.iter().enumerate() {
        let start = stream.len();
        frame(&mut stream, &vec![i as u8; size]);
        assert_eq!(stream.len() - start, prefix.len() + size);
        assert_eq!(&stream[start..start + prefix.len()], prefix);
    }
    let mut rest = stream.as_slice();
    for (i, &(size, _)) in cases.iter().enumerate() {
        let payload = next_frame(&mut rest).unwrap().unwrap();
        assert_eq!(payload.len(), size);
        assert!(payload.iter().all(|&byte| byte == i as u8));
    }
    assert!(rest.is_empty());
}

#[test]
fn t10_frame_reads_preserve_partial_data_and_reject_noncanonical_lengths() {
    for (size, prefix) in [(1, 1), (255, 1), (256, 4), (MAX_FRAME, 4)] {
        let mut bytes = Vec::new();
        frame(&mut bytes, &vec![0xa5; size]);
        for end in (0..prefix).chain([prefix, bytes.len() - 1]) {
            let input = &bytes[..end];
            let mut rest = input;
            assert_eq!(next_frame(&mut rest).unwrap(), None, "cut at {end}");
            assert_eq!(rest, input);
        }
    }
    for size in [0, 1, 255, MAX_FRAME + 1, 0xff_ffff] {
        let [lo, mid, hi, _] = (size as u32).to_le_bytes();
        let prefix = [0, lo, mid, hi];
        let mut rest = prefix.as_slice();
        assert_eq!(
            next_frame(&mut rest).unwrap_err().kind(),
            io::ErrorKind::InvalidData,
            "long length {size}"
        );
    }
}

#[test]
fn t10_interrupted_tcp_defers_progress_without_masking_closed_links() {
    use io::ErrorKind::*;
    for kind in [WouldBlock, Interrupted] {
        assert_eq!(poll_io(Err(kind.into())).unwrap(), None);
    }
    for kind in [BrokenPipe, ConnectionReset, TimedOut] {
        assert_eq!(poll_io(Err(kind.into())).unwrap_err().kind(), kind);
    }
    assert_eq!(poll_io(Ok(0)).unwrap(), Some(0));
    assert_eq!(poll_io(Ok(7)).unwrap(), Some(7));
}

#[test]
fn t10_packed_sticks_round_trip_every_digital_combination() {
    let seen = Stamp {
        tick: 128,
        lease: 16_384,
        topology: 1 << 45,
        round: u64::MAX - 1,
    };
    let sequence = u64::MAX;
    let mut bytes = Vec::new();
    for mut combination in 0..3_u16.pow(7) {
        let codes: [u16; 7] = std::array::from_fn(|_| {
            let code = combination % 3;
            combination /= 3;
            code
        });
        let [pitch, yaw, roll, throttle, x, y, z] = codes.map(|code| [0, 1, -1][code as usize]);
        let digital = codes
            .into_iter()
            .enumerate()
            .fold(0, |word, (axis, code)| word | (code << (2 * axis)));
        for analog in [[0, 0], [127, 0], [0, -127], [-1, 1]] {
            let sticks = Sticks {
                pitch,
                yaw,
                roll,
                throttle,
                translation: [x, y, z],
                analog,
            };
            bytes.clear();
            encode(
                &mut bytes,
                &Order {
                    seen,
                    sequence,
                    input: Input::Flight(Command::Sticks(sticks)),
                },
            )
            .unwrap();
            let mut action = bytes.as_slice();
            assert_eq!(header(&mut action).unwrap(), (seen, sequence));
            let flags = (((analog[0] != 0) as u16) << 14) | (((analog[1] != 0) as u16) << 15);
            let [lo, hi] = (digital | flags).to_le_bytes();
            assert_eq!(action[..3], [248, lo, hi]);
            assert!(
                action[3..].iter().copied().eq(analog
                    .into_iter()
                    .filter(|&value| value != 0)
                    .map(|value| value as u8))
            );
            for order in [decode(&bytes).unwrap(), decode_direct(&bytes).unwrap()] {
                assert_eq!((order.seen, order.sequence), (seen, sequence));
                assert!(matches!(order.input, Input::Flight(Command::Sticks(s)) if s == sticks));
            }
        }
    }
}

#[test]
fn t10_packed_sticks_reject_noncanonical_or_invalid_values() {
    let rejects = |action: &[u8]| {
        let mut bytes = vec![1, 2, 3, 4, 5]; // Five single-byte header counters.
        bytes.extend_from_slice(action);
        assert!(decode(&bytes).is_err(), "TCP accepted {action:?}");
        assert!(decode_direct(&bytes).is_err(), "UDP accepted {action:?}");
    };
    for axis in 0..7 {
        let [lo, hi] = (3_u16 << (2 * axis)).to_le_bytes();
        rejects(&[248, lo, hi]);
    }
    let valid = [248, 0, 0xc0, 1, 255];
    for n in 0..valid.len() {
        rejects(&valid[..n]);
    }
    for action in [
        &[248, 0, 0x40][..],
        &[248, 0, 0x80],
        &[248, 0, 0x40, 0],
        &[248, 0, 0x80, 0],
        &[248, 0, 0x40, 0x80],
        &[248, 0, 0x80, 0x80],
        &[248, 0, 0, 1],
        &[248, 0, 0xc0, 1, 255, 1],
        &[20, 0, 0, 0, 0, 0, 0, 0, 0, 0], // Valid legacy KMR sticks.
    ] {
        rejects(action);
    }
    for sticks in [
        Sticks {
            pitch: 2,
            ..Sticks::default()
        },
        Sticks {
            translation: [0, -2, 0],
            ..Sticks::default()
        },
        Sticks {
            analog: [i8::MIN, 0],
            ..Sticks::default()
        },
        Sticks {
            analog: [0, i8::MIN],
            ..Sticks::default()
        },
    ] {
        let order = Order {
            seen: Stamp::default(),
            sequence: 1,
            input: Input::Flight(Command::Sticks(sticks)),
        };
        assert!(
            encode(&mut Vec::new(), &order).is_err(),
            "encoded {sticks:?}"
        );
    }
}

#[test]
fn t10_counters_are_canonical_bounded_and_independent() {
    for n in [
        0,
        1,
        127,
        128,
        16383,
        16384,
        u32::MAX as u64,
        1 << 63,
        u64::MAX,
    ] {
        let mut bytes = Vec::new();
        put_number(&mut bytes, n);
        assert_eq!(
            bytes.len(),
            (64 - n.leading_zeros()).max(1).div_ceil(7) as usize
        );
        for i in 0..bytes.len() {
            assert!(number(&mut &bytes[..i]).is_err());
        }
        bytes.push(42);
        let mut data = bytes.as_slice();
        assert_eq!(number(&mut data).unwrap(), n);
        assert_eq!(data, [42]);
    }
    for malformed in [&[0x80, 0][..], &[0xff, 0], &[0xff; 11], &[0x80; 10]] {
        assert!(number(&mut &malformed[..]).is_err());
    }
    let mut overflow = [0xff; 10];
    overflow[9] = 2;
    assert!(number(&mut overflow.as_slice()).is_err());
}

#[test]
fn t10_clock_round_trips_full_width_counters_and_checks_the_tail() {
    for clock in [
        Clock::default(),
        Clock {
            tick: u64::MAX,
            digest: 0xfedcba98,
            cursor: 1 << 63,
            receipt: (1 << 48, true),
            delay: timing::MAX_DELAY,
            rtt: 2 * timing::MAX_DELAY,
            probe: u64::MAX,
        },
    ] {
        let mut bytes = clock.encode();
        assert_eq!(Clock::decode(&bytes).unwrap(), clock);
        for n in 0..bytes.len() {
            assert!(Clock::decode(&bytes[..n]).is_err());
        }
        for i in 9..=11 {
            let mut bad = bytes.clone();
            bad[bytes.len() - i] = 255;
            assert!(Clock::decode(&bad).is_err());
        }
        bytes.push(0);
        assert!(Clock::decode(&bytes).is_err());
    }
}

#[test]
#[ignore = "opens a loopback TCP socket"]
fn t10_stalled_journal_does_not_accumulate_stale_clocks() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (peer, _) = listener.accept().unwrap();
    let mut link = Link::new(socket).unwrap();
    let mut log = Vec::new();
    frame(&mut log, b"first");
    let pulse = |tick| Clock {
        tick,
        ..Clock::default()
    };
    let mut cursor = 0;
    // The initial welcome remains coalesced with the first journal chunk
    // so joining still delivers a verified clock on the accepting poll.
    link.queue(b"welcome").unwrap();
    assert!(link.try_preview(b"control").unwrap());
    let would_fill = vec![0; CHUNK - link.outgoing.len() - 4];
    assert!(!link.try_preview(&would_fill).unwrap());
    link.stage_journal(&log, &mut cursor, pulse(1)).unwrap();
    let pending = link.outgoing.clone();
    let mut expected = Vec::new();
    frame(&mut expected, b"welcome");
    frame(&mut expected, b"control");
    expected.extend_from_slice(&log);
    frame(&mut expected, &pulse(1).encode());
    assert_eq!(pending, expected);
    let initial_cursor = log.len();
    assert_eq!(cursor, initial_cursor);

    // Model WouldBlock before the first byte, leaving sent at zero and
    // the exact framed journal/clock queued for a retry.
    for _ in 0..64 {
        link.stage_journal(&log, &mut cursor, pulse(2)).unwrap();
        assert_eq!(link.outgoing, pending);
    }
    frame(&mut log, b"second");
    link.stage_journal(&log, &mut cursor, pulse(3)).unwrap();
    assert_eq!(link.outgoing, pending);
    assert_eq!(cursor, initial_cursor);

    // Also exercise a partially sent prefix: the queued bytes and
    // cursor cannot change until the remainder is sent.
    link.socket.write_all(&pending[..1]).unwrap();
    link.sent = 1;
    link.stage_journal(&log, &mut cursor, pulse(33)).unwrap();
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
    link.journal(&log, &mut cursor, pulse(4)).unwrap();
    assert_eq!(cursor, log.len());
    let mut expected = log[previous..].to_vec();
    frame(&mut expected, &pulse(4).encode());
    let mut received = vec![0; expected.len()];
    peer.read_exact(&mut received).unwrap();
    assert_eq!(received, expected);
}

#[test]
#[ignore = "opens a loopback TCP socket"]
fn t10_journal_splits_mixed_frames_at_a_complete_boundary() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let mut sender = Link::new(socket).unwrap();
    let mut receiver = Link::new(listener.accept().unwrap().0).unwrap();
    let large = vec![0xa5; CHUNK - 7];
    let long = [0x5a; 256];
    let payloads = [b"a".as_slice(), &large, b"b", &long];
    let mut log = Vec::new();
    for data in payloads {
        frame(&mut log, data);
    }
    // The second short frame would exceed CHUNK by one byte.
    let split = CHUNK - 1;
    let pulse = Clock {
        tick: 42,
        ..Clock::default()
    };
    let mut scratch = receive_buffer();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut drain = |sender: &mut Link, expected: &[&[u8]]| {
        for &payload in expected {
            loop {
                let now = Instant::now();
                assert!(now < deadline);
                sender.flush().unwrap();
                receiver.receive(now, &mut scratch).unwrap();
                if let Some(next) = receiver.next().unwrap() {
                    assert_eq!(next, payload);
                    break;
                }
                std::thread::yield_now();
            }
        }
        assert!(sender.outgoing.is_empty());
        assert!(receiver.next().unwrap().is_none());
    };

    let mut cursor = 0;
    sender.stage_journal(&log, &mut cursor, pulse).unwrap();
    assert_eq!(cursor, split);
    assert_eq!(sender.outgoing, log[..split]);
    drain(&mut sender, &payloads[..2]);

    sender.stage_journal(&log, &mut cursor, pulse).unwrap();
    assert_eq!(cursor, log.len());
    drain(&mut sender, &[payloads[2], payloads[3], &pulse.encode()]);
}

#[test]
#[ignore = "opens a loopback TCP socket"]
fn t10_live_previews_flush_at_chunk_boundaries_and_stay_in_order() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let mut sender = Link::new(socket).unwrap();
    let mut receiver = Link::new(listener.accept().unwrap().0).unwrap();
    let large = vec![0xA5; CHUNK];
    let previews = [b"turn".as_slice(), b"burn", &large, b"cut"];
    sender.queue_preview(previews[0]).unwrap();
    sender.queue_preview(previews[1]).unwrap();
    assert_eq!(sender.writes, 0);
    sender.queue_preview(previews[2]).unwrap();
    assert_eq!(sender.writes, 1);
    sender.queue_preview(previews[3]).unwrap();

    let mut scratch = receive_buffer();
    let start = Instant::now();
    let mut read = 0;
    while read < previews.len() {
        assert!(start.elapsed() < Duration::from_secs(3));
        sender.flush().unwrap();
        receiver.receive(Instant::now(), &mut scratch).unwrap();
        while let Some(frame) = receiver.next().unwrap() {
            assert_eq!(frame, previews[read]);
            read += 1;
        }
        std::thread::yield_now();
    }
    assert!(sender.outgoing.is_empty());
}

#[test]
#[ignore = "opens a loopback TCP socket"]
fn t10_control_queue_reclaims_the_sent_journal_prefix() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (_peer, _) = listener.accept().unwrap();
    let mut link = Link::new(socket).unwrap();
    let mut log = Vec::new();
    frame(&mut log, &vec![0xA5; MAX_FRAME]);
    let mut cursor = 0;
    let pulse = Clock {
        probe: 0x0102_0304_0506_0708,
        ..Clock::default()
    };
    link.stage_journal(&log, &mut cursor, pulse).unwrap();
    let staged = cursor;

    // The socket has sent all but the last three bytes of the clock.
    link.sent = link.outgoing.len() - 3;
    let control = vec![0x5A; CHUNK - 12];
    assert!(link.outgoing.len() + control.len() > MAX_FRAME + CHUNK);
    let mut pending = link.outgoing[link.sent..].to_vec();
    frame(&mut pending, &control);
    link.queue(&control).unwrap();
    assert_eq!(link.sent, 0);
    assert_eq!(link.outgoing, pending);
    assert!(link.journal_pending);

    // Resetting sent makes this buffer eligible for another chunk by size.
    // The old journal still owns the buffer until its suffix has been sent.
    assert!(pending.len() < CHUNK);
    frame(&mut log, b"next journal entry");
    link.stage_journal(&log, &mut cursor, pulse).unwrap();
    assert_eq!(cursor, staged);
    assert_eq!(link.outgoing, pending);

    link.queue(b"another control").unwrap();
    frame(&mut pending, b"another control");
    assert!(pending.len() > CHUNK);
    let error = link.queue(&vec![0x6B; MAX_FRAME]).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);
    assert_eq!(link.outgoing, pending);
    assert_eq!(link.sent, 0);
    assert!(link.journal_pending);

    // Once the socket is almost drained, a checkpoint hint fits again.
    link.sent = pending.len() - 1;
    assert!(link.try_preview(b"pending burn").unwrap());
    frame(&mut pending, b"pending burn");
    assert_eq!(link.outgoing, pending);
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
    frame(&mut frame_bytes, &[0xA5; 256]);
    frame(&mut frame_bytes, b"next");
    peer.write_all(&frame_bytes[..2]).unwrap();
    pump(&mut link, &mut scratch, 2);
    assert_eq!(link.next().unwrap(), None);
    peer.write_all(&frame_bytes[2..15]).unwrap();
    pump(&mut link, &mut scratch, 15);
    assert_eq!(link.next().unwrap(), None);
    peer.write_all(&frame_bytes[15..]).unwrap();
    pump(&mut link, &mut scratch, frame_bytes.len());
    assert_eq!(link.next().unwrap(), Some(&[0xA5; 256][..]));
    assert_eq!(link.next().unwrap(), Some(&b"next"[..]));
    assert_eq!(link.next().unwrap(), None);
    // A poll with no bytes must not append stale data. The next invalid
    // length still fails with the same error, without allocating it.
    link.receive(Instant::now(), &mut scratch).unwrap();
    assert!(link.incoming.is_empty());
    assert_eq!(link.next().unwrap(), None);
    peer.write_all(&(((MAX_FRAME + 1) as u32) << 8).to_le_bytes())
        .unwrap();
    pump(&mut link, &mut scratch, 4);
    assert_eq!(link.next().unwrap_err().kind(), io::ErrorKind::InvalidData);
}
