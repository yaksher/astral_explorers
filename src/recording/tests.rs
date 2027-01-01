use super::*;
use crate::{
    control::program::Program,
    craft::Part,
    flight::{Body, Hold, Vec3},
    pilot::{Computer, MapAction, Sticks, Warp, WarpMode},
    terrain::Terrain,
};

fn vernier() -> Craft {
    Craft::decode(include_str!("../../examples/vernier.craft")).unwrap()
}

fn target() -> Craft {
    Craft::decode("KSP7 0 AaBaDa").unwrap()
}

fn ground() -> Terrain {
    let mut edits = Terrain::default();
    for body in [Body::Earth, Body::Moon] {
        edits.excavate(body, Vec3::X, 16., 2.).unwrap();
    }
    edits
}

fn same(a: &Run, b: &Run) {
    assert_eq!(a.warp(), b.warp());
    assert_eq!(a.warp_stop(), b.warp_stop());
    assert_eq!(a.paused(), b.paused());
    assert_eq!(a.running(), b.running());
    assert_eq!(a.computer().active(), b.computer().active());
    let (a, b) = (&a.sim, &b.sim);
    assert_eq!(a.sample(), b.sample());
    assert_eq!(a.status, b.status);
    assert_eq!(a.topology_revision(), b.topology_revision());
    assert_eq!(a.coast_epoch(), b.coast_epoch());
    assert_eq!(a.angular_momentum(), b.angular_momentum());
    assert_eq!(a.direction(), b.direction());
    assert_eq!(a.right(), b.right());
    assert_eq!(a.gear(), b.gear());
    assert_eq!(a.hold(), b.hold());
    assert_eq!(a.throttle, b.throttle);
    assert_eq!(a.crew_strain(), b.crew_strain());
    assert_eq!(a.eva(), b.eva());
    assert_eq!(a.suit().map(|s| s.sample()), b.suit().map(|s| s.sample()));
    assert_eq!(a.stages().len(), b.stages().len());
    assert_eq!(a.mass(), b.mass());
    assert_eq!(a.collision_count, b.collision_count);
    assert_eq!(a.last_collision, b.last_collision);
    assert_eq!(a.pending_work(), b.pending_work());
    assert_eq!(a.cut_energy, b.cut_energy);
    assert_eq!(a.terrain().encode(), b.terrain().encode());
    assert_eq!(
        a.display_group().instances.len(),
        b.display_group().instances.len()
    );
    for i in 0..a.display_group().instances.len() {
        assert_eq!(a.part_heat(i), b.part_heat(i));
        assert_eq!(a.propellants(i), b.propellants(i));
    }
    assert_eq!(a.debris().len(), b.debris().len());
    for (x, y) in a.debris().iter().zip(b.debris()) {
        assert_eq!(x.sample(), y.sample());
        assert_eq!(x.coast_epoch(), y.coast_epoch());
        assert_eq!(x.basis(), y.basis());
        assert_eq!(x.angular_momentum(), y.angular_momentum());
        assert_eq!(x.mass(), y.mass());
        assert_eq!(x.pending_work(), y.pending_work());
        assert_eq!(x.impact_damage(), y.impact_damage());
        for i in 0..x.instances().len() {
            assert_eq!(x.part_heat(i), y.part_heat(i));
            assert_eq!(x.propellants(i), y.propellants(i));
        }
    }
}

fn restore(live: &Session) -> Session {
    let tape = live.recording().unwrap();
    let raw = tape.encode().unwrap();
    let read = Recording::decode(&raw).unwrap();
    assert_eq!(&read, tape);
    assert_eq!(read.encode().unwrap(), raw);
    let resumed = read.resume().unwrap();
    same(resumed.run(), live.run());
    resumed
}

fn timed_tick(session: &mut Session, millis: u64) {
    assert!(!session.tick());
    session.account_step(Duration::from_millis(millis));
}

#[test]
fn gameplay_and_checkpoints_are_independent_of_the_debug_recording() {
    let mut live = Session::new(vernier(), Start::Orbit(Body::Earth)).unwrap();
    let mut debug = Session::recorded(vernier(), Start::Orbit(Body::Earth)).unwrap();
    for s in [&mut live, &mut debug] {
        s.command(Command::Throttle(0.3));
        timed_tick(s, 1);
        s.command(Command::Suspend(true));
        s.edit(Edit::Name("Scout".into())).unwrap();
        assert!(s.edit(Edit::Name(" ".into())).is_err());
        assert!(
            s.edit(Edit::Launch {
                name: "Invalid".into(),
                craft: Box::new(target()),
                orbit: Some(Body::Earth),
                boarding: true,
            })
            .is_err()
        );
        let checkpoint = s.checkpoint();
        assert_eq!(checkpoint.recording(), Err(Error::Unrecorded));
        assert_eq!(checkpoint.vessels()[0].name, "Scout");
        assert_eq!(checkpoint.run().timing.steps, 0);
        assert!(checkpoint.practice_craft().is_none());
        same(s.run(), checkpoint.run());
    }
    assert_eq!(live.recording(), Err(Error::Unrecorded));
    assert_eq!(debug.recording().unwrap().ticks(), 1);
    same(live.run(), restore(&debug).run());
}

#[test]
fn t09_million_warp_replays_and_resumes_on_the_rotating_pad() {
    let mut live = Session::recorded(target(), Start::Pad).unwrap();
    live.command(Command::Select(WarpMode::Time, 8));
    assert_eq!(live.run().warp_rate(), 1_000_000.);
    assert!(!live.tick());
    assert_eq!(live.run().sim.time, 1_000_000. / 60.);
    live.command(Command::Suspend(true));
    let mut replay = restore(&live);
    let mut saved = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
    same(live.run(), saved.run());
    for s in [&mut live, &mut replay, &mut saved] {
        s.command(Command::Suspend(false));
        assert_eq!(s.run().warp_selection(), (WarpMode::Time, 8));
        assert!(!s.tick());
    }
    same(live.run(), replay.run());
    same(live.run(), saved.run());
    assert!(command::decode(&mut Reader(&[6, 1, 9])).is_err());
    assert!(command::encode(&mut Vec::new(), &Command::Select(WarpMode::Time, 9)).is_err());
}

#[test]
fn t09_restored_million_warp_stops_at_the_same_fractional_node() {
    let mut run = Start::Orbit(Body::Earth).run(&target()).unwrap();
    let radius = Body::Earth.radius() + 5_000_000.;
    run.sim.pos = Vec3::Y * radius;
    run.sim.vel = Vec3::X * (Body::Earth.mu() / radius).sqrt();
    let mut live = Session::unrecorded(run);
    let end = 20_000.123;
    live.command(Command::Map(MapAction::Warp(end)));
    assert!(!live.tick());
    assert_eq!(live.run().sim.time, 1_000_000. / 60.);
    live.command(Command::Suspend(true));
    let mut saved = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
    for s in [&mut live, &mut saved] {
        s.command(Command::Suspend(false));
        assert_eq!(s.run().warp(), Warp::ToNode(end));
        assert_eq!(s.run().warp_rate(), 1_000_000.);
        assert!(s.tick());
        assert_eq!(s.run().sim.time, end);
        assert_eq!(s.run().warp(), Warp::AtNode);
    }
    same(live.run(), saved.run());
}

#[test]
fn physics_warp_ignores_two_hitches_and_replays_sustained_reductions() {
    use crate::pilot::WarpStop;
    for (millis, expected) in [(25, 8.), (50, 4.), (90, 2.), (150, 1.)] {
        let mut live = Session::recorded(vernier(), Start::Orbit(Body::Earth)).unwrap();
        live.command(Command::Select(WarpMode::Physics, 4));
        for _ in 0..11 {
            timed_tick(&mut live, millis);
            assert_eq!(live.run().warp_rate(), 16.);
        }
        timed_tick(&mut live, millis);
        assert_eq!(live.run().warp_rate(), expected);
        assert_eq!(live.run().warp_stop(), Some(WarpStop::PhysicsLoad));
        let mut replay = restore(&live);
        let start = replay.run().sim.time;
        for i in 0..24 {
            timed_tick(&mut live, if (10..12).contains(&i) { 1000 } else { 14 });
            replay.tick();
            assert_eq!(live.run().warp_rate(), expected);
        }
        assert!((live.run().sim.time - start - 24. * expected / 60.).abs() < 1e-9);
        same(live.run(), replay.run());
        live.command(Command::Select(WarpMode::Physics, 4));
        assert_eq!(live.run().warp_rate(), 16.);
        assert_eq!(live.run().warp_stop(), None);
    }
}

