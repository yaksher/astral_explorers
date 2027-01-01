use super::*;

fn edge(game: &Session, pilot: usize, cmd: Command) -> Order {
    Order {
        seen: game.brief(pilot).unwrap().seen,
        sequence: game.seats[pilot].sequence + 1,
        input: Input::Flight(cmd),
    }
}

#[test]
fn t10_axes_refusal_requires_the_latest_sample_on_the_exact_lease() {
    let mut feedback = Refusals::default();
    let mut axes = Order {
        seen: Stamp {
            lease: 5,
            ..Stamp::default()
        },
        sequence: 7,
        input: Input::Flight(Command::Sticks(Sticks::default())),
    };
    feedback.sent(&axes);
    feedback.reject(4, 7);
    assert_eq!(feedback.refused_axes, 0);
    feedback.reject(5, 7);
    feedback.reject(5, 8);
    assert_eq!((feedback.latest, feedback.refused_axes), (8, 7));
    axes.sequence = 9;
    feedback.sent(&axes);
    feedback.reject(5, 7);
    assert_eq!(feedback.refused_axes, 0);
}

#[test]
fn t10_wire_rejects_invalid_rates_untrusted_files_and_trailing_data() {
    let s = Session::new(&Craft::default(), Site::Apron).unwrap();
    let mut bytes = Vec::new();
    wire::encode(
        &mut bytes,
        &edge(&s, 0, Command::Select(WarpMode::Physics, 2)),
    )
    .unwrap();
    for n in 0..bytes.len() {
        assert!(wire::decode(&bytes[..n]).is_err());
    }
    assert!(wire::decode(&bytes).is_ok());
    let index = bytes.len() - 1;
    bytes[index] = 255;
    assert!(wire::decode(&bytes).is_err());
    bytes[index] = 2;
    bytes.push(0);
    assert!(wire::decode(&bytes).is_err());
    bytes.pop();
    let mut payload = bytes.as_slice();
    wire::header(&mut payload).unwrap();
    let action = bytes.len() - payload.len();
    for tag in [4, 21, 22] {
        bytes[action] = tag;
        assert!(wire::decode(&bytes).is_err());
    }
    bytes.clear();
    wire::craft(&mut bytes, &Craft::default(), Site::Apron);
    assert!(wire::design(&bytes).is_ok());
    for offset in [0, 4] {
        bytes[offset] ^= 1;
        assert!(wire::design(&bytes).is_err());
        bytes[offset] ^= 1;
    }
}

#[test]
#[ignore = "requires an installed ASTRAL_KSP_PARTS catalogue"]
fn installed_lan_join_checks_the_imported_joint_model() {
    let part = crate::craft::parts()
        .iter()
        .copied()
        .find(|p| p.axial() && p.spec().imported)
        .unwrap();
    let mut craft = Craft::empty();
    craft.insert(part, 0).unwrap();
    let mut bytes = Vec::new();
    wire::craft(&mut bytes, &craft, Site::Orbit);
    let (model, _) = crate::recording::model_and_catalogue(&craft, &crate::recording::Start::Pad);
    assert_eq!(&bytes[..4], &model.to_le_bytes());
    assert!(wire::design(&bytes).is_ok());
    for stale in [model - 1, 461, 462, 463, 464] {
        bytes[..4].copy_from_slice(&stale.to_le_bytes());
        assert!(wire::design(&bytes).is_err());
    }
}

