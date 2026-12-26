//! Control messages identify the checkpoint boundary. The second TCP stream
//! carries independently compressed chunks while the journal continues.
use super::*;
use std::{
    hash::{DefaultHasher, Hasher},
    io::{Read, Write},
    sync::{Arc, OnceLock},
};

#[path = "bulk_chunks.rs"]
mod chunks;
use chunks::CHUNK;

const BLOCK: usize = 4096;
const MAX_MANIFEST: usize = checkpoint::MAX_BYTES.div_ceil(BLOCK) * 4;
const IO_BUDGET: usize = 1024 * 1024;
// Retain one length per marker when the control socket outpaces bulk.
// Even 256 undrained replacements take only 2 KiB on a 64-bit host.
const MAX_MARKERS: usize = 256;
const TIMEOUT: Duration = Duration::from_secs(5);

fn block_hash(block: &[u8]) -> [u8; 4] {
    // Keep this independent of the checkpoint CRC. Hashing the last block
    // with the same CRC would mask edits covered by its own trailing CRC.
    let mut hash = DefaultHasher::new();
    hash.write(block);
    (hash.finish() as u32).to_le_bytes()
}

// Both ends count the ordered SNAPSHOT markers on this connection.
// An earlier request is already covered by a more recent marker, even
// if its payload has finished writing by the time the request arrives.
pub(super) fn request(checkpoints: u64, bytes: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(11 + (bytes.len().div_ceil(BLOCK) * 4).min(MAX_MANIFEST));
    frame.push(REPAIR);
    wire::put_number(&mut frame, checkpoints);
    if bytes.len() > checkpoint::MAX_BYTES {
        return frame;
    }
    for block in bytes.chunks(BLOCK) {
        frame.extend(block_hash(block));
    }
    frame
}

pub(super) fn requested_blocks(checkpoints: u64, mut data: &[u8]) -> io::Result<Option<&[u8]>> {
    let seen = wire::number(&mut data)?;
    if seen > checkpoints || !valid_manifest(data) {
        return Err(invalid());
    }
    Ok((seen == checkpoints).then_some(data))
}

fn mask_size(size: usize) -> usize {
    size.div_ceil(BLOCK * 8)
}

fn valid_manifest(hashes: &[u8]) -> bool {
    hashes.len() <= MAX_MANIFEST && hashes.len().is_multiple_of(4)
}

/// A shorter decoded payload starts with one bit per destination block, low bit
/// first. Set bits carry replacement bytes in ascending block order.
fn patch(bytes: &[u8], hashes: &[u8]) -> io::Result<Option<Vec<u8>>> {
    if !valid_manifest(hashes) {
        return Err(invalid());
    }
    if hashes.is_empty() {
        return Ok(None);
    }
    let mut mask = vec![0u8; mask_size(bytes.len())];
    let mut changed = 0;
    let mut known = hashes.chunks_exact(4);
    for (index, block) in bytes.chunks(BLOCK).enumerate() {
        if known.next().is_none_or(|hash| hash != block_hash(block)) {
            mask[index / 8] |= 1 << (index % 8);
            changed += block.len();
        }
    }
    if mask.len() + changed >= bytes.len() {
        return Ok(None);
    }
    let mut payload = Vec::with_capacity(mask.len() + changed);
    payload.extend_from_slice(&mask);
    for (index, block) in bytes.chunks(BLOCK).enumerate() {
        if mask[index / 8] & (1 << (index % 8)) != 0 {
            payload.extend_from_slice(block);
        }
    }
    Ok(Some(payload))
}

