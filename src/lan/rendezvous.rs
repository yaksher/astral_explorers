//! P3d's shared-clock rendezvous. The visiting pilot previews a private
//! coast, docks, disconnects and returns. The player host surprises the
//! visitor with a short burn. Every command uses the normal transport.
use super::*;
use crate::flight::DockState;

fn send_host(lab: &mut Lab, command: Command) {
    let s = lab.host.predicted();
    let order = Order {
        seen: s.brief(0).unwrap().seen,
        sequence: s.seats[0].sequence + 1,
        input: Input::Flight(command),
    };
    lab.host.send(order).unwrap();
}

fn setup(players: usize, path: Path) -> Lab {
    let craft = Craft::docking_trainer();
    let mut lab = Lab::new(&craft, players, path, true);
    // Seed a checkpoint with the visiting pilots' reserved stations before
    // the handshake. No position or velocity adjustments follow this point.
    let writer = &mut lab.host.writer;
    for id in 1..players {
        let mut hello = TAG.to_vec();
        hello.extend([id as u8; 16]);
        wire::craft(&mut hello, &craft, Site::Orbit);
        assert_eq!(writer.join(&hello).unwrap(), id);
        writer.leave(id);
    }
    let world = &mut writer.game.run.sim;
    for id in 0..players {
        world.ship_mut(id).unwrap().time = 996.;
    }
    world.docking_fixture();
    let offset = world.direction() * 25.093;
    let visitor = world.ship_mut(1).unwrap();
    visitor.pos = visitor.pos + offset;
    lab.until(Lab::ready);
    lab
}

