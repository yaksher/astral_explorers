//! Ordered authority. Immediate hints never mutate the committed session.
use super::*;

#[cfg(test)]
#[path = "checkpoint_bench.rs"]
mod checkpoint_bench;

#[cfg(test)]
#[path = "relay_bench.rs"]
mod relay_bench;

fn hint(input: &Scheduled) -> io::Result<Option<Vec<u8>>> {
    if !relayed(&input.order) {
        return Ok(None);
    }
    let mut frame = Vec::with_capacity(48);
    frame.extend([HINT, input.pilot as u8]);
    wire::put_number(&mut frame, input.tick);
    wire::encode(&mut frame, &input.order)?;
    Ok(Some(frame))
}

struct Peer {
    link: Link,
    bulk: TcpStream,
    pilot: usize,
    cursor: usize,
    // Bytes still to queue before the saved clock. A relative distance
    // survives compaction of the prefix shared with the other peers.
    journal_boundary: Option<(usize, wire::Clock)>,
    endpoint: Option<SocketAddr>,
    rtt: timing::Rtt,
    checkpoints: u64,
    repair: Option<Vec<u8>>,
    upload: Option<bulk::Upload>,
}

impl Peer {
    fn receive(
        &mut self,
        now: Instant,
        present: u64,
        scratch: &mut wire::ReceiveBuffer,
        batch: &mut Vec<Scheduled>,
    ) -> io::Result<()> {
        self.link.receive(now, scratch)?;
        for _ in 0..64 {
            let Some(frame) = self.link.next()? else {
                break;
            };
            match frame {
                [KEEPALIVE, token @ ..] if token.len() == 8 => {
                    self.rtt
                        .echo(u64::from_le_bytes(token.try_into().unwrap()), now);
                }
                [ORDER, bytes @ ..] => {
                    let mut bytes = bytes;
                    let tick = wire::number(&mut bytes)?;
                    let order = wire::decode(bytes)?;
                    self.rtt.input(present, tick, now);
                    batch.push(Scheduled {
                        tick,
                        pilot: self.pilot,
                        order,
                    });
                }
                [REPAIR, data @ ..] => {
                    if let Some(hashes) = bulk::requested_blocks(self.checkpoints, data)?
                        && self.upload.is_none()
                    {
                        self.repair = Some(hashes.to_vec());
                    }
                }
                _ => return Err(invalid()),
            }
        }
        Ok(())
    }

    fn start_checkpoint(
        &mut self,
        snapshot: Option<&bulk::Snapshot>,
        history_len: usize,
        pending: &VecDeque<Scheduled>,
        now: Instant,
    ) -> io::Result<()> {
        if let Some(hashes) = self.repair.take() {
            let snapshot = snapshot.ok_or_else(invalid)?;
            self.upload = Some(snapshot.upload(&mut self.link, &hashes, now)?);
            self.checkpoints += 1;
            self.cursor = history_len;
            self.journal_boundary = None;
            // A new peer missed the broadcasts for controls which are
            // still pending at this checkpoint. Send just the previews
            // that fit in the initial control chunk. All eventual decisions
            // still travel through the ordered journal.
            for input in pending {
                if let Some(frame) = hint(input)?
                    && !self.link.try_preview(&frame)?
                {
                    break;
                }
            }
        }
        Ok(())
    }

    fn publish(
        &mut self,
        writer: &Writer,
        pending: &VecDeque<Scheduled>,
        snapshot: Option<&bulk::Snapshot>,
        clock: wire::Clock,
        now: Instant,
    ) -> io::Result<()> {
        self.start_checkpoint(snapshot, writer.history.len(), pending, now)?;
        if let Some(upload) = &mut self.upload
            && upload.poll(&mut self.bulk, now)?
        {
            self.upload = None;
        }
        // Freeze one boundary when a publication spans chunks. Otherwise
        // a steady stream of new orders can keep the tail forever just
        // out of reach, leaving a live guest with no verifiable clock.
        let (end, pulse) = if let Some((left, saved)) = self.journal_boundary {
            (self.cursor + left, saved)
        } else {
            (
                writer.history.len(),
                wire::Clock {
                    receipt: writer.receipts[self.pilot],
                    rtt: self.rtt.ticks(),
                    probe: self.rtt.probe(now),
                    ..clock
                },
            )
        };
        let start = self.cursor;
        self.link
            .journal(&writer.history[..end], &mut self.cursor, pulse)?;
        if self.cursor != start {
            self.journal_boundary = (self.cursor < end).then_some((end - self.cursor, pulse));
        }
        Ok(())
    }
}

