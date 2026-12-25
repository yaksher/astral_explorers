use super::*;
use astral_explorers::{
    craft::Craft,
    flight::{Body, Maneuver},
    pilot::Command,
    recording::Start,
};
use std::{fs, time::Duration};

fn pad() -> (Session, Mission) {
    let mut s = Session::new(Craft::default(), Start::Pad).unwrap();
    s.command(Command::Suspend(true));
    let m = Mission::from_run(s.run().clone());
    (s, m)
}

#[test]
fn t09_moon_orbit_and_planet_focus_round_trip_independently() {
    let mut s = Session::new(Craft::default(), Start::Orbit(Body::Azure)).unwrap();
    s.tick();
    s.command(Command::Suspend(true));
    let mut flight = Mission::from_run(s.run().clone());
    flight.view = View::Map;
    flight.chart.record(&flight.run.sim);
    flight.chart.focus_body(Body::Viridian);
    let display = Display::capture(&flight);
    let bytes = encode(&s, &display).unwrap();
    let saved = decode(&bytes).unwrap();
    let resumed = saved.tape.resume_while(|_| true).unwrap();
    assert_eq!(resumed.run().sim.body, Body::Azure);
    assert_eq!(state::observed(resumed.run()), saved.expected);
    flight.chart = saved.display.chart;
    assert_eq!(Display::capture(&flight), display);
}

#[test]
fn t09_flight_record_bounds_and_view_reject_invalid_fields_before_replay() {
    let (mut saved, mut m) = pad();
    let plain = Display::capture(&m);
    let original = encode(&saved, &plain).unwrap();
    assert_eq!(&original[..4], b"KFS\x0f");
    assert_eq!(&original[8..12], b"KMR\x06");
    let decoded = decode(&original).unwrap();
    assert_eq!(decoded.expected, state::observed(saved.run()));
    assert_eq!(&decoded.tape, saved.recording().unwrap());
    for n in 0..original.len() {
        assert!(decode(&original[..n]).is_err(), "cut at {n}");
    }
    let mut trailing = original.clone();
    trailing.push(0);
    assert!(decode(&trailing).is_err());
    for version in [original[3] - 1, original[3] + 1] {
        let mut bad = original.clone();
        bad[3] = version;
        assert!(decode(&bad).is_err());
    }
    let at_state = 8 + decoded.tape.encode().unwrap().len();
    let at_view = at_state + 4 + decoded.expected.len();
    for offset in [4, at_state, at_view] {
        let mut bad = original.clone();
        bad[offset..offset + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&bad).is_err());
    }
    // View, translation keys, optional burn, follow mode, active mode,
    // yaw, elevation, zoom, lens, pan and the final overlay flags.
    for offset in [0, 1, 2, 3, 4, plain.len() - 1] {
        let mut data = plain.clone();
        data[offset] = 255;
        assert!(Display::read(&data, 0.).is_none());
    }
    for (offset, value) in [(5, f64::NAN), (13, 1.56), (21, 0.), (29, 161.), (37, 2.)] {
        let mut data = plain.clone();
        data[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        assert!(Display::read(&data, 0.).is_none());
    }
    m.chart.add_node(Maneuver {
        time: 10.,
        prograde: 1.,
        normal: 2.,
        radial: f64::INFINITY,
    });
    assert!(Display::read(&Display::capture(&m), 0.).is_none());
    saved.command(Command::Suspend(false));
    assert!(encode(&saved, &plain).is_err());
    assert!(
        Session::unrecorded(saved.run().clone())
            .checkpoint()
            .is_err()
    );
}