fn trial(players: usize, ms: u64) {
    let path = Path { ms, jitter: true };
    let mut lab = setup(players, path);
    let topology = lab.host.session().world().topology_revision();
    let mask = (1 << players) - 1;
    lab.until(|l| l.host.session().tick() >= 240 && l.clients[0].guest.current().is_some());
    assert_eq!(lab.host.session().active, mask);
    let visitor = &lab.clients[0].guest;
    let (s, id) = visitor.current().unwrap();
    assert_eq!(id, 1);
    let mut preview = s.clone();
    while preview.tick() < 240 {
        preview.advance();
    }
    assert!((preview.world().time - 1000.).abs() < 1e-7);
    let mut check = preview.clone();
    while check.tick() < lab.host.session().tick() {
        check.advance();
    }
    assert!(checkpoint::encode(&check).unwrap() == checkpoint::encode(lab.host.session()).unwrap());
    let live = lab.host.session().tick();
    for _ in 0..3600 {
        preview.advance();
    }
    assert!((preview.world().time - 1060.).abs() < 1e-7);
    assert_eq!(lab.host.session().tick(), live);
    let before = lab.host.session().world().thrust_delta_v;
    while lab.host.predicted().tick() < 840 {
        assert!(lab.wall < 1200, "host forecast stalled");
        lab.tick(true);
    }
    assert_eq!(lab.host.predicted().tick(), 840);
    assert!((lab.host.predicted().world().time - 1010.).abs() < 1e-7);
    assert_eq!(lab.host.predicted().world().thrust_delta_v, before);
    send_host(&mut lab, Command::Throttle(0.2));
    lab.tick(true);
    send_host(&mut lab, Command::Throttle(0.));
    // A shrinking delay can commit two ticks in one poll.
    lab.until(|l| l.host.session().tick() >= 841);
    let impulse = (lab.host.session().world().thrust_delta_v - before).len();
    assert!((0.010..0.012).contains(&impulse), "burn {impulse}");
    lab.until(|l| l.host.session().tick() >= 960);
    assert_eq!(lab.host.session().world().throttle, 0.);

    let proposed = lab.wall;
    send_host(&mut lab, Command::Map(MapAction::Warp(1060.)));
    lab.until(|l| {
        l.clients
            .iter()
            .all(|c| c.guest.predicted().is_some_and(|(s, _)| s.vote.is_some()))
    });
    let now = lab.now();
    for c in &mut lab.clients {
        c.send(
            Command::WarpStep {
                up: true,
                physics: false,
            },
            now,
            lab.wall,
        );
    }
    lab.until(|l| l.host.session().vote.is_none());
    let vote_ticks = lab.wall - proposed;
    lab.until(|l| {
        l.clients.iter().all(|c| {
            c.guest
                .current()
                .is_some_and(|(s, _)| s.run.warp() == Warp::AtNode)
        })
    });
    let stop = lab.host.session().world();
    assert_eq!(stop.time, 1060.);
    let surprise = (stop.pos - preview.world().pos).len();
    assert!(surprise > 0.4, "forecast missed the burn by {surprise}");
    assert_eq!(
        lab.clients[0].guest.current().unwrap().0.world().pos,
        stop.pos
    );

    send_host(&mut lab, Command::ResumeNode);
    lab.until(|l| {
        l.clients[0]
            .guest
            .current()
            .is_some_and(|(s, _)| s.world().time > 1061.)
    });
    let now = lab.now();
    send_host(&mut lab, Command::Dock(DockState::Armed));
    lab.clients[0].send(Command::Dock(DockState::Armed), now, lab.wall);
    let mut stale = None;
    let deadline = lab.wall + 1500;
    while !lab.host.session().world().docked() {
        assert!(
            lab.wall < deadline && lab.host.session().world().time < 1082.,
            "missed dock {players} pilots {ms} ms"
        );
        if let Some((s, id)) = lab.clients[0].guest.predicted()
            && !s.world().docked()
        {
            stale = Some(s.brief(id).unwrap().seen);
        }
        lab.tick(true);
    }
    let docked = lab.host.session().world();
    let capture = docked.time;
    assert!((capture - 1080.).abs() < 0.1, "capture {capture}");
    assert_eq!(docked.topology_revision(), topology + 1);
    assert_eq!(docked.collision_count, 0);
    let lease = lab.host.session().seats[1].term;
    let seen = stale.unwrap();
    assert_eq!(seen.lease + 1, lease);
    let now = lab.now();
    let c = &mut lab.clients[0];
    let sequence = c.sequence + 1;
    c.guest
        .send_at(
            Order {
                seen,
                sequence,
                input: Input::Flight(Command::Throttle(0.9)),
            },
            now,
        )
        .unwrap();
    lab.until(|l| l.clients[0].guest.last_rejection() == sequence);
    assert_eq!(lab.host.session().world().ship(1).unwrap().throttle, 0.);
    assert!(lab.host.session().world().docked());
    let previous = lab.host.session().brief(1).unwrap().seen;
    let bytes = lab.clients.remove(0).relay.bytes();
    lab.until(|l| l.host.session().active == mask & !2);
    lab.clients.insert(
        0,
        Client::new(
            &lab.host,
            &Craft::docking_trainer(),
            Ticket([1; 16]),
            path,
            lab.now(),
        ),
    );
    lab.until(|l| l.ready() && l.clients[0].guest.current().unwrap().0.active == mask);
    let (s, id) = lab.clients[0].guest.current().unwrap();
    assert_eq!((id, s.seats[id].term), (1, lease + 1));
    assert!(s.world().docked());
    // A neutral release is allowed on a docked passenger even through
    // topology changes or long delays. Only the old lease rules it out.
    let cursor = lab.host.writer.cursor;
    let now = lab.now();
    lab.clients[0]
        .guest
        .send_at(
            Order {
                seen: previous,
                sequence: 1,
                input: Input::Flight(Command::Sticks(Sticks::default())),
            },
            now,
        )
        .unwrap();
    lab.until(|l| l.clients[0].guest.last_rejection() == 1);
    assert_eq!(lab.host.writer.cursor, cursor);
    assert_eq!(lab.host.session().seats[id].sequence, 0);
    send_host(&mut lab, Command::Dock(DockState::Release));
    lab.until(|l| !l.host.session().world().docked());
    for _ in 0..120 {
        lab.tick(true);
    }
    lab.finish();
    let s = lab.host.session();
    assert_eq!(s.seats[1].term, lease + 2);
    assert_eq!(s.world().topology_revision(), topology + 2);
    assert_eq!(s.world().collision_count, 0);
    let mut traffic = lab
        .clients
        .iter()
        .map(|c| c.relay.bytes())
        .collect::<Vec<_>>();
    traffic[0].0 += bytes.0;
    traffic[0].1 += bytes.1;
    traffic[0].2 += bytes.2;
    let traffic = traffic
        .iter()
        .map(|(u, d, h)| format!("{u}/{d}/{h}"))
        .collect::<Vec<_>>()
        .join(" ");
    let stats = &mut lab.stats;
    assert!(stats.max_lead <= MAX_LEAD as f64 / 60. + 1e-7);
    eprintln!(
        "T10,{players},{ms},{capture:.5},{surprise:.6},{vote_ticks},{:.6},{:.6},{:.6},{:.6},{:.6},{},{},{},{},{},{},{traffic}",
        stats.max_error,
        stats.time_error,
        stats.max_lead,
        stats.max_forward,
        stats.max_backward,
        stats.comparisons,
        stats.repairs,
        s.tick(),
        lab.host.writer.cursor,
        stats.server.summary(),
        stats.pilots.summary()
    );
}

