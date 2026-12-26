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
#[ignore]
fn retained_hull_workload() {
    let pilot = Flight::formation(&Craft::default(), flight::Site::Orbit).unwrap();
    let instances = &pilot.display_group().instances;
    let tank = Flight::formation(&Craft::decode("KSP7 0 Ba").unwrap(), flight::Site::Orbit)
        .unwrap()
        .passive_image();
    let mut cam = front_camera();
    println!("hulls,frame,rebuild,draws,vertices,indices,cpu_ns,wall_ns");
    for hulls in [10, 1000] {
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
        for frame in 0..368 {
            let n = hulls - frame / 8 % 2;
            cam.forward = Vec3::Z * if frame % 8 < 4 { 1. } else { -1. };
            cam.right = cam.forward.cross(cam.up);
            let rev = model.revision;
            let cpu = thread_ns();
            let wall = Instant::now();
            model.update(
                instances,
                [],
                Configuration::default(),
                (&[], &[]),
                &pieces[..n],
            );
            model.draw_hulls(
                &pieces[..n],
                pilot.body,
                pilot.pos,
                |p| p,
                &cam,
                (1600., 1000.),
            );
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