#[test]
fn t10_queued_clocks_survive_split_headers_wrapped_payloads_and_partial_replay() {
    let game = Session::new(&Craft::default(), Site::Apron).unwrap();
    let mut next = game.clone();
    for _ in 0..4 {
        next.advance();
    }
    let clock = |s: &Session| {
        wire::Clock {
            tick: s.tick(),
            digest: checkpoint::digest(s),
            ..Default::default()
        }
        .encode()
    };
    let first = clock(&game);
    let later = clock(&next);
    let size = 4 + first.len();
    assert_eq!(size, 4 + later.len());
    for split in [1, 2, 3, 4, 9, size - 1] {
        let mut replay = Replay {
            game: Some(game.clone()),
            pending: VecDeque::with_capacity(2 * size + split),
            ..Replay::default()
        };
        assert!(replay.queue(&first) && replay.queue(&first));
        assert!(replay.apply(&mut 30, Instant::now()).unwrap());
        assert!(replay.queue(&later));
        assert!(!replay.pending.as_slices().1.is_empty());
        assert!(replay.apply(&mut 30, Instant::now()).unwrap());
        assert!(!replay.apply(&mut 1, Instant::now()).unwrap());
        assert!(!replay.verified);
        assert_eq!(replay.pending.len(), size);
        assert!(replay.queue(&later));
        while !replay.pending.is_empty() {
            replay.apply(&mut 1, Instant::now()).unwrap();
        }
        assert!(!replay.apply(&mut 1, Instant::now()).unwrap());
        assert!(replay.verified);
        assert_eq!(replay.game.unwrap().tick(), next.tick());
    }
}

#[test]
fn t10_a_split_after_each_order_still_publishes_every_verified_clock() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut host = Writer::new(&craft, Site::Orbit).unwrap();
    let mut replay = Replay {
        game: Some(host.game.clone()),
        cursor: host.cursor,
        recovery: Recovery::RetryingFull,
        restored_at: host.game.tick(),
        ..Default::default()
    };
    for n in 0..=64 {
        // End each TCP read just before the next clock. No older view
        // exists on the first poll after loading a checkpoint.
        let clock = wire::Clock {
            tick: host.game.tick(),
            cursor: host.cursor,
            receipt: (n, true),
            digest: checkpoint::digest(&host.game),
            ..Default::default()
        };
        assert!(replay.queue(&clock.encode()));
        if n < 64 {
            let order = edge(&host.game, 0, Command::Sas);
            assert!(host.submit(0, order).unwrap());
            assert!(replay.queue(&host.event));
            host.game.advance();
        }
        replay.catch_up(|_| Duration::ZERO).unwrap();
        assert!(replay.verified, "no verified picture at tick {n}");
        // The snapshot's own clock can be shown immediately. A later
        // verified step is needed before another patch may be attempted.
        assert_eq!(
            replay.recovery,
            if n == 0 {
                Recovery::RetryingFull
            } else {
                Recovery::Healthy
            }
        );
        assert_eq!(replay.receipt, clock.receipt);
        assert_eq!(replay.cursor, clock.cursor);
        let shown = replay.game.as_ref().unwrap();
        assert_eq!(shown.tick(), n);
        assert_eq!(shown.seats[0].sequence, n);
        assert_eq!(checkpoint::digest(shown), clock.digest);
        assert_eq!(replay.pending.is_empty(), n == 64);
        assert_eq!(replay.catch_up(|_| Duration::ZERO).unwrap(), 0);
        assert!(replay.verified);
    }
    assert!(
        checkpoint::encode(replay.game.as_ref().unwrap()).unwrap()
            == checkpoint::encode(&host.game).unwrap()
    );
}

#[test]
fn t10_replay_publishes_a_clock_even_when_each_budget_ends_after_an_order() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    for chunks in [1, 2] {
        let mut host = Writer::new(&craft, Site::Orbit).unwrap();
        let mut replay = Replay {
            game: Some(host.game.clone()),
            cursor: host.cursor,
            ..Default::default()
        };
        let clock = |host: &Writer| wire::Clock {
            tick: host.game.tick(),
            cursor: host.cursor,
            digest: checkpoint::digest(&host.game),
            ..Default::default()
        };
        assert!(replay.queue(&clock(&host).encode()));
        let mut seals = Vec::new();
        for _ in 0..4 {
            // One clock followed by enough controls to consume exactly
            // one or two frame allowances, with another clock waiting.
            for _ in 1..chunks * JOURNAL_FRAMES_PER_POLL {
                let order = edge(&host.game, 0, Command::Sas);
                assert!(host.submit(0, order).unwrap());
                assert!(replay.queue(&host.event));
            }
            host.game.advance();
            let seal = clock(&host);
            assert!(replay.queue(&seal.encode()));
            seals.push(seal);
        }
        for _ in 0..chunks {
            assert_eq!(replay.catch_up(|_| Duration::ZERO).unwrap(), 0);
            assert!(!replay.verified);
        }
        for seal in seals {
            for _ in 0..chunks {
                replay.catch_up(|_| Duration::ZERO).unwrap();
                if replay.verified {
                    break;
                }
            }
            assert!(replay.verified, "hidden clock at tick {}", seal.tick);
            assert_eq!(replay.cursor, seal.cursor);
            assert_eq!(
                checkpoint::digest(replay.game.as_ref().unwrap()),
                seal.digest
            );
        }
        assert!(replay.pending.is_empty());
    }
}