#[test]
fn physics_warp_uses_fresh_samples_after_pause_rate_changes_and_restore() {
    let mut live = Session::recorded(vernier(), Start::Orbit(Body::Earth)).unwrap();
    live.command(Command::Select(WarpMode::Time, 3));
    for _ in 0..15 {
        timed_tick(&mut live, 100);
    }
    assert_eq!(live.run().warp_rate(), 50.);
    live.command(Command::Select(WarpMode::Physics, 4));
    for _ in 0..10 {
        timed_tick(&mut live, 50);
    }
    live.command(Command::Pause);
    live.command(Command::Pause);
    for _ in 0..10 {
        timed_tick(&mut live, 50);
    }
    assert_eq!(live.run().warp_rate(), 16.);
    for mut session in [live.checkpoint(), restore(&live)] {
        for _ in 0..10 {
            timed_tick(&mut session, 50);
        }
        assert_eq!(session.run().warp_rate(), 16.);
        session.command(Command::Select(WarpMode::Physics, 3));
        for _ in 0..12 {
            timed_tick(&mut session, 10);
        }
        assert_eq!(session.run().warp_rate(), 8.);
        for _ in 0..12 {
            timed_tick(&mut session, 20);
        }
        assert_eq!(session.run().warp_rate(), 4.);
    }
}

#[test]
fn physics_warp_does_not_charge_gear_motion_or_on_time_ticks_to_overload() {
    let mut live = Session::new(Craft::default(), Start::Pad).unwrap();
    live.command(Command::Stage);
    live.command(Command::Gear);
    live.command(Command::Select(WarpMode::Physics, 4));
    for _ in 0..15 {
        assert_eq!(live.run().warp_rate(), 1.);
        timed_tick(&mut live, 100);
    }
    assert_eq!(live.run().warp_selection(), (WarpMode::Physics, 4));
    for _ in 0..160 {
        live.tick();
        live.account_step(Duration::from_secs_f64(1. / 60.));
    }
    assert_eq!(live.run().warp_rate(), 16.);
    assert_eq!(live.run().warp_stop(), None);
}

#[test]
fn t06_charge_replay_keeps_a_running_deadline() {
    let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
    let x = crate::craft::Part::from_code(b'X'.into()).unwrap();
    craft.attach(x, 1, 90, 0, 1).unwrap();
    let mut live = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
    live.command(Command::Stage);
    for _ in 0..20 {
        live.tick();
    }
    let mut resumed = restore(&live);
    assert!(resumed.run().sim.rupturing());
    for _ in 0..50 {
        live.tick();
        resumed.tick();
    }
    same(live.run(), resumed.run());
    let f = &resumed.run().sim;
    assert!(f.events().iter().any(
        |e| matches!(e.cue,crate::flight::Cue::Explosion{part,..} if part==x) && e.time == 1.
    ));
    assert_eq!(live.run().sim.events(), f.events());
}

#[test]
fn t06_beam_replay_in_the_middle_of_a_pulse() {
    let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
    let part = crate::craft::Part::from_code(b'Z'.into()).unwrap();
    let slot = craft.attach(part, 1, 90, 0, 1).unwrap();
    // Face the carrier from outside. A half turn about the inboard
    // mount puts the emitter one housing depth inside without a standoff.
    let depth = craft.check().instances()[slot].wall_depth();
    craft
        .set_pose(
            slot,
            crate::craft::Pose {
                offset: [0, 0, (100. * depth).round() as i16],
                rotation: [0, 180, 0],
            },
        )
        .unwrap();
    let mut live = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
    live.command(Command::Stage);
    for _ in 0..20 {
        live.tick();
    }
    let mut resumed = restore(&live);
    let f = &resumed.run().sim;
    assert_eq!(f.beams().count(), 1);
    assert!(f.part_heat(1).unwrap().kelvin > 289.);
    for _ in 0..50 {
        resumed.tick();
        live.tick();
    }
    same(live.run(), resumed.run());
    assert_eq!(live.run().sim.beams().count(), 0);
}

#[test]
fn t06_impactor_round_trip_at_ignition_and_later_stage() {
    let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
    let slot = craft
        .attach(
            crate::craft::Part::from_code(b'K'.into()).unwrap(),
            1,
            90,
            0,
            1,
        )
        .unwrap();
    for row in [0, 1] {
        let mut live = Session::recorded(
            craft.assign_stage(slot, row).unwrap(),
            Start::Orbit(Body::Earth),
        )
        .unwrap();
        assert_eq!(live.run().sim.debris().len(), row);
        live.command(Command::Stage);
        live.tick();
        let mut copy = restore(&live);
        copy.command(Command::Stage);
        copy.tick();
        let f = &copy.run().sim;
        assert_eq!(f.debris().len(), 1);
        assert!((f.debris()[0].vel - f.vel).len() > 400.);
        restore(&copy);
    }
}

#[test]
fn t09_record_at_the_control_boundary_and_continue_after_a_cut() {
    let mut live = Session::recorded(Craft::default(), Start::Pad).unwrap();
    live.command(Command::Suspend(true));
    live.command(Command::Terrain(ground()));
    live.command(Command::Stage); // no launch while suspended
    live.command(Command::Suspend(false));
    live.command(Command::Stage);
    assert_eq!(live.run().sim.terrain().revision(), 2);
    for _ in 0..120 {
        live.tick();
    }
    live.command(Command::Autopilot);
    live.command(Command::Sticks(Sticks {
        pitch: 1,
        roll: -1,
        ..Default::default()
    }));
    live.command(Command::Throttle(0.431));
    for _ in 0..10 {
        live.tick();
    }
    live.command(Command::Suspend(true));
    for _ in 0..100 {
        assert!(live.tick());
    }
    assert_eq!(live.recording().unwrap().ticks(), 130);
    let mut resumed = restore(&live);
    for flight in [&mut live, &mut resumed] {
        flight.command(Command::Suspend(false));
        flight.command(Command::Stage);
        flight.command(Command::Gear);
        flight.command(Command::Select(WarpMode::Physics, 1));
        for _ in 0..50 {
            flight.tick();
        }
    }
    assert!(!live.run().sim.debris().is_empty());
    same(live.run(), resumed.run());
    assert_eq!(live.recording(), resumed.recording());
    restore(&resumed);
}

#[test]
fn t09_program_state_and_fractional_warp_are_rebuilt_without_the_source_file() {
    let mut session = Session::recorded(vernier(), Start::Orbit(Body::Earth)).unwrap();
    let revision = session.run().sim.topology_revision();
    let text = include_str!("../../examples/vernier.pilot");
    let code = Program::compile(text).unwrap();
    assert_eq!(code.source(), text);
    session.command(Command::Program {
        revision,
        code: code.into(),
    });
    session.tick();
    session.command(Command::Select(WarpMode::Time, 7));
    for _ in 0..100 {
        session.tick();
    }
    let mut copy = restore(&session);
    assert!(copy.run().computer().active());
    for _ in 0..200 {
        session.tick();
        copy.tick();
        same(session.run(), copy.run());
    }
    assert!(matches!(copy.run().computer(), Computer::Finished));
    let end = copy.run().sim.time + 75.123;
    copy.command(Command::Map(MapAction::Warp(end)));
    for _ in 0..200 {
        if copy.tick() {
            break;
        }
    }
    assert_eq!(copy.run().sim.time, end);
    assert_eq!(copy.run().warp(), Warp::AtNode);
    let mut at_node = restore(&copy);
    at_node.command(Command::ResumeNode);
    at_node.tick();
    assert!(at_node.run().sim.time > end);
    restore(&at_node);
}

