//! Test the submitted triangle grid independently of the cockpit, deck and trees.
use super::*;
use astral_explorers::{craft::Craft, flight::Flight};

const EARTH: Body = Body::Earth;

// Match the native diagonal and include triangles crossing the near plane.
// Barycentric weights in ray-relative coordinates give linear view depth.
fn depth(vertices: &[Vertex], ray: [f64; 2]) -> f64 {
    let mut nearest = f64::INFINITY;
    for grid in vertices.chunks_exact(COUNT) {
        if grid.iter().all(|v| f64::from(v.view[2]) > nearest)
            || grid.iter().all(|v| v.view[2] < 0.1)
        {
            continue;
        }
        let coords: [_; COUNT] = std::array::from_fn(|i| {
            let [x, y, z] = grid[i].view.map(f64::from);
            [x - ray[0] * z, y - ray[1] * z, z]
        });
        if (0..2).any(|j| coords.iter().all(|p| p[j] > 0.) || coords.iter().all(|p| p[j] < 0.)) {
            continue;
        }
        for y in 0..N {
            for x in 0..N {
                let i = y * ROW + x;
                for [j, k] in [[i + 1, i + ROW + 1], [i + ROW + 1, i + ROW]] {
                    let [a, b, c] = [coords[i], coords[j], coords[k]];
                    let cross = |a: [f64; 3], b: [f64; 3]| a[0] * b[1] - a[1] * b[0];
                    let weights = [cross(b, c), cross(c, a), cross(a, b)];
                    let total: f64 = weights.iter().sum();
                    if total != 0. && weights.iter().all(|w| w / total >= 0.) {
                        let z = (weights[0] * a[2] + weights[1] * b[2] + weights[2] * c[2]) / total;
                        if z >= 0.1 {
                            nearest = nearest.min(z);
                        }
                    }
                }
            }
        }
    }
    nearest
}

fn chase(terrain: &Terrain, x: f64, z: f64, range: f64, angle: f64) -> (Vec3, View) {
    let up = Vec3::new(x, EARTH.radius(), z).normalized();
    let tangent = up.clockwise().normalized();
    let mut view = super::tests::view();
    let (s, c) = 0.2_f64.sin_cos();
    let forward = tangent * c - up * s;
    let right = forward.cross(up).normalized();
    view.axes = [right, right.cross(forward), forward];
    view.angle = angle.to_radians();
    let n = (up * EARTH.radius() - tangent * (range * c)).normalized();
    let eye = n * (EARTH.radius() + terrain.height(EARTH, n, 0.) + 0.6 + range * s);
    (eye, view)
}

fn draw(mesh: &mut Landscape, terrain: &Terrain, (eye, view): (Vec3, View), budget: Option<usize>) {
    let mut eyes = [Vec3::Z * 1e14; BODIES];
    eyes[0] = eye;
    mesh.begin();
    mesh.stream.remaining = budget;
    mesh.draw_system(terrain, eyes, &view);
}

fn ray_errors(live: &Landscape, reference: &Landscape) -> (usize, usize, f64) {
    let mut hits = 0;
    let mut missed = 0;
    let mut max = 0_f64;
    for y in [-0.32, -0.23, -0.11, -0.04, 0.06] {
        for x in [-0.54, -0.35, -0.18, 0., 0.18, 0.35, 0.54] {
            let ray = [x, y];
            let target = depth(&reference.vertices, ray);
            if target <= 40. {
                hits += 1;
                let actual = depth(&live.vertices, ray);
                if actual.is_infinite() {
                    missed += 1;
                } else {
                    max = max.max((actual - target).abs());
                }
            }
        }
    }
    (hits, missed, max)
}

fn dry_crater() -> Terrain {
    let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
    let mut dry = craft.config(1).unwrap();
    dry.fuel = 0;
    dry.oxidizer = 0;
    craft.set_config(1, dry).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.launch();
    f.set_autopilot(false);
    f.set_throttle(0.);
    f.pos = Vec3::new(90., EARTH.radius(), -120.).normalized() * (f.pos.len() + 0.001);
    f.vel = EARTH.surface_velocity(f.pos) - Vec3::Y * 160.;
    f.step(0.01);
    let (_, center, _, _) = f.terrain().damage_regions().next().unwrap();
    let floor = f.terrain().sample(EARTH, center.normalized(), 0.);
    assert!(floor.height < 0. && floor.material > 0.);
    f.terrain().clone()
}