#[test]
fn t10_slow_replay_closes_a_gap_while_the_host_keeps_advancing() {
    // A 24-tick stall, followed by one new clock per poll. Charge
    // exactly 3 ms per real solver step regardless of machine load.
    for batched in [false, true] {
        let mut host = Session::new(&Craft::default(), Site::Apron).unwrap();
        let mut replay = Replay {
            game: Some(host.clone()),
            ..Replay::default()
        };
        for frame in 1..=48 {
            host.advance();
            if !batched || frame >= 24 {
                let clock = wire::Clock {
                    tick: host.tick(),
                    digest: checkpoint::digest(&host),
                    ..Default::default()
                };
                assert!(replay.queue(&clock.encode()));
            }
            if frame > 24 {
                let steps = replay
                    .catch_up(|n| Duration::from_millis(3 * n as u64))
                    .unwrap();
                assert!(steps <= 2);
            }
        }
        assert_eq!(replay.game.as_ref().unwrap().tick(), host.tick());
        assert!(replay.pending.is_empty() && replay.verified);
        assert!(
            checkpoint::encode(replay.game.as_ref().unwrap()).unwrap()
                == checkpoint::encode(&host).unwrap()
        );
    }
}

#[test]
fn t10_replay_step_allowance_is_bounded_for_cheap_and_expensive_frames() {
    let base = Session::new(&Craft::default(), Site::Apron).unwrap();
    let mut host = base.clone();
    for _ in 0..60 {
        host.advance();
    }
    let clock = wire::Clock {
        tick: host.tick(),
        digest: checkpoint::digest(&host),
        ..Default::default()
    };
    for (micros, expected) in [(0, 30), (250, 8), (2000, 2), (5999, 2), (6000, 1)] {
        let mut replay = Replay {
            game: Some(base.clone()),
            ..Replay::default()
        };
        assert!(replay.queue(&clock.encode()));
        let steps = replay
            .catch_up(|n| Duration::from_micros(micros * n as u64))
            .unwrap();
        assert_eq!(steps, expected);
        assert!(!replay.verified && !replay.pending.is_empty());
    }
}

#[test]
fn t10_replay_storage_counts_whole_frames_and_releases_an_abandoned_suffix() {
    let mut replay = Replay::default();
    let frame = wire::Clock::default().encode();
    let size = 4 + frame.len();
    let count = MAX_HISTORY / size;
    for _ in 0..count {
        assert!(replay.queue(&frame));
    }
    assert!(!replay.queue(&frame));
    assert_eq!(replay.queued_clocks, count);
    assert_eq!(replay.pending.len(), count * size);
    assert!(replay.pending.capacity() <= MAX_HISTORY);
    replay.abandon_suffix();
    assert_eq!(replay.queued_clocks, 0);
    assert_eq!(replay.pending.capacity(), 0);
    assert!(replay.queue(&frame));
}

#[test]
fn t10_replay_never_publishes_a_partial_or_diverging_boundary() {
    let game = Session::new(&Craft::default(), Site::Apron).unwrap();
    let mut replay = Replay {
        game: Some(game),
        ..Replay::default()
    };
    let clock = wire::Clock {
        tick: 80,
        ..Default::default()
    }
    .encode();
    assert!(replay.queue(&clock));
    assert!(!replay.apply(&mut 30, Instant::now()).unwrap());
    assert!(replay.game.as_ref().unwrap().tick() <= 30);
    assert!(!replay.verified);
    loop {
        match replay.apply(&mut 30, Instant::now()) {
            Ok(false) => continue,
            Err(e) if e.kind() == io::ErrorKind::InvalidData => break,
            _ => panic!("accepted bad clock"),
        }
    }
    assert!(!replay.verified);
}

