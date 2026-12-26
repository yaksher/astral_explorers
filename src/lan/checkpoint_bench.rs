//! Time a single publication including clock, new transfers and first writes.
//! Physics, guest decoding, checks and any subsequent flushes are outside it.
use super::super::measure::Work;
use super::*;

fn stations() -> (Host, Vec<Guest>) {
    let craft = Craft::docking_trainer();
    assert_eq!(craft.count(), 21);
    let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &craft, Site::Orbit).unwrap();
    let address = host.address().unwrap();
    let guests = (1..4)
        .map(|i| Guest::connect(address, Ticket([i; 16]), &craft, Site::Orbit).unwrap())
        .collect();
    let deadline = Instant::now() + Duration::from_secs(5);
    while host.peers.len() != 3 {
        assert!(Instant::now() < deadline);
        host.service(Instant::now()).unwrap();
    }
    (host, guests)
}

fn verify(host: &mut Host, guests: &mut [Guest]) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let connected = host.peers.len();
    let image = checkpoint::encode(host.session()).unwrap();
    let target = host.session().tick();
    loop {
        for guest in guests.iter_mut() {
            guest.poll(Instant::now()).unwrap();
        }
        if guests.iter().all(|guest| {
            guest
                .current()
                .is_some_and(|(game, _)| game.tick() == target)
        }) {
            break;
        }
        assert!(Instant::now() < deadline);
        host.service(Instant::now()).unwrap();
        host.publish(Instant::now());
        assert_eq!(host.peers.len(), connected);
    }
    for guest in guests {
        assert!(checkpoint::encode(guest.current().unwrap().0).unwrap() == image);
    }
    image
}

#[test]
#[ignore = "opens loopback TCP sockets"]
fn t10_same_tick_departure_changes_the_next_checkpoint_and_clock() {
    let (mut host, mut guests) = stations();
    host.publish(Instant::now());
    let before = verify(&mut host, &mut guests);
    let departed = guests.pop().unwrap().current().unwrap().1;
    let deadline = Instant::now() + Duration::from_secs(5);
    while host.session().brief(departed).is_some() {
        assert!(Instant::now() < deadline);
        host.service(Instant::now()).unwrap();
    }
    // One guest gets a new image and the other replays the departure.
    host.peers[0].repair = Some(Vec::new());
    while guests.iter().any(|g| {
        g.current()
            .is_none_or(|(game, _)| game.brief(departed).is_some())
    }) {
        assert!(Instant::now() < deadline);
        host.publish(Instant::now());
        for guest in &mut guests {
            guest.poll(Instant::now()).unwrap();
        }
    }
    assert_eq!(host.session().tick(), 0);
    assert_eq!(host.peers[0].checkpoints, 2);
    assert_eq!(host.peers[1].checkpoints, 1);
    assert!(verify(&mut host, &mut guests) != before);
}

#[test]
#[ignore = "opens loopback TCP sockets"]
fn t10_simultaneous_joins_share_one_image_and_drain_independently() {
    let (mut host, mut guests) = stations();
    // Exceed one poll's bulk budget with an ordinary fleet. All three
    // uploads must retain their own progress into the next publication.
    let craft = Craft::decode(&format!("KSP7 0 Aa{}BaDaEaBaDa", "La".repeat(256))).unwrap();
    let mut sequence = 0;
    while checkpoint::fingerprint(host.session()).1 <= 1024 * 1024 {
        sequence += 1;
        assert!(sequence <= 32);
        let launch = Order {
            seen: host.session().brief(0).unwrap().seen,
            sequence,
            input: Input::Launch(Box::new(craft.clone()), Site::Orbit),
        };
        assert!(host.writer.submit(0, launch).unwrap());
    }
    host.publish(Instant::now());
    assert_eq!(host.peers.len(), 3);
    let image = host.peers[0].upload.as_ref().unwrap();
    for peer in &host.peers[1..] {
        assert!(image.shares_image(peer.upload.as_ref().unwrap()));
    }
    let original = verify(&mut host, &mut guests[1..]);
    assert!(guests[0].current().is_none());
    assert!(verify(&mut host, &mut guests[..1]) == original);
    assert!(
        host.peers
            .iter()
            .all(|p| p.checkpoints == 1 && p.upload.is_none())
    );
}

#[test]
#[ignore = "release benchmark of simultaneous checkpoint sends on loopback"]
fn lan_checkpoint_batch() {
    let n = std::env::var("ASTRAL_LAN_TICKS").map_or(360, |s| s.parse::<usize>().unwrap());
    let warmup = 40;
    for recipients in [0, 1, 3] {
        let (mut host, mut guests) = stations();
        host.publish(Instant::now());
        verify(&mut host, &mut guests);
        let mut work = Work::default();
        let mut crc = u32::MAX;
        let mut bytes = 0;
        for i in 0..warmup + n {
            host.service(Instant::now()).unwrap();
            host.step().unwrap();
            for peer in host.peers.iter_mut().take(recipients) {
                assert!(peer.repair.is_none() && peer.upload.is_none());
                peer.repair = Some(Vec::new());
            }
            let now = Instant::now();
            if i < warmup {
                host.publish(now);
            } else {
                work.measure(|| host.publish(now));
            }
            assert_eq!(host.peers.len(), 3);
            for (index, peer) in host.peers.iter().enumerate() {
                let sent = if index < recipients { i as u64 + 1 } else { 0 };
                assert_eq!(peer.checkpoints, 1 + sent);
            }
            let image = verify(&mut host, &mut guests);
            if i >= warmup {
                bytes += image.len();
                // Include only each checkpoint's checksum. Appending a CRC
                // to its own protected bytes would give a fixed residue.
                crc = crate::checkpoint::checksum_update(crc, image.last_chunk::<4>().unwrap());
            }
        }
        assert_eq!(work.steps, 0);
        eprintln!(
            "CHECKPOINT,4,21,{recipients},{crc},{bytes},{}",
            work.comparison()
        );
    }
}
