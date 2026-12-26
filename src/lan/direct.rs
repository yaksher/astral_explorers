//! Best-effort guest input hints. The host advertises the endpoints over TCP
//! and its ordered stream is the authority for all input decisions.
use super::{Command, Input, Order, PILOTS, speculative, wire};
use std::{
    io,
    net::{SocketAddr, UdpSocket},
};

const TAG: &[u8; 4] = b"AED\x01";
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

    pub(super) fn send(&self, tick: u64, order: &Order) {
        if matches!(order.input, Input::Flight(Command::Program { .. }))
            || !speculative(order)
            || self.peers.iter().all(Option::is_none)
        {
            return;
        }
        let mut packet = Vec::with_capacity(MAX_PACKET);
        packet.extend(TAG);
        packet.extend(tick.to_le_bytes());
        if wire::encode(&mut packet, order).is_err() || packet.len() > MAX_PACKET {
            return;
        }
        for peer in self.peers.iter().flatten() {
            let _ = self.socket.send_to(&packet, peer);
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
    let (tick, data) = packet.strip_prefix(TAG)?.split_first_chunk::<8>()?;
    // The five order stamp words precede the action tag. Leave programs
    // and fleet operations on the ordered stream.
    if matches!(data.get(5 * size_of::<u64>())?, 22 | 249..=254) {
        return None;
    }
    let order = wire::decode(data).ok()?;
    speculative(&order).then_some((u64::from_le_bytes(*tick), order))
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
        packet.extend(30u64.to_le_bytes());
        wire::encode(&mut packet, &command).unwrap();
        let mut oversized = packet.clone();
        oversized.resize(MAX_PACKET + 1, 0);
        sender
            .socket
            .send_to(&oversized, receiver_endpoint)
            .unwrap();

        let mut fleet = Vec::new();
        fleet.extend(TAG);
        fleet.extend(30u64.to_le_bytes());
        wire::encode(&mut fleet, &order(Input::Return)).unwrap();
        sender.socket.send_to(&fleet, receiver_endpoint).unwrap();

        let stranger = UdpSocket::bind(loopback).unwrap();
        stranger.send_to(&packet, receiver_endpoint).unwrap();
        sender.send(31, &command);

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
        sender.send(32, &command);
        receiver.poll(|_, _, _| panic!("removed endpoint was accepted"));
    }
}