#[test]
fn saturn_strike_origins_preserve_both_ships_without_a_docking_target() {
    for (speed, tag) in [(StrikeSpeed::Mps500, 13), (StrikeSpeed::Mps250, 14)] {
        let start = Start::SaturnStrike(speed);
        assert!(start.run(&vernier()).is_err());
        let mut live = Session::recorded(Craft::lunar(), start.clone()).unwrap();
        assert!(live.run().paused() && !live.run().suspended);
        assert!(!live.run().running());
        assert_eq!(live.vessels().len(), 2);
        let f = &live.run().sim;
        assert!(f.live_target().is_none());
        let deck = f.ships().nth(1).unwrap();
        assert_eq!(f.time, 1. / 60.);
        assert_eq!(f.time, deck.time);
        assert_eq!(deck.status, crate::flight::Status::Landed);
        assert_eq!(f.collision_count, 0);
        let relative = f.vel - f.body.surface_velocity(f.pos);
        assert!((relative.len() - f64::from(speed.metres_per_second())).abs() < 1e-8);

        let tape = live.recording().unwrap();
        let mut bad = tape.encode().unwrap();
        let origin = bad.len() - 9;
        assert_eq!(bad[origin], tag);
        bad[origin] = 17;
        assert_eq!(recheck(bad), Err(Error::Design));
        let mut paired = tape.clone();
        paired.start = Start::Rendezvous(target(), Approach::Impact);
        let mut bad = paired.encode().unwrap();
        let origin = bad.len() - 9;
        bad[origin] = tag;
        assert_eq!(recheck(bad), Err(Error::Design));
        assert!(restore(&live).run().paused());

        live.command(Command::Pause);
        for _ in 0..3 {
            live.tick();
        }
        assert!(live.run().sim.collision_count > 0 && !live.run().sim.debris().is_empty());
        let replay = restore(&live);
        assert_eq!(replay.recording().unwrap().start(), &start);
        assert_eq!(replay.vessels().len(), 2);
        assert_eq!(replay.vessels()[1].name, "Saturn V - deck");
        assert_eq!(replay.practice_craft(), Some(&Craft::lunar()));
        assert_eq!(
            replay.run().sim.ships().nth(1).unwrap().sample(),
            live.run().sim.ships().nth(1).unwrap().sample()
        );
    }
}

#[test]
fn hypervelocity_tape_and_suspended_checkpoint_recover_the_stock_hit() {
    let pilot = Craft::rcs_trainer();
    let start = Start::Rendezvous(Craft::rcs_target(), Approach::Hypervelocity);
    let mut live = Session::recorded(pilot.clone(), start.clone()).unwrap();
    for _ in 1..480 {
        live.tick();
    }
    assert_eq!(live.run().sim.collision_count, 0);
    let mut saved = live.checkpoint();
    saved.command(Command::Suspend(true));
    let mut recovered = check_model(&saved, live.recording().unwrap(), STOCK_MODEL);
    recovered.command(Command::Suspend(false));
    for _ in 0..3 {
        live.tick();
        recovered.tick();
        same(live.run(), recovered.run());
    }
    assert!(live.run().sim.collision_count > 0 && live.run().sim.time > 8.03);
    let replay = restore(&live);
    let tape = replay.recording().unwrap();
    assert_eq!(tape.craft, pilot);
    assert_eq!(tape.start, start);
    let mut bad = tape.encode().unwrap();
    // Start precedes the edge length, edges and checksum.
    let origin = bad.len() - tape.edges.len() - 9;
    assert_eq!(bad[origin], 12);
    bad[origin] = u8::MAX;
    assert_eq!(recheck(bad), Err(Error::Design));

    let mut solo = tape.clone();
    solo.start = Start::Pad;
    let mut empty_target = solo.encode().unwrap();
    let origin = empty_target.len() - solo.edges.len() - 9;
    empty_target[origin] = 12;
    assert_eq!(recheck(empty_target), Err(Error::Design));
}

#[test]
fn t09_formation_and_impact_replay_each_control_tick() {
    for approach in [Approach::Formation, Approach::Closing, Approach::Impact] {
        let start = Start::Rendezvous(target(), approach);
        let mut session = Session::recorded(vernier(), start.clone()).unwrap();
        session.command(Command::Select(WarpMode::Time, 7));
        for _ in 0..180 {
            if session.tick() {
                break;
            }
        }
        let restored = restore(&session);
        assert_eq!(restored.practice_craft(), Some(&vernier()));
        let tape = restored.recording().unwrap();
        let mut player = tape.playback().unwrap();
        assert_eq!(
            player.branch().checkpoint().practice_craft(),
            Some(&vernier())
        );
        let mut direct = start.run(&vernier()).unwrap();
        direct.command(Command::Select(WarpMode::Time, 7));
        let mut steps = 0;
        while player.advance().unwrap() {
            direct.tick();
            steps += 1;
            assert_eq!(player.tick(), steps);
            same(player.run(), &direct);
            assert_eq!(
                player.run().sim.collision_starts(),
                direct.sim.collision_starts()
            );
        }
        assert_eq!(steps, tape.ticks());
        assert_eq!(
            direct.sim.collision_count > 0,
            approach != Approach::Formation
        );
    }
    let mut splash = Session::recorded(Craft::default(), Start::Splash).unwrap();
    for _ in 0..60 {
        splash.tick();
    }
    restore(&splash);
}

#[test]
fn proportional_steering_matches_physical_axes_and_replays_release() {
    let mut live = Session::recorded(vernier(), Start::Orbit(Body::Earth)).unwrap();
    let mut reference = live.run().sim.clone();
    for (sticks, pitch, yaw) in [
        (
            Sticks {
                analog: [32, -64],
                ..Default::default()
            },
            -64. / 127.,
            32. / 127.,
        ),
        (
            Sticks {
                pitch: 1,
                yaw: -1,
                analog: [32, 64],
                ..Default::default()
            },
            1.,
            -1. + 32. / 127.,
        ),
        (Sticks::default(), 0., 0.),
    ] {
        live.command(Command::Sticks(sticks));
        for _ in 0..4 {
            live.tick();
            reference.steer(pitch, yaw, 0.);
            reference.step_to(live.run().sim.time);
            assert_eq!(
                reference.angular_momentum(),
                live.run().sim.angular_momentum()
            );
            assert_eq!(reference.direction(), live.run().sim.direction());
        }
        restore(&live);
    }
}

#[test]
fn lan_sticks_keep_signed_proportional_axes_and_reject_invalid_ranges() {
    let sticks = Sticks {
        roll: -1,
        analog: [-127, 127],
        ..Default::default()
    };
    let mut raw = Vec::new();
    write_input(&mut raw, &Command::Sticks(sticks)).unwrap();
    assert_eq!(raw, [20, 0, 0, 255, 0, 0, 0, 0, 129, 127]);
    assert!(matches!(read_input(&raw), Ok(Command::Sticks(s)) if s == sticks));
    for (slot, invalid) in [(1, 2), (7, 254), (8, 128), (9, 128)] {
        let mut bad = raw.clone();
        bad[slot] = invalid;
        assert!(read_input(&bad).is_err());
    }
    let invalid = Command::Sticks(Sticks {
        analog: [i8::MIN, 0],
        ..Default::default()
    });
    assert!(write_input(&mut Vec::new(), &invalid).is_err());
}

