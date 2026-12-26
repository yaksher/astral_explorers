//! A userspace relay for opt-in loopback tests. Bytes cross real sockets in
//! both directions. Only time in transit is virtual. The game still owns
//! framing, clock probes, deadlines, prediction, validation and recovery.
use super::*;
use std::{
    io::{Read, Write},
    net::UdpSocket,
    rc::Rc,
};

const LOCAL: &str = "127.0.0.1:0";

#[derive(Clone, Copy)]
pub(super) struct Path {
    pub ms: u64,
    pub jitter: bool,
}

impl Path {
    // Schedule at the first receiving poll on or after the due time.
    fn arrival(self, now: u64, lane: u64, tcp: bool) -> u64 {
        let mut ms = self.ms;
        if self.jitter {
            let phase = (now * 31 + lane * 13) % 101;
            ms = (ms + phase % 25).saturating_sub(12);
            if tcp && phase == 0 {
                // Retransmission blocks all later bytes on this stream.
                ms += 100;
            }
        }
        now + (ms * 60).div_ceil(1000).max(1)
    }
}

#[derive(Default)]
struct Queue {
    bytes: u64,
    packets: VecDeque<(u64, Vec<u8>)>,
    sent: usize,
    hold_until: u64,
    bytes_per_poll: Option<usize>,
}