#[test]
fn near_earth_first_frame() {
    let base = Terrain::default();
    let crater = dry_crater();
    for angle in [1.2, 0.35] {
        for (site, x, z, terrain) in [
            ("stand", 391., -581., &base),
            ("pad", 0., 0., &base),
            ("patch", -3., -581., &base),
            ("patch", 9., -581., &base),
            ("face", EARTH.radius() - 3., -581., &base),
            ("face", EARTH.radius() + 3., -581., &base),
            ("crater", 90., -120., &crater),
        ] {
            let pose = chase(terrain, x, z, 12., angle);
            let mut live = Landscape::default();
            let mut reference = Landscape::default();
            draw(&mut live, terrain, pose, Some(FLIGHT_GRIDS));
            draw(&mut reference, terrain, pose, None);
            let (hits, missed, max) = ray_errors(&live, &reference);
            println!(
                "{site} x={x} {angle}° live {} grids {} patches scalar {} hits {hits} missed {missed} max {max:.4} center {:.4} -> {:.4}",
                live.cache[0].len(),
                live.vertices.len() / COUNT,
                reference.cache[0].len(),
                depth(&live.vertices, [0., -0.23]),
                depth(&reference.vertices, [0., -0.23])
            );

            assert_eq!(live.generated, FLIGHT_GRIDS);
            assert_eq!(hits, 35);
            assert_eq!(missed, 0);
            assert!(max < 0.15, "{site} {angle}° {max}");
            let seams = check_near_seams(&live);
            assert!(seams > 0);
            println!("  seams {seams}");
            if site == "crater" {
                // Grazing the near lip is more sensitive than looking
                // straight down into the bowl.
                let ray = [-0.121875, -0.065625];
                let lip = (depth(&live.vertices, ray) - depth(&reference.vertices, ray)).abs();
                println!("  lip error {lip}");
                assert!(lip < 0.15);
                let scar = live
                    .vertices
                    .iter()
                    .filter(|p| p.cover as u8 > 25)
                    .collect::<Vec<_>>();
                assert!(!scar.is_empty() && scar.iter().all(|p| p.material > 0.));
            }
            let mut frames = 1;
            while live.complete.is_none() && frames < 100 {
                let before = live.generated;
                draw(&mut live, terrain, pose, Some(FLIGHT_GRIDS));
                assert!(live.generated - before <= FLIGHT_GRIDS);
                frames += 1;
            }
            assert!(live.complete.is_some());
            assert!(live.vertices == reference.vertices);
            assert_eq!(live.trees.models, reference.trees.models);
            assert_eq!(live.trees.sprites, reference.trees.sprites);
            let grids = live.cache[0].len();
            let directions = live.cache[0]
                .values()
                .filter(|p| p.directions.get().is_some())
                .count();
            println!(
                "  frames {frames} grids {grids} directions {directions} points {} vertex capacity {}",
                grids * size_of::<[Point; COUNT]>(),
                live.vertices.capacity() * size_of::<Vertex>()
            );
        }
    }
}

#[test]
fn split_ridge_first_frame_covers_the_edited_bank() {
    // Same hillside as the contact sweep. Look straight down so all 35
    // probes hit the bank, including the slope beyond the excavation.
    let across = (Vec3::X - Vec3::Z).normalized();
    let bank = (Vec3::new(5000., EARTH.radius(), 5000.) + across * 680.).normalized();
    let right = bank.clockwise().normalized();
    let mut terrain = Terrain::default();
    assert!(terrain.survey(EARTH, bank, 0.).normal.dot(across) < -0.45);
    for edited in [false, true] {
        if edited {
            terrain.excavate(EARTH, bank, 8., 1.5).unwrap();
        }
        let eye = bank * (EARTH.radius() + terrain.height(EARTH, bank, 0.) + 12.);
        for angle in [1.2_f64, 0.35] {
            let mut view = super::tests::view();
            view.axes = [right, bank.cross(right), bank * -1.];
            view.angle = angle.to_radians();
            let mut live = Landscape::default();
            let mut reference = Landscape::default();
            draw(&mut live, &terrain, (eye, view), Some(FLIGHT_GRIDS));
            draw(&mut reference, &terrain, (eye, view), None);
            let (hits, missed, error) = ray_errors(&live, &reference);
            println!("bank edited={edited} {angle}° hits {hits} missed {missed} max {error:.4}");
            assert_eq!((hits, missed), (35, 0));
            assert!(live.generated <= FLIGHT_GRIDS && error < 0.15);
            assert!(check_near_seams(&live) > 0);
        }
    }
}

