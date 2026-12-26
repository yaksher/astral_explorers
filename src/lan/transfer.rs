//! Pair the event stream and the host-to-guest checkpoint stream before
//! assigning a station. A retry gets a fresh ID even with the same ticket.
use super::{Craft, Link, PILOTS, Site, TAG, Ticket, direct, invalid, take, wire};
use std::{
    io::{self, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream},
    time::{Duration, Instant},
};

const CONTROL: u8 = 1;
const BULK: u8 = 2;
const TIMEOUT: Duration = Duration::from_secs(5);

pub(super) struct Joined {
    pub(super) link: Link,
    pub(super) bulk: TcpStream,
    pub(super) hello: Vec<u8>,
    pub(super) endpoint: Option<SocketAddr>,
}

fn header(ticket: Ticket, attempt: Ticket, channel: u8) -> Vec<u8> {
    let mut hello = TAG.to_vec();
    hello.extend(ticket.0);
    hello.extend(attempt.0);
    hello.push(channel);
    hello
}

pub(super) fn connect(
    address: SocketAddr,
    ticket: Ticket,
    craft: &Craft,
    site: Site,
) -> io::Result<(Link, TcpStream, Option<direct::Direct>)> {
    let attempt = Ticket::new()?;
    let start = Instant::now();
    let remaining = || {
        Duration::from_secs(4)
            .checked_sub(start.elapsed())
            .filter(|time| !time.is_zero())
            .ok_or_else(|| io::Error::from(io::ErrorKind::TimedOut))
    };
    let control = TcpStream::connect_timeout(&address, remaining()?)?;
    let direct = direct::Direct::open(control.local_addr()?).ok();
    let mut link = Link::new(control)?;
    let mut bulk = TcpStream::connect_timeout(&address, remaining()?)?;
    // Finish this short, fixed-size greeting within the connection deadline.
    // From here on only the host writes to the checkpoint connection.
    let mut greeting = Vec::new();
    wire::frame(&mut greeting, &header(ticket, attempt, BULK));
    bulk.set_write_timeout(Some(remaining()?))?;
    bulk.write_all(&greeting)?;
    bulk.set_write_timeout(None)?;
    bulk.set_nonblocking(true)?;

    let mut hello = header(ticket, attempt, CONTROL);
    let port = direct.as_ref().map_or(0, direct::Direct::port);
    hello.extend(port.to_le_bytes());
    wire::craft(&mut hello, craft, site);
    link.queue(&hello)?;
    link.flush()?;
    Ok((link, bulk, direct))
}

#[derive(PartialEq, Eq)]
struct Pair {
    source: IpAddr,
    ticket: Ticket,
    attempt: Ticket,
}

enum Hello {
    Bulk(Pair),
    Control {
        pair: Pair,
        hello: Vec<u8>,
        endpoint: Option<SocketAddr>,
    },
}

fn parse(source: IpAddr, mut data: &[u8]) -> io::Result<Hello> {
    if &take(&mut data)? != TAG {
        return Err(invalid());
    }
    let pair = Pair {
        source,
        ticket: Ticket(take(&mut data)?),
        attempt: Ticket(take(&mut data)?),
    };
    match take(&mut data)? {
        [BULK] if data.is_empty() => Ok(Hello::Bulk(pair)),
        [CONTROL] => {
            let port = u16::from_le_bytes(take(&mut data)?);
            let endpoint = (port != 0 && source.is_ipv4()).then(|| SocketAddr::new(source, port));
            let mut hello = TAG.to_vec();
            hello.extend(pair.ticket.0);
            hello.extend(data);
            Ok(Hello::Control {
                pair,
                hello,
                endpoint,
            })
        }
        _ => Err(invalid()),
    }
}

struct Pending {
    link: Link,
    source: IpAddr,
    accepted: Instant,
    hello: Option<Hello>,
}