// A missed vote or resume is a refusal, never a delayed action. Only
// an explicit refusal lets this test pilot issue a new command.
fn guest_clock_action(lab: &mut Lab, command: Command) -> u64 {
    let before = lab.host.session();
    let (vote, warp, accepted) = (before.vote, before.run.warp(), before.seats[1].sequence);
    for _ in 0..2 {
        let now = lab.now();
        let c = &mut lab.clients[0];
        let target = c.guest.sync.present(now).max(c.displayed.unwrap().tick);
        c.send(command.clone(), now, lab.wall);
        let sequence = c.sequence;
        lab.until(|l| {
            l.host.session().seats[1].sequence == sequence
                || l.clients[0].guest.last_rejection() == sequence
        });
        let s = lab.host.session();
        if s.seats[1].sequence == sequence {
            // A shrinking buffer can cross two boundaries in one poll.
            assert!((target + 1..=target + 2).contains(&s.tick()));
            return target;
        }
        assert!(s.tick() > target);
        assert_eq!(s.seats[1].sequence, accepted);
        assert!(s.vote == vote);
        assert_eq!(s.run.warp(), warp);
        eprintln!("Refused guest clock command {sequence} for tick {target}");
    }
    panic!("two consecutive clock commands refused");
}

#[test]
#[ignore = "impaired TCP and UDP loopback flight"]
fn t10_a_guest_can_resume_after_an_idle_second_at_a_node() {
    idle_stop(false);
    idle_stop(true);
}

fn idle_stop(delay_resume: bool) {
    let path = Path {
        ms: 500,
        jitter: false,
    };
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut lab = Lab::new(&craft, 2, path, false);
    lab.until(|l| l.ready() && l.wall >= 180);
    let stop = lab.host.session().world().time + 6.;
    send_host(&mut lab, Command::Map(MapAction::Warp(stop)));
    lab.until(|l| {
        l.clients[0]
            .guest
            .predicted()
            .is_some_and(|(s, _)| s.vote.is_some())
    });
    guest_clock_action(
        &mut lab,
        Command::WarpStep {
            up: true,
            physics: false,
        },
    );
    lab.until(|l| {
        l.clients[0]
            .guest
            .current()
            .is_some_and(|(s, _)| s.run.warp() == Warp::AtNode)
    });
    let start = lab.clients[0].displayed.unwrap().tick;
    for _ in 0..60 {
        lab.tick(true);
        let guest = &lab.clients[0].guest;
        let (s, _) = guest.predicted().unwrap();
        assert_eq!(s.world().time, stop);
        assert_eq!(s.tick(), guest.current().unwrap().0.tick());
    }
    assert!(lab.clients[0].displayed.unwrap().tick > start);
    let before = lab.stats.rejections;
    if delay_resume {
        // Hold the first resume beyond the maximum commit delay.
        lab.clients[0].relay.hold_uplink_until(lab.wall + 48);
    }
    let target = guest_clock_action(&mut lab, Command::ResumeNode);
    if delay_resume {
        assert_eq!(lab.stats.rejections, before + 1);
    }
    let s = lab.host.session();
    assert_eq!(s.run.warp(), Warp::REALTIME);
    let elapsed = (s.tick() - target) as f64 / 60.;
    assert!((s.world().time - stop - elapsed).abs() < 1e-9);
    lab.finish();
    assert_eq!(lab.stats.rejections + 2, lab.clients[0].sequence);
    assert_eq!(lab.stats.repairs, 0);
}

#[test]
#[ignore = "impaired TCP and UDP loopback flight"]
fn t10_impaired_rendezvous_rejoin_and_split() {
    for players in [2, 3, 4] {
        for ms in [20, 80, 180, 500] {
            trial(players, ms);
        }
    }
}
