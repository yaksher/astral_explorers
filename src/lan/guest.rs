//! Checkpoint traffic and live orders use independent connections.
use super::*;

const MAX_BACKLOG: u64 = 60;

#[derive(Clone, Copy)]
struct ReplaySample {
    at: Instant,
    tick: u64,
    behind: u64,
}

#[cfg(test)]
#[derive(Default)]
struct GuestCounts {
    repair_requests: usize,
    rejections: u64,
    own_hints: u64,
}

pub struct Guest {
    link: Link,
    bulk: TcpStream,
    direct: Option<direct::Direct>,
    replay: Replay,
    pilot: Option<usize>,
    sync: timing::Sync,
    lag: Option<ReplaySample>,
    pub(super) refusals: Refusals,
    scratch: wire::ReceiveBuffer,
    checkpoints: u64,
    download: Option<bulk::Download>,
    baseline: Vec<u8>,
    waiting: bool,
    last_ping: Instant,
    token: u64,
    #[cfg(test)]
    counts: GuestCounts,
}

impl Guest {
    pub fn connect(
        address: SocketAddr,
        ticket: Ticket,
        craft: &Craft,
        site: Site,
    ) -> io::Result<Self> {
        let (link, bulk, direct) = transfer::connect(address, ticket, craft, site)?;
        Ok(Self {
            link,
            bulk,
            direct,
            replay: Replay::default(),
            pilot: None,
            sync: timing::Sync::default(),
            lag: None,
            refusals: Refusals::default(),
            scratch: wire::receive_buffer(),
            checkpoints: 0,
            download: None,
            baseline: Vec::new(),
            waiting: true,
            last_ping: Instant::now(),
            token: 0,
            #[cfg(test)]
            counts: GuestCounts::default(),
        })
    }

    /// The last completely verified host boundary. Headless observers can
    /// compare this while the cockpit predicts ahead.
    pub fn current(&self) -> Option<(&Session, usize)> {
        if !self.replay.verified {
            return None;
        }
        Some((self.replay.game.as_ref()?, self.pilot?))
    }

    pub fn predicted(&self) -> Option<(&Session, usize)> {
        let (session, pilot) = self.current()?;
        Some((self.replay.prediction.displayed(session), pilot))
    }

    pub fn receipt(&self) -> (u64, bool) {
        self.replay.receipt
    }

    /// Checkpoint markers received on this connection, including the
    /// initial join and any replacement while a transfer is in progress.
    pub fn checkpoints_started(&self) -> u64 {
        self.checkpoints
    }

    pub fn last_rejection(&self) -> u64 {
        self.refusals.latest
    }

    pub fn send(&mut self, order: Order) -> io::Result<()> {
        self.send_at(order, Instant::now())
    }

    fn send_at(&mut self, order: Order, now: Instant) -> io::Result<()> {
        let pilot = self.pilot.ok_or(io::ErrorKind::NotConnected)?;
        let tick = self.sync.present(now).max(order.seen.tick);
        let mut bytes = Vec::with_capacity(48);
        bytes.push(ORDER);
        wire::put_number(&mut bytes, tick);
        wire::encode(&mut bytes, &order)?;
        self.link.queue(&bytes)?;
        self.link.flush()?;
        self.refusals.sent(&order);
        if let Some(direct) = &self.direct {
            direct.send(&order, &bytes[1..]);
        }
        self.replay
            .prediction
            .local(Scheduled { tick, pilot, order });
        Ok(())
    }