#[test]
fn all_commands_have_bounded_unambiguous_records() {
    use Command::*;
    let commands = [
        Stage,
        CancelWarp,
        ResumeNode,
        Pause,
        Suspend(true),
        WarpStep {
            up: true,
            physics: false,
        },
        Select(WarpMode::Physics, 1),
        Map(MapAction::None),
        Map(MapAction::Warp(19.125)),
        Map(MapAction::Cancel),
        Gear,
        Sas,
        Rcs,
        Priority,
        Autopilot,
        Hold(crate::flight::Hold::RadialIn),
        ManeuverTarget(None),
        ManeuverTarget(Some(Vec3::new(-1., 0.5, 7.))),
        Reference,
        Throttle(0.75),
        Sticks(crate::pilot::Sticks {
            pitch: 1,
            yaw: -1,
            translation: [0, -1, 1],
            ..Default::default()
        }),
        Terrain(ground()),
        Program {
            revision: u64::MAX,
            code: crate::control::program::Program::compile("stop")
                .unwrap()
                .into(),
        },
        Board,
        Eva,
        BrakeSuit,
        Grip,
        ReducePhysics(2),
        SuitSticks(Vec3::new(0.6, -0.2, 0.8)),
        Dock(crate::flight::DockState::Armed),
        Fire,
        Joint {
            id: 318,
            goal: Some(70),
        },
        Jettison,
        Part {
            id: 318,
            action: crate::flight::PartAction::FlowPriority(-10),
        },
        SuitPace(crate::flight::astronaut::Pace::Gallop),
        Jump,
        SuitChute,
        LogSite,
    ];
    for (tag, cmd) in (0..=26).chain(33..=43).zip(&commands) {
        let mut raw = Vec::new();
        command::encode(&mut raw, cmd).unwrap();
        assert_eq!(raw[0], tag);
        for count in 0..raw.len() {
            assert!(command::decode(&mut Reader(&raw[..count])).is_err());
        }
        let mut input = Reader(&raw);
        let recovered = command::decode(&mut input).unwrap();
        assert!(input.0.is_empty());
        let mut again = Vec::new();
        command::encode(&mut again, &recovered).unwrap();
        assert_eq!(again, raw);
    }
    assert!(command::decode(&mut Reader(&[33, 4])).is_err());
    assert!(write_input(&mut Vec::new(), &ReducePhysics(1)).is_err());
    assert!(read_input(&[33, 1]).is_err());
    assert!(read_input(&[35, 3]).is_err());
    assert!(read_input(&[37, 1, 0, 0, 0, 101]).is_err());
    assert!(matches!(
        read_input(&[37, 1, 0, 0, 0, 255]),
        Ok(Joint { id: 1, goal: None })
    ));
    assert!(matches!(read_input(&[36]), Ok(Command::Fire)));
    assert!(matches!(read_input(&[38]), Ok(Command::Jettison)));
    for intent in [
        crate::flight::DockState::Closed,
        crate::flight::DockState::Armed,
        crate::flight::DockState::Release,
    ] {
        let mut raw = Vec::new();
        write_input(&mut raw, &Dock(intent)).unwrap();
        assert!(matches!(read_input(&raw), Ok(Dock(a)) if a == intent));
    }
    assert!(command::encode(&mut Vec::new(), &SuitSticks(Vec3::new(f64::NAN, 0., 0.))).is_err());
    assert!(command::encode(&mut Vec::new(), &SuitSticks(Vec3::Y * 2.)).is_err());
    assert!(write_input(&mut Vec::new(), &SuitSticks(Vec3::ZERO)).is_err());
    assert!(write_input(&mut Vec::new(), &SuitPace(Default::default())).is_err());
    assert!(write_input(&mut Vec::new(), &Jump).is_err());
    assert!(read_input(&[40, 0]).is_err());
    assert!(read_input(&[41]).is_err());
    assert!(write_input(&mut Vec::new(), &SuitChute).is_err());
    assert!(read_input(&[42]).is_err());
    assert!(write_input(&mut Vec::new(), &LogSite).is_err());
    assert!(read_input(&[43]).is_err());
    assert!(command::decode(&mut Reader(&[40, 3])).is_err());
}

#[test]
fn part_inputs_preserve_hardware_ids_and_reject_invalid_settings() {
    use crate::{craft::EngineRole, flight::PartAction::*};
    for (action, tag, value) in [
        (Engine(true), 0, 1),
        (Thrust(100), 1, 100),
        (Gimbal(0), 2, 0),
        (Authority(50), 3, 50),
        (Role(EngineRole::Main), 4, 0),
        (Role(EngineRole::Reaction), 4, 1),
        (Role(EngineRole::Shared), 4, 2),
        (FlowPriority(-10), 5, 246),
        (FlowPriority(10), 5, 10),
        (Gear(false), 6, 0),
        (Decouple, 7, 0),
        (Jettison, 8, 0),
        (ArmChute, 9, 0),
        (ArmCharge, 10, 0),
        (FireBeam, 11, 0),
        (FireCannon, 12, 0),
        (Deploy(false), 13, 0),
        (Deploy(true), 13, 1),
    ] {
        let mut raw = Vec::new();
        write_input(&mut raw, &Command::Part { id: 0x1234, action }).unwrap();
        assert_eq!(raw, [39, 0x34, 0x12, 0, 0, tag, value]);
        assert!(matches!(
            read_input(&raw),
            Ok(Command::Part { id: 0x1234, action: decoded }) if decoded == action
        ));
    }
    for (tag, value) in [
        (0, 2),
        (1, 101),
        (4, 3),
        (5, 245),
        (5, 11),
        (6, 2),
        (7, 1),
        (13, 2),
        (14, 0),
    ] {
        assert!(read_input(&[39, 1, 0, 0, 0, tag, value]).is_err());
    }
    for action in [Thrust(101), Gimbal(101), Authority(101), FlowPriority(-11)] {
        assert!(write_input(&mut Vec::new(), &Command::Part { id: 1, action }).is_err());
    }
}

#[test]
#[ignore = "requires an installed ASTRAL_KSP_PARTS catalogue"]
fn installed_catalogue_is_required_only_for_tapes_using_local_hardware() {
    let local = crate::craft::parts()
        .iter()
        .copied()
        .find(|part| part.axial() && part.spec().imported)
        .unwrap();
    let mut craft = Craft::empty();
    craft.insert(local, 0).unwrap();
    let stock = crate::craft::catalogue_stamp(false);
    assert_eq!(
        model_and_catalogue(&vernier(), &Start::Orbit(Body::Earth)),
        (STOCK_MODEL, stock)
    );
    let (model, stamp) = model_and_catalogue(&craft, &Start::Orbit(Body::Earth));
    assert_eq!(model, IMPORTED_MODEL);
    assert_ne!(stamp, stock);
    assert_eq!(
        model_and_catalogue(
            &vernier(),
            &Start::Rendezvous(craft.clone(), Approach::Closing)
        ),
        (model, stamp)
    );
    let session = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
    let tape = session.recording().unwrap();
    let mut data = tape.encode().unwrap();
    let mut saved = session.checkpoint();
    saved.command(Command::Suspend(true));
    let recovered = check_model(&saved, tape, IMPORTED_MODEL);
    same(saved.run(), recovered.run());
    data[24..28].copy_from_slice(&stock.to_le_bytes());
    assert_eq!(recheck(data), Err(Error::Model));
}

// Check the simulation model and catalogue independently. A valid checksum
// alone cannot establish matching flight rules or installed hardware.
fn check_model(saved: &Session, tape: &Recording, model: u32) -> Session {
    let checkpoint = saved.snapshot().unwrap();
    let recording = tape.encode().unwrap();
    assert_eq!(&checkpoint[4..8], &model.to_le_bytes());
    assert_eq!(&recording[20..24], &model.to_le_bytes());
    assert_eq!(&checkpoint[8..12], &recording[24..28]);
    assert_eq!(&Recording::decode(&recording).unwrap(), tape);
    assert_eq!(&checkpoint[..4], b"KSS\x37");
    for previous in [52, 53, 54] {
        let mut wrong_layout = checkpoint.clone();
        wrong_layout[3] = previous;
        assert_eq!(
            Session::from_snapshot(&wrong_layout).map(drop),
            Err(Error::Format)
        );
    }
    for old in [
        1_u32, 449, 450, 451, 452, 453, 454, 455, 456, 457, 458, 459, 460, 461, 462, 463, 464,
    ] {
        let mut stale = checkpoint.clone();
        stale[4..8].copy_from_slice(&old.to_le_bytes());
        assert_eq!(Session::from_snapshot(&stale).map(drop), Err(Error::Model));
        let mut stale = recording.clone();
        stale[20..24].copy_from_slice(&old.to_le_bytes());
        assert_eq!(recheck(stale), Err(Error::Model));
    }
    Session::from_snapshot(&checkpoint).unwrap()
}

#[test]
fn wren_checkpoint_resumes_from_the_access_arm_and_a_powered_tractor() {
    let mut craft = Craft::empty();
    for (slot, part) in [Part::WrenProp, Part::WrenCabin, Part::SparFuselage]
        .into_iter()
        .enumerate()
    {
        craft.insert(part, slot).unwrap();
    }
    let mut live = Session::recorded(craft, Start::Pad).unwrap();
    live.command(Command::Eva);
    live.command(Command::Suspend(true));
    let mut arm = check_model(&live, live.recording().unwrap(), STOCK_MODEL);
    same(live.run(), arm.run());
    for s in [&mut live, &mut arm] {
        s.command(Command::Suspend(false));
        assert!(s.run().sim.can_board());
        s.command(Command::Board);
        s.command(Command::Autopilot);
        s.command(Command::Throttle(0.5));
        s.command(Command::Stage);
        for _ in 0..12 {
            s.tick();
        }
        assert!(s.run().sim.engine_output(0) > 0.);
        let rise = Part::WrenProp.spec().air_response().unwrap().0;
        let expected = 40. * 0.5_f64.cbrt() * (1. - (-0.2 / rise).exp());
        assert!((s.run().sim.propeller_hz(0).unwrap() - expected).abs() < 1e-7);
        s.command(Command::Suspend(true));
    }
    let hot = live.snapshot().unwrap();
    assert!(arm.snapshot().unwrap() == hot);
    let mut resumed = Session::from_snapshot(&hot).unwrap();
    // Model 455's stock manifest with the current model and a valid CRC.
    let prior = 0x1462_996e_u32.to_le_bytes();
    let mut stale = hot;
    stale[8..12].copy_from_slice(&prior);
    assert_eq!(Session::from_snapshot(&stale).map(drop), Err(Error::Model));
    let mut stale = live.recording().unwrap().encode().unwrap();
    stale[24..28].copy_from_slice(&prior);
    assert_eq!(recheck(stale), Err(Error::Model));
    for s in [&mut live, &mut resumed] {
        s.command(Command::Suspend(false));
        for _ in 0..60 {
            s.tick();
        }
        let rise = Part::WrenProp.spec().air_response().unwrap().0;
        let expected = 40. * 0.5_f64.cbrt() * (1. - (-1.2 / rise).exp());
        assert!((s.run().sim.propeller_hz(0).unwrap() - expected).abs() < 1e-7);
        s.command(Command::Suspend(true));
    }
    let expected = live.snapshot().unwrap();
    assert!(resumed.snapshot().unwrap() == expected);
    assert!(restore(&live).snapshot().unwrap() == expected);
}

