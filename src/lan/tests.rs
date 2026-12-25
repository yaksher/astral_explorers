use super::*;

fn edge(game: &Session, pilot: usize, cmd: Command) -> Order {
    Order {
        seen: game.brief(pilot).unwrap().seen,
        sequence: game.seats[pilot].sequence + 1,
        input: Input::Flight(cmd),
    }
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
    bytes[index] = 0;
    bytes.push(0);
    assert!(wire::decode(&bytes).is_err());
    for tag in [4, 21, 22] {
        bytes[40] = tag;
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
    bytes[..4].copy_from_slice(&(model - 1).to_le_bytes());
    assert!(wire::design(&bytes).is_err());
}

#[test]
fn t10_replay_never_publishes_a_partial_or_diverging_boundary() {
    let game = Session::new(&Craft::default(), Site::Apron).unwrap();
    let mut replay = Replay {
        game: Some(game),
        ..Replay::default()
    };
    replay.pending.push(CLOCK);
    replay.pending.extend(80u64.to_le_bytes());
    replay.pending.extend(0u32.to_le_bytes());
    replay.pending.extend([0; 9]);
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
        let len = u32::from_le_bytes(take(&mut log).unwrap()) as usize;
        replay.pending.extend_from_slice(&log[..len]);
        log = &log[len..];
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
        let mut encoded = Vec::new();
        wire::encode(&mut encoded, &wire::decode(&bytes).unwrap()).unwrap();
        assert_eq!(encoded, bytes);
        if matches!(request.input, Input::Launch(..)) {
            bytes[41] ^= 1;
            assert!(wire::decode(&bytes).is_err());
            bytes[41] ^= 1;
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
        "{} ticks, {} bytes of join history, {} ships",
        host.session().tick(),
        host.writer.history.len(),
        host.session().world().ships().count()
    );
}
