use super::*;
use astral_explorers::{flight::Cue, terrain::Terrain};

fn meteor_flight() -> astral_explorers::flight::Flight {
    let craft = Craft::decode("KSP7 0 AaBa").unwrap();
    let mut flight = Start::Meteors.run(&craft).unwrap().sim;
    flight.step_to(1.);
    flight.step_to(10.5);
    flight
}

fn meteor_game(flight: &astral_explorers::flight::Flight) -> Game {
    Game {
        screen: Screen::Flight(Box::new(live(paused(Session::unrecorded(Run::new(
            flight.clone(),
        )))))),
        ..Default::default()
    }
}

fn checks_surface(
    game: &mut Game,
    frame: &mut Frame,
    input: &Input,
    expected: &Terrain,
    sites: &[astral_explorers::flight::Vec3],
) {
    game.render(input, frame);
    let rendered = frame.terrain.snapshot();
    assert_eq!(rendered.encode(), expected.encode());
    let body = game.mission().run.sim.body;
    for &site in sites {
        assert_eq!(
            rendered.sample(body, site, 0.).height,
            expected.sample(body, site, 0.).height
        );
    }
    assert!(!frame.terrain.vertices.is_empty());
}

#[test]
fn meteor_crater_inspection_reveals_and_restores_each_boundary() {
    let mut flight = meteor_flight();
    let absent = Terrain::default();
    let mut impacts: Vec<_> = flight
        .events()
        .iter()
        .filter(|e| matches!(e.cue, Cue::Explosion { part, .. } if part.natural()))
        .map(|e| {
            let delta = e.pos - flight.body.position(e.time);
            (
                e.time + 0.09,
                delta.normalized().rotated(
                    astral_explorers::flight::Vec3::Z,
                    e.time * flight.body.angular_speed(),
                ),
            )
        })
        .collect();
    impacts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let [(first, first_site), (second, second_site)] = impacts.try_into().unwrap();
    let sites = [first_site, second_site];
    let cut = flight.terrain().clone();
    assert_eq!(cut.revision(), 2);
    for site in sites {
        assert!(
            cut.sample(flight.body, site, 0.).height
                < absent.sample(flight.body, site, 0.).height - 1.
        );
    }

    for (id, time, delayed) in [
        (0, 10.5, 0),
        (1, first - 0.0001, 0),
        (2, first, 1),
        (3, second - 0.0001, 1),
        (4, second, 2),
    ] {
        flight.step_to(time);
        assert_eq!(flight.time, time);
        let normal = flight.display_terrain(&absent);
        assert_eq!(normal.revision(), delayed);
        let mut game = meteor_game(&flight);
        let mut frame = Frame::default();
        let mut idle = test_input();
        idle.dt = 0.;
        checks_surface(&mut game, &mut frame, &idle, &normal, &sites);
        let before = frame.terrain.vertices.clone();
        let effects = frame.effects.clone();

        // Pointer edge must change the same rendered frame with positive dt
        // and with old grids still resident. Key 8 switches that cache back.
        let camera = game.mission().camera.clone();
        let tap = click(&frame, HIDE);
        checks_surface(&mut game, &mut frame, &tap, &cut, &sites);
        assert!(game.mission().hide_flashes);
        let full = frame.terrain.vertices.clone();
        assert_eq!(before == full, delayed == 2);
        game.mission().camera = camera;
        let mut show = toggle();
        show.dt = 0.;
        checks_surface(&mut game, &mut frame, &show, &normal, &sites);
        assert_eq!(frame.effects, effects);
        assert!(
            frame.terrain.vertices == before,
            "restored mesh at case {id}"
        );

        let shown = still(&mut game, test_input());
        let hidden = still(&mut game, toggle());
        let restored = still(&mut game, toggle());
        assert!(shown == restored);
        assert_eq!(shown.terrain == hidden.terrain, delayed == 2);
        assert_eq!(shown.draws, hidden.draws);
        assert_eq!(shown.header.scene, hidden.header.scene);
        assert_eq!(game.mission().run.timing.steps, 0);
        assert_eq!(game.mission().run.sim.time, time);
        assert!(game.mission().effects.mix.is_none());
        if id == 0 || id == 2 || id == 4 {
            save(800 + id, "shown", &shown);
            save(800 + id, "hidden", &hidden);
            save(800 + id, "restored", &restored);
        }
        let heights = sites.map(|site| {
            (
                normal.sample(flight.body, site, 0.).height,
                cut.sample(flight.body, site, 0.).height,
            )
        });
        eprintln!(
            "case={id} time={time:.9} cuts={delayed}/2 heights_m={heights:?} vertices={}/{}",
            before.len(),
            full.len()
        );

        let saved = checkpoint(game.mission());
        assert!(saved == snapshot(&Session::unrecorded(Run::new(flight.clone()))));
    }
}

#[test]
fn meteor_crater_inspection_survives_steps_and_releases_the_cache() {
    let flight = meteor_flight();
    let mut game = meteor_game(&flight);
    let mut frame = Frame::default();
    let idle = test_input();
    let empty = Terrain::default();
    let cut = flight.terrain().clone();

    checks_surface(&mut game, &mut frame, &toggle(), &cut, &[]);
    let mut camera = test_input();
    camera.scroll = 1.;
    let old_distance = game.mission().camera.distance;
    checks_surface(&mut game, &mut frame, &camera, &cut, &[]);
    assert_ne!(game.mission().camera.distance, old_distance);
    game.render(&input(), &mut frame);
    reached(game.mission(), 1);
    checks_surface(&mut game, &mut frame, &idle, &cut, &[]);
    let stepped = game.mission().run.sim.time;
    let delayed = game.mission().run.sim.display_terrain(&empty);
    assert_ne!(delayed.encode(), cut.encode());

    let mut map = toggle();
    map.hits[b'M' as usize] = 1;
    game.render(&map, &mut frame);
    assert!(game.mission().view == View::Map);
    assert!(game.mission().hide_flashes);
    assert!(!frame.texts.iter().any(|t| t.text == HIDE || t.text == SHOW));
    checks_surface(&mut game, &mut frame, &map, &cut, &[]);
    assert!(game.mission().view == View::Pilot);

    game.mission().set_menu(true);
    wait(game.mission(), |r| r.suspended);
    checks_surface(&mut game, &mut frame, &toggle(), &delayed, &[]);
    assert!(game.mission().hide_flashes);
    assert!(frame.effects.iter().any(|e| e.kind == Effect::EJECTA));
    let saved = checkpoint(game.mission());

    let restored = Session::from_snapshot(&saved).unwrap();
    game.screen = Screen::Flight(Box::new(live(restored)));
    assert!(!game.mission().hide_flashes);
    checks_surface(&mut game, &mut frame, &idle, &delayed, &[]);
    assert_eq!(game.mission().run.sim.time, stepped);
    checks_surface(&mut game, &mut frame, &toggle(), &cut, &[]);

    game.mission().command(Command::Pause);
    wait(game.mission(), |r| !r.paused);
    game.render(&idle, &mut frame);
    let normal = game.mission().run.sim.display_terrain(&empty);
    assert!(!game.mission().hide_flashes);
    assert_eq!(frame.terrain.snapshot().encode(), normal.encode());
    assert!(game.mission().effects.mix.is_some());
}
