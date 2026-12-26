//! Ordered authority. Immediate hints never mutate the committed session.
use super::*;

struct Peer {
    link: Link,
    bulk: TcpStream,
    pilot: usize,
    cursor: usize,
    endpoint: Option<SocketAddr>,
    rtt: timing::Rtt,
    repair: Option<Vec<u8>>,
    upload: Option<bulk::Upload>,
}

impl Peer {
    fn receive(
        &mut self,
        now: Instant,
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
                    let tick = u64::from_le_bytes(take(&mut bytes)?);
                    let order = wire::decode(bytes)?;
                    batch.push(Scheduled {
                        tick,
                        pilot: self.pilot,
                        order,
                    });
                }
                [REPAIR, hashes @ ..] if hashes.len() % 4 == 0 && self.upload.is_none() => {
                    self.repair = Some(hashes.to_vec());
                }
                _ => return Err(invalid()),
            }
        }
        Ok(())
    }

    fn publish(&mut self, writer: &Writer, clock: wire::Clock, now: Instant) -> io::Result<()> {
        if let Some(hashes) = self.repair.take() {
            self.upload = Some(bulk::Upload::start(
                &mut self.link,
                &writer.game,
                writer.cursor,
                &hashes,
                now,
            )?);
            self.cursor = writer.history.len();
        }
        if let Some(upload) = &mut self.upload
            && upload.poll(&mut self.bulk, now)?
        {
            self.upload = None;
        }
        let pulse = wire::Clock {
            receipt: writer.receipts[self.pilot],
            rtt: self.rtt.ticks(),
            probe: self.rtt.probe(now),
            ..clock
        };
        self.link
            .journal(&writer.history, &mut self.cursor, &pulse.encode())
    }
}

pub struct Host {
    listener: TcpListener,
    lobby: transfer::Lobby,
    pub(super) writer: Writer,
    peers: Vec<Peer>,
    scratch: wire::ReceiveBuffer,
    pending: VecDeque<Scheduled>,
    delay: timing::Delay,
    prediction: Prediction,
    roster_changed: bool,
    rejected: u64,
}

impl Host {
    pub fn bind(address: SocketAddr, craft: &Craft, site: Site) -> io::Result<Self> {
        let writer = Writer::new(craft, site)?;
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            writer,
            prediction: Prediction::default(),
            lobby: transfer::Lobby::default(),
            peers: Vec::with_capacity(PILOTS),
            scratch: wire::receive_buffer(),
            pending: VecDeque::new(),
            delay: timing::Delay::default(),
            roster_changed: false,
            rejected: 0,
        })
    }

    pub fn address(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// The simulation authority, also used by headless observers.
    pub fn session(&self) -> &Session {
        &self.writer.game
    }

    pub fn predicted(&self) -> &Session {
        self.prediction.view(self.session())
    }

    pub fn send(&mut self, order: Order) -> io::Result<()> {
        let tick = self.present().max(order.seen.tick);
        self.schedule(Scheduled {
            tick,
            pilot: 0,
            order,
        })
    }

    pub fn receipt(&self) -> (u64, bool) {
        self.writer.receipts[0]
    }

    pub fn last_rejection(&self) -> u64 {
        self.rejected
    }

    fn present(&self) -> u64 {
        self.writer.game.tick() + u64::from(self.delay.ticks())
    }

    fn disconnect(&mut self, id: usize) {
        self.writer.leave(id);
        self.pending.retain(|input| input.pilot != id);
        self.roster_changed = true;
    }

    fn broadcast(&mut self, frame: &[u8]) {
        let mut lost = Vec::new();
        self.peers.retain_mut(|p| {
            let ok = p.link.queue(frame).and_then(|()| p.link.flush()).is_ok();
            if !ok {
                lost.push(p.pilot);
            }
            ok
        });
        for id in lost {
            self.disconnect(id);
        }
    }

    fn endpoints(&mut self) {
        let mut frame = vec![ENDPOINTS; 1];
        for pilot in 1..PILOTS {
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
        let lease = input.order.seen.lease;
        if !matches!(input.order.input, Input::Flight(_) | Input::NextTarget) {
            self.writer.receipts[id] = (sequence, false);
            return;
        }
        self.prediction.reject(id, lease, sequence);
        if id == 0 {
            self.rejected = sequence;
        }
        let mut frame = vec![REJECT, id as u8];
        frame.extend(lease.to_le_bytes());
        frame.extend(sequence.to_le_bytes());
        self.broadcast(&frame);
    }

    fn schedule(&mut self, mut input: Scheduled) -> io::Result<()> {
        let tick = self.writer.game.tick();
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
        {
            self.reject(&input);
            return Ok(());
        }
        if matches!(order.input, Input::Flight(_) | Input::NextTarget) {
            let mut hint = vec![HINT, input.pilot as u8];
            hint.extend(input.tick.to_le_bytes());
            wire::encode(&mut hint, order)?;
            // Flush to every pilot now, before we run physics or wait
            // for this input's scheduled boundary.
            self.broadcast(&hint);
            self.prediction.hint(input.clone());
        }
        let index = self.pending.partition_point(|s| s.key() < input.key());
        self.pending.insert(index, input);
        Ok(())
    }

    fn step(&mut self) -> io::Result<()> {
        while self
            .pending
            .front()
            .is_some_and(|s| s.tick <= self.writer.game.tick())
        {
            let input = self.pending.pop_front().unwrap();
            if !self.writer.submit(input.pilot, input.order.clone())? {
                self.reject(&input);
            }
        }
        let elapsed = advance_timed(&mut self.writer.game);
        self.writer.observe_physics(elapsed);
        Ok(())
    }

    fn publish(&mut self, now: Instant) {
        let game = &self.writer.game;
        let digest = checkpoint::digest(game);
        self.prediction.confirm(game.tick(), digest);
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
            if self.writer.history.len() - peer.cursor > MAX_HISTORY {
                if peer.upload.is_some() {
                    lost.push(peer.pilot);
                    return false;
                }
                peer.repair = Some(Vec::new());
            }
            if peer.publish(&self.writer, clock, now).is_ok() {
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
        self.peers.retain_mut(|peer| {
            let before = batch.len();
            if peer.receive(now, &mut self.scratch, &mut batch).is_ok() {
                return true;
            }
            batch.truncate(before);
            lost.push(peer.pilot);
            false
        });
        for id in lost {
            self.disconnect(id);
        }
        for input in batch {
            self.schedule(input)?;
        }
        for mut joined in self.lobby.accept(&self.listener, now, &mut self.scratch)? {
            let Ok(id) = self.writer.join(&joined.hello) else {
                continue;
            };
            let mut welcome = TAG.to_vec();
            welcome.push(id as u8);
            joined.link.queue(&welcome)?;
            self.peers.push(Peer {
                link: joined.link,
                bulk: joined.bulk,
                pilot: id,
                cursor: self.writer.history.len(),
                endpoint: joined.endpoint,
                rtt: timing::Rtt::default(),
                repair: Some(Vec::new()),
                upload: None,
            });
            self.roster_changed = true;
        }
        if self.roster_changed {
            self.endpoints();
        }
        Ok(())
    }

    pub fn poll(&mut self, now: Instant) -> io::Result<()> {
        self.service(now)?;
        let requested = self
            .peers
            .iter()
            .map(|p| p.rtt.delay())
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
        self.prediction
            .advance(&self.writer.game, self.present(), Instant::now());
        Ok(())
    }
}