fn unpack(mut base: Vec<u8>, size: usize, payload: &[u8]) -> io::Result<Vec<u8>> {
    let (mask, mut changes) = payload
        .split_at_checked(mask_size(size))
        .ok_or_else(invalid)?;
    let used = size.div_ceil(BLOCK) % 8;
    if used != 0 && mask[mask.len() - 1] >> used != 0 {
        return Err(invalid());
    }
    // New blocks must arrive in full. Never fill missing base bytes with
    // zeros or allocate the declared result on the strength of a mask alone.
    let available = base.len();
    if available > checkpoint::MAX_BYTES || size > available + changes.len() {
        return Err(invalid());
    }
    base.resize(size, 0);
    for (index, block) in base.chunks_mut(BLOCK).enumerate() {
        if mask[index / 8] & (1 << (index % 8)) != 0 {
            let (bytes, rest) = changes.split_at_checked(block.len()).ok_or_else(invalid)?;
            block.copy_from_slice(bytes);
            changes = rest;
        } else if index * BLOCK + block.len() > available {
            return Err(invalid());
        }
    }
    if !changes.is_empty() {
        return Err(invalid());
    }
    Ok(base)
}

fn complete(done: bool, last: Instant, now: Instant) -> io::Result<bool> {
    if !done && now.saturating_duration_since(last) >= TIMEOUT {
        return Err(io::ErrorKind::TimedOut.into());
    }
    Ok(done)
}

// Clone only the references when several peers need the same checkpoint.
// Each upload drops its reference as soon as it writes a chunk. A slow
// peer can keep earlier chunks alive, but never needs a second encoding.
#[derive(Clone)]
struct Payload {
    raw: Arc<Vec<u8>>,
    packets: VecDeque<Arc<OnceLock<Vec<u8>>>>,
}

impl Payload {
    fn new(raw: Vec<u8>) -> Self {
        Self {
            packets: raw.chunks(CHUNK).map(|_| Arc::default()).collect(),
            raw: Arc::new(raw),
        }
    }

    fn packet(&self) -> Option<&[u8]> {
        let front = self.packets.front()?;
        Some(front.get_or_init(|| {
            let index = self.raw.len().div_ceil(CHUNK) - self.packets.len();
            let start = index * CHUNK;
            chunks::pack(&self.raw[start..self.raw.len().min(start + CHUNK)])
        }))
    }
}

/// One publication can serve several new or recovering guests. Keep
/// the boundary and the bytes together, even while the host advances.
pub(super) struct Snapshot {
    image: Payload,
    digest: u32,
    tick: u64,
    cursor: u64,
}

impl Snapshot {
    pub fn capture(game: &Session, cursor: u64) -> io::Result<Self> {
        let (bytes, digest) = checkpoint::encode_with_digest(game)?;
        Ok(Self {
            image: Payload::new(bytes),
            digest,
            tick: game.tick(),
            cursor,
        })
    }

    pub fn fingerprint(&self) -> (u32, usize) {
        (self.digest, self.image.raw.len())
    }

    fn payload(&self, hashes: &[u8]) -> io::Result<Payload> {
        Ok(patch(&self.image.raw, hashes)?.map_or_else(|| self.image.clone(), Payload::new))
    }

    pub fn upload(&self, link: &mut Link, hashes: &[u8], now: Instant) -> io::Result<Upload> {
        let payload = self.payload(hashes)?;
        let mut marker = vec![SNAPSHOT];
        marker.extend(self.tick.to_le_bytes());
        marker.extend(self.cursor.to_le_bytes());
        marker.extend((self.image.raw.len() as u32).to_le_bytes());
        marker.extend((payload.raw.len() as u32).to_le_bytes());
        link.queue(&marker)?;
        Ok(Upload {
            payload,
            sent: 0,
            last: now,
        })
    }
}

pub(super) struct Upload {
    payload: Payload,
    sent: usize,
    last: Instant,
}

impl Upload {
    #[cfg(test)]
    pub fn shares_image(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.payload.raw, &other.payload.raw)
            && self
                .payload
                .packets
                .back()
                .zip(other.payload.packets.back())
                .is_some_and(|(a, b)| Arc::ptr_eq(a, b))
    }

    pub fn poll(&mut self, socket: &mut TcpStream, now: Instant) -> io::Result<bool> {
        let Some(packet) = self.payload.packet() else {
            return Ok(true);
        };
        while self.sent < packet.len() {
            match wire::poll_io(socket.write(&packet[self.sent..]))? {
                Some(0) => return Err(io::ErrorKind::WriteZero.into()),
                Some(n) => {
                    self.sent += n;
                    self.last = now;
                }
                None => break,
            }
        }
        if self.sent == packet.len() {
            self.payload.packets.pop_front();
            self.sent = 0;
        }
        complete(self.payload.packets.is_empty(), self.last, now)
    }
}