#[test]
fn lan_step_timings_skip_idle_ticks_and_stay_local() {
    let mut session = Session::new(&Craft::default(), Site::Apron).unwrap();
    advance_timed(&mut session);
    assert_eq!(session.run.timing.steps, 0);
    let mut view = session.run.clone();
    assert!(session.submit(0, edge(&session, 0, Command::Stage)));
    let elapsed = advance_timed(&mut session);
    session.publish(0, &mut view).unwrap();
    assert_eq!(view.timing.steps, 1);
    assert_eq!(view.timing.elapsed, elapsed);
    assert_eq!(
        view.timing.steps_since(0).next(),
        Some(elapsed.as_secs_f32() * 1000.)
    );
    let digest = wire::digest(&session);
    session.run.timing = Default::default();
    assert_eq!(wire::digest(&session), digest);
}

#[test]
fn t10_million_warp_vote_and_clock_survive_checkpoint_and_journal() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut host = Writer::new(&craft, Site::Apron).unwrap();
    let mut hello = TAG.to_vec();
    hello.extend([1; 16]);
    wire::craft(&mut hello, &craft, Site::Apron);
    host.join(&hello).unwrap();
    for id in 0..2 {
        let request = edge(&host.game, id, Command::Select(WarpMode::Time, 8));
        assert!(host.submit(id, request).unwrap());
        let (data, _) = checkpoint::encode_with_digest(&host.game).unwrap();
        let copy = checkpoint::decode(&data).unwrap();
        assert_eq!(copy.brief(1), host.game.brief(1));
        assert_eq!(
            copy.brief(1).unwrap().rate,
            if id == 0 { 1. } else { 1_000_000. }
        );
    }
    let mut replay = Replay::default();
    let mut log = host.history.as_slice();
    while let Some(event) = wire::next_frame(&mut log).unwrap() {
        assert!(replay.queue(event));
        while !replay.apply(&mut 30, Instant::now()).unwrap() {}
    }
    let guest = replay.game.as_mut().unwrap();
    for game in [&mut host.game, &mut *guest] {
        assert!(game.advance());
        assert_eq!(game.world().time, 1_000_000. / 60.);
        assert_eq!(game.brief(1).unwrap().selection, (WarpMode::Time, 8));
    }
    assert_eq!(wire::digest(guest), wire::digest(&host.game));
}

#[test]
fn t10_replay_applies_host_physics_warp_reduction_at_the_same_tick() {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut host = Writer::new(&craft, Site::Orbit).unwrap();
    let mut hello = TAG.to_vec();
    hello.extend([1; 16]);
    wire::craft(&mut hello, &craft, Site::Orbit);
    host.join(&hello).unwrap();
    // Fly at 8× with a 16× proposal still awaiting the guest's vote.
    for (id, index) in [(0, 3), (1, 3), (0, 4)] {
        let request = edge(&host.game, id, Command::Select(WarpMode::Physics, index));
        host.submit(id, request).unwrap();
    }
    assert_eq!(host.game.brief(1).unwrap().rate, 8.);
    assert!(host.game.vote.is_some());
    for _ in 0..60 {
        host.game.advance();
        host.observe_physics(Duration::from_millis(50));
        if host.event[0] == WARP_REDUCTION {
            break;
        }
    }
    assert_eq!(host.event[0], WARP_REDUCTION);
    assert_eq!(host.game.brief(1).unwrap().rate, 2.);
    assert!(host.game.vote.is_none());
    assert_eq!(host.game.seats[0].sequence, 2);

    let mut replay = Replay::default();
    let mut log = host.history.as_slice();
    while !log.is_empty() {
        assert!(replay.queue(wire::next_frame(&mut log).unwrap().unwrap()));
        while !replay.apply(&mut 30, Instant::now()).unwrap() {}
    }
    let guest = replay.game.as_mut().unwrap();
    assert_eq!(guest.brief(1), host.game.brief(1));
    assert_eq!(wire::digest(guest), wire::digest(&host.game));
    guest.advance();
    host.game.advance();
    assert_eq!(wire::digest(guest), wire::digest(&host.game));
}