impl Queue {
    fn pump(&mut self, mut from: &TcpStream, mut to: &TcpStream, due: u64, now: u64) {
        let mut buffer = [0; 16384];
        loop {
            match from.read(&mut buffer) {
                Ok(0) => panic!("unexpected disconnection at poll {now}"),
                Ok(n) => {
                    self.bytes += n as u64;
                    self.packets.push_back((due, buffer[..n].to_vec()));
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => panic!("read: {e}"),
            }
        }
        let mut remaining = self.bytes_per_poll.unwrap_or(usize::MAX);
        while let Some((due, bytes)) = self.packets.front() {
            if *due > now || now < self.hold_until || remaining == 0 {
                break;
            }
            let end = self.sent + (bytes.len() - self.sent).min(remaining);
            match to.write(&bytes[self.sent..end]) {
                Ok(0) => panic!("closed relay"),
                Ok(n) => {
                    self.sent += n;
                    remaining -= n;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => panic!("write: {e}"),
            }
            if self.sent == bytes.len() {
                self.packets.pop_front();
                self.sent = 0;
            }
        }
    }
}

struct Bridge {
    a: TcpStream,
    b: TcpStream,
    up: Queue,
    down: Queue,
}

impl Bridge {
    fn new(listener: &TcpListener, to: SocketAddr) -> Self {
        let a = listener.accept().unwrap().0;
        let b = TcpStream::connect(to).unwrap();
        for socket in [&a, &b] {
            socket.set_nodelay(true).unwrap();
            socket.set_nonblocking(true).unwrap();
        }
        Self {
            a,
            b,
            up: Queue::default(),
            down: Queue::default(),
        }
    }

    fn pump(&mut self, uplink: Path, downlink: Path, tick: u64, lane: u64) {
        // Capture all writes from the preceding poll. FIFO delivery also
        // models head-of-line blocking when a packet has a longer delay.
        let up = uplink.arrival(tick - 1, lane, true);
        let down = downlink.arrival(tick - 1, lane + 1, true);
        self.up.pump(&self.a, &self.b, up, tick);
        self.down.pump(&self.b, &self.a, down, tick);
    }
}

pub(super) struct Relay {
    control: Bridge,
    bulk: Bridge,
    udp: Rc<UdpSocket>,
    from: u16,
    datagrams: Vec<(u64, u16, Vec<u8>)>,
    udp_bytes: u64,
    packets: usize,
}

impl Relay {
    pub fn limit_control_download(&mut self, bytes_per_poll: usize) {
        assert!(bytes_per_poll > 0);
        self.control.down.bytes_per_poll = Some(bytes_per_poll);
    }

    pub fn limit_checkpoint_download(&mut self, bytes_per_poll: usize) {
        assert!(bytes_per_poll > 0);
        self.bulk.down.bytes_per_poll = Some(bytes_per_poll);
    }

    pub fn checkpoint_bytes(&self) -> u64 {
        self.bulk.down.bytes
    }

    pub fn hold_uplink_until(&mut self, tick: u64) {
        self.control.up.hold_until = tick;
    }

    pub fn hold_control_downlink_until(&mut self, tick: u64) {
        self.control.down.hold_until = tick;
    }

    pub fn hold_checkpoint_until(&mut self, tick: u64) {
        self.bulk.down.hold_until = tick;
    }

    pub fn damage_held_block(&mut self) {
        let down = &mut self.bulk.down;
        assert_eq!(down.sent, 0);
        // Preserve the length. Force the LZ4 decoder to copy a match
        // before it has emitted its first byte, even on split reads.
        let mut block = down
            .packets
            .iter_mut()
            .flat_map(|(_, packet)| packet)
            .skip(4);
        for byte in [0, 1, 0] {
            *block.next().unwrap() = byte;
        }
    }

    pub fn open(host: &Host, craft: &Craft, ticket: Ticket) -> (Guest, Self) {
        let listener = TcpListener::bind(LOCAL).unwrap();
        let guest =
            Guest::connect(listener.local_addr().unwrap(), ticket, craft, Site::Orbit).unwrap();
        let to = host.address().unwrap();
        let udp = UdpSocket::bind(LOCAL).unwrap();
        udp.set_nonblocking(true).unwrap();
        let from = guest.direct.as_ref().unwrap().port();
        (
            guest,
            Self {
                control: Bridge::new(&listener, to),
                bulk: Bridge::new(&listener, to),
                udp: Rc::new(udp),
                from,
                datagrams: Vec::new(),
                udp_bytes: 0,
                packets: 0,
            },
        )
    }

    pub fn bytes(&self) -> (u64, u64, u64) {
        (
            self.control.up.bytes + self.bulk.up.bytes,
            self.control.down.bytes + self.bulk.down.bytes,
            self.udp_bytes,
        )
    }

    pub fn pump(&mut self, uplink: Path, downlink: Path, now: u64, lane: u64) {
        self.control.pump(uplink, downlink, now, lane * 4);
        self.bulk.pump(uplink, downlink, now, lane * 4 + 2);
    }

    pub fn endpoint(&self) -> SocketAddr {
        self.udp.local_addr().unwrap()
    }

    pub fn socket(&self) -> (u16, Rc<UdpSocket>) {
        (self.from, self.udp.clone())
    }

    pub fn datagrams(&mut self, ports: &[(u16, Rc<UdpSocket>)], path: Path, now: u64) {
        let mut packet = [0; 128];
        while let Ok((size, from)) = self.udp.recv_from(&mut packet) {
            let Some(sender) = ports.iter().position(|(port, _)| *port == from.port()) else {
                continue;
            };
            self.udp_bytes += size as u64;
            self.packets += 1;
            let n = self.packets;
            if path.jitter && n.is_multiple_of(5) {
                continue;
            }
            let mut due = path.arrival(now - 1, sender as u64, false);
            if path.jitter && n % 7 == 2 {
                due += 9; // reorder consecutive samples
            }
            self.datagrams
                .push((due, from.port(), packet[..size].to_vec()));
            if path.jitter && n.is_multiple_of(3) {
                self.datagrams
                    .push((due + 2, from.port(), packet[..size].to_vec()));
            }
        }
        self.datagrams.retain(|(due, sender, bytes)| {
            if *due > now {
                return true;
            }
            // A rejoin can change both the pilot order and the UDP socket.
            if let Some((_, socket)) = ports.iter().find(|(port, _)| port == sender) {
                socket
                    .send_to(bytes, SocketAddr::from(([127, 0, 0, 1], self.from)))
                    .unwrap();
            }
            false
        });
    }
}