pub(super) struct Download {
    pub tick: u64,
    pub cursor: u64,
    size: usize,
    payload: usize,
    // Remaining decoded lengths, oldest first. Only the final payload
    // is wanted. Earlier tails still have to respect their own bounds.
    pending: VecDeque<usize>,
    packet: Vec<u8>,
    bytes: io::Result<Vec<u8>>,
    last: Instant,
}

impl Download {
    pub fn is_patch(&self) -> bool {
        self.payload < self.size
    }

    pub fn start(mut marker: &[u8], now: Instant) -> io::Result<Self> {
        let tick = u64::from_le_bytes(take(&mut marker)?);
        let cursor = u64::from_le_bytes(take(&mut marker)?);
        let size = u32::from_le_bytes(take(&mut marker)?) as usize;
        let payload = u32::from_le_bytes(take(&mut marker)?) as usize;
        if !marker.is_empty()
            || !(1..=checkpoint::MAX_BYTES).contains(&size)
            || !(mask_size(size)..=size).contains(&payload)
        {
            return Err(invalid());
        }
        Ok(Self {
            tick,
            cursor,
            size,
            payload,
            pending: VecDeque::from([payload]),
            packet: Vec::new(),
            bytes: Ok(Vec::new()),
            last: now,
        })
    }

    /// A new marker can overtake the previous payload on the other
    /// connection. Retain just the partial packet and the length of each
    /// unread payload. Markers alone are no progress.
    pub fn supersede(&mut self, previous: Self) -> io::Result<()> {
        if self.tick < previous.tick
            || self.cursor < previous.cursor
            || previous.pending.len() >= MAX_MARKERS
        {
            return Err(invalid());
        }
        self.pending = previous.pending;
        self.pending.push_back(self.payload);
        self.packet = previous.packet;
        self.last = previous.last;
        Ok(())
    }