/// Both hosting modes use the same listener. A dedicated process has no
/// local craft, so it can accept connections before a world exists.
pub struct Listener {
    socket: TcpListener,
    lobby: transfer::Lobby,
    scratch: wire::ReceiveBuffer,
}

impl Listener {
    pub fn bind(address: SocketAddr) -> io::Result<Self> {
        let socket = TcpListener::bind(address)?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            lobby: transfer::Lobby::default(),
            scratch: wire::receive_buffer(),
        })
    }

    pub fn address(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    fn accept(&mut self, now: Instant) -> io::Result<Vec<transfer::Joined>> {
        self.lobby.accept(&self.socket, now, &mut self.scratch)
    }

    #[cfg(feature = "server")]
    pub fn serve(mut self) -> io::Result<()> {
        let period = Duration::from_secs_f64(1. / 60.);
        let mut host = 'waiting: loop {
            let mut arrivals = self.accept(Instant::now())?.into_iter();
            while let Some(first) = arrivals.next() {
                let Ok((ticket, craft, site)) = Writer::hello(&first.hello) else {
                    continue;
                };
                let Ok(mut writer) = Writer::new(&craft, site) else {
                    continue;
                };
                writer.tickets[0] = Some(ticket);
                let mut host = Host::start(self, writer, None);
                host.attach(0, first)?;
                host.admit(arrivals)?;
                break 'waiting host;
            }
            std::thread::sleep(period);
        };
        // Anchor the cadence to deadlines, not to the duration of a step.
        // After a stall resume in real time without a burst of old ticks.
        let mut next = Instant::now();
        loop {
            host.poll(Instant::now())?;
            next = (next + period).max(Instant::now());
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    }
}

pub struct Host {
    listener: Listener,
    pub(super) writer: Writer,
    peers: Vec<Peer>,
    pending: VecDeque<Scheduled>,
    delay: timing::Delay,
    prediction: Option<Prediction>,
    roster_changed: bool,
    pub(super) refusals: Refusals,
    highest_refusal: [(u64, u64); PILOTS],
}

impl Host {
    pub fn bind(address: SocketAddr, craft: &Craft, site: Site) -> io::Result<Self> {
        let writer = Writer::new(craft, site)?;
        Ok(Self::start(
            Listener::bind(address)?,
            writer,
            Some(Prediction::default()),
        ))
    }

    pub(super) fn start(
        listener: Listener,
        writer: Writer,
        prediction: Option<Prediction>,
    ) -> Self {
        Self {
            listener,
            writer,
            prediction,
            peers: Vec::with_capacity(PILOTS),
            pending: VecDeque::new(),
            delay: timing::Delay::default(),
            roster_changed: false,
            refusals: Refusals::default(),
            highest_refusal: [(0, 0); PILOTS],
        }
    }

    pub fn address(&self) -> io::Result<SocketAddr> {
        self.listener.address()
    }

    /// The simulation authority, also used by headless observers.
    pub fn session(&self) -> &Session {
        &self.writer.game
    }

    pub fn predicted(&self) -> &Session {
        self.prediction
            .as_ref()
            .map_or(self.session(), |p| p.displayed(self.session()))
    }

    pub fn send(&mut self, order: Order) -> io::Result<()> {
        self.refusals.sent(&order);
        let tick = self.present().max(order.seen.tick);
        self.schedule(
            Scheduled {
                tick,
                pilot: 0,
                order,
            },
            Link::send,
        )
    }

