//! Release-mode network experiments. All helpers live behind cfg(test).
use super::*;
use crate::{flight::Vec3, thread_clock::thread_ns};

#[path = "impairment.rs"]
mod impairment;
use impairment::{Path, Relay};

#[derive(Default)]
struct Work {
    ns: Vec<u64>,
    cpu: u64,
    steps: u64,
}

impl Work {
    fn measure(&mut self, poll: impl FnOnce()) {
        let steps = STEPS.get();
        let cpu = thread_ns();
        let started = Instant::now();
        poll();
        self.ns.push(started.elapsed().as_nanos() as u64);
        self.cpu += thread_ns() - cpu;
        self.steps += STEPS.get() - steps;
    }

    fn summary(&mut self) -> String {
        self.ns.sort_unstable();
        let n = self.ns.len();
        let percentile = |p: usize| self.ns[(n * p).div_ceil(100) - 1];
        format!(
            "{},{},{},{},{},{}",
            n,
            self.steps,
            self.cpu / n as u64,
            percentile(50),
            percentile(95),
            percentile(99)
        )
    }
}

struct Client {
    guest: Guest,
    relay: Relay,
    sequence: u64,
    views: VecDeque<(u64, f64, Vec<Vec3>)>,
    sent: VecDeque<(u64, u64)>,
    last: u64,
}

impl Client {
    fn new(host: &Host, craft: &Craft, ticket: Ticket) -> Self {
        let (guest, relay) = Relay::open(host, craft, ticket);
        Self {
            guest,
            relay,
            sequence: 0,
            views: VecDeque::new(),
            sent: VecDeque::new(),
            last: 0,
        }
    }

    fn send(&mut self, command: Command, now: Instant, wall: u64) {
        let (s, id) = self.guest.predicted().unwrap();
        self.sequence += 1;
        let order = Order {
            seen: s.brief(id).unwrap().seen,
            sequence: self.sequence,
            input: Input::Flight(command),
        };
        self.guest.send_at(order, now).unwrap();
        self.sent.push_back((self.sequence, wall));
    }
}

#[derive(Default)]
struct Stats {
    server: Work,
    pilots: Work,
    backward: u64,
    lost_ticks: u64,
    input_lag: Vec<u64>,
    max_error: f64,
    time_error: f64,
    comparisons: usize,
    repairs: usize,
}

impl Stats {
    fn observe(&mut self, c: &mut Client, game: &Session, wall: u64, now: Instant) {
        while let Some((tick, time, positions)) = c.views.front() {
            if *tick > game.tick() {
                break;
            }
            if *tick == game.tick() {
                let dt = (game.world().time - time).abs();
                self.time_error = self.time_error.max(dt);
                if dt < 1e-9 {
                    self.comparisons += 1;
                    for (p, ship) in positions.iter().zip(game.world().ships()) {
                        self.max_error = self.max_error.max((*p - ship.pos).len());
                    }
                }
            }
            c.views.pop_front();
        }
        let Some((s, id)) = c.guest.predicted() else {
            return;
        };
        if c.last > s.tick() {
            self.backward += 1;
        }
        self.lost_ticks += c.guest.sync.present(now).saturating_sub(s.tick());
        c.last = s.tick();
        while c
            .sent
            .front()
            .is_some_and(|&(seq, _)| seq <= s.seats[id].sequence)
        {
            self.input_lag.push(wall - c.sent.pop_front().unwrap().1);
        }
        if s.tick() > game.tick() && c.views.back().is_none_or(|(t, ..)| *t < s.tick()) {
            c.views.push_back((
                s.tick(),
                s.world().time,
                s.world().ships().map(|s| s.pos).collect(),
            ));
        }
    }
}

struct Lab {
    host: Host,
    clients: Vec<Client>,
    epoch: Instant,
    wall: u64,
    path: Path,
    direct: bool,
    stats: Stats,
}

impl Lab {
    fn new(craft: &Craft, players: usize, path: Path, direct: bool) -> Self {
        let host = Host::bind("127.0.0.1:0".parse().unwrap(), craft, Site::Orbit).unwrap();
        let clients = (1..players)
            .map(|id| Client::new(&host, craft, Ticket([id as u8; 16])))
            .collect();
        Self {
            host,
            clients,
            epoch: Instant::now(),
            wall: 0,
            path,
            direct,
            stats: Stats::default(),
        }
    }

    fn now(&self) -> Instant {
        self.epoch + Duration::from_secs_f64(self.wall as f64 / 60.)
    }

    fn tick(&mut self, running: bool) {
        self.wall += 1;
        let now = self.now();
        let ports = self
            .clients
            .iter()
            .map(|c| c.relay.socket())
            .collect::<Vec<_>>();
        for (lane, c) in self.clients.iter_mut().enumerate() {
            c.relay.pump(self.path, self.wall, lane as u64);
            c.relay.datagrams(&ports, self.path, self.wall);
        }
        if running {
            self.stats.server.measure(|| self.host.poll(now).unwrap());
        }
        for c in &mut self.clients {
            let repairing = c.guest.verifying_repair;
            self.stats.pilots.measure(|| c.guest.poll(now).unwrap());
            if !repairing && c.guest.verifying_repair {
                self.stats.repairs += 1;
            }
            self.stats.observe(c, self.host.session(), self.wall, now);
        }
        // Override advertised endpoints so no datagram can take a shortcut
        // over the unimpeded loopback interface.
        let routes = self
            .clients
            .iter()
            .filter_map(|c| Some((c.guest.pilot?, c.relay.endpoint())))
            .collect::<Vec<_>>();
        for c in &mut self.clients {
            let direct = c.guest.direct.as_mut().unwrap();
            for &(id, addr) in &routes {
                direct.update(
                    id,
                    (self.direct && c.guest.pilot != Some(id)).then_some(addr),
                );
            }
        }
    }