#[test]
#[ignore = "export KFRs for offline native replay into GROUND_DIR"]
fn capture_ground() {
    use crate::{
        Game,
        draw::Canvas,
        platform::{Frame, test_input, test_record},
    };
    let dir = std::path::PathBuf::from(std::env::var_os("GROUND_DIR").unwrap());
    let quality = crate::terrain_quality::TerrainQuality::startup().unwrap();
    for (label, terrain, x, z) in [
        ("stand", Terrain::default(), 391., -581.),
        ("impact", dry_crater(), 90., -120.),
    ] {
        for (state, dt) in [("first", 1. / 60.), ("full", 0.)] {
            let mut game = Game::default();
            game.terrain_quality = quality;
            game.launch();
            let mut input = test_input();
            input.width = 1440.;
            input.height = 900.;
            input.dt = dt;
            let mut frame = Frame::default();
            let g = Canvas::scaled(&mut frame, &input, game.ui_scale);
            let m = game.mission();
            m.run.sim.set_terrain(terrain.clone());
            let (eye, view) = chase(&terrain, x, z, 12., 0.35);
            let [right, up, forward] = view.axes;
            let pose = crate::free_cam::Pose {
                body: EARTH,
                eye,
                right,
                up,
                forward,
                center: (g.w / 2., g.h / 2.),
                focal: f64::from(g.w) / 1.2,
            };
            m.free_cam.remember(&g, pose, 12., 0., false);
            m.free_cam.set_enabled(true);
            let mut shot = test_record(&mut game, &input);
            // Exclude the detached camera's overlay and test atlas metrics.
            shot.shapes.clear();
            shot.glyphs.clear();
            println!("{label} {state}: {} patches", shot.terrain.len() / COUNT);
            std::fs::write(
                dir.join(format!("{label}-{state}.kfr")),
                shot.encode().unwrap(),
            )
            .unwrap();
        }
    }
}

#[test]
fn parked_impacts_keep_simulation_and_camera() {
    use crate::{
        Game, Mission,
        platform::{Frame, test_input},
    };
    use astral_explorers::recording::StrikeSpeed::{Mps250, Mps500};
    for (speed, tick) in [(Mps500, 21), (Mps250, 41)] {
        let mut game = Game::default();
        game.enter_flight(Mission::capture_strike(speed, tick));
        let sample = game.mission().run.sim.sample();
        assert!(game.mission().run.sim.collision_count > 0);
        let mut frame = Frame::default();
        game.render(&test_input(), &mut frame);
        assert_eq!(sample, game.mission().run.sim.sample());
        let range = game.mission().camera.distance;
        assert!(range > 200.);
        assert!(!frame.terrain.vertices.is_empty());
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        for vertex in &frame.terrain.vertices {
            vertex.view.map(f32::to_bits).hash(&mut hash);
            vertex.normal.map(f32::to_bits).hash(&mut hash);
            vertex.material.to_bits().hash(&mut hash);
            vertex.biome.hash(&mut hash);
            vertex.cover.hash(&mut hash);
        }
        println!(
            "{speed:?} tick {tick} altitude {} range {range} grids {} patches {} mesh {:x}",
            frame.scene[12],
            frame.terrain.cache[0].len(),
            frame.terrain.vertices.len() / COUNT,
            hash.finish()
        );
    }
}