    pub fn receipt(&self) -> (u64, bool) {
        self.writer.receipts[0]
    }

    pub fn last_rejection(&self) -> u64 {
        self.refusals.latest
    }

    fn present(&self) -> u64 {
        self.writer.game.tick() + u64::from(self.delay.ticks())
    }

    fn disconnect(&mut self, id: usize) {
        self.writer.leave(id);
        self.roster_changed = true;
        // Every relayed preview needs a decision even if its sender left
        // before the target tick. In particular, an abandoned clock vote
        // would otherwise block prediction for all remaining pilots.
        let mut canceled = Vec::new();
        self.pending.retain(|input| {
            if input.pilot != id {
                return true;
            }
            if relayed(&input.order) {
                canceled.push((input.order.seen.lease, input.order.sequence));
            }
            false
        });
        for (lease, sequence) in canceled {
            self.cancel(id, lease, sequence);
        }
    }

    fn write_peers(&mut self, mut write: impl FnMut(&mut Peer) -> io::Result<()>) {
        let mut lost = Vec::new();
        self.peers.retain_mut(|p| {
            let ok = write(p).is_ok();
            if !ok {
                lost.push(p.pilot);
            }
            ok
        });
        for id in lost {
            self.disconnect(id);
        }
    }

    fn broadcast(&mut self, frame: &[u8]) {
        self.write_peers(|p| p.link.send(frame));
    }

    fn endpoints(&mut self) {
        let mut frame = vec![ENDPOINTS; 1];
        for pilot in 0..PILOTS {
            let endpoint = self
                .peers
                .iter()
                .find(|p| p.pilot == pilot)
                .and_then(|p| p.endpoint);
            if let Some(SocketAddr::V4(peer)) = endpoint {
                frame.extend(peer.ip().octets());
                frame.extend(peer.port().to_le_bytes());
            } else {
                frame.extend([0; 6]);
            }
        }
        self.roster_changed = false;
        self.broadcast(&frame);
    }

    fn reject(&mut self, input: &Scheduled) {
        let id = input.pilot;
        let sequence = input.order.sequence;
        if !relayed(&input.order) {
            self.writer.receipts[id] = (sequence, false);
            return;
        }
        self.cancel(id, input.order.seen.lease, sequence);
    }

    fn cancel(&mut self, id: usize, lease: u64, sequence: u64) {
        self.highest_refusal[id] = self.highest_refusal[id].max((lease, sequence));
        if let Some(prediction) = &mut self.prediction {
            prediction.reject(id, lease, sequence);
            if id == 0 {
                self.refusals.reject(lease, sequence);
            }
        }
        let mut frame = [REJECT; 18];
        frame[1] = id as u8;
        frame[2..10].copy_from_slice(&lease.to_le_bytes());
        frame[10..].copy_from_slice(&sequence.to_le_bytes());
        self.broadcast(&frame);
    }