    fn ready(&self) -> bool {
        self.clients.iter().all(|c| {
            c.guest
                .current()
                .is_some_and(|(s, _)| s.seats.len() == self.clients.len() + 1)
        })
    }

    fn until(&mut self, ready: impl Fn(&Self) -> bool) {
        let end = self.wall + 480;
        while !ready(self) {
            assert!(
                self.wall < end,
                "stalled at poll {}, host tick {}, path {} ms",
                self.wall,
                self.host.session().tick(),
                self.path.ms
            );
            self.tick(true);
        }
    }

    fn finish(&mut self) {
        let tick = self.host.session().tick();
        let end = self.wall + 240;
        while self
            .clients
            .iter()
            .any(|c| c.guest.current().is_none_or(|(s, _)| s.tick() != tick))
        {
            assert!(self.wall < end, "failed to drain tick {tick}");
            self.tick(false);
        }
        let expected = checkpoint::encode(self.host.session()).unwrap();
        for c in &self.clients {
            assert_eq!(c.guest.replay.cursor, self.host.writer.cursor);
            assert!(checkpoint::encode(c.guest.current().unwrap().0).unwrap() == expected);
        }
    }
}

#[test]
#[ignore = "release benchmark with loopback sockets"]
fn lan_latency_matrix() {
    let n = std::env::var("ASTRAL_LAN_TICKS").map_or(360, |s| s.parse::<u64>().unwrap());
    for (players, direct, jitter) in [(2, false, false), (4, false, false), (4, true, true)] {
        for ms in [20, 80, 180, 500] {
            let mut lab = Lab::new(
                &Craft::decode("KSP7 0 AaBaDa").unwrap(),
                players,
                Path { ms, jitter },
                direct,
            );
            lab.until(Lab::ready);
            let join = lab.wall;
            // Exercise the join separately from steady-state measurements.
            // Use the same input trace even if the first edge misses its deadline.
            while lab.wall < 150 {
                lab.tick(true);
            }
            let now = lab.now();
            lab.clients[0].send(Command::Sas, now, lab.wall);
            while lab.wall < 240 {
                lab.tick(true);
            }
            for c in &mut lab.clients {
                c.sent.clear();
                c.views.clear();
                c.last = 0;
            }
            let start = lab.clients[0].relay.bytes();
            lab.stats = Stats::default();
            for frame in 0..n {
                let now = lab.now();
                for (i, c) in lab.clients.iter_mut().enumerate() {
                    if frame % 60 == 0 {
                        c.send(
                            Command::Throttle(if frame % 120 == 0 { 0.25 } else { 0. }),
                            now,
                            lab.wall,
                        );
                    }
                    if (frame + i as u64).is_multiple_of(4) {
                        c.send(
                            Command::Sticks(Sticks {
                                analog: [((frame * 11) % 95) as i8 - 47, 0],
                                ..Sticks::default()
                            }),
                            now,
                            lab.wall,
                        );
                    }
                }
                lab.tick(true);
            }
            let mut measured = std::mem::take(&mut lab.stats);
            let (up, down, udp) = lab.clients[0].relay.bytes();
            let (up, down, udp) = (up - start.0, down - start.1, udp - start.2);
            for _ in 0..120 {
                lab.tick(true)
            }
            lab.finish();
            measured.input_lag.sort_unstable();
            let lag95 = measured.input_lag[(measured.input_lag.len() * 95).div_ceil(100) - 1];
            let digest = checkpoint::digest(lab.host.session());
            eprintln!(
                "LAN,{players},{ms},{jitter},{join},{digest},{up},{down},{udp},{},{},{lag95},{:.6},{},{},{},{}",
                measured.backward,
                measured.lost_ticks,
                measured.max_error,
                measured.comparisons,
                measured.repairs,
                measured.server.summary(),
                measured.pilots.summary()
            );
        }
    }
}

#[test]
#[ignore = "requires loopback sockets"]
fn lan_join_sample() {
    for ms in [20, 80, 180, 500] {
        let mut lab = Lab::new(
            &Craft::decode("KSP7 0 AaBaDa").unwrap(),
            2,
            Path { ms, jitter: false },
            false,
        );
        lab.until(Lab::ready);
        let now = lab.now();
        lab.clients[0].send(Command::Sas, now, lab.wall);
        for _ in 0..150 {
            lab.tick(true);
        }
        lab.finish();
        let rejected = lab.clients[0].guest.last_rejection();
        let sequence = lab.host.session().seats[1].sequence;
        eprintln!("JOIN,{ms},{rejected},{sequence}");
    }
}
