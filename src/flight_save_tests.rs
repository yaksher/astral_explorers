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
fn fine_steering_survives_a_manual_save_and_rejects_unknown_flags() {
    let (session, mut mission) = pad();
    mission.hud.fine = true;
    mission.show_aero();
    let mut view = Display::capture(&mission);
    let bytes = encode(&session, &view).unwrap();
    let (_, display) = decode(&bytes).unwrap();
    assert!(display.hud.fine);
    assert_eq!(display.hud.flags(), mission.hud.flags());
    *view.last_mut().unwrap() |= 32;
    assert!(Display::read(&view, 0.).is_none());
}

#[test]
fn t09_moon_orbit_and_planet_focus_round_trip_independently() {
    let mut s = Session::new(Craft::default(), Start::Orbit(Body::Titan)).unwrap();
    s.tick();
    s.command(Command::Suspend(true));
    let mut flight = Mission::from_run(s.run().clone());
    flight.view = View::Map;
    flight.chart.record(&flight.run.sim);
    flight.chart.focus_body(Body::Jupiter);
    let display = Display::capture(&flight);
    let bytes = encode(&s, &display).unwrap();
    let (resumed, restored) = decode(&bytes).unwrap();
    assert_eq!(resumed.run().sim.body, Body::Titan);
    assert_eq!(resumed.run().sim.sample(), s.run().sim.sample());
    flight.chart = restored.chart;
    assert_eq!(Display::capture(&flight), display);
}