#[test]
fn t10_programs_only_travel_on_the_ordered_stream() {
    let s = Session::new(&Craft::default(), Site::Apron).unwrap();
    let command = Command::Program {
        revision: 1234,
        code: crate::control::program::Program::compile("throttle = 0.2")
            .unwrap()
            .into(),
    };
    let mut request = edge(&s, 0, command);
    request.sequence = 1 << 48;
    let mut bytes = Vec::new();
    wire::encode(&mut bytes, &request).unwrap();
    assert!(wire::decode_direct(&bytes).is_err());
    let mut encoded = Vec::new();
    wire::encode(&mut encoded, &wire::decode(&bytes).unwrap()).unwrap();
    assert_eq!(encoded, bytes);
}

#[test]
fn t10_fleet_orders_round_trip_and_validate_later_designs() {
    let session = Session::new(&Craft::default(), Site::Apron).unwrap();
    for input in [
        Input::Launch(Box::default(), Site::Orbit),
        Input::Pilot(7),
        Input::Delete(8),
        Input::DeleteDebris(9),
        Input::Cull {
            keep: 3,
            oldest: true,
        },
        Input::Return,
    ] {
        let mut request = edge(&session, 0, Command::Pause);
        request.input = input;
        let mut bytes = Vec::new();
        wire::encode(&mut bytes, &request).unwrap();
        assert!(wire::decode_direct(&bytes).is_err());
        let mut encoded = Vec::new();
        wire::encode(&mut encoded, &wire::decode(&bytes).unwrap()).unwrap();
        assert_eq!(encoded, bytes);
        if matches!(request.input, Input::Launch(..)) {
            let mut payload = bytes.as_slice();
            wire::header(&mut payload).unwrap();
            let model = bytes.len() - payload.len() + 1;
            bytes[model] ^= 1;
            assert!(wire::decode(&bytes).is_err());
            bytes[model] ^= 1;
        }
        bytes.push(0);
        assert!(wire::decode(&bytes).is_err());
    }
}