fn recheck(mut bytes: Vec<u8>) -> Result<Recording> {
    bytes.truncate(bytes.len() - 4);
    bytes.extend(checksum(&bytes).to_le_bytes());
    Recording::decode(&bytes)
}

#[test]
fn t09_reject_stale_units_corrupt_order_oversized_and_parked_ticks() {
    let mut session = Session::recorded(vernier(), Start::Orbit(Body::Earth)).unwrap();
    session.tick();
    session.command(Command::Reference);
    session.tick();
    session.command(Command::Throttle(0.75));
    let tape = session.recording().unwrap();
    let raw = tape.encode().unwrap();
    for i in 0..raw.len() {
        assert!(Recording::decode(&raw[..i]).is_err());
    }
    let start = raw.len() - 4 - tape.edges.len();
    for (at, v, error) in [
        (3, raw[3] - 1, Error::Format),
        (4, b'c', Error::Model),
        (16, 30, Error::Model),
        (20, raw[20] ^ 1, Error::Model),
        (24, raw[24] ^ 1, Error::Model),
        (31, 128, Error::Limit),
        (start + 5, 0, Error::Order),
        (start + 5, 3, Error::Order),
        (start + 9, 99, Error::Command),
    ] {
        let mut corrupt = raw.clone();
        corrupt[at] = v;
        assert_eq!(recheck(corrupt), Err(error));
    }
    let mut nan = raw.clone();
    nan[start + 10..start + 18].copy_from_slice(&f64::NAN.to_le_bytes());
    assert_eq!(recheck(nan), Err(Error::Command));
    let mut parked = raw;
    parked[start + 4] = 3; // pause instead of a reference switch
    assert!(matches!(
        recheck(parked).unwrap().resume(),
        Err(Error::Stopped)
    ));
    // Losing a recording must never stop control delivery.
    session.log.as_mut().unwrap().ticks = MAX_TICKS;
    let before = session.run().sim.time;
    session.tick();
    assert_eq!(session.recording(), Err(Error::Limit));
    assert_eq!(session.checkpoint().recording(), Err(Error::Unrecorded));
    assert!(session.run().sim.time > before);
    session.command(Command::Hold(Hold::Prograde));
    assert_eq!(session.run().sim.hold(), Hold::Prograde);
}

#[test]
fn cancelling_a_private_resume_keeps_the_original_recording() {
    let mut live = Session::recorded(vernier(), Start::Orbit(Body::Earth)).unwrap();
    for _ in 0..150 {
        live.tick();
    }
    let tape = live.recording().unwrap();
    let mut seen = Vec::new();
    assert!(matches!(
        tape.clone().resume_while(|tick| {
            seen.push(tick);
            tick < 64
        }),
        Err(Error::Cancelled)
    ));
    assert_eq!(seen, [0, 64]);
    same(live.run(), tape.clone().resume().unwrap().run());
}

#[test]
fn t09_restore_before_a_command_then_branch_at_the_same_boundary() {
    let mut s = Session::recorded(vernier(), Start::Orbit(Body::Earth)).unwrap();
    s.command(Command::Throttle(0.));
    for _ in 0..6 {
        s.tick();
    }
    s.command(Command::Reference);
    s.command(Command::Throttle(0.65));
    for _ in 0..12 {
        s.tick();
    }
    s.command(Command::Suspend(true));
    let tape = s.recording().unwrap();
    let mut a = tape.playback().unwrap();
    for _ in 0..5 {
        assert!(a.advance().unwrap());
    }
    let mut b = a.clone();
    let mut branch = a.branch();
    assert!(b.advance().unwrap());
    assert_eq!(b.run().sim.throttle, 0.65);
    let after = b.branch();
    assert_eq!(after.recording().unwrap().ticks(), 6);
    restore(&after);
    branch.command(Command::Throttle(0.1));
    for _ in 0..13 {
        branch.tick();
    }
    assert_eq!(branch.run().sim.throttle, 0.1);
    assert!(branch.run().running());
    restore(&branch);
    while a.advance().unwrap() {}
    while b.advance().unwrap() {}
    same(s.run(), a.run());
    same(a.run(), b.run());
    assert_eq!(a.branch().recording(), s.recording());
}

fn move_pilot(s: &mut Session, pitch: i8, yaw: i8, throttle: i8, ticks: usize) {
    s.command(Command::Sticks(Sticks {
        pitch,
        yaw,
        throttle,
        ..Default::default()
    }));
    for _ in 0..ticks {
        s.tick();
    }
    s.command(Command::Sticks(Sticks::default()));
}

#[test]
fn astronaut_jump_and_part_setting_share_a_recording_and_snapshot() {
    use crate::flight::{
        PartAction,
        astronaut::{Motion, Pace},
    };
    let mut live = Session::recorded(target(), Start::Pad).unwrap();
    let tank = live.run().sim.part_id(1).unwrap() as u32;
    live.command(Command::Part {
        id: tank,
        action: PartAction::FlowPriority(-7),
    });
    live.command(Command::Eva);
    live.command(Command::SuitPace(Pace::Gallop));
    move_pilot(&mut live, 1, 0, 0, 5);
    live.command(Command::Jump);
    live.command(Command::Suspend(true));

    let replay = restore(&live);
    let snapshot = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
    for session in [&live, &replay, &snapshot] {
        let sim = &session.run().sim;
        assert_eq!(sim.part_supply(1).unwrap().priority, -7);
        let pilot = sim.eva().unwrap();
        assert_eq!(pilot.pace, Pace::Gallop);
        assert_eq!(pilot.motion, Motion::Falling);
    }
}

#[test]
fn astronaut_resolved_camera_input_replays_and_releases_on_suspend() {
    let mut s = Session::recorded(target(), Start::Orbit(Body::Earth)).unwrap();
    s.command(Command::Eva);
    s.command(Command::SuitSticks(Vec3::new(0.6, 0., 0.8)));
    let hatch = s.run().sim.hatch().unwrap();
    s.tick();
    let thrust = (hatch.right * 0.6 + hatch.out * 0.8) * 2.;
    assert!((s.run().sim.eva().unwrap().thrust - thrust).len() < 1e-12);
    let mut s = restore(&s);
    s.tick();
    assert!((s.run().sim.eva().unwrap().thrust - thrust).len() < 1e-10);
    s.command(Command::Suspend(true));
    s.command(Command::SuitSticks(Vec3::X));
    let mut snapshot = Session::from_snapshot(&s.snapshot().unwrap()).unwrap();
    for run in [&mut s, &mut snapshot] {
        run.command(Command::Suspend(false));
        run.tick();
        assert_eq!(run.run().sim.eva().unwrap().thrust, Vec3::ZERO);
    }
    assert_eq!(s.run().sim.eva(), snapshot.run().sim.eva());
}

