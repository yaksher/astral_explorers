//! Release-mode network experiments. All helpers live behind cfg(test).
use super::*;
use crate::flight::Vec3;
use measure::Work;

#[path = "impairment.rs"]
mod impairment;
#[path = "rendezvous.rs"]
mod rendezvous;
#[path = "replay_bench.rs"]
mod replay_bench;
use impairment::{Path, Relay};

type Forecasts = VecDeque<(u64, f64, Vec<Vec3>)>;

struct Client {
    guest: Guest,
    relay: Relay,
    path: Path,
    uplink: Option<Path>,
    sequence: u64,
    views: Forecasts,
    sent: VecDeque<(u64, u64)>,
    last: u64,
    verified: u64,
    last_time: Option<f64>,
    displayed: Option<Stamp>,
}

impl Client {
    fn new(host: &Host, craft: &Craft, ticket: Ticket, path: Path, now: Instant) -> Self {
        let (mut guest, relay) = Relay::open(host, craft, ticket);
        guest.last_ping = now;
        Self {
            guest,
            relay,
            path,
            uplink: None,
            sequence: 0,
            views: VecDeque::new(),
            sent: VecDeque::new(),
            last: 0,
            verified: 0,
            last_time: None,
            displayed: None,
        }
    }

    fn send(&mut self, command: Command, now: Instant, wall: u64) {
        // As in the desktop cockpit, keep using the last displayed stamp
        // when a partial journal frame spans multiple polls.
        let seen = self.displayed.expect("send before first verified frame");
        self.sequence += 1;
        let order = Order {
            seen,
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
    max_view_age: u64,
    max_verified_age: u64,
    rejections: u64,
    input_lag: Vec<u64>,
    max_error: f64,
    time_error: f64,
    max_lead: f64,
    max_forward: f64,
    max_backward: f64,
    comparisons: usize,
    repairs: usize,
}

impl Stats {
    fn compare(&mut self, views: &mut Forecasts, game: &Session) {
        while let Some((tick, time, positions)) = views.front() {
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
            views.pop_front();
        }
    }

    fn observe(&mut self, c: &mut Client, game: &Session, wall: u64, now: Instant) {
        let counts = std::mem::take(&mut c.guest.counts);
        self.repairs += counts.repair_requests;
        self.rejections += counts.rejections;
        self.compare(&mut c.views, game);
        // A cockpit holds its previous view while recovery is in progress.
        // Compare it to the host even when the guest clock stops advancing.
        let prediction = c.guest.predicted();
        if let Some((s, id)) = prediction {
            c.displayed = Some(s.brief(id).unwrap().seen);
            c.verified = c.guest.current().unwrap().0.tick();
        }
        if let Some(view) = c.displayed {
            self.max_view_age = self.max_view_age.max(game.tick().saturating_sub(view.tick));
            self.max_verified_age = self.max_verified_age.max(game.tick() - c.verified);
        }
        let Some((s, id)) = prediction else {
            return;
        };
        if c.last > s.tick() {
            self.backward += 1;
        }
        if let Some(old) = c.last_time.replace(s.world().time) {
            self.max_forward = self.max_forward.max(s.world().time - old);
            self.max_backward = self.max_backward.max(old - s.world().time);
        }
        self.max_lead = self
            .max_lead
            .max(s.world().time - c.guest.current().unwrap().0.world().time);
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
    direct: bool,
    stats: Stats,
}

impl Lab {
    fn new(craft: &Craft, players: usize, path: Path, direct: bool) -> Self {
        let host = Host::bind("127.0.0.1:0".parse().unwrap(), craft, Site::Orbit).unwrap();
        let epoch = Instant::now();
        let clients = (1..players)
            .map(|id| Client::new(&host, craft, Ticket([id as u8; 16]), path, epoch))
            .collect();
        Self {
            host,
            clients,
            epoch,
            wall: 0,
            direct,
            stats: Stats::default(),
        }
    }

    fn now(&self) -> Instant {
        self.epoch + Duration::from_secs_f64(self.wall as f64 / 60.)
    }

    fn tick(&mut self, running: bool) {
        self.try_tick(running).unwrap();
    }

    fn try_tick(&mut self, running: bool) -> io::Result<()> {
        self.wall += 1;
        let now = self.now();
        let ports = self
            .clients
            .iter()
            .map(|c| c.relay.socket())
            .collect::<Vec<_>>();
        for (lane, c) in self.clients.iter_mut().enumerate() {
            c.relay
                .pump(c.uplink.unwrap_or(c.path), c.path, self.wall, lane as u64);
            c.relay.datagrams(&ports, c.path, self.wall);
        }
        if running {
            self.stats.server.measure(|| self.host.poll(now).unwrap());
        }
        for c in &mut self.clients {
            self.stats.pilots.measure(|| c.guest.poll(now))?;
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
        Ok(())
    }

    fn ready(&self) -> bool {
        self.clients.iter().all(|c| {
            c.guest
                .current()
                .is_some_and(|(s, _)| s.seats.len() == self.clients.len() + 1)
        })
    }

    fn begin_sample(&mut self) {
        // Keep every request, even if recovery straddles the warmup.
        self.stats = Stats {
            repairs: self.stats.repairs,
            ..Stats::default()
        };
    }

    #[track_caller]
    fn until(&mut self, ready: impl Fn(&Self) -> bool) {
        let end = self.wall + 480;
        while !ready(self) {
            assert!(
                self.wall < end,
                "stalled at poll {}, host tick {}, path {} ms",
                self.wall,
                self.host.session().tick(),
                self.clients.first().map_or(0, |c| c.path.ms)
            );
            self.tick(true);
        }
    }

    fn finish_sample(&mut self) -> Stats {
        let mut measured = std::mem::take(&mut self.stats);
        // Charge each forecast to the interval in which it was shown.
        // Keep the quiet tail's own previews and timing samples separate.
        let mut outstanding: Vec<_> = self
            .clients
            .iter_mut()
            .map(|client| std::mem::take(&mut client.views))
            .collect();
        for _ in 0..120 {
            self.tick(true);
            for views in &mut outstanding {
                measured.compare(views, self.host.session());
            }
        }
        assert!(outstanding.iter().all(VecDeque::is_empty));
        self.finish();
        measured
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
#[ignore = "requires loopback sockets"]
fn t10_only_measured_forecasts_contribute_to_position_error_during_the_quiet_tail() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let path = Path {
        ms: 20,
        jitter: false,
    };
    let mut lab = Lab::new(&craft, 2, path, false);
    lab.until(Lab::ready);
    let mut next = lab.host.session().clone();
    next.advance();
    let mut positions: Vec<_> = next.world().ships().map(|s| s.pos).collect();
    positions[1].x += 3.;
    positions[1].y += 4.;
    let views = &mut lab.clients[0].views;
    views.clear();
    views.push_back((next.tick(), next.world().time, positions));
    lab.begin_sample();
    let measured = lab.finish_sample();
    assert_eq!(measured.comparisons, 1);
    assert!((measured.max_error - 5.).abs() < 1e-7);
    assert!(
        lab.stats.comparisons > 0,
        "quiet polls produced no forecasts"
    );
    assert_eq!(lab.stats.max_error, 0.);
}

#[test]
#[ignore = "release benchmark with loopback sockets"]
fn lan_latency_matrix() {
    let n = std::env::var("ASTRAL_LAN_TICKS").map_or(360, |s| s.parse::<u64>().unwrap());
    let period = std::env::var("ASTRAL_LAN_PERIOD").map_or(4, |s| s.parse::<u64>().unwrap());
    assert!(n > 0 && period > 0);
    let craft = match std::env::var("ASTRAL_LAN_CRAFT").as_deref() {
        Err(_) | Ok("small") => Craft::decode("KSP7 0 AaBaDa").unwrap(),
        Ok("trainer") => Craft::docking_trainer(),
        Ok("lunar") => Craft::lunar(),
        Ok(value) => panic!("unknown benchmark craft {value}"),
    };
    eprintln!(
        "{} parts per craft, one stick sample every {period} poll{}",
        craft.count(),
        if period == 1 { "" } else { "s" }
    );
    for (players, direct, jitter) in [(2, false, false), (4, false, false), (4, true, true)] {
        for ms in [20, 80, 180, 500] {
            let mut lab = Lab::new(&craft, players, Path { ms, jitter }, direct);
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
                c.last_time = None;
            }
            let start = lab.clients[0].relay.bytes();
            let cursor = lab.host.writer.cursor;
            lab.begin_sample();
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
                    if (frame + i as u64).is_multiple_of(period) {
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
            let (up, down, udp) = lab.clients[0].relay.bytes();
            let (up, down, udp) = (up - start.0, down - start.1, udp - start.2);
            let mut measured = lab.finish_sample();
            // Include controls that did not become visible until the
            // quiet tail. Dropping them would hide a starved predictor.
            measured.input_lag.extend(&lab.stats.input_lag);
            assert!(lab.clients.iter().all(|c| c.sent.is_empty()));
            measured.input_lag.sort_unstable();
            let lag95 = measured.input_lag[(measured.input_lag.len() * 95).div_ceil(100) - 1];
            let digest = checkpoint::digest(lab.host.session());
            let sent = measured.input_lag.len() as u64;
            let accepted = lab.host.writer.cursor - cursor;
            let rejected = measured.rejections + lab.stats.rejections;
            assert_eq!(accepted + rejected, sent, "missing control decision");
            eprintln!(
                "HEALTH,{players},{ms},{jitter},{sent},{accepted},{rejected},{},{}",
                measured.max_view_age, measured.max_verified_age
            );
            eprintln!(
                "LAN,{players},{ms},{jitter},{join},{digest},{up},{down},{udp},{},{},{lag95},{:.6},{},{},{},{}",
                measured.backward,
                measured.lost_ticks,
                measured.max_error,
                measured.comparisons,
                measured.repairs + lab.stats.repairs,
                measured.server.summary(),
                measured.pilots.summary()
            );
        }
    }
}

#[test]
#[ignore = "release benchmark with bandwidth-limited loopback sockets"]
fn lan_control_capacity() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    for limit in [0, 136, 160, 204, 256] {
        let mut lab = Lab::new(
            &craft,
            4,
            Path {
                ms: 80,
                jitter: false,
            },
            false,
        );
        lab.until(Lab::ready);
        while lab.wall < 240 {
            lab.tick(true);
        }
        // Limit just the first guest's incoming control channel. A slow
        // station must not hold back delivery to the other two pilots.
        if limit != 0 {
            lab.clients[0].relay.limit_control_download(limit);
        }
        let (up, down, _) = lab.clients[0].relay.bytes();
        let cursor = lab.host.writer.cursor;
        let mut age = [Vec::new(), Vec::new()];
        lab.begin_sample();
        for frame in 0..360 {
            let now = lab.now();
            let sticks = |pilot| {
                Command::Sticks(Sticks {
                    analog: [((frame * 11 + pilot) % 95) as i8 - 47, 0],
                    ..Sticks::default()
                })
            };
            lab.host
                .send(Order {
                    seen: lab.host.predicted().brief(0).unwrap().seen,
                    sequence: frame + 1,
                    input: Input::Flight(sticks(0)),
                })
                .unwrap();
            for (i, client) in lab.clients.iter_mut().enumerate() {
                client.send(sticks(i as u64 + 1), now, lab.wall);
            }
            lab.tick(true);
            for (ages, c) in age.iter_mut().zip(&lab.clients) {
                ages.push(lab.host.session().tick() - c.guest.replay.prediction.latest());
            }
        }
        let (sent, received, _) = lab.clients[0].relay.bytes();
        let mut sample = std::mem::take(&mut lab.stats);
        let start = lab.wall;
        // Keep the same limit and host clock while the FIFO drains.
        // The 80 ms flight takes five polls. Allow a few scheduling ticks.
        while lab.clients[0]
            .guest
            .current()
            .is_none_or(|(s, _)| lab.host.session().tick() - s.tick() > 8)
        {
            assert!(lab.wall < start + 900, "control FIFO did not drain");
            lab.tick(true);
        }
        let recovery = lab.wall - start;
        for _ in 0..120 {
            lab.tick(true);
        }
        lab.finish();
        let accepted = lab.host.writer.cursor - cursor;
        let repairs = sample.repairs + lab.stats.repairs;
        let [slow, fast] = age.map(|mut a| {
            a.sort_unstable();
            a[(a.len() * 95).div_ceil(100) - 1]
        });
        eprintln!(
            "CAPACITY,{limit},{},{},{slow},{fast},{recovery},{accepted},{repairs},{},{}",
            sent - up,
            received - down,
            sample.server.summary(),
            sample.pilots.summary()
        );
    }
}

#[test]
#[ignore = "release benchmark with a bandwidth-limited checkpoint socket"]
fn lan_checkpoint_capacity() {
    const LIMIT: usize = 2048;
    let path = Path {
        ms: 80,
        jitter: false,
    };
    for (players, craft) in [
        (2, Craft::decode("KSP7 0 AaBaDa").unwrap()),
        (4, Craft::docking_trainer()),
        (4, Craft::lunar()),
    ] {
        let mut lab = Lab::new(&craft, players - 1, path, false);
        lab.until(Lab::ready);
        for _ in 0..120 {
            lab.tick(true);
        }
        let cursor = lab.host.writer.cursor;
        let mut client = Client::new(&lab.host, &craft, Ticket([9; 16]), path, lab.now());
        client.relay.limit_checkpoint_download(LIMIT);
        lab.clients.push(client);
        let last = lab.clients.len() - 1;
        let mut sequence = 0;
        let mut samples = [(0, 0); 3];
        for (i, sample) in samples.iter_mut().enumerate() {
            // Start with a late join, then repair a damaged state using
            // its block manifest, then request an independent image.
            let c = &mut lab.clients[last];
            let bytes = c.relay.checkpoint_bytes();
            if i == 1 {
                c.guest.replay.game.as_mut().unwrap().run.sim.throttle = 0.9;
                c.guest.repair(true).unwrap();
            } else if i == 2 {
                c.guest.repair(false).unwrap();
            }
            let start = lab.wall;
            for frame in 0..260 {
                if frame < 60 {
                    sequence += 1;
                    lab.host
                        .send(Order {
                            seen: lab.host.predicted().brief(0).unwrap().seen,
                            sequence,
                            input: Input::Flight(Command::Sticks(Sticks {
                                analog: [(frame % 31) as i8 - 15, 0],
                                ..Sticks::default()
                            })),
                        })
                        .unwrap();
                }
                lab.tick(true);
                let c = &lab.clients[last];
                if sample.1 == 0
                    && c.guest
                        .current()
                        .is_some_and(|(s, _)| lab.host.session().tick() - s.tick() <= 8)
                {
                    *sample = (c.relay.checkpoint_bytes() - bytes, lab.wall - start);
                }
            }
            assert!(sample.0 > 0, "checkpoint did not catch up");
            assert_eq!(lab.clients[last].guest.checkpoints_started(), i as u64 + 1);
            assert_eq!(lab.host.session().seats[0].sequence, sequence);
        }
        lab.finish();
        let accepted = lab.host.writer.cursor - cursor - 1; // Exclude the join.
        assert_eq!(accepted, 180);
        assert_eq!(lab.stats.repairs, 2);
        let [(jb, jp), (pb, pp), (fb, fp)] = samples;
        eprintln!(
            "BULK,{players},{},{LIMIT},{accepted},{},{jb},{jp},{pb},{pp},{fb},{fp}",
            craft.count(),
            lab.stats.repairs
        );
    }
}

#[test]
#[ignore = "release deadline probe with loopback sockets"]
fn lan_discrete_deadlines() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    for ms in [20, 80, 180, 500] {
        for jitter in [false, true] {
            let mut lab = Lab::new(&craft, 2, Path { ms, jitter }, false);
            lab.until(Lab::ready);
            while lab.wall < 240 {
                lab.tick(true);
            }
            // Probe every phase of the relay's 101-poll jitter pattern.
            // Each toggle is an edge. Unlike a stick or throttle sample
            // it cannot be retimed when its target tick has closed.
            let cursor = lab.host.writer.cursor;
            let mut delays = Vec::new();
            for _ in 0..8 * 101 {
                let now = lab.now();
                lab.clients[0].send(Command::Sas, now, lab.wall);
                lab.tick(true);
                let present = lab.wall + u64::from(timing::MIN_DELAY);
                delays.push(present - lab.host.session().tick());
            }
            for _ in 0..120 {
                lab.tick(true);
            }
            lab.finish();
            let sent = lab.clients[0].sequence;
            let accepted = lab.host.writer.cursor - cursor;
            delays.sort_unstable();
            let median = delays[delays.len() / 2];
            let p95 = delays[(delays.len() * 95).div_ceil(100) - 1];
            let missed = sent - accepted;
            eprintln!("DEADLINES,{ms},{jitter},{sent},{missed},{median},{p95}");
            assert_eq!(lab.stats.repairs, 0);
            // Real TCP scheduling can delay a poll even on the steady
            // route. Record those misses too, and verify the refusal
            // reached the pilot instead of silently losing an order.
            assert_eq!(missed, lab.stats.rejections);
            assert!(accepted > 0);
        }
    }
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_shared_delay_recovers_when_the_only_slow_route_improves() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut lab = Lab::new(
        &craft,
        3,
        Path {
            ms: 20,
            jitter: false,
        },
        false,
    );
    lab.clients[1].path.ms = 500;
    lab.until(Lab::ready);
    for _ in 0..180 {
        lab.tick(true);
    }
    let pilot = lab.clients[0].guest.pilot.unwrap();
    let sent = lab.wall;
    let now = lab.now();
    lab.clients[0].send(Command::Throttle(0.25), now, sent);
    lab.until(|l| l.host.session().seats[pilot].sequence == 1);
    assert_eq!(
        lab.host.session().world().ship(pilot).unwrap().throttle,
        0.25
    );
    let previous_delay = lab.wall - sent;
    assert!(
        previous_delay > 20,
        "slow route did not raise the shared delay"
    );
    let cursor = lab.host.writer.cursor;
    lab.begin_sample();
    // Keep both TCP streams. Bytes already in the relay still have their
    // original delivery times when this path changes in both directions.
    lab.clients[1].path.ms = 20;
    let now = lab.now();
    let mut previous: [u64; 2] = std::array::from_fn(|i| lab.clients[i].guest.sync.present(now));
    let start = lab.host.session().tick();
    for frame in 0..540 {
        let now = lab.now();
        if frame < 480 && frame % 12 == 0 {
            lab.clients[0].send(Command::Sas, now, lab.wall);
            let axes = Sticks {
                yaw: if frame % 24 == 0 { 1 } else { -1 },
                ..Sticks::default()
            };
            lab.clients[1].send(Command::Sticks(axes), now, lab.wall);
        }
        let before = lab.host.session().tick();
        lab.tick(true);
        assert!(lab.host.session().tick() - before <= 2);
        let now = lab.now();
        for (client, prior) in lab.clients.iter().zip(&mut previous) {
            let present = client.guest.sync.present(now);
            assert!(present >= *prior, "guest input clock went backward");
            *prior = present;
        }
    }
    // Real socket scheduling can move the short path by a few ticks.
    // Count net recovery, including any new holds during the quiet tail.
    let advanced = lab.host.session().tick() - start;
    assert!(advanced >= 540 + 20, "host advanced only {advanced} ticks");

    let now = lab.now();
    let sent = lab.wall;
    lab.clients[0].send(Command::Throttle(0.), now, sent);
    lab.clients[1].send(Command::Sticks(Sticks::default()), now, sent);
    while lab
        .clients
        .iter()
        .any(|c| lab.host.session().seats[c.guest.pilot.unwrap()].sequence != c.sequence)
    {
        assert!(
            lab.wall - sent < 12,
            "fresh input still uses the slow delay"
        );
        lab.tick(true);
    }
    let recovered = lab.wall - sent;
    lab.finish();
    assert_eq!(lab.host.session().world().ship(pilot).unwrap().throttle, 0.);
    let other = lab.clients[1].guest.pilot.unwrap();
    assert_eq!(lab.host.session().seats[other].sticks, Sticks::default());
    assert_eq!(lab.clients[1].guest.last_rejection(), 0);
    // A discrete SAS edge that misses its deadline must be explicitly
    // refused. No continuous input may be lost during the transition.
    let accepted = lab.host.writer.cursor - cursor;
    let refusals = lab.stats.rejections;
    eprintln!(
        "Control commit {previous_delay} to {recovered} polls, {advanced} ticks in 540 polls, accepted {accepted}, refused {refusals}"
    );
    assert_eq!(accepted + refusals, 82);
    assert_eq!(lab.stats.repairs, 0);
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_asymmetric_links_switch_direction_during_a_burn() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    for jitter in [false, true] {
        let fast = Path { ms: 20, jitter };
        let slow = Path { ms: 500, jitter };
        // The same round trip, but different clock and input ages. Use
        // only the server relay, including for the first control.
        let mut lab = Lab::new(&craft, 3, fast, false);
        lab.clients[0].uplink = Some(slow);
        lab.clients[1].path = slow;
        lab.clients[1].uplink = Some(fast);
        lab.until(Lab::ready);
        let now = lab.now();
        for c in &mut lab.clients {
            c.send(Command::Throttle(0.5), now, lab.wall);
        }
        while lab.wall < 240 {
            lab.tick(true);
        }
        let throttle = |lab: &Lab, c: &Client| {
            let id = c.guest.pilot.unwrap();
            lab.host.session().world().ship(id).unwrap().throttle
        };
        assert!(lab.clients.iter().all(|c| throttle(&lab, c) == 0.5));
        let cursor = lab.host.writer.cursor;
        lab.begin_sample();
        let mut cutoff = [0; 2];
        for frame in 0..360 {
            let now = lab.now();
            for (i, c) in lab.clients.iter_mut().enumerate() {
                if frame == 60 {
                    std::mem::swap(&mut c.path, c.uplink.as_mut().unwrap());
                    c.send(Command::Throttle(0.), now, lab.wall);
                }
                c.send(
                    Command::Sticks(Sticks {
                        analog: [((frame + i) % 95) as i8 - 47, 0],
                        ..Sticks::default()
                    }),
                    now,
                    lab.wall,
                );
            }
            lab.tick(true);
            for (i, c) in lab.clients.iter().enumerate() {
                if cutoff[i] != 0 {
                    assert_eq!(throttle(&lab, c), 0.);
                } else if frame >= 60 && throttle(&lab, c) == 0. {
                    cutoff[i] = frame - 60 + 1;
                }
            }
        }
        let now = lab.now();
        for c in &mut lab.clients {
            c.send(Command::Sticks(Sticks::default()), now, lab.wall);
        }
        for _ in 0..120 {
            lab.tick(true);
        }
        lab.finish();
        eprintln!(
            "ASYMMETRIC,{jitter},{},{},{},{}",
            cutoff[0], cutoff[1], lab.stats.max_view_age, lab.stats.max_verified_age
        );
        assert!(
            cutoff
                .into_iter()
                .all(|n| (1..=MAX_LEAD as usize).contains(&n))
        );
        assert_eq!(lab.stats.repairs, 0);
        assert_eq!(lab.stats.rejections, 0);
        assert_eq!(lab.host.writer.cursor - cursor, 2 * (360 + 2));
        for c in &lab.clients {
            let seat = &lab.host.session().seats[c.guest.pilot.unwrap()];
            assert_eq!(seat.sequence, c.sequence);
            assert_eq!(seat.sticks, Sticks::default());
            assert_eq!(throttle(&lab, c), 0.);
        }
    }
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_headless_authority_handles_four_changing_links() {
    // Resume an empty dedicated server. P1 has the slowest link, so
    // another station starts the clock before the original pilot returns.
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut writer = Writer::new(&craft, Site::Orbit).unwrap();
    writer.tickets[0] = Some(Ticket([0; 16]));
    writer.leave(0);
    let listener = host::Listener::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let host = Host::start(listener, writer, None);
    let epoch = Instant::now();
    let clients = [500, 20, 80, 180]
        .into_iter()
        .enumerate()
        .map(|(id, ms)| {
            let path = Path { ms, jitter: true };
            Client::new(&host, &craft, Ticket([id as u8; 16]), path, epoch)
        })
        .collect();
    let mut lab = Lab {
        host,
        clients,
        epoch,
        wall: 0,
        direct: true,
        stats: Stats::default(),
    };
    lab.until(|l| {
        l.clients
            .iter()
            .all(|c| c.guest.current().is_some_and(|(s, _)| s.active == 0b1111))
    });
    assert_eq!(lab.clients[0].guest.pilot, Some(0));
    for frame in 0..360 {
        if frame == 180 {
            lab.clients[0].path.ms = 20;
            lab.clients[1].path.ms = 500;
        }
        let now = lab.now();
        for c in &mut lab.clients {
            let id = c.guest.pilot.unwrap();
            if frame % 4 == 0 {
                c.send(
                    Command::Sticks(Sticks {
                        analog: [((frame + id) % 95) as i8 - 47, 0],
                        ..Sticks::default()
                    }),
                    now,
                    lab.wall,
                );
            }
        }
        lab.tick(true);
    }
    let now = lab.now();
    for c in &mut lab.clients {
        let id = c.guest.pilot.unwrap();
        c.send(Command::Sticks(Sticks::default()), now, lab.wall);
        c.send(Command::Throttle((id + 1) as f64 / 8.), now, lab.wall);
    }
    for _ in 0..120 {
        lab.tick(true);
    }
    lab.finish();
    let game = lab.host.session();
    assert_eq!(lab.stats.server.steps, game.tick(), "server predicted");
    assert_eq!(lab.stats.repairs, 0);
    for c in &lab.clients {
        let id = c.guest.pilot.unwrap();
        assert_eq!(game.seats[id].sequence, c.sequence);
        assert_eq!(game.seats[id].sticks, Sticks::default());
        assert_eq!(
            game.world().ship(id).unwrap().throttle,
            (id + 1) as f64 / 8.
        );
    }
    eprintln!(
        "DEDICATED,{},{}",
        lab.stats.server.summary(),
        lab.stats.pilots.summary()
    );
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_a_late_join_receives_the_uncommitted_controls_after_its_checkpoint() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut lab = Lab::new(
        &craft,
        2,
        Path {
            ms: 500,
            jitter: false,
        },
        false,
    );
    lab.until(Lab::ready);
    while lab.wall < 180 {
        lab.tick(true);
    }
    let stamp = lab.host.predicted().brief(0).unwrap().seen;
    lab.host
        .send(Order {
            seen: stamp,
            sequence: 1,
            input: Input::Flight(Command::Throttle(0.35)),
        })
        .unwrap();
    // The immediate broadcast is over. A new guest receives a checkpoint
    // before the host executes the control already in its pending queue.
    lab.clients.push(Client::new(
        &lab.host,
        &craft,
        Ticket([2; 16]),
        Path {
            ms: 20,
            jitter: false,
        },
        lab.now(),
    ));
    lab.until(|l| {
        l.clients[1]
            .guest
            .predicted()
            .is_some_and(|(s, _)| s.tick() > stamp.tick)
    });
    let joiner = &lab.clients[1].guest;
    assert_eq!(lab.host.session().seats[0].sequence, 0);
    assert_eq!(joiner.current().unwrap().0.seats[0].sequence, 0);
    assert_eq!(joiner.predicted().unwrap().0.world().throttle, 0.35);
    for _ in 0..100 {
        lab.tick(true);
    }
    lab.finish();
    assert_eq!(lab.host.session().seats[0].sequence, 1);
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_a_four_second_downlink_gap_replays_live_controls_without_a_repair() {
    downlink_gap(None, 0);
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_a_burst_split_across_polls_preserves_a_replay_catching_up_at_double_speed() {
    downlink_gap(Some(2), 0);
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_a_replay_that_only_keeps_pace_after_a_burst_requests_a_checkpoint() {
    downlink_gap(Some(1), 1);
}

fn downlink_gap(replay_steps: Option<usize>, expected_repairs: usize) {
    let mut lab = Lab::new(
        &Craft::decode("KSP7 0 AaBaDa").unwrap(),
        4,
        Path {
            ms: 80,
            jitter: true,
        },
        true,
    );
    lab.until(Lab::ready);
    let id = lab.clients[0].guest.pilot.unwrap();
    let ship = lab.host.session().seats[id].ship;
    let now = lab.now();
    lab.clients[0].send(Command::Throttle(0.5), now, lab.wall);
    lab.until(|l| {
        l.clients[0]
            .guest
            .current()
            .is_some_and(|(s, _)| s.seats[id].sequence == 1)
    });
    let cursor = lab.host.writer.cursor;
    let start = lab.wall;
    lab.clients[0]
        .relay
        .hold_control_downlink_until(start + 241);
    lab.clients[0].guest.replay.steps_per_poll = replay_steps;
    for frame in 0..240 {
        let now = lab.now();
        // The other pilots keep flying. Their direct hints can still
        // arrive out of order while the reliable control stream is held.
        for (i, client) in lab.clients[1..].iter_mut().enumerate() {
            client.send(
                Command::Sticks(Sticks {
                    analog: [((frame + i) % 95) as i8 - 47, 0],
                    ..Sticks::default()
                }),
                now,
                lab.wall,
            );
        }
        if frame == 180 {
            // The displayed stamp is too old to stage or increase thrust.
            // The same pilot can still cut the engine over the live uplink.
            for cmd in [Command::Stage, Command::Throttle(1.), Command::Throttle(0.)] {
                lab.clients[0].send(cmd, now, lab.wall);
            }
        }
        lab.tick(true);
    }
    assert!(lab.stats.max_view_age > 180 && lab.stats.max_verified_age > 180);
    assert_eq!(lab.host.session().seats[id].sequence, 4);
    assert_eq!(lab.host.session().world().ship(ship).unwrap().throttle, 0.);
    assert_eq!(lab.clients[0].guest.last_rejection(), 0);
    lab.until(|l| {
        let guest = &l.clients[0].guest;
        guest.last_rejection() == 3
            && guest.current().is_some_and(|(s, _)| {
                s.seats[id].sequence == 4 && l.host.session().tick() - s.tick() <= 12
            })
    });
    let recovered = lab.wall - start - 240;
    let now = lab.now();
    lab.clients[0].send(Command::Throttle(0.25), now, lab.wall);
    for _ in 0..120 {
        lab.tick(true);
    }
    lab.finish();
    assert_eq!(lab.host.writer.cursor - cursor, 2 * 240 + 2);
    assert_eq!(
        lab.host.session().world().ship(ship).unwrap().throttle,
        0.25
    );
    assert_eq!(lab.stats.rejections, 2);
    assert_eq!(lab.stats.repairs, expected_repairs);
    eprintln!("Downlink restored to within 12 committed ticks in {recovered} polls");
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_one_way_control_timeouts_release_the_pilot_and_allow_rejoin() {
    for uplink in [true, false] {
        one_way_timeout(uplink);
    }
}

fn one_way_timeout(uplink: bool) {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let path = Path {
        ms: 20,
        jitter: false,
    };
    let mut lab = Lab::new(&craft, 3, path, false);
    lab.until(Lab::ready);
    let now = lab.now();
    lab.clients[0].send(Command::Throttle(0.5), now, lab.wall);
    lab.until(|l| l.host.session().seats[1].sequence == 1);
    let game = lab.host.session();
    let old = game.brief(1).unwrap().seen;
    let ship = game.seats[1].ship;
    let cursor = lab.host.writer.cursor;
    let start = lab.wall;
    let now = lab.now();
    if uplink {
        lab.clients[0].relay.hold_uplink_until(start + 360);
    } else {
        lab.clients[0]
            .relay
            .hold_control_downlink_until(start + 360);
    }
    lab.clients[0].send(Command::Throttle(1.), now, start);

    // Only one direction has failed. Clocks or inputs still reach the far side.
    for _ in 0..180 {
        lab.tick(true);
    }
    let guest_tick = lab.clients[0].guest.current().unwrap().0.tick();
    if uplink {
        assert!(guest_tick > old.tick);
        assert_eq!(lab.host.session().world().ship(ship).unwrap().throttle, 0.5);
        while lab.host.session().brief(1).is_some() {
            assert!(lab.wall < start + 340, "the silent uplink kept its seat");
            lab.tick(true);
        }
    } else {
        assert!(guest_tick <= old.tick);
        assert!(lab.stats.max_view_age > 120);
        assert!(lab.stats.max_verified_age > 120);
        assert_eq!(lab.host.session().world().ship(ship).unwrap().throttle, 1.);
        loop {
            assert!(lab.wall < start + 340, "the guest kept a frozen cockpit");
            if let Err(e) = lab.try_tick(true) {
                assert_eq!(e.kind(), io::ErrorKind::TimedOut);
                break;
            }
        }
        // Keepalives on the live uplink still reach the host.
        assert!(lab.host.session().brief(1).is_some());
    }
    assert!(lab.wall >= start + 280, "premature timeout");
    // Drop the expired link and its held bytes before pumping it again.
    lab.clients.remove(0);
    lab.until(|l| {
        l.clients[0].guest.current().is_some_and(|(s, id)| {
            id == 2 && s.active == 0b101 && s.world().ship(ship).unwrap().throttle == 0.
        })
    });
    assert_eq!(lab.host.writer.cursor, cursor + 1 + u64::from(!uplink));
    assert_eq!(lab.host.session().world().ship(ship).unwrap().throttle, 0.);

    lab.clients.insert(
        0,
        Client::new(&lab.host, &craft, Ticket([1; 16]), path, lab.now()),
    );
    lab.until(|l| l.clients[0].guest.current().is_some());
    let (game, pilot) = lab.clients[0].guest.current().unwrap();
    assert_eq!((pilot, game.seats[pilot].ship), (1, ship));
    assert_eq!(game.seats[pilot].term, old.lease + 1);

    let now = lab.now();
    lab.clients[0]
        .guest
        .send_at(
            Order {
                seen: old,
                sequence: 99,
                input: Input::Flight(Command::Sticks(Sticks::default())),
            },
            now,
        )
        .unwrap();
    lab.until(|l| l.clients[0].guest.last_rejection() == 99);
    assert_eq!(lab.host.session().seats[1].sequence, 0);
    let now = lab.now();
    lab.clients[0].send(Command::Throttle(0.25), now, lab.wall);
    lab.until(|l| l.host.session().seats[1].sequence == 1);
    lab.finish();
    assert_eq!(
        lab.host.session().world().ship(ship).unwrap().throttle,
        0.25
    );
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_rejoin_after_the_first_checkpoint_is_interrupted() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let path = Path {
        ms: 80,
        jitter: false,
    };
    let ticket = Ticket([2; 16]);
    let mut lab = Lab::new(&craft, 2, path, false);
    lab.until(Lab::ready);
    let mut newcomer = Client::new(&lab.host, &craft, ticket, path, lab.now());
    newcomer.relay.hold_checkpoint_until(u64::MAX);
    lab.clients.push(newcomer);
    let observed = |lab: &Lab, active| {
        lab.clients[0]
            .guest
            .current()
            .is_some_and(|(s, _)| s.active == active)
    };
    lab.until(|l| observed(l, 0b111) && l.clients[1].guest.download.is_some());
    let first_marker = lab.wall;
    let original = lab.host.session().brief(2).unwrap();
    assert_eq!(original.active, 0b111);
    assert_eq!(lab.host.session().ships().count(), 3);
    for _ in 0..90 {
        lab.tick(true);
        assert!(lab.clients[1].guest.current().is_none());
    }

    // Both sockets and the delayed checkpoint bytes disappear with this attempt.
    drop(lab.clients.pop().unwrap());
    lab.until(|l| observed(l, 0b011));
    assert_eq!(lab.host.session().ships().count(), 3);

    let retry = Client::new(&lab.host, &craft, ticket, path, lab.now());
    lab.clients.push(retry);
    lab.until(|l| l.ready() && observed(l, 0b111));
    assert!(
        lab.wall - first_marker < 300,
        "retry took five virtual seconds"
    );
    let (game, pilot) = lab.clients[1].guest.current().unwrap();
    let resumed = game.brief(pilot).unwrap();
    assert_eq!(pilot, 2);
    assert_eq!(resumed.active, 0b111);
    assert_eq!(resumed.ship, original.ship);
    assert_eq!(resumed.seen.lease, original.seen.lease + 1);
    assert_eq!(game.ships().count(), 3);
    let now = lab.now();
    lab.clients[1].send(Command::Throttle(0.25), now, lab.wall);
    lab.until(|l| l.host.session().seats[2].sequence == 1);
    lab.finish();
    assert_eq!(lab.stats.repairs, 0);
    assert_eq!(lab.stats.rejections, 0);
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_a_stalled_uplink_still_delivers_engine_cutoff() {
    let mut lab = Lab::new(
        &Craft::decode("KSP7 0 AaBaDa").unwrap(),
        2,
        Path {
            ms: 20,
            jitter: false,
        },
        false,
    );
    lab.until(Lab::ready);
    let now = lab.now();
    lab.clients[0].send(Command::Throttle(0.5), now, lab.wall);
    lab.until(|l| l.host.session().seats[1].sequence == 1);
    let cursor = lab.host.writer.cursor;
    let start = lab.wall;
    let now = lab.now();
    let pilot = &mut lab.clients[0];
    // The control connection resumes after the ordinary stamp deadline,
    // before the connection timeout. The downlink stays live throughout.
    pilot.relay.hold_uplink_until(start + 150);
    pilot.send(Command::Throttle(1.), now, start);
    pilot.send(Command::Stage, now, start);
    pilot.send(Command::Throttle(0.), now, start);
    for _ in 0..149 {
        lab.tick(true);
    }
    assert_eq!(lab.host.session().world().ship(1).unwrap().throttle, 0.5);
    for _ in 0..90 {
        lab.tick(true);
    }
    lab.finish();
    assert_eq!(lab.host.session().world().ship(1).unwrap().throttle, 0.);
    assert_eq!(lab.host.session().seats[1].sequence, 4);
    assert_eq!(lab.host.writer.cursor, cursor + 1, "only cutoff can commit");
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_damaged_compressed_patch_falls_back_to_one_full_transfer() {
    let path = Path {
        ms: 80,
        jitter: false,
    };
    let mut lab = Lab::new(&Craft::docking_trainer(), 2, path, false);
    lab.until(Lab::ready);
    for _ in 0..120 {
        lab.tick(true);
    }
    let release = lab.wall + 90;
    let c = &mut lab.clients[0];
    c.relay.hold_checkpoint_until(release);
    let start = c.relay.checkpoint_bytes();
    c.guest.replay.game.as_mut().unwrap().run.sim.throttle = 0.9;
    c.guest.repair(true).unwrap();
    lab.until(|l| {
        let c = &l.clients[0];
        c.guest.download.is_some() && c.relay.checkpoint_bytes() >= start + 7
    });
    assert!(lab.wall < release);
    let c = &mut lab.clients[0];
    assert!(c.guest.download.as_ref().unwrap().is_patch());
    c.relay.damage_held_block();
    lab.until(|l| l.clients[0].guest.waiting);
    assert!(lab.clients[0].guest.baseline.is_empty());
    lab.until(Lab::ready);
    lab.finish();
    assert_eq!(lab.stats.repairs, 2);
    assert_eq!(lab.clients[0].guest.checkpoints_started(), 3);
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_full_replay_queue_during_download_resumes_from_a_fresh_checkpoint() {
    let mut lab = Lab::new(
        &Craft::decode("KSP7 0 AaBaDa").unwrap(),
        2,
        Path {
            ms: 80,
            jitter: false,
        },
        false,
    );
    lab.until(Lab::ready);
    let release = lab.wall + 90;
    let client = &mut lab.clients[0];
    client.relay.hold_checkpoint_until(release);
    client.guest.repair(false).unwrap();
    lab.until(|l| l.clients[0].guest.download.is_some());
    let guest = &mut lab.clients[0].guest;
    let first = guest.download.as_ref().unwrap().tick;
    let clock = wire::Clock::default().encode();
    while guest.replay.queue(&clock) {}
    // The next real clock cannot fit. Keep draining the old transfer
    // without applying this suffix or retaining its allocation.
    lab.until(|l| l.clients[0].guest.waiting);
    lab.host
        .send(Order {
            seen: lab.host.predicted().brief(0).unwrap().seen,
            sequence: 1,
            input: Input::Flight(Command::Throttle(0.4)),
        })
        .unwrap();
    while lab.wall + 1 < release {
        lab.tick(true);
        let guest = &lab.clients[0].guest;
        assert_eq!(guest.download.as_ref().unwrap().tick, first);
        assert_eq!(guest.replay.pending.capacity(), 0);
        assert!(guest.current().is_none());
    }
    lab.until(Lab::ready);
    lab.finish();
    assert_eq!(lab.stats.repairs, 2, "overflow requires a second request");
    assert_eq!(
        lab.clients[0].guest.current().unwrap().0.world().throttle,
        0.4
    );
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_new_checkpoint_overtakes_a_stalled_payload_and_preserves_later_controls() {
    let mut lab = Lab::new(
        &Craft::decode("KSP7 0 AaBaDa").unwrap(),
        2,
        Path {
            ms: 80,
            jitter: false,
        },
        false,
    );
    lab.until(Lab::ready);
    let release = lab.wall + 120;
    let client = &mut lab.clients[0];
    client.relay.hold_checkpoint_until(release);
    client.guest.repair(true).unwrap();
    lab.until(|l| l.clients[0].guest.download.is_some());
    let first = lab.clients[0].guest.download.as_ref().unwrap().tick;
    lab.host
        .send(Order {
            seen: lab.host.predicted().brief(0).unwrap().seen,
            sequence: 1,
            input: Input::Flight(Command::Throttle(0.2)),
        })
        .unwrap();
    lab.until(|l| l.host.session().seats[0].sequence == 1);

    // Model an exhausted delivery history. The server must supersede
    // this entire prefix with a full image, never parse or forward it.
    // Its first upload is already in the relay, unread by the guest.
    assert!(lab.host.writer.history.is_empty());
    lab.host.writer.history.resize(MAX_HISTORY + 1, 0);
    lab.until(|l| {
        l.clients[0]
            .guest
            .download
            .as_ref()
            .is_some_and(|d| d.tick > first)
    });
    assert!(lab.wall < release);
    assert!(lab.clients[0].guest.current().is_none());
    lab.host
        .send(Order {
            seen: lab.host.predicted().brief(0).unwrap().seen,
            sequence: 2,
            input: Input::Flight(Command::Throttle(0.65)),
        })
        .unwrap();
    lab.until(|l| {
        l.clients[0]
            .guest
            .current()
            .is_some_and(|(s, _)| s.seats[0].sequence == 2)
    });
    lab.finish();
    assert_eq!(lab.host.session().world().throttle, 0.65);
    assert_eq!(lab.stats.repairs, 1, "unexpected additional repair");
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_live_controls_survive_a_slow_checkpoint_on_the_other_socket() {
    let mut lab = Lab::new(
        &Craft::decode("KSP7 0 AaBaDa").unwrap(),
        2,
        Path {
            ms: 500,
            jitter: false,
        },
        false,
    );
    lab.until(Lab::ready);
    while lab.wall < 180 {
        lab.tick(true);
    }
    let start = lab.wall;
    let c = &mut lab.clients[0];
    c.relay.hold_checkpoint_until(start + 150);
    c.guest.replay.game.as_mut().unwrap().run.sim.throttle = 0.9;
    c.guest.repair(true).unwrap();
    while lab.wall < start + 115 {
        lab.tick(true);
    }
    let guest = &lab.clients[0].guest;
    assert!(guest.download.is_some() && guest.current().is_none());
    let stamp = lab.host.predicted().brief(0).unwrap().seen;
    lab.host
        .send(Order {
            seen: stamp,
            sequence: 1,
            input: Input::Flight(Command::Throttle(0.35)),
        })
        .unwrap();
    while lab.wall < start + 149 {
        lab.tick(true);
    }
    let guest = &lab.clients[0].guest;
    assert!(guest.download.is_some() && !guest.replay.pending.is_empty());
    // Send a release from the frozen cockpit just before restore.
    // Its preview must survive replacement of the local checkpoint.
    let now = lab.now();
    let target = guest.sync.present(now);
    lab.clients[0].send(Command::Sticks(Sticks::default()), now, lab.wall);
    lab.until(|l| {
        let guest = &l.clients[0].guest;
        guest
            .current()
            .is_some_and(|(s, _)| s.tick() == guest.replay.prediction.latest())
            && guest
                .predicted()
                .is_some_and(|(s, _)| s.tick() > target.max(stamp.tick))
    });
    let guest = &lab.clients[0].guest;
    // The hint crossed the live channel during download. Its authoritative
    // order and clock are still in transit when prediction catches up.
    assert_eq!(guest.current().unwrap().0.seats[0].sequence, 0);
    assert_eq!(guest.predicted().unwrap().0.world().throttle, 0.35);
    assert_eq!(guest.current().unwrap().0.seats[1].sequence, 0);
    assert_eq!(guest.predicted().unwrap().0.seats[1].sequence, 1);
    for _ in 0..90 {
        lab.tick(true);
    }
    lab.finish();
    assert_eq!(lab.host.session().seats[0].sequence, 1);
    assert_eq!(lab.host.session().seats[1].sequence, 1);
    assert_eq!(lab.stats.repairs, 1, "a second recovery was needed");
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_first_control_survives_the_initial_round_trip() {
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
        assert_eq!((rejected, sequence), (0, 1), "one way {ms} ms");
    }
}

#[test]
#[ignore = "requires loopback sockets"]
fn t10_a_slow_join_does_not_break_an_existing_pilots_clock() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut lab = Lab::new(
        &craft,
        2,
        Path {
            ms: 20,
            jitter: false,
        },
        false,
    );
    lab.until(Lab::ready);
    while lab.wall < 100 {
        lab.tick(true);
    }
    lab.clients.push(Client::new(
        &lab.host,
        &craft,
        Ticket([2; 16]),
        Path {
            ms: 500,
            jitter: false,
        },
        lab.now(),
    ));
    let mut sent = false;
    for _ in 0..220 {
        let now = lab.now();
        if lab.wall.is_multiple_of(12) && lab.clients[0].guest.predicted().is_some() {
            lab.clients[0].send(Command::Sas, now, lab.wall);
        }
        if !sent && lab.clients[1].guest.predicted().is_some() {
            lab.clients[1].send(Command::Sas, now, lab.wall);
            sent = true;
        }
        lab.tick(true);
    }
    assert!(sent);
    for _ in 0..90 {
        lab.tick(true);
    }
    lab.finish();
    for c in &lab.clients {
        assert_eq!(c.guest.last_rejection(), 0);
        assert_eq!(
            lab.host.session().seats[c.guest.pilot.unwrap()].sequence,
            c.sequence
        );
    }
}