fn sync(host: &mut Host, peers: &mut [Guest], accepted: impl Fn(&Session) -> bool) {
    let start = Instant::now();
    loop {
        if !accepted(host.session()) {
            host.poll(Instant::now()).unwrap();
        }
        for guest in peers.iter_mut() {
            guest.poll(Instant::now()).unwrap();
        }
        if accepted(host.session())
            && peers.iter().all(|p| {
                p.current()
                    .is_some_and(|(s, _)| s.tick() == host.session().tick())
            })
        {
            for peer in peers {
                let (s, i) = peer.current().unwrap();
                assert_eq!(s.brief(i), host.session().brief(i));
                assert_eq!(wire::digest(s), wire::digest(host.session()));
            }
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn send(peer: &mut Guest, cmd: Command) {
    let (s, i) = peer.current().unwrap();
    peer.send(edge(s, i, cmd)).unwrap();
}

#[test]
#[ignore = "opens loopback TCP sockets"]
fn t10_lan_four_pilots_rejoin_and_brake() {
    let small = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let jets = Craft::decode(include_str!("../../examples/vernier.craft")).unwrap();
    let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &small, Site::Orbit).unwrap();
    let addr = host.address().unwrap();
    let connect = |i| Guest::connect(addr, Ticket([i; 16]), &jets, Site::Orbit).unwrap();
    let mut peers = Vec::new();
    for _ in 0..80 {
        host.poll(Instant::now()).unwrap();
    }
    for id in 1..4 {
        peers.push(connect(id));
        sync(&mut host, &mut peers, |s| {
            s.active.count_ones() == u32::from(id) + 1
        });
    }
    assert_eq!(host.session().active, 15);
    assert_eq!(host.session().world().ships().count(), 4);
    assert!(!host.session().world().has_rcs());
    assert!(host.session().world().ship(2).unwrap().has_rcs());
    let period = || Command::WarpStep {
        up: true,
        physics: false,
    };
    send(&mut peers[1], Command::Select(WarpMode::Time, 3));
    sync(&mut host, &mut peers, |s| s.vote.is_some());
    assert_eq!(host.session().vote.unwrap().proposer, 2);
    host.send(edge(host.session(), 0, period())).unwrap();
    send(&mut peers[0], period());
    sync(&mut host, &mut peers, |s| {
        s.vote.is_some_and(|v| v.agreed == 7)
    });
    assert_eq!(host.session().brief(0).unwrap().rate, 1.);
    send(&mut peers[2], period());
    sync(&mut host, &mut peers, |s| s.vote.is_none());
    assert_eq!(host.session().brief(0).unwrap().rate, 50.);
    send(
        &mut peers[0],
        Command::WarpStep {
            up: false,
            physics: false,
        },
    );
    sync(&mut host, &mut peers, |s| s.brief(0).unwrap().rate == 10.);
    assert_eq!(host.session().brief(0).unwrap().rate, 10.);
    send(&mut peers[2], Command::Throttle(1.));
    sync(&mut host, &mut peers, |s| {
        s.world().ship(3).unwrap().throttle == 1.
    });
    assert_eq!(host.session().world().ship(3).unwrap().throttle, 1.);
    assert_eq!(host.session().world().throttle, 0.);
    let old = edge(host.session(), 3, Command::Throttle(1.));
    peers.pop();
    sync(&mut host, &mut peers, |s| s.active == 7);
    assert_eq!(host.session().active, 7);
    assert_eq!(host.session().world().ship(3).unwrap().throttle, 0.);
    peers.push(connect(3));
    sync(&mut host, &mut peers, |s| s.active == 15);
    peers[2].send(old).unwrap();
    let after = host.session().tick() + 5;
    sync(&mut host, &mut peers, |s| s.tick() >= after);
    assert_eq!(host.session().active, 15);
    assert_eq!(host.session().world().ships().count(), 4);
    assert_eq!(host.session().world().ship(3).unwrap().throttle, 0.);
    eprintln!(
        "{} ticks, {} undelivered journal bytes, {} ships",
        host.session().tick(),
        host.writer.history.len(),
        host.session().world().ships().count()
    );
}

fn docking_approach() -> (Host, Craft, Ticket) {
    use crate::flight::DockState;
    let craft = Craft::docking_trainer();
    let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &craft, Site::Orbit).unwrap();
    let ticket = Ticket([7; 16]);
    let mut hello = TAG.to_vec();
    hello.extend(ticket.0);
    wire::craft(&mut hello, &craft, Site::Orbit);
    assert_eq!(host.writer.join(&hello).unwrap(), 1);
    host.writer.game.run.sim.docking_fixture();
    for pilot in 0..2 {
        let arm = edge(host.session(), pilot, Command::Dock(DockState::Armed));
        assert!(host.writer.submit(pilot, arm).unwrap());
    }
    (host, craft, ticket)
}

#[test]
#[ignore = "opens a loopback listener"]
fn t10_host_validates_predicted_docking_lease_when_the_input_executes() {
    use crate::flight::DockState;
    let (mut host, _, _) = docking_approach();
    while !host.predicted().world().docked() {
        assert!(host.session().tick() < 420);
        host.poll(Instant::now()).unwrap();
    }
    assert!(!host.session().world().docked());
    let release = edge(host.predicted(), 0, Command::Dock(DockState::Release));
    let stamp = release.seen;
    assert!(stamp.lease > host.session().brief(0).unwrap().seen.lease);
    host.send(release).unwrap();
    while host.session().tick() < stamp.tick {
        host.poll(Instant::now()).unwrap();
    }
    assert!(host.session().world().docked());
    host.poll(Instant::now()).unwrap();
    assert!(!host.session().world().docked());
    assert_eq!(host.last_rejection(), 0);
}

#[test]
#[ignore = "opens loopback TCP sockets"]
fn t10_a_canceled_latch_exposes_the_still_held_control_for_release() {
    use crate::flight::DockState;
    let (mut host, _, _) = docking_approach();
    while !host.predicted().world().docked() {
        assert!(host.session().tick() < 420);
        host.poll(Instant::now()).unwrap();
    }
    let b = host.session().brief(0).unwrap();
    let latched = host.predicted().brief(0).unwrap();
    assert_eq!(latched.seen.lease, b.seen.lease + 1);
    // A late close changes the authoritative approach. P1 releases
    // steering against the still visible picture of the dock.
    let turn = edge(
        host.session(),
        0,
        Command::Sticks(Sticks {
            yaw: 1,
            ..Sticks::default()
        }),
    );
    let close = edge(host.session(), 1, Command::Dock(DockState::Closed));
    let sequence = turn.sequence + 1;
    assert!(host.writer.submit(0, turn).unwrap());
    assert!(host.writer.submit(1, close).unwrap());
    let mut connection = Connection::Host(Box::new(host));
    let mut release = Order {
        sequence,
        seen: latched.seen,
        input: Input::Flight(Command::Sticks(Sticks::default())),
    };
    connection.send(release.clone()).unwrap();
    for _ in 0..10 {
        connection.poll(Instant::now()).unwrap();
    }
    assert_eq!(connection.refused_axes(), sequence);
    assert_eq!(connection.held_axes(), Some((b.ship, b.seen.lease)));
    let Connection::Host(host) = &connection else {
        unreachable!()
    };
    assert!(!host.predicted().world().docked());
    assert_eq!(host.session().seats[0].sticks.yaw, 1);
    release.seen = host.predicted().brief(0).unwrap().seen;
    release.sequence += 1;
    connection.send(release).unwrap();
    for _ in 0..10 {
        connection.poll(Instant::now()).unwrap();
    }
    assert_eq!(connection.refused_axes(), 0);
    assert_eq!(connection.held_axes(), None);
    assert_eq!(connection.last_rejection(), sequence);
}

#[test]
#[ignore = "opens loopback TCP sockets"]
fn t10_passenger_can_order_thrust_under_its_predicted_separation_lease() {
    use crate::flight::DockState;
    let (mut host, craft, ticket) = docking_approach();
    while !host.session().world().docked() {
        assert!(host.session().tick() < 420);
        host.writer.game.advance();
    }
    // Start the TCP connection from a genuinely docked checkpoint.
    host.writer.leave(1);
    let mut peers = [Guest::connect(host.address().unwrap(), ticket, &craft, Site::Orbit).unwrap()];
    sync(&mut host, &mut peers, |s| s.active == 0b11);
    let passenger = |s: &Session| s.world().ship(1).unwrap().dock_passenger();
    assert!(passenger(host.session()));
    let boundary = host.session().tick();
    let docked_stamp = host.session().brief(1).unwrap().seen;
    let primary_impulse = host.session().world().thrust_delta_v;
    let passenger_impulse = host.session().world().ship(1).unwrap().thrust_delta_v;
    let release = edge(host.session(), 0, Command::Dock(DockState::Release));
    host.send(release).unwrap();

    let now = Instant::now() + Duration::from_millis(100);
    let deadline = Instant::now() + Duration::from_secs(3);
    let guest = &mut peers[0];
    let burn = loop {
        assert!(
            Instant::now() < deadline,
            "guest did not predict separation"
        );
        guest.poll(now).unwrap();
        if let Some((s, id)) = guest.predicted()
            && !s.world().docked()
        {
            assert_eq!(id, 1);
            break edge(s, id, Command::Throttle(0.6));
        }
        std::thread::yield_now();
    };
    assert_eq!(burn.seen.lease, docked_stamp.lease + 1);
    assert!(burn.seen.tick > boundary);
    assert!(passenger(host.session()));
    let sequence = burn.sequence;
    guest.send(burn).unwrap();
    // A stale order on the same stream proves the host read the burn
    // before advancing either ship. It must reject only this old lease.
    let mut stale = edge(host.session(), 1, Command::Sas);
    stale.seen.lease -= 1;
    stale.sequence = sequence + 1;
    guest.send(stale).unwrap();
    while guest.last_rejection() != sequence + 1 {
        assert!(Instant::now() < deadline, "host did not read the orders");
        host.service(Instant::now()).unwrap();
        guest.poll(now).unwrap();
        std::thread::yield_now();
    }
    assert_eq!(host.session().tick(), boundary);
    assert!(passenger(host.session()));
    assert_eq!(host.session().world().ship(1).unwrap().throttle, 0.);

    sync(&mut host, &mut peers, |s| {
        s.seats[1].sequence == sequence
            && s.world().ship(1).unwrap().thrust_delta_v != passenger_impulse
    });
    let world = host.session().world();
    assert!(!world.docked() && !world.ship(1).unwrap().docked());
    assert_eq!(world.throttle, 0.);
    assert_eq!(world.thrust_delta_v, primary_impulse);
    assert_eq!(world.ship(1).unwrap().throttle, 0.6);
    assert!(
        checkpoint::encode(peers[0].current().unwrap().0).unwrap()
            == checkpoint::encode(host.session()).unwrap()
    );
}

#[test]
fn t10_delayed_journal_converges_despite_missing_and_reordered_hints() {
    // Delay the reliable stream in both directions. Lose the burn hint,
    // duplicate the cutoff, and deliver a stage hint whose actual request
    // misses its deadline. No sleeping or sockets are needed.
    for millis in [20_u64, 80, 180, 500] {
        let lag = (millis * 60).div_ceil(1000);
        let delay = lag + 2;
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut writer = Writer::new(&craft, Site::Orbit).unwrap();
        let mut hello = TAG.to_vec();
        hello.extend([7; 16]);
        wire::craft(&mut hello, &craft, Site::Orbit);
        writer.join(&hello).unwrap();
        let snapshot = checkpoint::encode(&writer.game).unwrap();
        let mut replay = Replay {
            game: Some(checkpoint::decode(&snapshot).unwrap()),
            verified: true,
            cursor: writer.cursor,
            ..Replay::default()
        };
        writer.history.clear();
        let request = |tick, seq, cmd| {
            let mut order = edge(&writer.game, 1, cmd);
            order.sequence = seq;
            order.seen.tick = tick;
            Scheduled {
                pilot: 1,
                tick,
                order,
            }
        };
        let burn = request(4, 1, Command::Throttle(0.7));
        let cutoff = request(8, 2, Command::Throttle(0.));
        let stage = request(12, 3, Command::Stage);
        let mut incoming = VecDeque::new();
        let mut promoted = 0;
        for wall in 0..=delay + lag + 24 {
            if wall == 8 + lag {
                replay.prediction.hint(cutoff.clone());
                replay.prediction.hint(cutoff.clone());
            }
            if wall == 12 + lag {
                replay.prediction.hint(stage.clone());
            }
            if wall == 13 + lag {
                replay.prediction.hint(burn.clone());
            }
            if (delay..delay + 24).contains(&wall) {
                for input in [&burn, &cutoff] {
                    if writer.game.tick() == input.tick {
                        assert!(writer.submit(input.pilot, input.order.clone()).unwrap());
                    }
                }
                writer.game.advance();
                let mut log = writer.history.as_slice();
                while !log.is_empty() {
                    let frame = wire::next_frame(&mut log).unwrap().unwrap();
                    incoming.push_back((wall + lag, frame.to_vec()));
                }
                writer.history.clear();
                let clock = wire::Clock {
                    tick: writer.game.tick(),
                    cursor: writer.cursor,
                    digest: checkpoint::digest(&writer.game),
                    delay: delay as u8,
                    ..Default::default()
                };
                incoming.push_back((wall + lag, clock.encode()));
            }
            while incoming.front().is_some_and(|(due, _)| *due <= wall) {
                let frame = incoming.pop_front().unwrap().1;
                assert!(replay.queue(&frame));
                let mut budget = 30;
                let clock = frame[0] == CLOCK;
                while !replay.apply(&mut budget, Instant::now()).unwrap() {
                    budget = 30;
                }
                if clock && budget == 30 {
                    promoted += 1;
                }
            }
            let base = replay.game.as_ref().unwrap();
            replay
                .prediction
                .advance(base, wall.min(24), Instant::now());
        }
        assert!(incoming.is_empty() && replay.verified);
        assert_eq!(replay.cursor, writer.cursor);
        let verified = replay.game.unwrap();
        assert_eq!(verified.seats[1].sequence, 2);
        assert_eq!(
            checkpoint::digest(&verified),
            checkpoint::digest(&writer.game)
        );
        eprintln!("{millis} ms one-way, {promoted} of 24 seals reused a forecast");
    }
}
