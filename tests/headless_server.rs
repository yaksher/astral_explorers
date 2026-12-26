use astral_explorers::{
    craft::Craft,
    flight::Site,
    pilot::{
        Command, WarpMode,
        multiplayer::{
            Brief, Input, Order, PILOTS, Session,
            lan::{Guest, Ticket},
        },
    },
};
use std::{
    io::{self, BufRead, BufReader},
    net::SocketAddr,
    process::{Child, Command as Process, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(5);

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start() -> (Server, SocketAddr) {
    let mut server = Server(
        Process::new(env!("CARGO_BIN_EXE_astral-server"))
            .args(["--bind", "127.0.0.1:0"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut output = BufReader::new(server.0.stdout.take().unwrap());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        if output.read_line(&mut line).is_ok() {
            let _ = tx.send(line);
        }
        let _ = io::copy(&mut output, &mut io::sink());
    });
    let line = rx.recv_timeout(TIMEOUT).expect("server startup stalled");
    let addr: SocketAddr = line
        .trim()
        .strip_prefix("Listening on ")
        .unwrap()
        .parse()
        .unwrap();
    assert!(addr.ip().is_loopback());
    assert_ne!(addr.port(), 0);
    (server, addr)
}

#[track_caller]
fn wait_for(peers: &mut [Guest], ready: impl Fn(&Session, Brief) -> bool) {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        for peer in peers.iter_mut() {
            peer.poll(Instant::now()).unwrap();
        }
        if peers.iter().all(|peer| {
            peer.current()
                .is_some_and(|(s, id)| ready(s, s.brief(id).unwrap()))
        }) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "waiting for confirmed server state"
        );
        thread::sleep(Duration::from_millis(4));
    }
}

fn send(peer: &mut Guest, sequence: u64, command: Command) {
    let (s, id) = peer.current().unwrap();
    peer.send(Order {
        seen: s.brief(id).unwrap().seen,
        sequence,
        input: Input::Flight(command),
    })
    .unwrap();
}

#[test]
#[ignore = "starts a headless server and opens loopback sockets"]
fn t10_empty_server_keeps_the_world_and_can_admit_a_new_pilot_without_p1() {
    let (_server, addr) = start();
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let join = || Guest::connect(addr, Ticket::new().unwrap(), &craft, Site::Orbit).unwrap();
    let mut first = [join()];
    wait_for(&mut first, |_, b| b.pilot == 0);
    drop(first);

    // This join needs a fresh checkpoint with P1's ship but no P1 lease.
    let mut second = [join()];
    wait_for(&mut second, |s, b| {
        b.pilot == 1 && b.active == 0b10 && s.ships().count() == 2
    });
    send(&mut second[0], 1, Command::Select(WarpMode::Time, 1));
    wait_for(&mut second, |_, b| b.rate > 1.);
}

#[test]
#[ignore = "starts a headless server and opens loopback sockets"]
fn t10_headless_clock_pauses_without_pilots_and_resumes_on_rejoin() {
    let (_server, addr) = start();
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let ticket = Ticket::new().unwrap();
    let join = || Guest::connect(addr, ticket, &craft, Site::Orbit).unwrap();
    let mut first = [join()];
    wait_for(&mut first, |_, b| b.active == 1 && b.piloting == 1);
    let (session, _) = first[0].current().unwrap();
    let initial = (session.tick(), session.world().time);
    wait_for(&mut first, |s, b| {
        b.rate == 1. && s.tick() >= initial.0 + 4 && s.world().time > initial.1
    });
    let (session, id) = first[0].current().unwrap();
    let original = session.brief(id).unwrap();
    let before_idle = (session.tick(), session.world().time);
    drop(first);

    thread::sleep(Duration::from_secs(4));

    let mut resumed = [join()];
    wait_for(&mut resumed, |_, b| b.active == 1 && b.piloting == 1);
    let (session, id) = resumed[0].current().unwrap();
    let rejoined = session.brief(id).unwrap();
    assert_eq!(id, 0);
    assert_eq!(rejoined.ship, original.ship);
    assert_eq!(rejoined.seen.lease, original.seen.lease + 1);
    assert_eq!(session.ships().count(), 1);
    let resumed_clock = (session.tick(), session.world().time);
    // Allow live ticks around disconnect detection and the reconnect checkpoint.
    assert!(
        (before_idle.0..before_idle.0 + 120).contains(&resumed_clock.0),
        "tick advanced from {} to {} across the idle interval",
        before_idle.0,
        resumed_clock.0
    );
    assert!(
        (before_idle.1..before_idle.1 + 2.).contains(&resumed_clock.1),
        "simulation time advanced from {} to {} across the idle interval",
        before_idle.1,
        resumed_clock.1
    );
    wait_for(&mut resumed, |s, b| {
        b.rate == 1. && s.tick() >= resumed_clock.0 + 4 && s.world().time > resumed_clock.1
    });
}

#[test]
#[ignore = "starts a headless server and opens loopback sockets"]
fn t10_headless_server_leaves_all_stations_to_remote_pilots() {
    let (_server, addr) = start();
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let join = |ticket| Guest::connect(addr, ticket, &craft, Site::Orbit).unwrap();
    let ticket = Ticket::new().unwrap();
    let mut peers = vec![join(ticket)];
    wait_for(&mut peers, |s, b| b.pilot == 0 && s.ships().count() == 1);
    let first = peers[0].current().unwrap().0.brief(0).unwrap();
    for _ in 1..PILOTS {
        peers.push(join(Ticket::new().unwrap()));
    }
    wait_for(&mut peers, |s, b| {
        b.piloting == 0b1111 && s.ships().count() == PILOTS
    });

    send(&mut peers[0], 1, Command::Select(WarpMode::Time, 3));
    wait_for(&mut peers, |_, b| b.vote.is_some() && b.rate == 1.);
    for peer in &mut peers[1..] {
        send(peer, 1, Command::Select(WarpMode::Time, 3));
    }
    wait_for(&mut peers, |_, b| b.rate == 50.);
    send(&mut peers[0], 2, Command::CancelWarp);
    wait_for(&mut peers, |_, b| b.rate == 1.);
    send(&mut peers[0], 3, Command::Throttle(0.5));
    wait_for(&mut peers, |s, _| s.world().throttle == 0.5);

    drop(peers.remove(0));
    wait_for(&mut peers, |s, b| {
        b.active == 0b1110 && s.world().throttle == 0.
    });
    peers.insert(0, join(ticket));
    wait_for(&mut peers, |s, b| {
        b.active == 0b1111 && s.ships().count() == PILOTS
    });
    let (s, id) = peers[0].current().unwrap();
    let rejoined = s.brief(id).unwrap();
    assert_eq!(id, 0);
    assert_eq!(rejoined.ship, first.ship);
    assert!(rejoined.seen.lease > first.seen.lease);
}

#[test]
#[ignore = "starts a headless server and opens loopback sockets"]
fn t10_a_pilot_resuming_an_empty_server_cannot_use_the_pre_return_lease() {
    let (_server, addr) = start();
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let ticket = Ticket::new().unwrap();
    let join = || Guest::connect(addr, ticket, &craft, Site::Orbit).unwrap();
    let mut first = [join()];
    wait_for(&mut first, |_, b| b.pilot == 0 && b.piloting == 1);
    send(&mut first[0], 1, Command::Throttle(0.5));
    wait_for(&mut first, |s, _| s.world().throttle == 0.5);
    let (session, id) = first[0].current().unwrap();
    let original = session.brief(id).unwrap();
    first[0]
        .send(Order {
            seen: original.seen,
            sequence: 2,
            input: Input::Return,
        })
        .unwrap();
    wait_for(&mut first, |s, b| {
        b.active == 1 && b.piloting == 0 && s.world().throttle == 0.
    });
    let (session, id) = first[0].current().unwrap();
    let returned = session.brief(id).unwrap();
    assert!(returned.seen.lease > original.seen.lease);
    drop(first);

    // The server rejects a duplicate ticket until it has processed the old EOF.
    let deadline = Instant::now() + TIMEOUT;
    let mut resumed = join();
    loop {
        assert!(Instant::now() < deadline, "waiting for the pilot to resume");
        match resumed.poll(Instant::now()) {
            Ok(()) if resumed.current().is_some() => break,
            Ok(()) => (),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset
                ) =>
            {
                resumed = join()
            }
            Err(e) => panic!("resuming pilot: {e}"),
        }
        thread::sleep(Duration::from_millis(4));
    }
    let (session, id) = resumed.current().unwrap();
    let rejoined = session.brief(id).unwrap();
    assert_eq!(id, 0);
    assert_eq!(rejoined.ship, original.ship);
    assert_eq!(session.ships().count(), 1);
    assert_eq!((rejoined.active, rejoined.piloting), (1, 1));
    assert!(rejoined.seen.lease > returned.seen.lease);
    assert_eq!(session.world().throttle, 0.);

    for (sequence, input) in [
        (90, Input::Return),
        (91, Input::Flight(Command::Throttle(1.))),
    ] {
        resumed
            .send(Order {
                seen: original.seen,
                sequence,
                input,
            })
            .unwrap();
    }
    let deadline = Instant::now() + TIMEOUT;
    while resumed.receipt() != (90, false)
        || resumed.last_rejection() != 91
        || resumed.current().is_none()
    {
        assert!(
            Instant::now() < deadline,
            "waiting for stale order rejection"
        );
        resumed.poll(Instant::now()).unwrap();
        thread::sleep(Duration::from_millis(4));
    }
    let (session, id) = resumed.current().unwrap();
    assert_eq!(session.brief(id).unwrap().seen.lease, rejoined.seen.lease);
    assert_eq!(session.brief(id).unwrap().piloting, 1);
    assert_eq!(session.world().throttle, 0.);

    send(&mut resumed, 1, Command::Throttle(0.5));
    wait_for(&mut [resumed], |s, _| s.world().throttle == 0.5);
}