#[test]
fn astronaut_access_arm_climb_walk_and_board_replay() {
    use crate::flight::astronaut::Motion;
    let mut s = Session::recorded(Craft::default(), Start::Boarding).unwrap();
    assert!(!s.run().sim.has_control());
    s.command(Command::Board);
    s.command(Command::Stage);
    s.command(Command::Throttle(1.));
    s.command(Command::Select(WarpMode::Physics, 3));
    assert_eq!(s.run().warp(), Warp::REALTIME);
    assert_eq!(s.run().sim.throttle, 0.);
    assert_eq!(s.run().sim.status, crate::flight::Status::Pad);
    move_pilot(&mut s, -1, 0, 0, 90);
    assert!(!s.run().sim.can_board());
    let mut s = restore(&s);
    move_pilot(&mut s, -1, 0, 0, 110);
    assert!(s.run().sim.can_board());
    move_pilot(&mut s, 0, 0, -1, 60);
    assert_eq!(s.run().sim.eva().unwrap().motion, Motion::Climbing);
    assert!(!s.run().sim.can_board());
    let mut s = restore(&s);
    move_pilot(&mut s, 0, 0, -1, 1500);
    assert_eq!(s.run().sim.eva().unwrap().motion, Motion::Walking);
    move_pilot(&mut s, 1, 0, 0, 60);
    let p = s.run().sim.eva().unwrap().feet;
    assert!((p.len() - crate::flight::EARTH_RADIUS).abs() < 1e-6);
    move_pilot(&mut s, 0, 0, 1, 60);
    assert_eq!(s.run().sim.eva().unwrap().motion, Motion::Walking);
    move_pilot(&mut s, -1, 0, 0, 60);
    move_pilot(&mut s, 0, 0, 1, 1500);
    assert_eq!(s.run().sim.time, 0.);
    assert!(s.run().sim.can_board());
    s.command(Command::Board);
    assert!(s.run().sim.eva().is_none() && s.run().sim.has_control());
    assert!(s.run().sim.autopilot);
    s.command(Command::Eva);
    assert!(s.run().sim.can_board());
    s.command(Command::Board);
    s.command(Command::Stage);
    s.tick();
    assert!(s.run().sim.time > 0.);
    restore(&s);
}

#[test]
fn astronaut_orbit_jetpack_braking_pause_and_return() {
    let mut s = Session::recorded(target(), Start::Orbit(Body::Earth)).unwrap();
    s.command(Command::Select(WarpMode::Time, 4));
    s.command(Command::Eva);
    assert!(s.run().sim.can_board());
    assert_eq!(s.run().warp(), Warp::REALTIME);
    s.command(Command::Suspend(true));
    s.command(Command::Board);
    assert!(!s.run().running());
    s.command(Command::Suspend(false));
    let mut reference = s.clone();
    move_pilot(&mut s, 1, 0, 0, 60);
    s.command(Command::Board);
    assert!(s.run().sim.eva().is_some());
    s.command(Command::BrakeSuit);
    move_pilot(&mut s, 0, 0, 0, 75);
    let mut s = restore(&s);
    let f = &s.run().sim;
    let hatch = f.hatch().unwrap();
    let suit = f.eva().unwrap();
    assert!((suit.feet - hatch.sill).len() > 1.8);
    assert!((suit.velocity - hatch.velocity).len() < 0.01);
    move_pilot(&mut s, -1, 0, 0, 60);
    s.command(Command::BrakeSuit);
    move_pilot(&mut s, 0, 0, 0, 65);
    assert!(s.run().sim.can_board());
    for _ in 0..260 {
        reference.tick();
    }
    assert_eq!(s.run().sim.sample(), reference.run().sim.sample());
    assert_eq!(s.run().sim.coast_epoch(), reference.run().sim.coast_epoch());
    s.command(Command::Grip);
    s.tick();
    assert_eq!(
        s.run().sim.eva().unwrap().motion,
        crate::flight::astronaut::Motion::Gripping
    );
    s.command(Command::Grip);
    assert_eq!(s.run().sim.ships().count(), 2);
    s.command(Command::Board);
    assert!(s.run().sim.has_control() && s.run().sim.eva().is_none());
    assert_eq!(s.run().sim.ships().count(), 1);
    restore(&s);
}

#[test]
fn wren_pad_transfers_hold_the_sill_through_immediate_reboarding_and_replay() {
    use crate::flight::astronaut::{Motion, half_height};
    let mut craft = Craft::empty();
    craft.insert(Part::WrenCabin, 0).unwrap();
    for mounted in [false, true] {
        if mounted {
            craft.insert(Part::WrenProp, 0).unwrap();
            craft.insert(Part::SparFuselage, 2).unwrap();
        }
        let mut s = Session::recorded(craft.clone(), Start::Pad).unwrap();
        let start = &s.run().sim;
        let occupied = start.sample();
        let (nose, right) = (start.direction(), start.right());
        let sill = start.hatch().unwrap();
        let mass = start.mass();
        let check_arm = |f: &Flight| {
            let h = f.hatch().unwrap();
            let eva = f.eva().unwrap();
            let suit = f.suit().unwrap();
            assert!(f.can_board() && eva.motion == Motion::AccessArm);
            assert_eq!((f.direction(), f.right()), (nose, right));
            assert!(f.surface_velocity().len() < 1e-8);
            assert!((h.sill - sill.sill).len() < 1e-8);
            assert!((h.velocity - sill.velocity).len() < 1e-8);
            assert!((eva.feet - h.sill).len() < 1e-8);
            assert!((eva.velocity - h.velocity).len() < 1e-8);
            assert!((suit.pos - h.sill - f.up() * half_height()).len() < 1e-8);
            assert!(suit.surface_velocity().len() < 1e-8);
            assert!((suit.mass() + f.mass() - mass).abs() < 1e-8);
        };
        for _ in 0..16 {
            s.command(Command::Eva);
            check_arm(&s.run().sim);
            s.command(Command::Board);
            let f = &s.run().sim;
            assert!(f.has_control() && f.eva().is_none());
            assert_eq!(f.sample(), occupied);
            assert_eq!(f.mass(), mass);
        }
        s.command(Command::Eva);
        let mut s = restore(&s);
        check_arm(&s.run().sim);
        s.tick();
        check_arm(&s.run().sim);
        s.command(Command::Board);
        assert_eq!(restore(&s).run().sim.sample(), occupied);
    }
}

#[test]
fn astronaut_boards_and_exits_every_crewed_command_module() {
    use crate::craft::parts;
    use crate::flight::astronaut::Motion;

    for part in parts()
        .iter()
        .copied()
        .chain([Part::Capsule])
        .filter(|p| p.crewed_command())
    {
        let name = &part.spec().name;
        let mut craft = Craft::empty();
        craft.insert(part, 0).unwrap();
        let mut pad = Session::recorded(craft.clone(), Start::Boarding).unwrap();
        assert_eq!(
            pad.run().sim.eva().unwrap().motion,
            Motion::AccessArm,
            "{name}"
        );
        assert!(!pad.run().sim.can_board(), "{name}");
        move_pilot(&mut pad, -1, 0, 0, 200);
        assert!(pad.run().sim.can_board(), "{name}");
        pad.command(Command::Board);
        assert!(pad.run().sim.has_control(), "{name}");
        pad.command(Command::Eva);
        assert!(pad.run().sim.can_board(), "{name}");
        pad.command(Command::Board);
        assert!(pad.run().sim.eva().is_none(), "{name}");
        restore(&pad);

        let mut orbit = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
        let mass = orbit.run().sim.mass();
        orbit.command(Command::Eva);
        assert_eq!(
            orbit.run().sim.eva().unwrap().motion,
            Motion::Jetpack,
            "{name}"
        );
        assert_eq!(
            orbit.run().sim.mass() + orbit.run().sim.suit().unwrap().mass(),
            mass,
            "{name}"
        );
        // Drift briefly to expose a spawn point that overlaps the hull.
        for _ in 0..15 {
            orbit.tick();
        }
        assert!(orbit.run().sim.can_board(), "{name}");
        orbit.command(Command::Grip);
        assert!(orbit.run().sim.eva().unwrap().on_rail(), "{name}");
        let mut orbit = restore(&orbit);
        orbit.command(Command::Board);
        assert!(
            orbit.run().sim.has_control() && orbit.run().sim.eva().is_none(),
            "{name}"
        );
        assert_eq!(orbit.run().sim.mass(), mass, "{name}");
        restore(&orbit);
    }
}

#[test]
fn astronaut_absent_on_uncrewed_rigs() {
    let mut probe = Session::new(Craft::decode("KSP7 0 PaBaDa").unwrap(), Start::Boarding).unwrap();
    probe.command(Command::Eva);
    assert!(probe.run().sim.hatch().is_none() && probe.run().sim.has_control());
    let mut s = Session::new(Craft::decode("KSP7 0 BaDa").unwrap(), Start::Boarding).unwrap();
    s.command(Command::Eva);
    assert!(s.run().sim.eva().is_none());
    assert!(s.run().sim.hatch().is_none());
    assert!(s.run().sim.has_control());
    s.command(Command::Stage);
    assert!(s.run().running());

    let mut cabin = Craft::empty();
    cabin.insert(Part::Cabin, 0).unwrap();
    let cabin = Session::new(cabin, Start::Boarding).unwrap();
    assert!(!cabin.run().sim.eva_available() && cabin.run().sim.hatch().is_none());
}