    fn schedule(
        &mut self,
        mut input: Scheduled,
        relay: fn(&mut Link, &[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        let tick = self.writer.game.tick();
        let requested = input.tick;
        let order = &input.order;
        // TCP may deliver a burst after a gap. A current control sample
        // replaces the previous demand. Never silently retime an edge.
        if input.tick < tick
            && matches!(
                order.input,
                Input::Flight(
                    Command::Sticks(_)
                        | Command::Throttle(_)
                        | Command::CancelWarp
                        | Command::Pause
                        | Command::WarpStep { up: false, .. }
                        | Command::Select(_, 0)
                ) | Input::Return
            )
        {
            input.tick = tick;
        }
        if self.pending.iter().any(|s| s.same_command(&input)) {
            return Ok(());
        }
        if input.tick < tick
            || input.tick > tick + MAX_LEAD
            || order.seen.tick > input.tick
            || self.pending.len() >= MAX_PENDING
            // A predicted docking or release can already show a new lease.
            // Session::submit checks the exact term at execution.
            || self.writer.game.seats.get(input.pilot)
                .is_none_or(|seat| order.seen.lease < seat.term)
            || self.writer.game.active & (1 << input.pilot) == 0
        {
            self.reject(&input);
            return Ok(());
        }
        let preview = hint(&input)?;
        if preview.is_some()
            && let Some(prediction) = &mut self.prediction
        {
            prediction.relay(input.clone());
        }
        // The sender queued its own preview. Echo corrected targets and
        // possible retries: a refusal still in transit can erase a retry
        // with the same lease and sequence before the next clock arrives.
        let fresh = (order.seen.lease, order.sequence) > self.highest_refusal[input.pilot];
        let skip = (fresh && requested == input.tick).then_some(input.pilot);
        let index = self.pending.partition_point(|s| s.key() < input.key());
        self.pending.insert(index, input);
        // A failed write can disconnect the sender. Register the preview
        // first so disconnect can cancel it too.
        if let Some(preview) = preview {
            self.write_peers(|p| {
                if skip != Some(p.pilot) {
                    relay(&mut p.link, &preview)?;
                }
                Ok(())
            });
        }
        Ok(())
    }

    fn step(&mut self) -> io::Result<()> {
        while self
            .pending
            .front()
            .is_some_and(|s| s.tick <= self.writer.game.tick())
        {
            let input = self.pending.pop_front().unwrap();
            let decision = prediction::Decision::for_order(&self.writer.game, &input.order);
            if !self.writer.submit(input.pilot, input.order.clone())? {
                self.reject(&input);
            } else if let Some(prediction) = &mut self.prediction {
                decision.accepted(prediction, &self.writer.game);
            }
        }
        let elapsed = advance_timed(&mut self.writer.game);
        self.writer.observe_physics(elapsed);
        Ok(())
    }

    fn publish(&mut self, now: Instant) {
        let game = &self.writer.game;
        // A join or fleet edit can change the world without advancing
        // the tick. Share an image only within this publication.
        let history_len = self.writer.history.len();
        let exhausted = |p: &Peer| history_len - p.cursor > MAX_HISTORY;
        let snapshot = if self
            .peers
            .iter()
            .any(|p| p.repair.is_some() || (p.upload.is_none() && exhausted(p)))
        {
            // If the fleet exceeds the transfer limit, only guests
            // requiring a checkpoint lose their links.
            bulk::Snapshot::capture(game, self.writer.cursor).ok()
        } else {
            None
        };
        let (digest, bytes) = snapshot.as_ref().map_or_else(
            || checkpoint::fingerprint(game),
            bulk::Snapshot::fingerprint,
        );
        if let Some(prediction) = &mut self.prediction {
            if let Some(frame) = prediction.confirm(game.tick(), digest) {
                prediction.recycle(frame);
            } else {
                prediction.verified(game, bytes);
            }
        }
        let clock = wire::Clock {
            tick: game.tick(),
            digest,
            cursor: self.writer.cursor,
            delay: self.delay.ticks(),
            ..Default::default()
        };
        // A write failure is a new boundary event. All peers see the
        // same game for this clock, even when a connection drops.
        let mut lost = Vec::new();
        self.peers.retain_mut(|peer| {
            if exhausted(peer) {
                if peer.upload.is_some() {
                    lost.push(peer.pilot);
                    return false;
                }
                peer.repair = Some(Vec::new());
            }
            if peer
                .publish(&self.writer, &self.pending, snapshot.as_ref(), clock, now)
                .is_ok()
            {
                return true;
            }
            lost.push(peer.pilot);
            false
        });
        // Cursors into the transient delivery buffer are local. The event
        // cursor on the wire is monotone across compaction and rejoin.
        let consumed = self
            .peers
            .iter()
            .map(|p| p.cursor)
            .min()
            .unwrap_or(self.writer.history.len());
        self.writer.history.drain(..consumed);
        for peer in &mut self.peers {
            peer.cursor -= consumed;
        }
        for id in lost {
            self.disconnect(id);
        }
    }

    pub(super) fn service(&mut self, now: Instant) -> io::Result<()> {
        let mut batch = Vec::new();
        let mut lost = Vec::new();
        let present = self.present();
        self.peers.retain_mut(|peer| {
            let before = batch.len();
            if peer
                .receive(now, present, &mut self.listener.scratch, &mut batch)
                .is_ok()
            {
                return true;
            }
            batch.truncate(before);
            lost.push(peer.pilot);
            false
        });
        for id in lost {
            self.disconnect(id);
        }
        // With two guests each usually receives just the other's order.
        // Batch only if peers can receive several previews in one poll.
        let combine = self.peers.len() >= 3 && batch.len() >= 2;
        let relay = if combine {
            Link::queue_preview
        } else {
            Link::send
        };
        for input in batch {
            self.schedule(input, relay)?;
        }
        if combine {
            // Flush before new joins, physics or publication, even on a
            // service-only poll. Never wait for the commit deadline.
            self.write_peers(|p| p.link.flush());
        }
        let arrivals = self.listener.accept(now)?;
        self.admit(arrivals)?;
        if self.roster_changed {
            self.endpoints();
        }
        Ok(())
    }

    fn admit(&mut self, arrivals: impl IntoIterator<Item = transfer::Joined>) -> io::Result<()> {
        for joined in arrivals {
            if let Ok(id) = self.writer.join(&joined.hello) {
                self.attach(id, joined)?;
            }
        }
        Ok(())
    }

    fn attach(&mut self, id: usize, mut joined: transfer::Joined) -> io::Result<()> {
        let mut welcome = TAG.to_vec();
        welcome.push(id as u8);
        joined.link.queue(&welcome)?;
        self.peers.push(Peer {
            link: joined.link,
            bulk: joined.bulk,
            pilot: id,
            cursor: self.writer.history.len(),
            journal_boundary: None,
            endpoint: joined.endpoint,
            rtt: timing::Rtt::default(),
            checkpoints: 0,
            repair: Some(Vec::new()),
            upload: None,
        });
        self.roster_changed = true;
        Ok(())
    }

    pub fn poll(&mut self, now: Instant) -> io::Result<()> {
        self.service(now)?;
        if self.writer.game.active == 0 {
            // The next arrival always receives a new checkpoint. Keep the
            // fleet at its last boundary while the dedicated server is empty.
            self.writer.history.clear();
            return Ok(());
        }
        let requested = self
            .peers
            .iter_mut()
            .map(|p| p.rtt.delay(now))
            .max()
            .unwrap_or_default();
        let steps = self.delay.steps(requested);
        for _ in 0..steps {
            self.step()?;
            self.publish(now);
        }
        if steps == 0 {
            self.publish(now);
        }
        let present = self.present();
        if let Some(prediction) = &mut self.prediction {
            prediction.advance(&self.writer.game, present, Instant::now());
        }
        Ok(())
    }
}

#[test]
#[ignore = "opens loopback TCP sockets"]
fn t10_only_a_clock_brake_clears_the_vote_on_a_held_view() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    for (brake, same_tick) in [(true, false), (true, true), (false, false)] {
        let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &craft, Site::Orbit).unwrap();
        let game = &mut host.writer.game;
        game.join(&craft, Site::Orbit).unwrap();
        let prediction = host.prediction.as_mut().unwrap();
        while prediction.view(game).tick() < 32 {
            prediction.advance(game, 32, Instant::now());
        }
        let schedule = |host: &mut Host, pilot, action| {
            let order = Order {
                seen: host.session().brief(pilot).unwrap().seen,
                sequence: 1,
                input: Input::Flight(action),
            };
            host.schedule(
                Scheduled {
                    tick: host.session().tick(),
                    pilot,
                    order,
                },
                Link::send,
            )
            .unwrap();
        };
        let round = host.session().round;
        schedule(&mut host, 0, Command::Select(WarpMode::Time, 3));
        if !same_tick {
            host.step().unwrap();
            host.publish(Instant::now());
            assert!(host.predicted().vote.is_some());
            assert_eq!(host.predicted().tick(), 32);
        }
        let command = if brake {
            Command::Pause
        } else {
            Command::Program {
                revision: host.session().brief(1).unwrap().seen.topology,
                code: crate::control::program::Program::compile("throttle = 0.25")
                    .unwrap()
                    .into(),
            }
        };
        schedule(&mut host, 1, command);
        host.step().unwrap();
        host.publish(Instant::now());
        let shown = host.predicted();
        assert_eq!(shown.round, round + 2);
        assert_eq!(shown.run.warp(), Warp::REALTIME);
        assert!(shown.vote.is_none());
        if brake {
            assert_eq!(shown.tick(), 32);
            assert_eq!(shown.seats[1].sequence, 0);
        } else {
            assert_eq!(shown.tick(), host.session().tick());
            assert_eq!(shown.world().ship(1).unwrap().throttle, 0.25);
        }
    }
}