    fn repair(&mut self, diverged: bool) -> io::Result<()> {
        // A slow transfer or a journal overflow can require a fresh
        // anchor. Neither counts as a failed replay of a full retry.
        let recovery = match (diverged, self.replay.recovery) {
            (true, Recovery::RetryingFull) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "LAN replay still diverged after a full checkpoint",
                ));
            }
            (true, Recovery::AwaitingProgress) => Recovery::RetryingFull,
            (_, Recovery::Healthy) => Recovery::AwaitingProgress,
            (false, stage) => stage,
        };
        self.baseline.clear();
        // A patch can decode correctly yet fail the host's first clock.
        // In that case ask for an independent image, without the old base.
        if diverged
            && self.replay.recovery == Recovery::Healthy
            && let Some(game) = &self.replay.game
        {
            self.baseline = checkpoint::encode(game)?;
        }
        self.link
            .queue(&bulk::request(self.checkpoints, &self.baseline))?;
        #[cfg(test)]
        {
            self.counts.repair_requests += 1;
        }
        self.link.flush()?;
        self.waiting = true;
        self.replay.recovery = recovery;
        self.lag = None;
        self.replay.abandon_suffix();
        Ok(())
    }

    fn receive(&mut self, now: Instant) -> io::Result<()> {
        self.link.receive(now, &mut self.scratch)?;
        for _ in 0..256 {
            let Some(mut frame) = self.link.next()? else {
                break;
            };
            let Some(me) = self.pilot else {
                if &take(&mut frame)? != TAG || frame.len() != 1 || frame[0] as usize >= PILOTS {
                    return Err(invalid());
                }
                self.pilot = Some(frame[0] as usize);
                self.sync
                    .welcome(now.saturating_duration_since(self.last_ping));
                continue;
            };
            match frame {
                [ENDPOINTS, endpoints @ ..] if endpoints.len() == PILOTS * 6 => {
                    if let Some(direct) = &mut self.direct {
                        for (pilot, record) in endpoints.chunks_exact(6).enumerate() {
                            let ip: [u8; 4] = record[..4].try_into().unwrap();
                            let port = u16::from_le_bytes(record[4..].try_into().unwrap());
                            direct.update(
                                pilot,
                                (pilot != me && port != 0).then(|| SocketAddr::from((ip, port))),
                            );
                        }
                    }
                    continue;
                }
                [HINT, id, bytes @ ..] => {
                    #[cfg(test)]
                    if *id as usize == me {
                        self.counts.own_hints += 1;
                    }
                    let mut data = bytes;
                    let tick = wire::number(&mut data)?;
                    self.replay.prediction.relay(Scheduled {
                        tick,
                        pilot: *id as usize,
                        order: wire::decode(data)?,
                    });
                    continue;
                }
                [REJECT, id, bytes @ ..] if bytes.len() == 16 => {
                    let mut data = bytes;
                    let lease = u64::from_le_bytes(take(&mut data)?);
                    let sequence = u64::from_le_bytes(take(&mut data)?);
                    self.replay.prediction.reject(*id as usize, lease, sequence);
                    if *id as usize == me {
                        self.refusals.reject(lease, sequence);
                        #[cfg(test)]
                        {
                            self.counts.rejections += 1;
                        }
                    }
                    continue;
                }

                [SNAPSHOT, marker @ ..] => {
                    let mut download = bulk::Download::start(marker, now)?;
                    if let Some(previous) = self.download.take() {
                        download.supersede(previous)?;
                    }
                    // TCP orders the markers even when the payloads lag.
                    self.checkpoints += 1;
                    if !download.is_patch() {
                        self.baseline = Vec::new();
                    }
                    self.replay.prediction.seal_inputs(download.tick);
                    self.download = Some(download);
                    self.waiting = false;
                    self.replay.abandon_suffix();
                    continue;
                }
                [CLOCK, ..] => {
                    let clock = wire::Clock::decode(frame)?;
                    self.replay.prediction.seal_inputs(clock.tick);
                    self.sync.observe(clock.tick, clock.delay, clock.rtt, now);
                    self.token = clock.probe;
                }
                [SPAWN | RETURN | LEAVE | ORDER | WARP_REDUCTION, ..] => {}
                _ => return Err(invalid()),
            }
            if !self.waiting && !self.replay.queue(frame) {
                // Consume the old payload before requesting another anchor.
                self.replay.abandon_suffix();
                self.waiting = true;
                if self.download.is_none() {
                    self.repair(false)?;
                    break;
                }
            }
        }
        if self.token != 0
            || (self.pilot.is_some()
                && now.saturating_duration_since(self.last_ping) >= Duration::from_secs(1))
        {
            let mut ping = [KEEPALIVE; 9];
            ping[1..].copy_from_slice(&self.token.to_le_bytes());
            self.link.queue(&ping)?;
            self.last_ping = now;
            self.token = 0;
        }
        self.link.flush()
    }

    fn restore(&mut self, now: Instant) -> io::Result<()> {
        let Some(download) = &mut self.download else {
            return Ok(());
        };
        if !download.poll(&mut self.bulk, &mut self.scratch, now)? {
            return Ok(());
        }
        let download = self.download.take().unwrap();
        if self.waiting {
            return self.repair(false);
        }
        let patch = download.is_patch();
        let cursor = download.cursor;
        let game = match download.finish(std::mem::take(&mut self.baseline)) {
            Ok(game) => game,
            Err(_) if patch => return self.repair(false),
            Err(e) => return Err(e),
        };
        if game.brief(self.pilot.ok_or_else(invalid)?).is_none() {
            return Err(invalid());
        }
        self.replay.restored_at = game.tick();
        self.replay.game = Some(game);
        self.replay.cursor = cursor;
        self.replay.prediction.rebase();
        self.lag = None;
        Ok(())
    }

    pub fn poll(&mut self, now: Instant) -> io::Result<()> {
        self.receive(now)?;
        self.restore(now)?;
        if let Some(direct) = &self.direct {
            direct.poll(|pilot, tick, order| {
                self.replay
                    .prediction
                    .hint(Scheduled { pilot, tick, order });
            });
        }
        if self.waiting || self.download.is_some() {
            return Ok(());
        }
        let started = Instant::now();
        let replayed = match self.replay.catch_up(|_| started.elapsed()) {
            Err(e) if e.kind() == io::ErrorKind::InvalidData => return self.repair(true),
            Err(e) => return Err(e),
            Ok(steps) => steps,
        };
        if let Some(base) = &self.replay.game {
            let behind = self.replay.prediction.latest().saturating_sub(base.tick());
            if behind > MAX_BACKLOG {
                let sample = ReplaySample {
                    at: now,
                    tick: base.tick(),
                    behind,
                };
                let previous = self.lag.get_or_insert(sample);
                let elapsed = now.saturating_duration_since(previous.at);
                if elapsed >= Duration::from_secs(1) {
                    // A burst after a stall can span several reads. Its first
                    // clock understates the backlog. Keep replaying if the gap
                    // is closing or we are overtaking the 60 Hz host.
                    let advanced = sample.tick.saturating_sub(previous.tick);
                    if behind >= previous.behind && advanced as f64 <= 60. * elapsed.as_secs_f64() {
                        return self.repair(false);
                    }
                    *previous = sample;
                }
            } else {
                self.lag = None;
            }
            // A later received clock can retire previews before its
            // commands have been replayed. Do not extend a forecast
            // through that known suffix using the old controls. An
            // unsealed tail still has its previews and can be predicted.
            // If replay used the extra step, don't also force a third
            // expensive step for prediction on the same poll.
            if self.replay.verified
                && self.replay.queued_clocks == 0
                && (replayed < 2 || started.elapsed() < step_budget(replayed))
            {
                self.replay
                    .prediction
                    .advance(base, self.sync.present(now), started);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "latency.rs"]
mod latency;

#[cfg(test)]
mod tests {
    use super::*;

    fn connect(count: usize) -> (Host, Vec<Guest>) {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &craft, Site::Orbit).unwrap();
        for _ in 0..75 {
            host.poll(Instant::now()).unwrap();
        }
        let mut guests = (1..=count)
            .map(|id| {
                Guest::connect(
                    host.address().unwrap(),
                    Ticket([id as u8; 16]),
                    &craft,
                    Site::Orbit,
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        let until = Instant::now() + Duration::from_secs(5);
        while guests
            .iter()
            .any(|g| g.current().is_none_or(|(s, _)| s.seats.len() != count + 1))
        {
            assert!(Instant::now() < until);
            host.poll(Instant::now()).unwrap();
            for g in &mut guests {
                g.poll(Instant::now()).unwrap();
            }
        }
        (host, guests)
    }

    fn throttle(guest: &Guest) -> Order {
        let (s, id) = guest.current().unwrap();
        Order {
            seen: s.brief(id).unwrap().seen,
            sequence: 1,
            input: Input::Flight(Command::Throttle(0.6)),
        }
    }

    fn queue_order(guest: &mut Guest, tick: u64, order: &Order) {
        let mut bytes = vec![ORDER];
        wire::put_number(&mut bytes, tick);
        wire::encode(&mut bytes, order).unwrap();
        guest.link.queue(&bytes).unwrap();
    }

    #[test]
    #[ignore = "opens loopback TCP and UDP sockets"]
    fn t10_guests_predict_directly_while_the_host_is_idle() {
        let (host, mut guests) = connect(2);
        let id = guests[0].pilot.unwrap();
        let order = throttle(&guests[0]);
        guests[0].send(order).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let observer = &mut guests[1];
        while observer
            .predicted()
            .is_none_or(|(s, _)| s.world().ship(id).unwrap().throttle != 0.6)
        {
            assert!(Instant::now() < deadline);
            observer.poll(Instant::now()).unwrap();
            std::thread::yield_now();
        }
        assert_eq!(host.session().world().ship(id).unwrap().throttle, 0.);
        assert_eq!(
            observer
                .current()
                .unwrap()
                .0
                .world()
                .ship(id)
                .unwrap()
                .throttle,
            0.
        );
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_expired_stage_is_rejected_but_a_late_setpoint_can_still_take_effect() {
        let (mut host, mut guests) = connect(1);
        let guest = &mut guests[0];
        let id = guest.pilot.unwrap();
        let mut order = throttle(guest);
        order.seen.tick -= 1;
        let cursor = host.writer.cursor;
        // Put the edge last so its rejection also proves the setpoint has
        // arrived over the same pipe before we advance the host clock.
        for (sequence, command) in [(1, Command::Throttle(0.6)), (2, Command::Stage)] {
            order.sequence = sequence;
            order.input = Input::Flight(command);
            queue_order(guest, order.seen.tick, &order);
        }
        guest.link.flush().unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while guest.last_rejection() != 2 {
            assert!(Instant::now() < deadline);
            host.service(Instant::now()).unwrap();
            guest.poll(Instant::now()).unwrap();
        }
        assert_eq!(host.writer.cursor, cursor);
        assert_eq!(guest.counts.own_hints, 1, "missing retimed preview");
        host.poll(Instant::now()).unwrap();
        assert_eq!(host.session().seats[id].sequence, 1);
        assert_eq!(host.session().world().ship(id).unwrap().throttle, 0.6);
        assert_eq!(host.writer.cursor, cursor + 1);
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_unread_refusal_cannot_erase_a_retried_preview() {
        let (mut host, mut peers) = connect(1);
        let guest = &mut peers[0];
        let mut retry = throttle(guest);
        retry.input = Input::Flight(Command::Sas);
        let expired = retry.seen.tick - 1;
        let sent = Instant::now();
        let seen = sent + Duration::from_millis(100);
        guest.sync = timing::Sync::default();
        guest.sync.observe(host.session().tick(), 3, 2, sent);
        // Retry before reading the refusal of the first attempt. A
        // second expired edge fences all replies on the same stream.
        queue_order(guest, expired, &retry);
        guest.send_at(retry.clone(), sent).unwrap();
        retry.sequence = 2;
        queue_order(guest, expired, &retry);
        guest.link.flush().unwrap();
        let deadline = sent + Duration::from_secs(3);
        while guest.last_rejection() != 2 {
            assert!(Instant::now() < deadline);
            host.service(sent).unwrap();
            guest.poll(seen).unwrap();
        }
        assert_eq!(guest.counts.rejections, 2);
        assert_eq!(guest.counts.own_hints, 1);
        let (game, id) = guest.predicted().unwrap();
        assert_eq!(game.seats[id].sequence, 1);
        assert_eq!(host.session().seats[id].sequence, 0);
        while host.session().seats[id].sequence == 0 {
            assert!(Instant::now() < deadline);
            host.poll(seen).unwrap();
            guest.poll(seen).unwrap();
        }
        assert_eq!(host.session().seats[id].sequence, 1);
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_received_authority_takes_priority_over_a_new_forecast() {
        let (_host, mut peers) = connect(1);
        let guest = &mut peers[0];
        let order = throttle(guest);
        let (base, pilot) = guest.current().unwrap();
        let mut expected = base.clone();
        let boundary = base.tick();
        let cursor = guest.replay.cursor;
        let seal = wire::Clock {
            tick: boundary,
            cursor,
            digest: checkpoint::digest(base),
            ..Default::default()
        };
        guest.replay.prediction = Prediction::default();
        // Fill a poll's record budget with valid seals. The host has also
        // committed a burn in the queued suffix. The next live clock has
        // already retired its speculative hint.
        let first = seal.encode();
        for _ in 0..JOURNAL_FRAMES_PER_POLL {
            assert!(guest.replay.queue(&first));
        }
        let mut event = vec![ORDER];
        wire::put_number(&mut event, boundary);
        event.push(pilot as u8);
        wire::encode(&mut event, &order).unwrap();
        assert!(guest.replay.queue(&event));
        assert!(expected.submit(pilot, order));
        expected.advance();
        let last = wire::Clock {
            tick: expected.tick(),
            cursor: cursor + 1,
            digest: checkpoint::digest(&expected),
            ..Default::default()
        };
        assert!(guest.replay.queue(&last.encode()));
        guest.replay.prediction.seal_inputs(last.tick);
        let now = Instant::now();
        guest.sync.observe(last.tick, 6, 4, now);
        let steps = STEPS.get();
        guest.poll(now).unwrap();
        assert!(!guest.replay.pending.is_empty());
        assert_eq!(guest.predicted().unwrap().0.tick(), boundary);
        assert_eq!(STEPS.get(), steps, "predicted across queued authority");
        let deadline = Instant::now() + Duration::from_secs(2);
        while !guest.replay.pending.is_empty() {
            assert!(Instant::now() < deadline);
            guest.poll(now).unwrap();
        }
        let confirmed = guest.current().unwrap().0;
        assert_eq!(checkpoint::digest(confirmed), last.digest);
        let predicted = guest.predicted().unwrap().0;
        assert!(predicted.tick() > boundary);
        assert_eq!(predicted.world().ship(pilot).unwrap().throttle, 0.6);

        // The next cutoff and its preview arrive before its clock.
        // Keep showing that preview without mutating the verified burn.
        let cutoff = Order {
            seen: confirmed.brief(pilot).unwrap().seen,
            sequence: 2,
            input: Input::Flight(Command::Throttle(0.)),
        };
        let mut event = vec![ORDER];
        wire::put_number(&mut event, last.tick);
        event.push(pilot as u8);
        wire::encode(&mut event, &cutoff).unwrap();
        guest.replay.prediction.relay(Scheduled {
            pilot,
            tick: last.tick,
            order: cutoff,
        });
        assert!(guest.replay.queue(&event));
        loop {
            assert!(Instant::now() < deadline);
            guest.poll(now).unwrap();
            assert_eq!(checkpoint::digest(guest.current().unwrap().0), last.digest);
            assert_eq!(guest.replay.cursor, last.cursor);
            let (predicted, _) = guest.predicted().unwrap();
            if predicted.world().ship(pilot).unwrap().throttle == 0. {
                break;
            }
        }
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_departing_pilots_uncommitted_pause_cannot_freeze_another_cockpit() {
        let (mut host, mut guests) = connect(2);
        let mut leaving = guests.pop().unwrap();
        let mut observer = guests.pop().unwrap();
        let id = leaving.pilot.unwrap();
        let mut order = throttle(&leaving);
        order.input = Input::Flight(Command::Pause);
        let stop = host.session().tick() + 2;
        let mut bytes = vec![ORDER];
        wire::put_number(&mut bytes, stop);
        wire::encode(&mut bytes, &order).unwrap();
        leaving.link.queue(&bytes).unwrap();
        leaving.link.flush().unwrap();

        // Hear the immediate relay but do not let the host commit it.
        let deadline = Instant::now() + Duration::from_secs(3);
        let tip = |g: &Guest| g.replay.prediction.view(g.current().unwrap().0).tick();
        let now = Instant::now() + Duration::from_millis(100);
        loop {
            assert!(Instant::now() < deadline);
            host.service(now).unwrap();
            observer.poll(now).unwrap();
            if observer.current().is_some() && tip(&observer) == stop {
                break;
            }
        }
        drop(leaving);
        while host.session().brief(id).is_some() {
            assert!(Instant::now() < deadline);
            host.service(now).unwrap();
        }
        host.poll(now).unwrap();
        assert!(host.session().tick() <= stop);
        while observer
            .current()
            .is_none_or(|(s, _)| s.brief(id).is_some())
        {
            assert!(Instant::now() < deadline);
            observer.poll(now).unwrap();
        }
        for _ in 0..8 {
            observer.poll(now).unwrap();
        }
        assert!(
            tip(&observer) > stop,
            "a canceled pause still holds the forecast"
        );
        assert!(host.predicted().tick() > stop);
        assert_eq!(host.session().run.warp(), Warp::REALTIME);
    }

    #[test]
    #[ignore = "opens loopback TCP and UDP sockets"]
    fn t10_direct_hint_and_tcp_relay_reach_different_peers_before_commit() {
        let (mut host, mut guests) = connect(3);
        let [sender, direct_peer, relay_peer] = guests.as_mut_slice() else {
            unreachable!();
        };
        let pilot = sender.pilot.unwrap();
        let blocked = relay_peer.pilot.unwrap();
        let sink = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        sender
            .direct
            .as_mut()
            .unwrap()
            .update(blocked, Some(sink.local_addr().unwrap()));

        let start = Instant::now();
        let sent = start + Duration::from_secs_f64(1. / 60.);
        let received = sent + Duration::from_millis(100);
        let deadline = start + Duration::from_secs(3);
        let boundary = host.session().tick();
        let order = throttle(sender);
        sender.send_at(order, sent).unwrap();
        let visible = |guest: &Guest| {
            guest
                .predicted()
                .map(|(s, _)| s.world().ship(pilot).unwrap().throttle)
        };
        while visible(direct_peer) != Some(0.6) || visible(relay_peer).is_none() {
            assert!(Instant::now() < deadline, "direct peer missed the datagram");
            direct_peer.poll(received).unwrap();
            relay_peer.poll(received).unwrap();
            std::thread::yield_now();
        }
        // The sender actually transmitted the blocked copy as well.
        sink.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let (size, from) = sink.recv_from(&mut [0; 128]).unwrap();
        assert!(size > 0);
        assert_eq!(from.port(), sender.direct.as_ref().unwrap().port());
        assert_eq!(visible(relay_peer), Some(0.));

        while visible(relay_peer) != Some(0.6) {
            assert!(Instant::now() < deadline, "blocked peer missed the relay");
            host.service(Instant::now()).unwrap();
            direct_peer.poll(received).unwrap();
            relay_peer.poll(received).unwrap();
            std::thread::yield_now();
        }
        assert_eq!(visible(direct_peer), Some(0.6));
        assert_eq!(host.session().tick(), boundary);
        assert_eq!(host.session().world().ship(pilot).unwrap().throttle, 0.);

        while host.session().seats[pilot].sequence != 1 {
            assert!(
                Instant::now() < deadline,
                "host did not commit the throttle"
            );
            host.poll(Instant::now()).unwrap();
        }
        let expected = checkpoint::encode(host.session()).unwrap();
        for guest in [sender, direct_peer, relay_peer] {
            while guest
                .current()
                .is_none_or(|(s, _)| s.tick() != host.session().tick())
            {
                assert!(Instant::now() < deadline, "guest did not verify the commit");
                guest.poll(Instant::now().max(received)).unwrap();
                std::thread::yield_now();
            }
            assert!(checkpoint::encode(guest.current().unwrap().0).unwrap() == expected);
        }
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_simultaneous_guest_controls_relay_before_authority_advances() {
        let (mut host, mut guests) = connect(3);
        let boundary = host.session().tick();
        let cursor = host.writer.cursor;
        let target = boundary + 3;
        let sent = Instant::now();
        let received = sent + Duration::from_millis(100);
        let deadline = sent + Duration::from_secs(3);
        let demands = guests
            .iter()
            .zip([0.25, 0.5, 0.75])
            .map(|(guest, throttle)| (guest.pilot.unwrap(), throttle))
            .collect::<Vec<_>>();
        let demand =
            |s: &Session, pilot: usize| s.world().ship(s.seats[pilot].ship).unwrap().throttle;
        let all_applied = |s: &Session| {
            demands
                .iter()
                .all(|&(pilot, value)| demand(s, pilot) == value)
        };

        for (guest, &(_, value)) in guests.iter_mut().zip(&demands) {
            guest.direct = None;
            guest.sync = timing::Sync::default();
            guest.sync.observe(boundary, 3, 0, sent);
            let mut order = throttle(guest);
            order.input = Input::Flight(Command::Throttle(value));
            assert_eq!(guest.sync.present(sent).max(order.seen.tick), target);
            guest.send_at(order, sent).unwrap();
        }

        for (guest, &(pilot, value)) in guests.iter_mut().zip(&demands) {
            while guest
                .predicted()
                .is_none_or(|(s, _)| demand(s, pilot) != value)
            {
                assert!(Instant::now() < deadline, "missing local preview");
                guest.poll(received).unwrap();
                std::thread::yield_now();
            }
            let (s, _) = guest.predicted().unwrap();
            assert!(
                demands
                    .iter()
                    .all(|&(other, _)| other == pilot || demand(s, other) == 0.)
            );
        }

        // All orders target the same tick. Drain TCP without advancing the
        // host, since a nonblocking read can return just part of a frame.
        while guests
            .iter()
            .any(|guest| guest.predicted().is_none_or(|(s, _)| !all_applied(s)))
        {
            assert!(Instant::now() < deadline, "missing remote TCP preview");
            host.service(sent).unwrap();
            for guest in &mut guests {
                guest.poll(received).unwrap();
            }
            std::thread::yield_now();
        }
        assert_eq!(host.session().tick(), boundary);
        assert_eq!(host.writer.cursor, cursor);
        assert!(
            demands
                .iter()
                .all(|&(pilot, _)| demand(host.session(), pilot) == 0.)
        );

        while !all_applied(host.session()) {
            assert!(
                Instant::now() < deadline,
                "host did not commit the controls"
            );
            host.poll(Instant::now().max(received)).unwrap();
            if host.session().tick() <= target {
                assert_eq!(host.writer.cursor, cursor);
            }
        }
        assert_eq!(host.writer.cursor, cursor + 3);
        let expected = checkpoint::encode(host.session()).unwrap();
        for guest in &mut guests {
            while guest
                .current()
                .is_none_or(|(s, _)| s.tick() != host.session().tick())
            {
                assert!(Instant::now() < deadline, "guest did not verify the commit");
                guest.poll(Instant::now().max(received)).unwrap();
                std::thread::yield_now();
            }
            assert!(checkpoint::encode(guest.current().unwrap().0).unwrap() == expected);
        }
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_immediate_host_relay_predicts_before_the_control_deadline_without_udp() {
        let (mut host, mut guests) = connect(2);
        let id = guests[0].pilot.unwrap();
        for guest in &mut guests {
            guest.direct = None;
        }
        let order = throttle(&guests[0]);
        let start = Instant::now();
        // Include a tick of extrapolation at the sender. The host can
        // relay an input immediately even when its forecast has not yet
        // reached the timestamp at which that input should take effect.
        let sent = start + Duration::from_secs_f64(1. / 60.);
        let received = sent + Duration::from_millis(50);
        let target = guests[0].sync.present(sent).max(order.seen.tick);
        guests[0].send_at(order, sent).unwrap();
        // Service sockets without granting the host even one physics tick.
        let before = host.session().tick();
        let deadline = start + Duration::from_secs(3);
        for guest in &mut guests {
            while guest
                .predicted()
                .is_none_or(|(s, _)| s.world().ship(id).unwrap().throttle != 0.6)
            {
                assert!(
                    Instant::now() < deadline,
                    "pilot {:?}, rejected {}, tip {:?}",
                    guest.pilot,
                    guest.last_rejection(),
                    guest
                        .predicted()
                        .map(|(s, _)| (s.tick(), s.world().ship(id).unwrap().throttle))
                );
                // The sender must see the local input before the host
                // even reads it. The observer needs the immediate relay.
                if guest.pilot != Some(id) {
                    host.service(Instant::now()).unwrap();
                }
                guest.poll(received).unwrap();
                std::thread::yield_now();
            }
        }
        assert_eq!(host.session().tick(), before);
        assert_eq!(host.session().world().ship(id).unwrap().throttle, 0.);
        loop {
            assert!(Instant::now() < deadline);
            host.poll(Instant::now()).unwrap();
            let tip = host.predicted();
            assert!(
                host.session().tick() <= target,
                "preview arrived after commit"
            );
            assert_eq!(host.session().world().ship(id).unwrap().throttle, 0.);
            if tip.tick() > target {
                assert_eq!(tip.world().ship(id).unwrap().throttle, 0.6);
                break;
            }
            assert_eq!(tip.world().ship(id).unwrap().throttle, 0., "early throttle");
        }
        while host.session().tick() <= target {
            assert!(Instant::now() < deadline);
            host.poll(Instant::now()).unwrap();
        }
        assert_eq!(host.session().world().ship(id).unwrap().throttle, 0.6);
        for guest in &mut guests {
            while guest
                .current()
                .is_none_or(|(s, _)| s.tick() != host.session().tick())
            {
                assert!(Instant::now() < deadline);
                guest.poll(Instant::now().max(received)).unwrap();
            }
            assert_eq!(
                checkpoint::digest(guest.current().unwrap().0),
                checkpoint::digest(host.session())
            );
            assert_eq!(guest.counts.own_hints, 0, "redundant preview echo");
        }
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_a_persistent_replay_mismatch_stops_after_the_full_retry() {
        let (mut host, mut peers) = connect(1);
        let guest = &mut peers[0];
        guest.repair(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        for attempt in 1..=2 {
            while guest.waiting || guest.download.is_some() {
                assert!(Instant::now() < deadline);
                host.poll(Instant::now()).unwrap();
                guest.receive(Instant::now()).unwrap();
                guest.restore(Instant::now()).unwrap();
            }
            // Both images decode, but this build cannot reproduce even
            // the first clock after loading them.
            guest.replay.game.as_mut().unwrap().run.sim.throttle = 0.9;
            loop {
                assert!(Instant::now() < deadline);
                host.poll(Instant::now()).unwrap();
                let result = guest.poll(Instant::now());
                if result.is_err() || guest.waiting {
                    assert!(guest.current().is_none());
                    if attempt == 1 {
                        result.unwrap();
                        assert!(guest.baseline.is_empty());
                    } else {
                        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
                    }
                    break;
                }
            }
        }
        assert_eq!(guest.counts.repair_requests, 2);
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_failed_post_repair_clock_requires_an_independent_checkpoint() {
        let (mut host, mut peers) = connect(1);
        let guest = &mut peers[0];
        guest.repair(true).unwrap();
        assert!(!guest.baseline.is_empty());
        let deadline = Instant::now() + Duration::from_secs(3);
        while guest.waiting || guest.download.is_some() {
            assert!(Instant::now() < deadline);
            host.poll(Instant::now()).unwrap();
            guest.receive(Instant::now()).unwrap();
            guest.restore(Instant::now()).unwrap();
        }
        // Simulate a bad state surviving local decode, before the first
        // corresponding host clock can validate it.
        guest.replay.game.as_mut().unwrap().run.sim.throttle = 0.9;
        while !guest.waiting {
            assert!(Instant::now() < deadline);
            guest.poll(Instant::now()).unwrap();
        }
        assert!(guest.baseline.is_empty());
        while guest.current().is_none() || guest.replay.recovery != Recovery::Healthy {
            assert!(Instant::now() < deadline);
            host.poll(Instant::now()).unwrap();
            guest.poll(Instant::now()).unwrap();
        }
        assert_eq!(guest.counts.repair_requests, 2);
        assert_eq!(guest.current().unwrap().0.world().throttle, 0.);
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_damaged_guest_repairs_then_catches_up_to_a_live_burn() {
        let (mut host, mut peers) = connect(1);
        let mut guest = peers.pop().unwrap();
        let id = guest.pilot.unwrap();
        // Destroy both the local checkpoint and the transient copies,
        // forcing verified replay to detect a genuine desynchronization.
        guest.replay.prediction = Prediction::default();
        guest.replay.game.as_mut().unwrap().run.sim.throttle = 0.9;
        let deadline = Instant::now() + Duration::from_secs(5);
        while !guest.waiting {
            assert!(Instant::now() < deadline);
            host.poll(Instant::now()).unwrap();
            guest.poll(Instant::now()).unwrap();
        }
        assert!(!guest.baseline.is_empty());
        assert!(guest.current().is_none());
        let tick = host.session().tick();
        // Keep advancing after the checkpoint is sent. The later input
        // belongs to its suffix and must execute exactly once.
        for _ in 0..4 {
            host.poll(Instant::now()).unwrap();
        }
        let seen = host.session().brief(0).unwrap().seen;
        host.send(Order {
            seen,
            sequence: 1,
            input: Input::Flight(Command::Throttle(0.4)),
        })
        .unwrap();
        for _ in 0..12 {
            host.poll(Instant::now()).unwrap();
        }
        while guest
            .current()
            .is_none_or(|(s, _)| s.tick() != host.session().tick())
        {
            assert!(Instant::now() < deadline);
            guest.poll(Instant::now()).unwrap();
        }
        let (game, pilot) = guest.current().unwrap();
        assert_eq!(id, pilot);
        assert!(game.tick() > tick);
        assert_eq!(game.world().throttle, 0.4);
        assert_eq!(guest.replay.cursor, host.writer.cursor);
        assert_eq!(checkpoint::digest(game), checkpoint::digest(host.session()));
        assert!(host.writer.history.is_empty());
    }
}