#[test]
fn t09_warm_and_cold_flight_loads_reject_a_different_boundary_with_valid_outer_checksum() {
    let dir = std::env::temp_dir().join(format!(
        "astral-explorers-replay-check-{}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    let (s, m) = pad();
    let mut bytes = encode(&s, &Display::capture(&m)).unwrap();
    let at = 8 + s.recording().unwrap().encode().unwrap().len() + 4;
    bytes[at + 8] = 1; // witness now says Lune
    assert_eq!(s.run().sim.body, Body::Vale);
    CheckpointStore::open(&dir)
        .unwrap()
        .publish(LIMIT, &bytes, |b| decode(b).map(drop))
        .unwrap();
    for cached in [None, Some(Arc::new(s))] {
        let failure = load(&dir, cached, |_, _| true).err().unwrap();
        assert_eq!(failure.kind(), io::ErrorKind::InvalidData);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn t09_cold_replay_can_stop_midway_and_warm_replay_requires_the_same_tape() {
    let dir = std::env::temp_dir().join(format!(
        "astral-explorers-replay-progress-{}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    let mut s = Session::new(Craft::default(), Start::Pad).unwrap();
    s.command(Command::Stage);
    for _ in 0..130 {
        s.tick();
    }
    s.command(Command::Suspend(true));
    s.account_step(Duration::from_millis(50));
    let m = Mission::from_run(s.run().clone());
    publish(&dir, &s, &Display::capture(&m)).unwrap();
    let (_, from_disk, _) = load(&dir, None, |_, _| panic!("unexpected replay")).unwrap();
    assert_eq!(from_disk.run().timing.steps, 0);
    assert_eq!(from_disk.recording(), s.recording());
    assert_eq!(state::observed(from_disk.run()), state::observed(s.run()));
    // Damage only the optional cache to exercise cancellation during recovery.
    fs::write(dir.join("1.kmc"), b"short").unwrap();
    let mut ticks = Vec::new();
    let result = load(&dir, None, |i, n| {
        ticks.push((i, n));
        i < 64
    });
    assert_eq!(result.err().unwrap().kind(), io::ErrorKind::Interrupted);
    assert_eq!(ticks, [(0, 130), (64, 130)]);
    let mut steps = 0;
    let (_, cold, _) = load(&dir, Some(Arc::new(pad().0)), |_, _| {
        steps += 1;
        true
    })
    .unwrap();
    assert_eq!(steps, 4);
    assert_eq!(cold.run().timing.steps, 0);
    assert_eq!(cold.run().sim.sample(), s.run().sim.sample());
    load(&dir, None, |_, _| panic!("recovery did not repair cache")).unwrap();
    let (_, warm, _) = load(&dir, Some(cold.clone()), |_, _| panic!("unexpected replay")).unwrap();
    assert!(Arc::ptr_eq(&warm, &cold));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn astronaut_save_restores_both_flights_and_the_braking_controller() {
    use astral_explorers::pilot::Sticks;
    let mut s = Session::new(
        Craft::decode("KSP7 0 AaBaDa").unwrap(),
        Start::Orbit(Body::Niveus),
    )
    .unwrap();
    s.command(Command::Eva);
    s.command(Command::Sticks(Sticks {
        pitch: 1,
        ..Default::default()
    }));
    for _ in 0..60 {
        s.tick();
    }
    s.command(Command::Sticks(Sticks::default()));
    s.command(Command::BrakeSuit);
    s.tick();
    s.command(Command::Suspend(true));
    let m = Mission::from_run(s.run().clone());
    let bytes = encode(&s, &Display::capture(&m)).unwrap();
    let saved = decode(&bytes).unwrap();
    let mut replay = saved.tape.resume().unwrap();
    assert_eq!(replay.run().sim.body, Body::Niveus);
    assert_eq!(replay.run().sim.suit().unwrap().body, Body::Niveus);
    assert_eq!(saved.expected, state::observed(replay.run()));
    for session in [&mut s, &mut replay] {
        session.command(Command::Suspend(false));
        for _ in 0..70 {
            session.tick();
        }
    }
    assert_eq!(state::observed(s.run()), state::observed(replay.run()));
    assert_eq!(s.run().sim.eva(), replay.run().sim.eva());
    let f = &s.run().sim;
    assert!((f.eva().unwrap().velocity - f.hatch().unwrap().velocity).len() < 0.01);
}