#[test]
#[ignore = "opens loopback TCP sockets"]
fn t10_a_committed_cull_supersedes_an_anticipated_impact_on_both_cockpits() {
    let craft = Craft::docking_trainer();
    let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &craft, Site::Orbit).unwrap();
    let game = &mut host.writer.game;
    game.join(&craft, Site::Orbit).unwrap();
    game.run.sim.docking_fixture();
    let mut contact = game.clone();
    while contact.world().collision_count == 0 {
        assert!(contact.tick() < 750);
        contact.advance();
    }
    while game.tick() + 12 < contact.tick() {
        game.advance();
    }
    // The third ship releases a fragment unrelated to the encounter.
    let id = game.join(&Craft::default(), Site::Orbit).unwrap();
    let order = |game: &Session, id, input| Order {
        seen: game.brief(id).unwrap().seen,
        sequence: 1,
        input,
    };
    assert!(game.submit(id, order(game, id, Input::Flight(Command::Stage))));
    assert!(!game.world().debris().is_empty());
    let mut replay = Replay {
        game: Some(game.clone()),
        cursor: host.writer.cursor,
        ..Replay::default()
    };
    for prediction in [host.prediction.as_mut().unwrap(), &mut replay.prediction] {
        while prediction.view(game).tick() < contact.tick() {
            prediction.advance(game, contact.tick(), Instant::now());
        }
        prediction.relay(Scheduled {
            tick: game.tick() + 2,
            pilot: 1,
            order: order(game, 1, Input::Flight(Command::Sas)),
        });
        let held = prediction.displayed(game);
        assert!(held.world().collision_count > 0);
        assert_eq!(held.round, game.round + 1);
        assert!(!held.world().debris().is_empty());
    }

    let cull = Input::Cull {
        keep: 0,
        oldest: false,
    };
    let decision = Scheduled {
        tick: game.tick(),
        pilot: 0,
        order: order(game, 0, cull),
    };
    host.schedule(decision, Link::send).unwrap();
    host.step().unwrap();
    assert!(host.session().world().debris().is_empty());
    assert!(replay.queue(&host.writer.event));
    let clock = wire::Clock {
        tick: host.session().tick(),
        cursor: host.writer.cursor,
        digest: checkpoint::digest(host.session()),
        ..Default::default()
    };
    assert!(replay.queue(&clock.encode()));
    replay.catch_up(|_| Duration::ZERO).unwrap();
    host.publish(Instant::now());
    let guest = replay.game.as_ref().unwrap();
    assert!(replay.verified);
    assert!(checkpoint::encode(guest).unwrap() == checkpoint::encode(host.session()).unwrap());
    for (base, prediction) in [
        (&host.writer.game, host.prediction.as_mut().unwrap()),
        (guest, &mut replay.prediction),
    ] {
        assert!(prediction.displayed(base).world().debris().is_empty());
        while prediction.view(base).tick() < base.tick() + 2 {
            prediction.advance(base, base.tick() + 2, Instant::now());
        }
        assert_eq!(prediction.displayed(base).seats[1].sequence, 1);
    }
}

