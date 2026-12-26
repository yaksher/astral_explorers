//! Best-effort guest input hints. The host advertises the endpoints over TCP
//! and its ordered stream is the authority for all input decisions.
use super::{Command, Input, Order, PILOTS, speculative, wire};
use std::{
    io,
    net::{SocketAddr, UdpSocket},
};

const TAG: &[u8; 4] = b"AED\x02";
const MAX_PACKET: usize = 96;
const ORDERS_PER_POLL: usize = 64;

pub(super) struct Direct {
    socket: UdpSocket,
    port: u16,
    peers: [Option<SocketAddr>; PILOTS],
}

impl Direct {
    pub(super) fn open(local: SocketAddr) -> io::Result<Self> {
        let SocketAddr::V4(mut local) = local else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        if local.ip().is_unspecified() {
            return Err(io::ErrorKind::AddrNotAvailable.into());
        }
        local.set_port(0);
        let socket = UdpSocket::bind(local)?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            port: socket.local_addr()?.port(),
            socket,
            peers: [None; PILOTS],
        })
    }

    pub(super) fn port(&self) -> u16 {
        self.port
    }

    pub(super) fn update(&mut self, pilot: usize, endpoint: Option<SocketAddr>) {
        if let Some(peer) = self.peers.get_mut(pilot) {
            *peer = endpoint.filter(|endpoint| {
                let SocketAddr::V4(address) = endpoint else {
                    return false;
                };
                let ip = address.ip();
                address.port() != 0
                    && !ip.is_unspecified()
                    && !ip.is_multicast()
                    && !ip.is_broadcast()
            });
        }
    }

    pub(super) fn send(&self, order: &Order, payload: &[u8]) {
        if matches!(order.input, Input::Flight(Command::Program { .. }))
            || !speculative(order)
            || payload.len() > MAX_PACKET - TAG.len()
            || self.peers.iter().all(Option::is_none)
        {
            return;
        }
        // Reuse the exact tick and order already queued for the server.
        let mut packet = [0; MAX_PACKET];
        let packet = &mut packet[..TAG.len() + payload.len()];
        packet[..TAG.len()].copy_from_slice(TAG);
        packet[TAG.len()..].copy_from_slice(payload);
        for peer in self.peers.iter().flatten() {
            let _ = self.socket.send_to(packet, peer);
        }
    }

    pub(super) fn poll(&self, mut receive: impl FnMut(usize, u64, Order)) {
        // An oversized datagram must never become valid through truncation.
        let mut packet = [0; MAX_PACKET + 1];
        for _ in 0..ORDERS_PER_POLL {
            let (size, source) = match self.socket.recv_from(&mut packet) {
                Ok(datagram) => datagram,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            if size > MAX_PACKET {
                continue;
            }
            let Some(pilot) = self.peers.iter().position(|&peer| peer == Some(source)) else {
                continue;
            };
            if let Some((tick, order)) = decode(&packet[..size]) {
                receive(pilot, tick, order);
            }
        }
    }
}

fn decode(packet: &[u8]) -> Option<(u64, Order)> {
    let mut data = packet.strip_prefix(TAG)?;
    let tick = wire::number(&mut data).ok()?;
    let order = wire::decode_direct(data).ok()?;
    speculative(&order).then_some((tick, order))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pilot::multiplayer::Stamp;
    use std::time::{Duration, Instant};

    fn order(input: Input) -> Order {
        Order {
            seen: Stamp {
                tick: 29,
                lease: 7,
                topology: 2,
                round: 4,
            },
            sequence: 91,
            input,
        }
    }

    #[test]
    fn t10_direct_datagrams_decode_in_isolation_and_require_the_current_version() {
        let mut input = order(Input::Flight(Command::Throttle(0.5)));
        input.seen.tick = u64::MAX - 1;
        input.seen.lease = 1 << 45;
        input.seen.topology = 128;
        input.seen.round = 16384;
        input.sequence = u64::MAX;
        let mut packet = TAG.to_vec();
        wire::put_number(&mut packet, u64::MAX);
        wire::encode(&mut packet, &input).unwrap();
        assert!(packet.len() <= MAX_PACKET);
        let (tick, decoded) = decode(&packet).unwrap();
        assert_eq!(tick, u64::MAX);
        assert_eq!(decoded.seen, input.seen);
        assert_eq!(decoded.sequence, input.sequence);
        for n in 0..packet.len() {
            assert!(decode(&packet[..n]).is_none());
        }
        packet[3] = 1;
        assert!(decode(&packet).is_none());
    }

    #[test]
    #[ignore = "opens loopback UDP sockets"]
    fn t10_direct_hint_uses_only_the_advertised_endpoint() {
        let loopback = "127.0.0.1:0".parse().unwrap();
        let mut sender = Direct::open(loopback).unwrap();
        let mut receiver = Direct::open(loopback).unwrap();
        let sender_endpoint = SocketAddr::new(loopback.ip(), sender.port());
        let receiver_endpoint = SocketAddr::new(loopback.ip(), receiver.port());
        sender.update(2, Some(receiver_endpoint));
        receiver.update(1, Some(sender_endpoint));

        let command = order(Input::Flight(Command::Throttle(0.5)));
        let mut packet = Vec::new();
        packet.extend(TAG);
        wire::put_number(&mut packet, 30);
        wire::encode(&mut packet, &command).unwrap();
        let mut oversized = packet.clone();
        oversized.resize(MAX_PACKET + 1, 0);
        sender
            .socket
            .send_to(&oversized, receiver_endpoint)
            .unwrap();

        let mut fleet = Vec::new();
        fleet.extend(TAG);
        wire::put_number(&mut fleet, 30);
        wire::encode(&mut fleet, &order(Input::Return)).unwrap();
        sender.socket.send_to(&fleet, receiver_endpoint).unwrap();

        let stranger = UdpSocket::bind(loopback).unwrap();
        stranger.send_to(&packet, receiver_endpoint).unwrap();
        let mut payload = Vec::new();
        wire::put_number(&mut payload, 31);
        wire::encode(&mut payload, &command).unwrap();
        sender.send(&command, &payload);

        let deadline = Instant::now() + Duration::from_secs(1);
        let mut seen = false;
        while !seen && Instant::now() < deadline {
            receiver.poll(|pilot, tick, received| {
                assert!(!seen);
                assert_eq!(pilot, 1);
                assert_eq!(tick, 31);
                assert_eq!(received.seen, command.seen);
                assert_eq!(received.sequence, command.sequence);
                assert!(matches!(
                    received.input,
                    Input::Flight(Command::Throttle(0.5))
                ));
                seen = true;
            });
            if !seen {
                std::thread::yield_now();
            }
        }
        assert!(seen);

        receiver.update(1, None);
        sender.send(&command, &payload);
        receiver.poll(|_, _, _| panic!("removed endpoint was accepted"));
    }
}
