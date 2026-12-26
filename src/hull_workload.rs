//! Retain the FLEET background tanks through roster changes and camera cuts.
//! Time the CPU path from detached hulls to draw records, before submission.
use super::*;
use crate::thread_clock::thread_ns;
use std::time::Instant;

fn front_camera() -> Camera {
    Camera {
        eye: Vec3::ZERO,
        forward: Vec3::Z,
        right: Vec3::X * -1.,
        up: Vec3::Y,
        center: (800., 500.),
        focal: 1000.,
        tip: Vec3::ZERO,
    }
}

#[test]
fn repeated_hulls_keep_private_heat_poses_and_visibility() {
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    let cold = f.passive_image();
    f.launch();
    f.set_throttle(0.);
    f.pos = Vec3::Y * (flight::EARTH_RADIUS + 65_000.);
    f.vel = f.body.surface_velocity(f.pos) + Vec3::new(3600., -1250., 0.);
    f.step(25.);
    let hot = f.passive_image();
    let mut model = Model::default();
    let mut peers = vec![cold.clone(), hot, cold.clone()];
    for (piece, x) in peers.iter_mut().zip([-10., 10., 80.]) {
        piece.pos = Vec3::new(x, 0., 50.);
    }
    let mut revision = None;
    for step in 0..2 {
        model.update(
            cold.instances(),
            [],
            Configuration::default(),
            (&[], &[]),
            &peers,
        );
        assert_eq!(*revision.get_or_insert(model.revision), model.revision);
        assert!(
            model
                .debris
                .iter()
                .all(|d| d.first == model.debris[0].first)
        );
        model.peers = peers;
        model.draw_hulls(
            &[],
            Body::Earth,
            Vec3::ZERO,
            |p| p,
            &front_camera(),
            (1600., 1000.),
        );
        let pose = |i| model.posed_hull(Some(i), [0.; 4]).map(|h| h.flex.len());
        if step == 0 {
            assert_eq!(model.draws.len(), 2);
            assert_ne!(model.draws[0].pose, model.draws[1].pose);
            assert_eq!([pose(0), pose(1), pose(2)], [Some(0), Some(2), None]);
        } else {
            assert_eq!([pose(0), pose(1), pose(2)], [None, Some(2), Some(0)]);
        }
        peers = std::mem::take(&mut model.peers);
        peers.swap(0, 2);
    }
    // A different damage record or a signed mount coordinate must break
    // the run even if the two hulls have the same number of triangles.
    let cache = &mut model.debris[0];
    assert!(cache.matches(&cold));
    assert_eq!(cache.instances[0].x, 0.);
    cache.instances[0].x = -cache.instances[0].x;
    assert!(!cache.matches(&cold));
    cache.instances[0].x = cold.instances()[0].x;
    cache.damage.push(1);
    assert!(!cache.matches(&cold));
}

#[test]
fn repeated_hulls_keep_skin_budget_and_partial_fallback() {
    let piece = |s| {
        Flight::try_new(&Craft::decode(s).unwrap())
            .unwrap()
            .passive_image()
    };
    let tank = piece("KSP7 0 ~0191a~0191a~0191a");
    let gap = piece("KSP7 0 Aa");
    assert!(
        HullArt::detached(&gap, SiteView::None)
            .paths()
            .next()
            .is_none()
    );
    // Interleave unskinned capsules to force separate tank meshes with
    // the same available art budget. These 540 slots exhaust the S-IC
    // index allowance partway through one of the three-member stacks.
    let mut shared = Model::default();
    let mut separate = Model::default();
    let tanks = std::iter::repeat_n(&tank, 180);
    shared.update(
        gap.instances(),
        [],
        Configuration::default(),
        (&[], &[]),
        tanks.clone(),
    );
    separate.update(
        gap.instances(),
        [],
        Configuration::default(),
        (&[], &[]),
        tanks.flat_map(|d| [d, &gap]),
    );
    let spans: std::collections::BTreeSet<_> = shared.debris.iter().map(|d| d.first).collect();
    assert_eq!(spans.len(), 3);
    fn vertices<'a>(model: &'a Model, d: &DebrisMesh) -> impl Iterator<Item = &'a Vertex> {
        model.mesh.indices[d.first as usize..(d.first + d.count) as usize]
            .iter()
            .map(|&i| &model.mesh.vertices[i as usize])
    }
    for (a, b) in shared.debris.iter().zip(separate.debris.iter().step_by(2)) {
        assert!(vertices(&shared, a).eq(vertices(&separate, b)));
    }
}

