//! Time the path from sending simultaneous inputs to receiving every
//! TCP preview. No physics step, clock publication or UDP in the timer.
use super::super::measure::Work;
use super::*;

fn links(n: usize) -> (Host, Vec<(Link, TcpStream)>) {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    assert_eq!(craft.count(), 3);
    let mut writer = Writer::new(&craft, Site::Orbit).unwrap();
    writer.tickets[0] = Some(Ticket([0; 16]));
    writer.leave(0);
    let listener = Listener::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let mut host = Host::start(listener, writer, None);
    let mut clients = Vec::new();
    for pilot in 0..n {
        let ticket = Ticket([pilot as u8; 16]);
        let (link, bulk, _) =
            transfer::connect(host.address().unwrap(), ticket, &craft, Site::Orbit).unwrap();
        clients.push((link, bulk));
        let start = Instant::now();
        while host.peers.len() <= pilot {
            assert!(start.elapsed() < Duration::from_secs(5));
            host.service(Instant::now()).unwrap();
        }
        assert_eq!(host.peers[pilot].pilot, pilot);
    }
    (host, clients)
}

#[test]
#[ignore = "release benchmark of immediate control previews on loopback"]
fn lan_relay_batch() {
    let count = std::env::var("ASTRAL_LAN_TICKS").map_or(360, |s| s.parse::<usize>().unwrap());
    let warm = 40;
    for (players, samples) in [(2, 1), (3, 1), (4, 1), (4, 3)] {
        let (mut host, mut clients) = links(players);
        let mut scratch = wire::receive_buffer();
        let mut work = Work::default();
        let mut writes = 0;
        let mut previews = 0;
        let mut accepted = 0;
        for poll in 0..warm + count {
            let tick = host.session().tick();
            let cursor = host.writer.cursor;
            let mut expected = Vec::new();
            for (pilot, (link, _)) in clients.iter_mut().enumerate() {
                let seen = host.session().brief(pilot).unwrap().seen;
                for sample in 0..samples {
                    let sequence = (poll * samples + sample + 1) as u64;
                    let sticks = Sticks {
                        analog: [((sequence + pilot as u64 * 7) % 91) as i8 - 45, 0],
                        ..Sticks::default()
                    };
                    let order = Order {
                        seen,
                        sequence,
                        input: Input::Flight(Command::Sticks(sticks)),
                    };
                    let mut bytes = vec![ORDER];
                    wire::put_number(&mut bytes, tick);
                    wire::encode(&mut bytes, &order).unwrap();
                    link.queue(&bytes).unwrap();
                    expected.push(hint(&Scheduled { tick, pilot, order }).unwrap().unwrap());
                }
            }
            let mut observed = [[0; PILOTS]; PILOTS];
            let mut remaining = players * (players - 1) * samples;
            let mut relay = || {
                let end = Instant::now() + Duration::from_secs(3);
                while remaining != 0 {
                    for (link, _) in &mut clients {
                        link.flush().unwrap();
                    }
                    let now = Instant::now();
                    assert!(now < end);
                    host.service(now).unwrap();
                    for (id, (link, _)) in clients.iter_mut().enumerate() {
                        link.receive(now, &mut scratch).unwrap();
                        while let Some(frame) = link.next().unwrap() {
                            if poll == 0 && (frame.starts_with(TAG) || frame[0] == ENDPOINTS) {
                                continue;
                            }
                            assert_eq!(frame[0], HINT);
                            let pilot = frame[1] as usize;
                            assert_ne!(id, pilot);
                            let received = &mut observed[id][pilot];
                            assert!(*received < samples);
                            assert_eq!(frame, &expected[pilot * samples + *received]);
                            *received += 1;
                            remaining -= 1;
                        }
                    }
                }
            };
            if poll < warm {
                relay();
            } else {
                work.measure(relay);
            }
            assert_eq!(host.session().tick(), tick);
            assert_eq!(host.writer.cursor, cursor);
            assert_eq!(host.pending.len(), expected.len());
            let sent = host
                .peers
                .iter_mut()
                .map(|peer| std::mem::take(&mut peer.link.writes))
                .sum::<usize>();
            host.step().unwrap();
            assert_eq!(host.writer.cursor - cursor, expected.len() as u64);
            if poll >= warm {
                writes += sent;
                previews += expected.len() * (players - 1);
                accepted += expected.len();
            }
        }
        assert_eq!(work.steps, 0);
        let digest = checkpoint::digest(host.session());
        eprintln!(
            "RELAY,{players},3,{samples},{accepted},{previews},{writes},{digest},{}",
            work.comparison()
        );
    }
}