#[test]
fn t09_flight_record_bounds_and_view_reject_invalid_fields() {
    let (mut saved, mut m) = pad();
    let plain = Display::capture(&m);
    let original = encode(&saved, &plain).unwrap();
    assert_eq!(&original[..4], b"KFS\x2c");
    let snapshot = saved.snapshot().unwrap();
    let mut payload = &original[4..];
    assert_eq!(blob(&mut payload, MAX_SNAPSHOT_BYTES).unwrap(), snapshot);
    assert_eq!(blob(&mut payload, VIEW_LIMIT).unwrap(), plain);
    assert!(payload.is_empty());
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
    let at_view = 8 + snapshot.len();
    for offset in [4, at_view] {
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
    assert!(encode(&saved, &vec![0; VIEW_LIMIT + 1]).is_err());
    saved.command(Command::Suspend(false));
    assert!(encode(&saved, &plain).is_err());
}

#[test]
fn t09_invalid_snapshot_with_valid_outer_checksum_cannot_replace_a_flight() {
    let dir = std::env::temp_dir().join(format!(
        "astral-explorers-invalid-flight-{}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    let (s, m) = pad();
    let display = Display::capture(&m);
    publish(&dir, &s, &display).unwrap();
    let mut bytes = encode(&s, &display).unwrap();
    bytes[8] ^= 0xff; // Damage the snapshot header and leave the display intact.
    CheckpointStore::open(&dir)
        .unwrap()
        .publish(LIMIT, &bytes, |_| Ok(()))
        .unwrap();
    assert_eq!(load(&dir).err().unwrap().kind(), io::ErrorKind::InvalidData);
    assert!(publish(&dir, &s, &display).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn t09_manual_save_is_self_contained_even_from_a_debug_recording() {
    let dir = std::env::temp_dir().join(format!(
        "astral-explorers-flight-snapshot-{}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    let mut s = Session::recorded(Craft::default(), Start::Pad).unwrap();
    s.command(Command::Stage);
    for _ in 0..130 {
        s.tick();
    }
    s.command(Command::Suspend(true));
    s.account_step(Duration::from_millis(50));
    let m = Mission::from_run(s.run().clone());
    let display = Display::capture(&m);
    let bytes = encode(&s, &display).unwrap();
    // Repeated suspension grows the debug log without changing the state.
    let before = s.recording().unwrap().encode().unwrap().len();
    for _ in 0..4096 {
        s.command(Command::Suspend(true));
    }
    assert!(s.recording().unwrap().encode().unwrap().len() > before);
    assert_eq!(encode(&s, &display).unwrap(), bytes);
    publish(&dir, &s, &display).unwrap();
    assert!(!dir.join("1.kmc").exists());
    let copy = dir.join("copy");
    fs::create_dir(&copy).unwrap();
    fs::copy(dir.join("1.kms"), copy.join("1.kms")).unwrap();
    let (generation, restored, _) = load(&copy).unwrap();
    assert_eq!(generation, 1);
    assert!(restored.recording().is_err());
    assert_eq!(restored.run().timing.steps, 0);
    assert_eq!(restored.run().sim.sample(), s.run().sim.sample());
    assert_eq!(encode(&restored, &display).unwrap(), bytes);
    assert!(!copy.join("1.kmc").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn astronaut_save_restores_both_flights_and_the_braking_controller() {
    use astral_explorers::pilot::Sticks;
    let mut s = Session::new(
        Craft::decode("KSP7 0 AaBaDa").unwrap(),
        Start::Orbit(Body::Pluto),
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
    let (mut restored, _) = decode(&bytes).unwrap();
    assert_eq!(restored.run().sim.body, Body::Pluto);
    assert_eq!(restored.run().sim.suit().unwrap().body, Body::Pluto);
    for session in [&mut s, &mut restored] {
        session.command(Command::Suspend(false));
        for _ in 0..70 {
            session.tick();
        }
    }
    assert_eq!(s.run().sim.sample(), restored.run().sim.sample());
    assert_eq!(
        s.run().sim.suit().unwrap().sample(),
        restored.run().sim.suit().unwrap().sample()
    );
    assert_eq!(s.run().sim.eva(), restored.run().sim.eva());
    let f = &s.run().sim;
    assert!((f.eva().unwrap().velocity - f.hatch().unwrap().velocity).len() < 0.01);
}

#[test]
fn airbreathing_examples_resume_a_manual_save_during_light_off() {
    use astral_explorers::{craft::Part, flight::Hold};

    for design in [
        include_str!("../examples/shrike-ramjet.craft"),
        include_str!("../examples/peregrine-scramjet.craft"),
    ] {
        let craft = Craft::decode(design).unwrap();
        let report = craft.check();
        let booster = report
            .instances()
            .iter()
            .position(|p| p.part == Part::NineRutherford)
            .unwrap();
        let mut s = Session::new(craft, Start::Pad).unwrap();
        s.command(Command::Hold(Hold::Stability));
        s.command(Command::Stage);
        for _ in 0..45 * 60 {
            s.tick();
            if s.run().sim.engine_output(booster) == 0. {
                break;
            }
        }
        assert_eq!(s.run().sim.throttle, 0.);
        s.command(Command::Stage);
        s.command(Command::Throttle(1.));
        for _ in 0..3 {
            s.tick();
        }
        let f = &s.run().sim;
        let jet = f
            .display_group()
            .instances
            .iter()
            .position(|p| p.part.spec().airbreathing)
            .unwrap();
        let drive = f.engine_response(jet).unwrap();
        assert!(f.engine_output(jet) > 0. && drive > 0. && drive < 1.);

        s.command(Command::Suspend(true));
        let mut mission = Mission::from_run(s.run().clone());
        mission.hud.fine = true;
        let dir = std::env::temp_dir().join(format!("air-light-off-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        publish(&dir, &s, &Display::capture(&mission)).unwrap();
        let (_, mut resumed, display) = load(&dir).unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert!(display.hud.fine);
        let restored = Arc::get_mut(&mut resumed).unwrap();
        assert_eq!(s.snapshot().unwrap(), restored.snapshot().unwrap());
        for session in [&mut s, &mut *restored] {
            session.command(Command::Suspend(false));
            for _ in 0..120 {
                session.tick();
            }
            assert!(session.run().sim.engine_output(jet) > 0.);
            session.command(Command::Suspend(true));
        }
        assert_eq!(s.snapshot().unwrap(), restored.snapshot().unwrap());
    }
}

#[test]
fn eva_survey_manual_save_resumes_at_the_first_site() {
    use astral_explorers::flight::astronaut::{FieldSurvey, SiteCheck};
    let mut s = Session::new(Craft::decode("KSP7 0 AaBaDa").unwrap(), Start::Pad).unwrap();
    s.command(Command::Eva);
    for (direction, ticks) in [(Vec3::Y * -1., 220), (Vec3::X, 600), (Vec3::ZERO, 1)] {
        s.command(Command::SuitSticks(direction));
        for _ in 0..ticks {
            s.tick();
        }
    }
    s.command(Command::LogSite);
    let survey = s.run().sim.field_survey().copied();
    assert!(matches!(survey, Some(FieldSurvey::First { .. })));
    s.command(Command::Suspend(true));
    let display = Display::capture(&Mission::from_run(s.run().clone()));
    let (mut restored, _) = decode(&encode(&s, &display).unwrap()).unwrap();
    restored.command(Command::Suspend(false));
    restored.command(Command::LogSite);
    assert_eq!(restored.run().sim.field_survey().copied(), survey);
    assert_eq!(restored.run().sim.survey_site().0, SiteCheck::Walk);
}