#[test]
#[ignore = "opens loopback TCP sockets"]
fn t10_a_busy_journal_still_delivers_intermediate_clocks_and_accepts_a_new_checkpoint() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &craft, Site::Orbit).unwrap();
    let mut guest = Guest::connect(
        host.address().unwrap(),
        Ticket([1; 16]),
        &craft,
        Site::Orbit,
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while guest.current().is_none() {
        assert!(Instant::now() < deadline);
        host.service(Instant::now()).unwrap();
        host.publish(Instant::now());
        guest.poll(Instant::now()).unwrap();
    }

    // Eight valid program orders fit in a control chunk. Keep two
    // chunks in flight, replenishing the journal as each prefix drains.
    let text = format!("throttle = 0.25{}", " ".repeat(8000));
    let code = crate::control::program::Program::compile(&text).unwrap();
    let command = Command::Program {
        revision: host.session().brief(0).unwrap().seen.topology,
        code: code.into(),
    };
    let mut images = vec![checkpoint::encode(host.session()).unwrap()];
    for tick in 1..=9 {
        for _ in 0..if tick == 1 { 16 } else { 8 } {
            let order = Order {
                seen: host.session().brief(0).unwrap().seen,
                sequence: host.session().seats[0].sequence + 1,
                input: Input::Flight(command.clone()),
            };
            assert!(host.writer.submit(0, order).unwrap());
        }
        host.step().unwrap();
        images.push(checkpoint::encode(host.session()).unwrap());
        let before = host.writer.history.len();
        while host.writer.history.len() == before {
            assert!(Instant::now() < deadline);
            host.publish(Instant::now());
            guest.poll(Instant::now()).unwrap();
        }
        assert!(!host.writer.history.is_empty());
        if tick % 2 == 0 {
            while guest.current().is_none_or(|(s, _)| s.tick() < tick - 1) {
                assert!(Instant::now() < deadline, "no clock at tick {}", tick - 1);
                host.peers[0].link.flush().unwrap();
                guest.poll(Instant::now()).unwrap();
            }
            let image = guest.current().unwrap().0;
            assert_eq!(image.tick(), tick - 1);
            assert!(checkpoint::encode(image).unwrap() == images[tick as usize - 1]);
        }
    }
    assert_eq!(host.peers[0].checkpoints, 1);

    // A marker skips the remainder of the old journal, including
    // the clock whose first chunk is already queued.
    host.peers[0].repair = Some(Vec::new());
    while guest.current().is_none_or(|(s, _)| s.tick() != 9) {
        assert!(Instant::now() < deadline);
        host.service(Instant::now()).unwrap();
        host.publish(Instant::now());
        guest.poll(Instant::now()).unwrap();
    }
    assert_eq!(host.peers[0].checkpoints, 2);
    assert!(checkpoint::encode(guest.current().unwrap().0).unwrap() == images[9]);
}