#[test]
fn live_peer_translation_keeps_fresh_draws_and_rejects_heat_or_pose_changes() {
    let tank = Craft::decode("KSP7 0 Ba").unwrap();
    let mut f = Flight::formation(&Craft::default(), flight::Site::Orbit).unwrap();
    let mut model = Model::default();
    for x in [-12., 12.] {
        let id = f.add_ship(&tank, flight::Site::Orbit).unwrap();
        f.focus_ship(id).unwrap();
        f.pos = Vec3::new(x, 0., 100.);
        f.focus_ship(id).unwrap();
    }
    model.flight(&f.display_group().instances, false, &f);
    assert_eq!(model.peers.len(), 2);
    let revision = model.revision;
    let retained: Vec<_> = model.peers.iter().map(|d| d.instances().as_ptr()).collect();
    f.focus_ship(2).unwrap();
    f.pos = f.pos + Vec3::X;
    f.vel = f.vel + Vec3::Y;
    f.focus_ship(2).unwrap();
    model.flight(&f.display_group().instances, false, &f);
    assert_eq!(model.revision, revision);
    for (old, d) in retained.into_iter().zip(&model.peers) {
        assert_eq!(old, d.instances().as_ptr(), "rebuilt an unchanged tank");
    }
    let mut fresh = Model::default();
    fresh.flight(&f.display_group().instances, false, &f);
    for scene in [&mut model, &mut fresh] {
        scene.draw_hulls(
            &[],
            f.body,
            Vec3::ZERO,
            |p| p,
            &front_camera(),
            (1600., 1000.),
        );
    }
    assert_eq!(model.draws.len(), 2);
    assert_eq!(model.draws, fresh.draws);
    assert_eq!(model.flex, fresh.flex);
    for (a, b) in model.peers.iter().zip(f.companion_hulls()) {
        assert_eq!(a.sample(), b.sample());
        assert_eq!(a.radius(), b.radius());
        assert_eq!(a.center_of_mass(), b.center_of_mass());
    }
    let mut capsule = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    capsule.launch();
    capsule.set_throttle(0.);
    let mut cold = capsule.passive_image();
    assert!(translate_peer(&mut cold, &capsule));
    assert!(!translate_peer(&mut cold, &f));
    let mut turned = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    turned.orbit_test();
    assert_ne!(cold.basis()[..2], [turned.right(), turned.direction()]);
    assert!(!translate_peer(&mut cold, &turned));
    capsule.pos = Vec3::Y * (flight::EARTH_RADIUS + 65_000.);
    capsule.vel = capsule.body.surface_velocity(capsule.pos) + Vec3::new(3600., -1250., 0.);
    capsule.step(25.);
    assert_ne!(cold.part_heat(0), capsule.part_heat(0));
    assert!(!translate_peer(&mut cold, &capsule));
}

#[test]
#[ignore]
fn retained_hull_workload() {
    time_hulls(false);
}

#[test]
#[ignore]
fn live_hull_workload() {
    time_hulls(true);
}

fn time_hulls(live: bool) {
    let design = Craft::decode("KSP7 0 Ba").unwrap();
    let tank = Flight::formation(&design, flight::Site::Orbit)
        .unwrap()
        .passive_image();
    let mut cam = front_camera();
    println!("hulls,frame,rebuild,draws,vertices,indices,cpu_ns,wall_ns");
    for hulls in [10, 1000] {
        let mut pilot = Flight::formation(&Craft::default(), flight::Site::Orbit).unwrap();
        let mut model = Model::default();
        let mut pieces = vec![tank.clone(); hulls];
        for (i, d) in pieces.iter_mut().enumerate() {
            let direction = if i % 2 == 0 { 1. } else { -1. };
            d.pos = pilot.pos
                + Vec3::new(
                    ((i / 2) % 25) as f64 * 4. - 48.,
                    (i / 50) as f64 * 4. - 38.,
                    100. * direction,
                );
        }
        // Toggle one vehicle every eight frames. Look in the opposite
        // direction halfway between roster changes, without invalidation.
        let mut roster = 0;
        for frame in 0..368 {
            let n = hulls - frame / 8 % 2;
            if live {
                // Position the frozen spacecraft for the camera. Roster
                // editing and flight dynamics are outside the interval.
                if roster > n {
                    pilot.remove_ship(roster).unwrap();
                    roster -= 1;
                }
                while roster < n {
                    let id = pilot.add_ship(&design, flight::Site::Orbit).unwrap();
                    pilot.focus_ship(id).unwrap();
                    pilot.pos = pieces[roster].pos;
                    pilot.focus_ship(id).unwrap();
                    roster += 1;
                }
            }
            cam.forward = Vec3::Z * if frame % 8 < 4 { 1. } else { -1. };
            cam.right = cam.forward.cross(cam.up);
            let instances = &pilot.display_group().instances;
            let rev = model.revision;
            let cpu = thread_ns();
            let wall = Instant::now();
            let debris = if live {
                model.flight(instances, false, &pilot);
                pilot.debris()
            } else {
                model.update(
                    instances,
                    [],
                    Configuration::default(),
                    (&[], &[]),
                    &pieces[..n],
                );
                &pieces[..n]
            };
            model.draw_hulls(debris, pilot.body, pilot.pos, |p| p, &cam, (1600., 1000.));
            let wall_ns = wall.elapsed().as_nanos();
            let cpu_ns = thread_ns() - cpu;
            let rebuild = model.revision != rev;
            assert_eq!(rebuild, frame % 8 == 0);
            let visible = if frame % 8 < 4 { n.div_ceil(2) } else { n / 2 };
            assert_eq!(model.draws.len(), visible);
            println!(
                "{hulls},{frame},{},{visible},{},{},{cpu_ns},{wall_ns}",
                u8::from(rebuild),
                model.mesh.vertices.len(),
                model.mesh.indices.len(),
            );
        }
    }
}