#[test]
fn survey_rover_wakes_pivots_reverses_and_parks_after_a_live_restore() {
    let design = include_str!("../../examples/survey-rover.craft");
    let c = Craft::decode(design).unwrap();
    assert_eq!(c.encode().trim(), design.trim());
    let mut drive = Session::recorded(c, Start::Runway).unwrap();
    let command = |s: &mut Session, turn, travel, ticks| {
        s.command(Command::Sticks(Sticks {
            translation: [turn, travel, 0],
            ..Sticks::default()
        }));
        for _ in 0..ticks {
            s.tick();
        }
    };
    command(&mut drive, 0, 0, 60);
    let f = &drive.run().sim;
    assert_eq!(f.status, crate::flight::Status::Landed);
    assert!(f.uses_translation_keys() && !f.has_rcs());
    assert!((f.mass() - 13.2).abs() < 1e-6);
    command(&mut drive, 0, 1, 90);
    let f = &drive.run().sim;
    assert!((f.surface_velocity().dot(f.direction()) - 0.01).abs() < 2e-5);
    assert_eq!(f.throttle, 0.);
    assert!(f.electricity().demand > 0.012);
    command(&mut drive, 1, 1, 120);
    let f = &drive.run().sim;
    assert!((f.horizontal_speed() - 0.005).abs() < 2e-5);
    assert!(f.direction().z > 0.04);
    let mut recorded = restore(&drive);
    drive.command(Command::Suspend(true));
    let mut saved = Session::from_snapshot(&drive.snapshot().unwrap()).unwrap();
    drive.command(Command::Suspend(false));
    saved.command(Command::Suspend(false));
    for s in [&mut drive, &mut recorded, &mut saved] {
        assert_eq!(s.run().sim.wheel_drive_input(), [1, 1]);
        command(s, -1, 0, 120);
        assert!(s.run().sim.direction().z < -0.04);
        assert!(s.run().sim.horizontal_speed() < 1e-4);
        command(s, 0, -1, 60);
        let f = &s.run().sim;
        assert!((f.surface_velocity().dot(f.direction()) + 0.01).abs() < 2e-5);
        command(s, 0, 0, 60);
        let f = &s.run().sim;
        assert_eq!(f.status, crate::flight::Status::Landed);
        assert_eq!(f.impact_damage(), &[0; 5]);
        assert!(f.surface_velocity().len() < 1e-6);
    }
    for other in [&recorded, &saved] {
        same(drive.run(), other.run());
        assert_eq!(
            drive.run().sim.electricity().charge,
            other.run().sim.electricity().charge
        );
    }
}

#[test]
fn fairing_during_powered_ascent_survives_replay_and_snapshot() {
    for command in [Command::Stage, Command::Jettison] {
        let craft = Craft::decode(include_str!("../../examples/payload-fairing.craft")).unwrap();
        let mut live = Session::recorded(craft, Start::Pad).unwrap();
        live.command(Command::Stage);
        for _ in 0..600 {
            live.tick();
        }
        let sim = &live.run().sim;
        assert!(sim.has_fairing() && sim.under_thrust() && !sim.grounded());
        assert_eq!(sim.aerodynamic_loads().next().unwrap().drag, Vec3::ZERO);
        let mass = sim.mass();
        live.command(command);
        let sim = &live.run().sim;
        let release = sim.fairing_release().unwrap();
        assert!((mass - sim.mass() - release.shell.shell_mass()).abs() < 1e-7);
        assert!(sim.under_thrust() && !sim.has_fairing());
        assert!(sim.aerodynamic_loads().next().unwrap().drag.len() > 0.);
        for _ in 0..30 {
            live.tick();
        }
        live.command(Command::Suspend(true));
        let mut replay = restore(&live);
        let mut saved = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut replay, &mut saved] {
            s.command(Command::Suspend(false));
            for _ in 0..12 {
                s.tick();
            }
        }
        for s in [&replay, &saved] {
            same(s.run(), live.run());
            let panel = |f: &Session| {
                let sim = &f.run().sim;
                sim.fairing_release().unwrap().pose(1, sim.time)
            };
            assert_eq!(panel(s), panel(&live));
        }
    }
}

#[test]
fn astronaut_pace_stride_and_grip_replay_and_resume() {
    use crate::flight::astronaut::{Motion, Pace};
    let mut s = Session::recorded(target(), Start::Boarding).unwrap();
    s.command(Command::SuitSticks(Vec3::Z * -1.));
    for (pace, distance, period) in [
        (Pace::Walk, 0.66, 0.86),
        (Pace::Trot, 0.96, 0.96 / 1.85),
        (Pace::Gallop, 1.39, 0.39),
    ] {
        let start = *s.run().sim.eva().unwrap();
        s.command(Command::SuitPace(pace));
        for _ in 0..30 {
            s.tick();
        }
        let end = s.run().sim.eva().unwrap();
        assert_eq!(end.pace, pace);
        assert!(((end.feet - start.feet).len() - distance * 0.5 / period).abs() < 1e-6);
        let phase = start.stride + std::f64::consts::TAU * 0.5 / period;
        assert!((end.stride - phase.rem_euclid(std::f64::consts::TAU)).abs() < 1e-6);
        restore(&s);
    }

    let mut s = Session::recorded(target(), Start::Orbit(Body::Earth)).unwrap();
    s.command(Command::Eva);
    s.command(Command::Grip);
    s.command(Command::SuitPace(Pace::Gallop));
    s.command(Command::SuitSticks(Vec3::X));
    for _ in 0..110 {
        s.tick();
    }
    let f = &s.run().sim;
    assert_eq!(f.eva().unwrap().motion, Motion::Gripping);
    assert!(!f.eva().unwrap().on_rail() && !f.can_board());
    let mut live = restore(&s);
    live.command(Command::Suspend(true));
    assert_eq!(live.run().suit_pace(), Pace::Trot);
    assert_eq!(live.run().sim.eva().unwrap().pace, Pace::Gallop);
    let mut copy = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
    for s in [&mut live, &mut copy] {
        s.command(Command::Suspend(false));
        s.tick();
        assert!(!s.run().sim.eva().unwrap().moving);
        s.command(Command::SuitSticks(Vec3::Z));
        for _ in 0..20 {
            s.tick();
        }
        s.command(Command::Grip);
        s.tick();
        assert_eq!(s.run().sim.eva().unwrap().motion, Motion::Jetpack);
    }
    same(live.run(), copy.run());
}

#[test]
fn astronaut_running_jump_carries_momentum_and_cannot_double_jump() {
    use crate::flight::astronaut::{Motion, Pace};
    let mut last = 0.;
    for pace in [Pace::Walk, Pace::Trot, Pace::Gallop] {
        let mut s = Session::recorded(target(), Start::Pad).unwrap();
        s.command(Command::Eva);
        s.command(Command::SuitSticks(Vec3::Y * (-1.)));
        for _ in 0..160 {
            s.tick();
        }
        s.command(Command::SuitPace(pace));
        s.command(Command::SuitSticks(Vec3::X));
        for _ in 0..60 {
            s.tick();
        }
        let start = s.run().sim.eva().unwrap().feet;
        s.command(Command::Jump);
        let launch = *s.run().sim.eva().unwrap();
        assert_eq!(launch.motion, Motion::Falling);
        s.command(Command::Jump);
        assert_eq!(*s.run().sim.eva().unwrap(), launch);
        s.command(Command::SuitSticks(Vec3::ZERO));
        for _ in 0..10 {
            s.tick();
        }
        assert!((s.run().sim.eva().unwrap().feet - start).y > 0.30);
        let mut s = restore(&s);
        for _ in 0..70 {
            s.tick();
        }
        let eva = s.run().sim.eva().unwrap();
        assert_eq!(eva.motion, Motion::Walking);
        let range = (eva.feet - start).x;
        assert!(range > last + 0.3, "{range} vs {last}");
        last = range;
    }
}