// Count only interior edges. The visibility pass may discard an entire
// neighbour at the frustum boundary. Ignore zero-length, snapped pairs.
fn check_near_seams(mesh: &Landscape) -> usize {
    let mut edges = HashMap::new();
    for tile in mesh.vertices.chunks_exact(COUNT) {
        let mut add = |i: usize, j: usize| {
            let mut pair = [tile[i].view, tile[j].view].map(|v| v.map(f32::to_bits));
            if pair[0] != pair[1]
                && pair.iter().all(|end| {
                    let [x, y, z] = end.map(f32::from_bits);
                    (0.1..150.).contains(&z) && x.abs() < 0.57 * z && y.abs() < 0.35 * z
                })
            {
                pair.sort();
                *edges.entry(pair).or_insert(0) += 1;
            }
        };
        for i in 0..N {
            add(i, i + 1);
            add(i + N * ROW, i + N * ROW + 1);
            add(i * ROW, (i + 1) * ROW);
            add(i * ROW + N, (i + 1) * ROW + N);
        }
    }
    for (pair, uses) in &edges {
        assert_eq!(
            *uses,
            2,
            "unmatched interior edge {:?}",
            pair.map(|v| v.map(f32::from_bits))
        );
    }
    edges.len()
}

#[test]
fn chase_reversal_and_camera_cuts_use_the_same_allowance() {
    let base = Terrain::default();
    let crater = dry_crater();
    let mut elsewhere = base.clone();
    elsewhere.excavate(EARTH, Vec3::X, 14., 2.).unwrap();
    let mut live = Landscape::default();
    let pose = chase(&base, 391., -581., 12., 1.2);
    draw(&mut live, &base, pose, Some(0));
    assert_eq!(live.generated, 6);
    assert!(live.complete.is_none());
    draw(&mut live, &base, pose, Some(0));
    assert_eq!(live.generated, 6);
    for angle in [1.2, 0.35] {
        for (range, x, z, terrain) in [
            (160., 391., -581., &base),
            (12., 391., -581., &base),
            (160., 391., -581., &base),
            (12., EARTH.radius() + 3., -581., &base),
            (12., 90., -120., &crater),
            (12., 90., -120., &elsewhere),
            (12., 90., -120., &crater),
            (12., 391., -581., &base),
        ] {
            let pose = chase(terrain, x, z, range, angle);
            let before = live.generated;
            draw(&mut live, terrain, pose, Some(FLIGHT_GRIDS));
            let n = live.generated - before;
            assert!(n <= FLIGHT_GRIDS);
            let mut reference = Landscape::default();
            draw(&mut reference, terrain, pose, None);
            let (hits, missed, error) = ray_errors(&live, &reference);
            let seams = check_near_seams(&live);
            assert!(seams > 0);
            let ray = [0., -0.32];
            let near = (depth(&live.vertices, ray) - depth(&reference.vertices, ray)).abs();
            println!(
                "cut {x} {range} m {angle}° grids {n} hits {hits} missed {missed} max {error:.4} forward {near:.4} seams {seams}"
            );
            if range < 160. {
                assert!(hits > 20 && missed == 0 && error < 0.15);
            }
            assert!(near < 1.);
        }
    }
}

#[test]
fn edited_and_tiny_streams_never_borrow_from_a_later_frame() {
    let base = Terrain::default();
    let mut under = base.clone();
    let mut far = base.clone();
    under
        .excavate(EARTH, Vec3::new(391., EARTH.radius(), -581.), 14., 2.)
        .unwrap();
    far.excavate(EARTH, Vec3::X, 14., 2.).unwrap();
    assert_eq!(under.revision(), far.revision());
    let mut mesh = Landscape::default();
    let pose = chase(&base, 391., -581., 12., 1.2);
    draw(&mut mesh, &base, pose, Some(0));
    for i in 0..36 {
        let terrain = if i % 2 == 0 { &under } else { &far };
        let limit = [1, 23, 24, 25, 48, 160][i % 6];
        let before = mesh.generated;
        draw(&mut mesh, terrain, pose, Some(limit));
        assert!(mesh.generated - before <= limit);
    }
    let mut reference = Landscape::default();
    draw(&mut reference, &far, pose, None);
    for _ in 0..20 {
        let before = mesh.generated;
        draw(&mut mesh, &far, pose, Some(FLIGHT_GRIDS));
        assert!(mesh.generated - before <= FLIGHT_GRIDS);
        if mesh.complete.is_some() {
            break;
        }
    }
    assert!(mesh.complete.is_some() && mesh.vertices == reference.vertices);
    let revision = mesh.output_revision();
    let before = mesh.generated;
    draw(&mut mesh, &far, pose, Some(FLIGHT_GRIDS));
    assert_eq!((mesh.output_revision(), mesh.generated), (revision, before));
}