#[test]
#[ignore = "opens loopback TCP sockets"]
fn t10_crossing_repair_does_not_cancel_an_upload_or_the_next_control() {
    for finish_upload_before_receive in [false, true] {
        crossing_repair(finish_upload_before_receive);
    }
}

#[cfg(test)]
fn crossing_repair(finish_upload_before_receive: bool) {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &craft, Site::Orbit).unwrap();
    let mut guest = Guest::connect(
        host.address().unwrap(),
        Ticket([1; 16]),
        &craft,
        Site::Orbit,
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while guest.current().is_none() {
        assert!(Instant::now() < deadline);
        host.poll(Instant::now()).unwrap();
        guest.poll(Instant::now()).unwrap();
    }
    while guest
        .current()
        .is_none_or(|(session, _)| session.tick() != host.session().tick())
    {
        assert!(Instant::now() < deadline);
        host.publish(Instant::now());
        guest.poll(Instant::now()).unwrap();
    }
    let seen = guest.current().unwrap().0.brief(1).unwrap().seen;
    let damaged = wire::Clock {
        tick: host.session().tick(),
        cursor: host.writer.cursor,
        digest: !checkpoint::digest(host.session()),
        ..Default::default()
    };
    host.peers[0].link.queue(&damaged.encode()).unwrap();
    // Have the guest send a manifest before it can observe the new marker.
    // The host has yet to read that request from the control stream.
    while guest.current().is_some() {
        assert!(Instant::now() < deadline);
        host.peers[0].link.flush().unwrap();
        guest.poll(Instant::now()).unwrap();
    }
    let peer = &mut host.peers[0];
    let initial_checkpoints = peer.checkpoints;
    peer.repair = Some(Vec::new());
    let image = bulk::Snapshot::capture(&host.writer.game, host.writer.cursor).unwrap();
    peer.start_checkpoint(
        Some(&image),
        host.writer.history.len(),
        &host.pending,
        Instant::now(),
    )
    .unwrap();
    assert!(peer.upload.is_some());
    let forced_checkpoint = peer.checkpoints;
    assert_eq!(forced_checkpoint, initial_checkpoints + 1);
    if finish_upload_before_receive {
        // Publishing also flushes the marker. Keep the guest unpolled so
        // it cannot observe it before the host receives the crossed request.
        while host.peers[0].upload.is_some() {
            assert!(Instant::now() < deadline);
            host.publish(Instant::now());
        }
    }
    guest
        .send(Order {
            seen,
            sequence: 1,
            input: Input::Flight(Command::Throttle(0.6)),
        })
        .unwrap();
    while host.pending.is_empty() {
        assert!(Instant::now() < deadline);
        host.service(Instant::now()).unwrap();
        assert_eq!(host.peers.len(), 1);
    }
    assert_eq!(
        host.peers[0].upload.is_some(),
        !finish_upload_before_receive
    );
    assert!(
        host.peers[0].repair.is_none(),
        "the crossed request queued an extra checkpoint with upload already completed = {finish_upload_before_receive}"
    );
    while host.session().seats[1].sequence != 1 {
        assert!(Instant::now() < deadline);
        host.poll(Instant::now()).unwrap();
        guest.poll(Instant::now()).unwrap();
    }
    while guest
        .current()
        .is_none_or(|(session, _)| session.tick() != host.session().tick())
    {
        assert!(Instant::now() < deadline);
        guest.poll(Instant::now()).unwrap();
    }
    let peer = &host.peers[0];
    assert_eq!(peer.checkpoints, forced_checkpoint);
    assert!(peer.repair.is_none() && peer.upload.is_none());
    assert_eq!(host.session().world().ship(1).unwrap().throttle, 0.6);
    assert!(
        checkpoint::encode(guest.current().unwrap().0).unwrap()
            == checkpoint::encode(host.session()).unwrap()
    );
}

#[test]
fn t10_four_pilots_at_one_hour_fit_a_15_kib_per_second_control_link() {
    let tick = 60 * 60 * 60;
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut writer = Writer::new(&craft, Site::Orbit).unwrap();
    for _ in 1..4 {
        writer.game.join(&craft, Site::Orbit).unwrap();
    }
    writer.game.tick = tick;
    writer.cursor = 4 * tick;
    writer.history.clear();
    let mut stream = Vec::new();
    for pilot in 0..4 {
        let order = Order {
            seen: writer.game.brief(pilot).unwrap().seen,
            sequence: tick,
            input: Input::Flight(Command::Sticks(Sticks {
                analog: [17, -3],
                ..Default::default()
            })),
        };
        let input = Scheduled { tick, pilot, order };
        wire::frame(&mut stream, &hint(&input).unwrap().unwrap());
        assert!(writer.submit(pilot, input.order).unwrap());
    }
    stream.extend(&writer.history);
    wire::Clock {
        tick,
        cursor: writer.cursor,
        receipt: (tick, true),
        ..Default::default()
    }
    .frame(&mut stream);
    assert!(
        stream.len() * 60 <= 15 * 1024,
        "{} bytes per tick",
        stream.len()
    );
}