#[test]
fn astronaut_armed_bailout_replays_and_restores_during_inflation() {
    let mut s = Session::recorded(Craft::default(), Start::Pad).unwrap();
    s.command(Command::Stage);
    for _ in 0..240 {
        s.tick();
    }
    assert!(s.run().sim.under_thrust() && s.run().sim.altitude() > 100.);
    s.command(Command::Eva);
    // The throttle closes but already lit solid boosters keep burning.
    assert_eq!(s.run().sim.throttle, 0.);
    assert!(s.run().sim.eva().is_some());
    s.command(Command::SuitChute);
    for _ in 0..1200 {
        s.tick();
        if s.run().sim.personal_chute().unwrap().opening > 0.1 {
            break;
        }
    }
    let opening = s.run().sim.personal_chute().unwrap().opening;
    assert!((0.1..1.).contains(&opening));
    s.command(Command::Suspend(true));
    let mut saved = Session::from_snapshot(&s.snapshot().unwrap()).unwrap();
    let mut replayed = restore(&s);
    for session in [&mut s, &mut saved, &mut replayed] {
        assert_eq!(session.run().sim.personal_chute().unwrap().opening, opening);
        session.command(Command::Suspend(false));
        for _ in 0..30 {
            session.tick();
        }
    }
    same(s.run(), saved.run());
    same(s.run(), replayed.run());
    assert!(saved.run().sim.personal_chute().unwrap().opening > opening);

    // Save on the downstroke, with a turn in progress. Releasing the
    // controls on suspend must preserve the heading and spent flare.
    s.command(Command::SuitSticks(Vec3::new(-1., 0., 1.)));
    for _ in 0..340 {
        s.tick();
    }
    s.command(Command::SuitSticks(Vec3::new(-1., 0., -1.)));
    for _ in 0..22 {
        s.tick();
    }
    let controls = s.run().sim.eva().unwrap().canopy;
    assert!(controls.turn < -0.9 && controls.flare > 0.5);
    s.command(Command::Select(WarpMode::Physics, 1));
    s.command(Command::Suspend(true));
    let mut saved = Session::from_snapshot(&s.snapshot().unwrap()).unwrap();
    let mut replayed = restore(&s);
    for session in [&mut s, &mut saved, &mut replayed] {
        assert_eq!(session.run().sim.eva().unwrap().canopy, controls);
        session.command(Command::Suspend(false));
        assert_eq!(session.run().warp_rate(), 2.);
        for _ in 0..45 {
            session.tick();
        }
    }
    same(s.run(), saved.run());
    same(s.run(), replayed.run());
}

#[test]
fn lunar_impact_origins_require_empty_target_and_the_dry_stack() {
    let craft = LunarApproach::craft();
    let wet = Craft::decode("KSP7 0 AaBa").unwrap();
    assert_ne!(craft, wet);
    for (angle, tag) in [(LunarApproach::Vertical, 15), (LunarApproach::Angled, 16)] {
        let start = Start::LunarImpact(angle);
        assert!(start.run(&wet).is_err());
        let live = Session::recorded(craft.clone(), start.clone()).unwrap();
        assert_eq!(live.lunar_approach(), Some(angle));
        assert!(live.run().can_step_paused());
        let f = &live.run().sim;
        assert_eq!(f.time, 0.);
        assert_eq!(f.body, Body::Moon);
        assert_eq!(f.terrain().revision(), 0);
        let approach =
            f.vel - f.body.velocity(0.) - f.body.surface_velocity(f.pos - f.body.position(0.));
        assert!((approach.len() - 8000.).abs() < 1e-8);
        assert_eq!(restore(&live).lunar_approach(), Some(angle));
        let tape = live.recording().unwrap();
        let mut bad = tape.encode().unwrap();
        let idx = bad.len() - 9;
        assert_eq!(bad[idx], tag);
        bad[idx] = 17;
        assert_eq!(recheck(bad), Err(Error::Design));
        let mut invalid = tape.clone();
        invalid.craft = wet.clone();
        assert_eq!(recheck(invalid.encode().unwrap()), Err(Error::Design));
        invalid.craft = craft.clone();
        invalid.start = Start::Rendezvous(target(), Approach::Impact);
        let mut bad = invalid.encode().unwrap();
        let idx = bad.len() - 9;
        bad[idx] = tag;
        assert_eq!(recheck(bad), Err(Error::Design));
    }
}

#[test]
fn moon_landing_requires_a_solo_eagle_and_preserves_the_survey() {
    use crate::flight::{Gear, Status};
    let craft = MoonLanding::craft();
    let session = Session::recorded(craft.clone(), Start::MoonLanding).unwrap();
    let f = &session.run().sim;
    assert!(session.run().can_step_paused());
    assert_eq!(session.practice_craft(), Some(&craft));
    assert!(session.lunar_approach().is_none());
    assert_eq!((f.body, f.time, f.status), (Body::Moon, 0., Status::Flying));
    assert_eq!(f.gear(), Gear::Stowed);
    assert!(f.has_control() && f.sas() && !f.autopilot);
    assert_eq!(f.throttle, 0.);
    assert_eq!(f.stages().len(), 1);
    assert_eq!(f.display_group().instances.len(), 4);
    assert_eq!(f.terrain().revision(), 0);
    let tile = crate::terrain::lunar_surveys()[1];
    let up = f.up();
    let east = up.x.atan2(up.y);
    let north = -up.z.asin();
    // Inside the full-resolution core of the real descent survey.
    assert!((east - tile.east).hypot(north - tile.north) * f.body.radius() < 500.);
    assert!((f.altitude() - 120.).abs() < 1e-5);
    assert!((f.tilt() - 10.).abs() < 1e-5);
    assert!((f.vertical_speed() + 6.).abs() < 1e-6 && f.horizontal_speed() < 1e-6);
    let tape = session.recording().unwrap();
    let bytes = tape.encode().unwrap();
    assert_eq!(bytes[bytes.len() - 9], 17);
    restore(&session);
    assert!(Start::MoonLanding.run(&Craft::lunar()).is_err());
    let mut invalid = tape.clone();
    invalid.craft = Craft::lunar();
    assert_eq!(
        Recording::decode(&invalid.encode().unwrap()),
        Err(Error::Design)
    );
    invalid.craft = craft;
    invalid.start = Start::Rendezvous(target(), Approach::Closing);
    let mut pair = invalid.encode().unwrap();
    let index = pair.len() - 9;
    pair[index] = 17;
    assert_eq!(recheck(pair), Err(Error::Design));
}

#[test]
fn moon_landing_replays_a_burn_and_a_hands_off_crash() {
    use crate::flight::{Gear, Status};
    for burn in [true, false] {
        let mut live = Session::recorded(MoonLanding::craft(), Start::MoonLanding).unwrap();
        assert!(live.tick());
        assert_eq!(live.run().sim.time, 0.);
        live.command(Command::Pause);
        let mut loaded = None;
        for tick in 0..1200 {
            if tick == 480 {
                live.command(Command::Pause);
                live.command(Command::Suspend(true));
                let mut saved = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
                for s in [&mut live, &mut saved] {
                    s.command(Command::Suspend(false));
                    assert!(s.run().paused() && s.tick());
                    s.command(Command::Pause);
                }
                loaded = Some(saved);
            }
            // Both writers receive exactly the same remaining control edges.
            for s in std::iter::once(&mut live).chain(&mut loaded) {
                if burn {
                    match tick {
                        60 => s.command(Command::Hold(Hold::Upright)),
                        90 => s.command(Command::Gear),
                        346 => {
                            assert_eq!(s.run().sim.altitude().round(), 58.);
                            s.command(Command::Throttle(1.));
                        }
                        766 => {
                            assert!((s.run().sim.vertical_speed() + 1.).abs() < 0.05);
                            s.command(Command::Throttle(0.));
                        }
                        _ => {}
                    }
                }
                s.tick();
            }
            if live.run().sim.status != Status::Flying {
                break;
            }
        }
        let f = &live.run().sim;
        if burn {
            assert_eq!(f.status, Status::Landed);
            assert_eq!(f.gear(), Gear::Deployed);
            assert!(f.has_control() && f.tilt() < 3. && f.touchdown_speed < 2.);
            assert_eq!(f.impact_damage(), [0; 4]);
        } else {
            assert_eq!(f.status, Status::Crashed);
            assert!(!f.has_control() && f.touchdown_speed > 20.);
        }
        eprintln!(
            "{:?} at tick {} / {:.3} m/s",
            f.status,
            live.recording().unwrap().ticks(),
            f.touchdown_speed
        );
        live.command(Command::Suspend(true));
        let mut loaded = loaded.unwrap();
        loaded.command(Command::Suspend(true));
        let bytes = live.snapshot().unwrap();
        assert!(loaded.snapshot().unwrap() == bytes);
        assert!(restore(&live).snapshot().unwrap() == bytes);
    }
}