impl Pending {
    fn poll(&mut self, now: Instant, scratch: &mut wire::ReceiveBuffer) -> io::Result<()> {
        self.link.receive(now, scratch)?;
        if self.hello.is_none()
            && let Some(bytes) = self.link.next()?
        {
            self.hello = Some(parse(self.source, bytes)?);
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Lobby {
    pending: Vec<Pending>,
}

impl Lobby {
    pub(super) fn accept(
        &mut self,
        listener: &TcpListener,
        now: Instant,
        scratch: &mut wire::ReceiveBuffer,
    ) -> io::Result<Vec<Joined>> {
        self.pending
            .retain(|p| now.saturating_duration_since(p.accepted) < TIMEOUT);
        for _ in 0..2 * PILOTS {
            let (socket, address) = match listener.accept() {
                Ok(incoming) => incoming,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::ConnectionAborted => continue,
                Err(e) => return Err(e),
            };
            if self.pending.len() >= 4 * PILOTS {
                continue;
            }
            let Ok(link) = Link::new(socket) else {
                continue;
            };
            self.pending.push(Pending {
                link,
                source: address.ip(),
                accepted: now,
                hello: None,
            });
        }

        self.pending.retain_mut(|p| p.poll(now, scratch).is_ok());
        let mut joined = Vec::new();
        while let Some((control, bulk)) = self.pair() {
            let checkpoint = self.pending.remove(bulk);
            let channel = self.pending.remove(control - usize::from(bulk < control));
            let Some(Hello::Control {
                hello, endpoint, ..
            }) = channel.hello
            else {
                unreachable!()
            };
            joined.push(Joined {
                link: channel.link,
                bulk: checkpoint.link.into_socket(),
                hello,
                endpoint,
            });
        }
        Ok(joined)
    }

    fn pair(&self) -> Option<(usize, usize)> {
        for (index, channel) in self.pending.iter().enumerate() {
            let Some(Hello::Control { pair, .. }) = &channel.hello else {
                continue;
            };
            if let Some(bulk) = self
                .pending
                .iter()
                .position(|p| matches!(&p.hello, Some(Hello::Bulk(key)) if key == pair))
            {
                return Some((index, bulk));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t10_bulk_handshake_validates_ticket_attempt_address_and_role() {
        let ip = IpAddr::from([127, 0, 0, 1]);
        let ticket = Ticket([1; 16]);
        let attempt = Ticket([2; 16]);
        let mut greeting = header(ticket, attempt, BULK);
        let mut previous = greeting.clone();
        previous[3] -= 1;
        assert!(parse(ip, &previous).is_err());
        for n in 0..greeting.len() {
            assert!(parse(ip, &greeting[..n]).is_err());
        }
        let Hello::Bulk(key) = parse(ip, &greeting).unwrap() else {
            panic!("wrong channel")
        };
        greeting.push(0);
        assert!(parse(ip, &greeting).is_err());
        for (source, pilot, id) in [
            (IpAddr::from([127, 0, 0, 2]), ticket, attempt),
            (ip, Ticket([3; 16]), attempt),
            (ip, ticket, Ticket([4; 16])),
        ] {
            let mut control = header(pilot, id, CONTROL);
            control.extend(0u16.to_le_bytes());
            control.extend([9; 10]);
            let Hello::Control { pair, endpoint, .. } = parse(source, &control).unwrap() else {
                panic!("wrong channel")
            };
            assert!(key != pair);
            assert_eq!(endpoint, None);
        }
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_bulk_pairing_keeps_pipelined_controls_and_expires_orphans() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let ticket = Ticket([1; 16]);
        let mut scratch = wire::receive_buffer();
        let mut lobby = Lobby::default();
        let mut orphan = TcpStream::connect(address).unwrap();
        let mut bytes = Vec::new();
        wire::frame(&mut bytes, &header(ticket, Ticket([0; 16]), BULK));
        orphan.write_all(&bytes).unwrap();
        let mut malformed = TcpStream::connect(address).unwrap();
        malformed.write_all(&u32::MAX.to_le_bytes()).unwrap();
        for role in [BULK, CONTROL] {
            let attempt = Ticket([role; 16]);
            let mut first = TcpStream::connect(address).unwrap();
            let mut second = TcpStream::connect(address).unwrap();
            let mut control = header(ticket, attempt, CONTROL);
            control.extend(5467u16.to_le_bytes());
            wire::craft(&mut control, &Craft::default(), Site::Orbit);
            let mut commands = Vec::new();
            wire::frame(&mut commands, &control);
            wire::frame(&mut commands, b"next");
            let mut bulk = Vec::new();
            wire::frame(&mut bulk, &header(ticket, attempt, BULK));
            let (packet, other, checkpoint) = if role == BULK {
                (&bulk, &commands, first.local_addr().unwrap())
            } else {
                (&commands, &bulk, second.local_addr().unwrap())
            };
            first.write_all(packet).unwrap();
            second.write_all(&other[..2]).unwrap();
            let now = Instant::now();
            assert!(
                lobby
                    .accept(&listener, now, &mut scratch)
                    .unwrap()
                    .is_empty()
            );
            second.write_all(&other[2..]).unwrap();
            let mut joined = loop {
                let mut ready = lobby
                    .accept(&listener, Instant::now(), &mut scratch)
                    .unwrap();
                if let Some(pair) = ready.pop() {
                    assert!(ready.is_empty());
                    break pair;
                }
                assert!(now.elapsed() < Duration::from_secs(2));
                std::thread::yield_now();
            };
            assert_eq!(joined.bulk.peer_addr().unwrap(), checkpoint);
            assert_eq!(joined.endpoint, Some(SocketAddr::new(address.ip(), 5467)));
            let mut expected = TAG.to_vec();
            expected.extend(ticket.0);
            wire::craft(&mut expected, &Craft::default(), Site::Orbit);
            assert_eq!(joined.hello, expected);
            loop {
                joined.link.receive(Instant::now(), &mut scratch).unwrap();
                if let Some(data) = joined.link.next().unwrap() {
                    assert_eq!(data, b"next");
                    break;
                }
                assert!(now.elapsed() < Duration::from_secs(2));
                std::thread::yield_now();
            }
        }
        assert_eq!(lobby.pending.len(), 1);
        lobby
            .accept(&listener, Instant::now() + TIMEOUT, &mut scratch)
            .unwrap();
        assert!(lobby.pending.is_empty());
    }
}