    pub fn poll(
        &mut self,
        socket: &mut TcpStream,
        scratch: &mut wire::ReceiveBuffer,
        now: Instant,
    ) -> io::Result<bool> {
        // Handle at most one chunk per poll, even when it compresses
        // to a few bytes. A discard consumes the same opportunity.
        while let Some(&unread) = self.pending.front() {
            let limit = CHUNK.min(unread);
            let remaining = chunks::remaining(&self.packet, limit)?;
            if remaining == 0 {
                if self.pending.len() == 1
                    && let Ok(bytes) = &mut self.bytes
                    && let Err(error) = chunks::append(bytes, &self.packet[4..], limit)
                {
                    if !self.is_patch() || error.kind() != io::ErrorKind::InvalidData {
                        return Err(error);
                    }
                    // The packet was framed correctly. Drain the rest of
                    // this bad patch so finish can trigger a full retry.
                    self.bytes = Err(error);
                }
                if unread == limit {
                    self.pending.pop_front();
                } else {
                    self.pending[0] -= limit;
                }
                self.packet.clear();
                break;
            }
            let limit = scratch.len().min(remaining);
            match wire::poll_io(socket.read(&mut scratch[..limit]))? {
                Some(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Some(n) => {
                    self.packet.extend_from_slice(&scratch[..n]);
                    scratch[..n].fill(0);
                    self.last = now;
                }
                None => break,
            }
        }
        complete(self.pending.is_empty(), self.last, now)
    }

    pub fn finish(self, base: Vec<u8>) -> io::Result<Session> {
        let patch = self.is_patch();
        let payload = self.bytes?;
        if payload.len() != self.payload {
            return Err(invalid());
        }
        let bytes = if patch {
            unpack(base, self.size, &payload)?
        } else {
            payload
        };
        let session = checkpoint::decode(&bytes)?;
        if session.tick() != self.tick {
            return Err(invalid());
        }
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(bytes: &[u8]) -> Vec<u8> {
        let request = request(1, bytes);
        requested_blocks(1, &request[1..])
            .unwrap()
            .unwrap()
            .to_vec()
    }

    #[test]
    fn t10_repairs_name_the_last_observed_marker_on_this_connection() {
        for count in [0, 1, 127, 128, 65536, u64::MAX - 1] {
            let frame = request(count, &[]);
            assert_eq!(frame[0], REPAIR);
            assert_eq!(requested_blocks(count, &frame[1..]).unwrap(), Some(&[][..]));
            assert!(requested_blocks(count + 1, &frame[1..]).unwrap().is_none());
            if count > 0 {
                assert!(requested_blocks(count - 1, &frame[1..]).is_err());
            }
        }
        let request = request(300, &[9; BLOCK + 7]);
        assert!(requested_blocks(300, &request[1..2]).is_err());
        assert!(requested_blocks(300, &request[1..request.len() - 1]).is_err());
        assert_eq!(
            requested_blocks(300, &request[1..]).unwrap().unwrap().len(),
            8
        );
        assert!(requested_blocks(301, &request[1..]).unwrap().is_none());
    }

    fn marker(tick: u64, size: usize, payload: usize) -> Vec<u8> {
        let mut bytes = tick.to_le_bytes().to_vec();
        bytes.extend(42u64.to_le_bytes());
        bytes.extend((size as u32).to_le_bytes());
        bytes.extend((payload as u32).to_le_bytes());
        bytes
    }

    #[test]
    fn t10_bulk_manifest_replaces_scattered_blocks_and_a_partial_tail() {
        let base = vec![41; BLOCK * 9 + 31];
        let hashes = manifest(&base);
        assert_eq!(hashes.len(), 40);
        let mut current = base[..BLOCK * 9 + 7].to_vec();
        current[BLOCK + 3] ^= 1;
        current[8 * BLOCK + 1] ^= 1;
        let delta = patch(&current, &hashes).unwrap().unwrap();
        assert_eq!(&delta[..2], &[0b10, 0b11]);
        assert_eq!(delta.len(), 2 + 2 * BLOCK + 7);
        assert_eq!(
            unpack(base.clone(), current.len(), &delta).unwrap(),
            current
        );
        let reverse = patch(&base, &manifest(&current)).unwrap().unwrap();
        assert_eq!(unpack(current.clone(), base.len(), &reverse).unwrap(), base);
        let short = &base[..BLOCK];
        let growth = patch(&current, &manifest(short)).unwrap().unwrap();
        assert_eq!(
            unpack(short.to_vec(), current.len(), &growth).unwrap(),
            current
        );
        assert!(patch(&current, &[]).unwrap().is_none());
        let replaced = vec![23; current.len()];
        assert!(patch(&replaced, &hashes).unwrap().is_none());
        assert!(patch(&current, &hashes[1..]).is_err());
    }

    #[test]
    fn t10_bulk_uses_each_pilots_own_manifest_on_a_shared_boundary() {
        let session = Session::new(&Craft::docking_trainer(), Site::Orbit).unwrap();
        let image = Snapshot::capture(&session, 1).unwrap();
        let full = image.payload(&[]).unwrap().raw;
        let mut first = full.as_ref().clone();
        let mut second = first.clone();
        first[0] ^= 1;
        second[BLOCK] ^= 1;
        let a = image.payload(&manifest(&first)).unwrap().raw;
        let b = image.payload(&manifest(&second)).unwrap().raw;
        assert_ne!(a[0], b[0]);
        assert!(unpack(first, full.len(), &a).unwrap() == *full);
        assert!(unpack(second, full.len(), &b).unwrap() == *full);
        let mut different = full.as_ref().clone();
        for block in different.chunks_mut(BLOCK) {
            block[0] ^= 1;
        }
        let replaced = image.payload(&manifest(&different)).unwrap().raw;
        assert!(Arc::ptr_eq(&full, &replaced));
        assert!(checkpoint::encode(&session).unwrap() == *full);
    }

    #[test]
    fn t10_bulk_rejects_truncated_or_inconsistent_patches() {
        let base = vec![8; BLOCK * 2 + 17];
        let mut current = base.clone();
        current[0] = 9;
        let size = current.len();
        let mut patch = patch(&current, &manifest(&base)).unwrap().unwrap();
        assert!(unpack(base.clone(), size, &[]).is_err());
        assert!(unpack(base.clone(), size, &patch[..patch.len() - 1]).is_err());
        assert!(unpack(base[..size - 1].to_vec(), size, &patch).is_err());
        patch[0] |= 0x80;
        assert!(unpack(base.clone(), size, &patch).is_err());
        patch[0] &= 0x7f;
        patch.push(0);
        assert!(unpack(base, size, &patch).is_err());
    }

    #[test]
    fn t10_bulk_finish_validates_marker_tick_and_reconstructed_checkpoint() {
        let original = Session::new(&Craft::default(), Site::Apron).unwrap();
        let bytes = checkpoint::encode(&original).unwrap();
        let patch = patch(&bytes, &manifest(&bytes)).unwrap().unwrap();
        assert_eq!(patch.len(), mask_size(bytes.len()));
        let now = Instant::now();
        let header = marker(original.tick(), bytes.len(), patch.len());
        for n in 0..header.len() {
            assert!(Download::start(&header[..n], now).is_err());
        }
        assert!(Download::start(&marker(0, checkpoint::MAX_BYTES + 1, 0), now).is_err());
        assert!(Download::start(&marker(0, 8192, 8193), now).is_err());
        assert!(Download::start(&marker(0, 9 * BLOCK, 1), now).is_err());
        let mut transfer = Download::start(&header, now).unwrap();
        assert_eq!(transfer.cursor, 42);
        transfer.bytes = Ok(patch);
        let restored = transfer.finish(bytes.clone()).unwrap();
        assert_eq!(checkpoint::digest(&original), checkpoint::digest(&restored));

        let mut full =
            Download::start(&marker(original.tick() + 1, bytes.len(), bytes.len()), now).unwrap();
        full.bytes = Ok(bytes.clone());
        assert!(full.finish(Vec::new()).is_err());
        let mut stale = Download::start(&header, now).unwrap();
        stale.bytes = Ok(vec![0; stale.payload]);
        let mut damaged = bytes;
        damaged[0] ^= 1;
        assert!(stale.finish(damaged).is_err());
    }

    #[test]
    fn t10_bulk_replacements_keep_only_unread_chunks_and_never_regress() {
        let now = Instant::now();
        let previous = || {
            let mut partial = Download::start(&marker(5, 8192, 4097), now).unwrap();
            partial.packet = chunks::pack(&[9; 4097])[..5].to_vec();
            partial
        };
        for mut bad in [
            Download::start(&marker(4, 512, 512), now).unwrap(),
            Download {
                cursor: 41,
                ..Download::start(&marker(6, 512, 512), now).unwrap()
            },
        ] {
            assert!(bad.supersede(previous()).is_err());
        }
        let mut next = Download::start(&marker(6, 512, 512), now).unwrap();
        next.supersede(previous()).unwrap();
        assert_eq!(next.pending, [4097, 512]);
        assert_eq!(next.packet, previous().packet);
        let mut last = Download::start(&marker(7, 8192, 4097), now + TIMEOUT).unwrap();
        last.supersede(next).unwrap();
        assert_eq!(last.pending, [4097, 512, 4097]);
        assert_eq!(last.packet, previous().packet);
        assert!(last.bytes.unwrap().is_empty());
        assert_eq!(last.last, now);
    }

    #[test]
    fn t10_bulk_markers_cannot_grow_the_queue_without_bound() {
        let now = Instant::now();
        let fresh = || Download::start(&marker(0, 512, 512), now).unwrap();
        let mut down = fresh();
        for _ in 1..MAX_MARKERS {
            let mut next = fresh();
            next.supersede(down).unwrap();
            down = next;
        }
        assert_eq!(down.pending.len(), MAX_MARKERS);
        assert!(fresh().supersede(down).is_err());
    }

    #[test]
    fn t10_bulk_shares_encoded_chunks_until_the_slowest_peer_writes_them() {
        let mut fast = Payload::new(vec![0x5a; CHUNK + 31]);
        let mut slow = fast.clone();
        assert!(fast.packets.iter().all(|p| p.get().is_none()));
        let sent = Arc::downgrade(&fast.packets[0]);
        assert!(std::ptr::eq(fast.packet().unwrap(), slow.packet().unwrap()));
        assert!(fast.packets[1].get().is_none());
        fast.packets.pop_front();
        assert_eq!(fast.packet().unwrap(), chunks::pack(&[0x5a; 31]));
        assert!(sent.upgrade().is_some());
        slow.packets.pop_front();
        assert!(sent.upgrade().is_none());
        assert!(std::ptr::eq(fast.packet().unwrap(), slow.packet().unwrap()));
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_bulk_repeated_replacements_preserve_a_partial_tail_and_its_deadline() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut server = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut client = listener.accept().unwrap().0;
        server.set_nodelay(true).unwrap();
        client.set_nonblocking(true).unwrap();
        let mut scratch = wire::receive_buffer();
        let start = Instant::now();
        let mut old = Download::start(&marker(1, CHUNK + 1, CHUNK + 1), start).unwrap();
        server.write_all(&chunks::pack(&vec![9; CHUNK])).unwrap();
        let tail = chunks::pack(b"x");
        server.write_all(&tail[..2]).unwrap();
        while old.pending != [1] || old.packet.len() != 2 {
            assert!(start.elapsed() < Duration::from_secs(3));
            assert!(!old.poll(&mut client, &mut scratch, start).unwrap());
            std::thread::yield_now();
        }
        let mut next = Download::start(&marker(2, 12, 12), start + TIMEOUT / 2).unwrap();
        next.supersede(old).unwrap();
        let just_before = start + TIMEOUT - Duration::from_nanos(1);
        let mut last = Download::start(&marker(3, 2, 2), just_before).unwrap();
        last.supersede(next).unwrap();
        assert_eq!(last.pending, [1, 12, 2]);
        assert!(!last.poll(&mut client, &mut scratch, just_before).unwrap());
        assert_eq!(last.last, start);
        server.write_all(&tail[2..]).unwrap();
        server.write_all(&chunks::pack(&[0; 12])).unwrap();
        server.write_all(&chunks::pack(b"ok")).unwrap();
        server.write_all(&[71]).unwrap();
        for left in [2, 1, 0] {
            while last.pending.len() > left {
                assert!(start.elapsed() < Duration::from_secs(3));
                let done = last.poll(&mut client, &mut scratch, just_before).unwrap();
                assert_eq!(done, last.pending.is_empty());
                std::thread::yield_now();
            }
            assert_eq!(last.pending.len(), left);
            if left != 0 {
                assert!(last.bytes.as_ref().unwrap().is_empty());
            }
        }
        assert_eq!(last.bytes.unwrap(), b"ok");
        client.set_nonblocking(false).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut byte = [0];
        client.read_exact(&mut byte).unwrap();
        assert_eq!(byte, [71]);
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_superseding_a_partial_checkpoint_header_skips_just_its_body() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut server = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut client = listener.accept().unwrap().0;
        client.set_nonblocking(true).unwrap();
        server.set_nodelay(true).unwrap();
        let mut scratch = wire::receive_buffer();
        let start = Instant::now();
        let old = chunks::pack(&[0; 8192]);
        let replacement = chunks::pack(b"next");
        let poll =
            |down: &mut Download, client: &mut TcpStream, scratch: &mut wire::ReceiveBuffer| {
                assert!(start.elapsed() < Duration::from_secs(3));
                down.poll(client, scratch, Instant::now()).unwrap()
            };
        for split in [1, 2, 3, 4, 5, old.len() - 1] {
            let mut previous = Download::start(&marker(4, 8192, 8192), start).unwrap();
            server.write_all(&old[..split]).unwrap();
            while previous.packet.len() < split {
                assert!(!poll(&mut previous, &mut client, &mut scratch));
                std::thread::yield_now();
            }
            let mut next = Download::start(&marker(5, 4, 4), start).unwrap();
            next.supersede(previous).unwrap();
            server.write_all(&old[split..]).unwrap();
            server.write_all(&replacement).unwrap();
            while !poll(&mut next, &mut client, &mut scratch) {
                std::thread::yield_now();
            }
            assert_eq!(next.bytes.unwrap(), b"next");
        }

        // The remaining payload is only four bytes. Reject this length
        // before waiting for any body or reserving the advertised size.
        let mut bad = Download::start(&marker(7, 1024, 1024), start).unwrap();
        bad.supersede(Download::start(&marker(6, 4, 4), start).unwrap())
            .unwrap();
        server.write_all(&5u32.to_le_bytes()).unwrap();
        loop {
            assert!(start.elapsed() < Duration::from_secs(3));
            match bad.poll(&mut client, &mut scratch, Instant::now()) {
                Ok(false) => std::thread::yield_now(),
                Err(e) => {
                    assert_eq!(e.kind(), io::ErrorKind::InvalidData);
                    assert!(bad.bytes.unwrap().is_empty());
                    break;
                }
                Ok(true) => panic!("accepted an oversized last packet"),
            }
        }
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_bulk_polls_bound_work_and_spare_the_next_transfer() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut server = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut client, _) = listener.accept().unwrap();
        server.set_nonblocking(true).unwrap();
        client.set_nonblocking(true).unwrap();
        let size = IO_BUDGET + 123;
        let mut scratch = wire::receive_buffer();
        let start = Instant::now();
        let header = marker(0, size, size);
        let mut stalled = Download::start(&header, start).unwrap();
        for offset in [TIMEOUT / 2, TIMEOUT] {
            let mut next = Download::start(&header, start + offset).unwrap();
            next.supersede(stalled).unwrap();
            stalled = next;
        }
        let error = stalled
            .poll(&mut client, &mut scratch, start + TIMEOUT)
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        let mut down = Download::start(&header, start).unwrap();
        let mut previous = Download::start(&header, start).unwrap();
        let mut stale = Upload {
            payload: Payload::new(vec![17; size]),
            sent: 17,
            last: start,
        };
        previous
            .packet
            .extend_from_slice(&stale.payload.packet().unwrap()[..stale.sent]);
        down.supersede(previous).unwrap();
        assert_eq!(down.pending, [size, size]);
        let mut up = Upload {
            payload: Payload::new(vec![95; size]),
            sent: 0,
            last: start,
        };
        let mut extra = false;
        loop {
            let now = Instant::now();
            let remaining = down.pending.iter().sum::<usize>();
            if !stale.payload.packets.is_empty() {
                stale.poll(&mut server, now).unwrap();
            } else if !up.payload.packets.is_empty() {
                let count = up.payload.packets.len();
                if up.poll(&mut server, now).unwrap() {
                    server.write_all(&[13]).unwrap();
                    extra = true;
                }
                assert!(count - up.payload.packets.len() <= 1);
            }
            let downloaded = down.poll(&mut client, &mut scratch, now).unwrap();
            assert!(remaining - down.pending.iter().sum::<usize>() <= CHUNK);
            if downloaded {
                assert!(extra);
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::yield_now();
        }
        assert_eq!(down.bytes.unwrap(), *up.payload.raw);
        client.set_nonblocking(false).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut next = [0];
        client.read_exact(&mut next).unwrap();
        assert_eq!(next, [13]);
    }
}
