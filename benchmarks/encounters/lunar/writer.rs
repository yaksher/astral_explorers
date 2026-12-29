// Append only to a disposable copy of src/mission/paused_step/tests/flashes.rs.
#[test]
fn inspect_lunar_writer() {
    use astral_explorers::{recording::LunarApproach, terrain::Terrain};

    fn key(b: u8) -> Input {
        let mut i = test_input();
        i.dt = 0.;
        i.hits[b as usize] = 1;
        i
    }
    for (angle, base) in [
        (LunarApproach::Vertical, 1500),
        (LunarApproach::Angled, 1600),
    ] {
        let mut game = Game {
            screen: Screen::Flight(Box::new(Mission::lunar_impact(angle, true).unwrap())),
            ..Default::default()
        };
        let mut reference =
            Session::recorded(LunarApproach::craft(), Start::LunarImpact(angle)).unwrap();
        let mut frame = Frame::default();
        let mut idle = test_input();
        idle.dt = 0.;
        for tick in 0..=4 {
            if tick > 0 {
                game.render(&key(b'7'), &mut frame);
                step(&mut reference);
            }
            reached(game.mission(), tick as u64);
            if !matches!(tick, 1 | 4) {
                continue;
            }
            let flight = &reference.run().sim;
            let full = flight.terrain();
            let delayed = flight.display_terrain(&Terrain::default());
            assert!(full.revision() > delayed.revision());
            game.render(&idle, &mut frame);
            assert_eq!(frame.terrain.snapshot().encode(), delayed.encode());
            let before = frame.terrain.vertices.clone();
            game.render(&toggle(), &mut frame);
            assert_eq!(frame.terrain.snapshot().encode(), full.encode());
            let revealed = frame.terrain.vertices.clone();
            assert!(!before.is_empty() && !revealed.is_empty() && before != revealed);
            game.render(&key(b'8'), &mut frame);
            assert!(before == frame.terrain.vertices);
            assert_eq!(frame.terrain.snapshot().encode(), delayed.encode());
            let shown = still(&mut game, test_input());
            let hidden = still(&mut game, toggle());
            let restored = still(&mut game, toggle());
            for (label, data) in [
                ("shown", &shown),
                ("hidden", &hidden),
                ("restored", &restored),
            ] {
                save(base + tick, label, data);
            }
            eprintln!(
                "{angle:?},{tick},{:.17},{},{},{},{},{},{}",
                flight.time,
                delayed.revision(),
                full.revision(),
                before.len(),
                revealed.len(),
                shown.effects.len(),
                hidden.effects.len()
            );
            assert!(shown == restored && shown.terrain != hidden.terrain);
            assert!(shown.draws == hidden.draws && shown.poses == hidden.poses);
            let mut expected = shown.effects.clone();
            expected.retain(|e| !matches!(e.kind, Effect::EXPLOSION | Effect::EJECTA));
            assert_eq!(hidden.effects, expected);
            assert!(shown.effects.len() > hidden.effects.len());
            assert!(game.mission().camera.lunar_site(flight).is_some());
            game.render(&key(b'V'), &mut frame);
            assert!(game.mission().camera.lunar_site(flight).is_none());
            game.render(&key(b'C'), &mut frame);
            assert!(game.mission().camera.lunar_site(flight).is_some());
            game.render(&toggle(), &mut frame);
            game.render(&key(b'M'), &mut frame);
            assert!(game.mission().view == View::Map);
            game.render(&key(b'M'), &mut frame);
            game.render(&idle, &mut frame);
            assert!(game.mission().view == View::Pilot && game.mission().hide_flashes);
            assert_eq!(frame.terrain.snapshot().encode(), full.encode());
            game.render(&key(b'8'), &mut frame);
            assert_eq!(frame.terrain.snapshot().encode(), delayed.encode());
            assert_eq!(game.mission().run.sim.time, flight.time);
            reached(game.mission(), tick as u64);
        }
        assert!(checkpoint(game.mission()) == snapshot(&reference));
    }
}

#[test]
fn inspect_lunar_writer_hidden_before_impact() {
    use astral_explorers::recording::LunarApproach;
    for (angle, base) in [
        (LunarApproach::Vertical, 1500),
        (LunarApproach::Angled, 1600),
    ] {
        let mut game = Game {
            screen: Screen::Flight(Box::new(Mission::lunar_impact(angle, true).unwrap())),
            ..Default::default()
        };
        let mut reference =
            Session::recorded(LunarApproach::craft(), Start::LunarImpact(angle)).unwrap();
        let mut frame = Frame::default();
        let mut idle = test_input();
        idle.dt = 0.;
        reached(game.mission(), 0);
        game.render(&toggle(), &mut frame);
        assert!(game.mission().hide_flashes);
        assert_eq!(game.mission().run.sim.time, 0.);
        for tick in 1..=4 {
            game.render(&input(), &mut frame);
            step(&mut reference);
            reached(game.mission(), tick as u64);
            game.render(&idle, &mut frame);
            let flight = &reference.run().sim;
            assert!(game.mission().hide_flashes);
            assert_eq!(frame.terrain.snapshot().encode(), flight.terrain().encode());
            assert!(
                !frame
                    .effects
                    .iter()
                    .any(|e| matches!(e.kind, Effect::EXPLOSION | Effect::EJECTA))
            );
            assert!(
                bincode::serialize(&game.mission().run.sim).unwrap()
                    == bincode::serialize(flight).unwrap()
            );
            if tick == 1 || tick == 4 {
                save(base + tick, "prehidden", &still(&mut game, test_input()));
            }
        }
        let mut resume = test_input();
        resume.hits[b'P' as usize] = 1;
        game.render(&resume, &mut frame);
        wait(game.mission(), |r| !r.paused && r.timing.steps > 4);
        game.render(&idle, &mut frame);
        assert!(!game.mission().hide_flashes);
        let suspend = checkpoint(game.mission());
        reference.command(Command::Pause);
        for _ in 4..game.mission().run.timing.steps {
            reference.tick();
        }
        reference.command(Command::Suspend(true));
        assert!(suspend == reference.checkpoint().snapshot().unwrap());
    }
}
