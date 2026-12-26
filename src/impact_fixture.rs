//! T01a and T05. Analytic impact oracles without gravity, engines or damping.
use super::*;
use crate::encounter::Piece;

const ELASTIC: Material = Material {
    grip: 0.,
    restitution: 1.,
    cushion: 0.,
    max_return: f64::INFINITY,
};

fn mover(inv_mass: f64, speed: f64) -> Motion {
    Motion {
        mode: impulse::Mode::default(),
        vel: Vec3::X * speed,
        spin: Vec3::ZERO,
        inv_mass,
        inv_i: Tensor::default(),
    }
}
fn fixed(piece: Piece, center: Vec3) -> Path {
    Path {
        piece,
        center,
        velocity: Vec3::ZERO,
        spin: Vec3::ZERO,
    }
}

#[test]
fn t01a_fast_impacts_in_translated_frames() {
    let sphere = Piece::sphere(Vec3::ZERO, 0.5);
    let pin = Piece::sphere(Vec3::ZERO, 0.01);
    let slab = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.001, 1., 1.));
    let contact = |a: Path, b: Path| {
        let relative = |_| b.velocity - a.velocity;
        first_contact(
            &UniformSweep::new(&a, &b),
            [0.002; 2],
            false,
            || None,
            relative,
            relative,
        )
    };
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        for shift in [0., 6e5, -6e5, 7e6, -7e6, 1.5e11, -1.5e11] {
            let frame = OrbitalState {
                primary: Body::Earth,
                epoch: crate::epoch::Epoch::ZERO,
                position: axis * shift,
                velocity: Vec3::ZERO,
            };
            let source = OrbitalState {
                velocity: Vec3::X * 7500.,
                ..frame
            };
            let path = |piece, offset, speed| {
                let site = source
                    .relative_site(frame, offset, Vec3::X * speed)
                    .unwrap();
                Path {
                    velocity: site.velocity,
                    ..fixed(piece, site.offset)
                }
            };
            let left = path(sphere, Vec3::X * -10., 10000.);
            let right = |y| path(sphere, Vec3::new(10., y, 0.), -10000.);
            let shot = path(pin, Vec3::X * -10., 20000.);
            let target = path(slab, Vec3::ZERO, 0.);
            for (a, b, time, momentum) in [
                (left, right(0.), 0.00095, 0.),
                (shot, target, 0.00049945, 20000.),
            ] {
                let Cast::Hit(hit) = contact(a, b) else {
                    panic!("missed impact at {time}")
                };
                assert!((hit.time - time).abs() <= 50e-9);
                let delta = b.at(hit.time).center - a.at(hit.time).center;
                assert!((delta + hit.arm_b - hit.arm_a).len() <= 0.001);
                // Elastic equal masses exchange velocities. Compare the
                // outgoing momentum in the original comoving frame.
                let mut bodies = [mover(1., a.velocity.x), mover(1., b.velocity.x)];
                let mut rows = [Constraint::new([0, 1], [0; 2], hit)];
                rows[0].prepare(delta, &bodies, ELASTIC);
                solve(&mut rows, &mut bodies, 16, &mut Vec::new());
                let [va, vb] = bodies.map(|m| m.vel - source.velocity);
                assert!((vb - va - Vec3::X * 20000.).len() < 1e-6);
                assert!((va + vb - Vec3::X * momentum).len() < 1e-6);
                let [mut a, mut b] = [a, b].map(|path| path.at(hit.time));
                a.velocity = bodies[0].vel;
                b.velocity = bodies[1].vel;
                assert!(matches!(contact(a, b), Cast::Clear));
            }
            // A geometric tangent has no closing speed or impulse. A 10 µm
            // miss would round onto the tangent if flattened at 150 Gm.
            let Cast::Hit(tangent) = encounter::sweep(left, right(1.), 0.002) else {
                panic!("lost tangent")
            };
            assert!((tangent.time - 0.001).abs() <= 50e-9);
            assert!(matches!(contact(left, right(1.)), Cast::Clear));
            assert!(matches!(
                encounter::sweep(left, right(1.00001), 0.002),
                Cast::Clear
            ));
        }
    }
}

#[test]
fn a_slow_sweep_can_cross_a_thin_plate_between_clear_endpoints() {
    let plate = fixed(
        Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.001, 1., 1.)),
        Vec3::ZERO,
    );
    for gap in [0.00005, 0.002] {
        let mut pin = fixed(Piece::sphere(Vec3::ZERO, 0.001), Vec3::X * (-0.002 - gap));
        pin.velocity = Vec3::X * 0.5;
        assert!(matches!(
            encounter::sweep(pin.at(CONTROL_DT), plate, 0.),
            Cast::Clear
        ));
        let velocity = |_| pin.velocity;
        let mut pair = UniformSweep::new(&plate, &pin);
        pair.start();
        let Cast::Hit(hit) =
            first_contact(&pair, [CONTROL_DT; 2], true, || None, velocity, velocity)
        else {
            panic!("lost a thin plate at {gap} m")
        };
        assert!((hit.time - gap / 0.5).abs() < 1e-7);
        assert!(hit.normal.x < -0.9999);
        let Cast::Hit(accelerating) = first_contact(
            &pair,
            [CONTROL_DT; 2],
            true,
            || None,
            |_| Vec3::ZERO,
            velocity,
        ) else {
            panic!("missed initial acceleration into the plate")
        };
        assert_eq!(accelerating.time, hit.time);
    }
}

#[test]
fn t05_a_rotating_graze_uses_the_actual_velocity_before_dropping_a_hit() {
    let plate = fixed(
        Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.001, 1., 1.)),
        Vec3::ZERO,
    );
    // A short chord with a spinning offset grazes a face within a
    // micrometre at both ends. The chord itself approaches the plate.
    let dt = 0.0001;
    let (s, c) = (-0.001_f64).sin_cos();
    let mut pin = fixed(
        Piece::sphere(Vec3::new(c, s, 0.), 0.001),
        Vec3::X * (-0.002 - c - 5.2e-8),
    );
    pin.spin = Vec3::Z * 20.;
    let physical = |h: Touch| pin.spin.cross(h.arm_b);
    let mut pair = UniformSweep::new(&plate, &pin);
    pair.start();
    let Cast::Hit(hit) = first_contact(&pair, [dt; 2], true, || None, physical, physical) else {
        panic!("missed a closing tip");
    };
    assert!(hit.time > 0. && hit.time < dt / 16.);
    // For an accelerating assembly the initial surface velocity may
    // actually be opening. There is no impulse to apply in this case.
    let opening = |h: Touch| physical(h) - Vec3::X * 0.021;
    assert!(matches!(
        first_contact(&pair, [dt; 2], true, || None, opening, physical),
        Cast::Clear
    ));
}

#[test]
fn t05_grazing_support_follows_a_rail_and_changes_faces_at_its_corner() {
    let plate = fixed(
        Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.001, 1., 1.)),
        Vec3::ZERO,
    );
    let pin = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.001, 0.001, 0.001));
    for (y, speed, normal) in [(0., 4., Vec3::X * -1.), (1.0009, 0., Vec3::Y)] {
        let mut p = fixed(pin, Vec3::new(-0.00202, y, 0.));
        p.velocity = Vec3::new(0.02, speed, 0.);
        let v = |_| p.velocity;
        let mut pair = UniformSweep::new(&plate, &p);
        pair.start();
        let Cast::Hit(hit) = first_contact(&pair, [CONTROL_DT; 2], speed == 0., || None, v, v)
        else {
            panic!("lost a shallow sliding contact")
        };
        assert_eq!(hit.time, CONTROL_DT);
        assert!(hit.normal.dot(normal) > 0.999);
        assert!(hit.penetration > 0. && hit.penetration < 0.0005);
    }
}

#[test]
fn t05_two_impacts_in_one_step_keep_the_remaining_time() {
    let walls = [-0.01, 1.01].map(|x| {
        fixed(
            Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.01, 1., 1.)),
            Vec3::X * x,
        )
    });
    let mut schedules = vec![
        vec![0.2],
        (1..=12)
            .map(|i| (f64::from(i) * CONTROL_DT).min(0.2))
            .collect(),
    ];
    for offset in [-0.5e-6, 0., 0.5e-6] {
        schedules.push(vec![
            0.011,
            0.069 + offset,
            0.103,
            0.159 + offset,
            0.181,
            0.2,
        ]);
    }
    for schedule in schedules {
        let mut body = fixed(Piece::sphere(Vec3::ZERO, 0.05), Vec3::X * 0.26);
        let mut motion = [mover(1., 10.), mover(0., 0.)];
        let mut accounts = Vec::new();
        let mut t = 0.;
        let mut events = 0;
        for &end in &schedule {
            while t < end {
                body.velocity = motion[0].vel;
                let mut first = None;
                for w in walls {
                    match encounter::sweep(body, w, end - t) {
                        Cast::Clear => (),
                        Cast::Unresolved(_) => panic!("unresolved plane"),
                        Cast::Hit(h) if body.velocity.dot(h.normal) > 0. => {
                            assert!(first.is_none());
                            first = Some((h, w));
                        }
                        Cast::Hit(_) => (),
                    }
                }
                let dt = first.map_or(end - t, |v| v.0.time);
                body.center = body.center + body.velocity * dt;
                if let Some((hit, wall)) = first {
                    t += dt;
                    assert!(
                        events < 2,
                        "extra impact at {t:.9} s, schedule {schedule:?}"
                    );
                    let (time, impulse) = [(0.069, 20.), (0.159, -20.)][events];
                    let mut rows = [Constraint::new([0, 1], [0, 0], hit)];
                    rows[0].prepare(wall.center - body.center, &motion, ELASTIC);
                    solve(&mut rows, &mut motion, 16, &mut accounts);
                    assert!((t - time).abs() < 1e-6);
                    assert!((rows[0].impulse().x - impulse).abs() < 1e-8);
                    assert!(rows[0].loss < 1e-9);
                    events += 1;
                } else {
                    t = end;
                }
            }
        }
        assert_eq!(events, 2, "schedule {schedule:?}");
        assert!((body.center.x - 0.46).abs() < 1e-4 && (motion[0].vel.x - 10.).abs() < 1e-9);
    }
}

#[test]
fn t05_cart_patch_order() {
    for cached in [[0., 0.], [0.75, 0.1], [1.2, 0.1]] {
        for reverse in [false, true] {
            let mut motion = [mover(0.5, 1.), mover(0.5, 0.)];
            let mut rows = [centered(0, 1), centered(0, 1)];
            for ((c, y), push) in rows.iter_mut().zip([-0.25, 0.25]).zip(cached) {
                c.hit.arm_a.y = y;
                c.hit.arm_b.y = y;
                c.prepare(Vec3::X, &motion, HARDWARE);
                c.push = push;
            }
            if reverse {
                rows.reverse();
            }
            for c in &rows {
                c.apply(&mut motion, c.impulse());
            }
            solve(&mut rows, &mut motion, 16, &mut Vec::new());
            let label = format!("cached={cached:?}, reverse={reverse}");
            for m in motion {
                assert!((m.vel - Vec3::X * 0.5).len() < 1e-12, "{label}");
            }
            let momentum = (motion[0].vel + motion[1].vel) * 2.;
            assert!((momentum - Vec3::X * 2.).len() < 1e-12, "{label}");
            assert!(
                (rows.iter().map(|r| r.push).sum::<f64>() - 1.).abs() < 1e-12,
                "{label}"
            );
            assert!(
                (rows.iter().map(|r| r.loss).sum::<f64>() - 0.5).abs() < 1e-12,
                "{label}"
            );
        }
    }
}

#[test]
fn t05_off_center_friction_preserves_pair_momentum() {
    let centers = [Vec3::new(-1.25, 0.35, -0.2), Vec3::new(0.75, -0.4, 0.6)];
    let masses: [f64; 2] = [2., 5.];
    let inertia = [
        Tensor::symmetric(|v| Vec3::new(3. * v.x, 2. * v.y, 4. * v.z)),
        Tensor::symmetric(|v| Vec3::new(6. * v.x + v.y, v.x + 4. * v.y, 5. * v.z)),
    ];
    let inverse = [
        Tensor::symmetric(|v| Vec3::new(v.x / 3., v.y / 2., v.z / 4.)),
        Tensor::symmetric(|v| Vec3::new((4. * v.x - v.y) / 23., (6. * v.y - v.x) / 23., v.z / 5.)),
    ];
    let points = [Vec3::new(-0.1, 0.1, -0.25), Vec3::new(-0.1, 0.8, 0.7)];
    let kicks = [Vec3::new(1.2, 0.2, -0.15), Vec3::new(1.7, -0.27, 0.1)];
    let spin = Vec3::new(0.2, -0.3, 0.1);
    let drift = Vec3::new(2., -3., 1.);
    let common_velocity = |p| drift + spin.cross(p);
    // Construct a sticking solution with two admissible impulses, then
    // subtract their known momentum transfers to generate the incoming state.
    let incoming: [Motion; 2] = std::array::from_fn(|i| {
        let direction = [-1., 1.][i];
        let angular_impulse =
            (points[0] - centers[i]).cross(kicks[0]) + (points[1] - centers[i]).cross(kicks[1]);
        Motion {
            vel: common_velocity(centers[i]) - (kicks[0] + kicks[1]) * (direction / masses[i]),
            spin: spin - inverse[i].apply(angular_impulse) * direction,
            inv_mass: masses[i].recip(),
            inv_i: inverse[i],
            ..Motion::default()
        }
    });
    let origin = Vec3::new(-5., 3., 7.);
    let momentum = |bodies: &[Motion; 2]| {
        let [pa, pb] = std::array::from_fn(|i| bodies[i].vel * masses[i]);
        let angular = (centers[0] - origin).cross(pa)
            + (centers[1] - origin).cross(pb)
            + inertia[0].apply(bodies[0].spin)
            + inertia[1].apply(bodies[1].spin);
        (pa + pb, angular)
    };
    let (linear_before, angular_before) = momentum(&incoming);
    let material = Material {
        grip: 0.6,
        restitution: 0.,
        ..ELASTIC
    };
    for (ids, normal) in [([0, 1], Vec3::X), ([1, 0], Vec3::X * -1.)] {
        let [a, b] = ids;
        for reverse in [false, true] {
            let mut bodies = incoming;
            // Offset the raw witnesses to exercise recovery of one common
            // point. Applying friction at separate witnesses adds a torque.
            let skew = Vec3::new(0.004, -0.002, 0.003);
            let mut rows = points.map(|point| {
                let mut c = Constraint::new(
                    ids,
                    [0; 2],
                    Touch {
                        time: 0.,
                        normal,
                        arm_a: point - centers[a] + skew,
                        arm_b: point - centers[b] - skew,
                        penetration: 0.008,
                    },
                );
                c.prepare(centers[b] - centers[a], &bodies, material);
                c
            });
            if reverse {
                rows.reverse();
            }
            solve(&mut rows, &mut bodies, 128, &mut Vec::new());
            let label = format!("ids={ids:?}, reverse={reverse}");
            let (linear_after, angular_after) = momentum(&bodies);
            assert!((linear_after - linear_before).len() < 1e-11, "{label}");
            assert!((angular_after - angular_before).len() < 1e-10, "{label}");
            for (center, body) in centers.into_iter().zip(bodies) {
                assert!((body.vel - common_velocity(center)).len() < 1e-8, "{label}");
                assert!((body.spin - spin).len() < 1e-8, "{label}");
            }
            assert!(rows.iter().all(|c| c.push > 1.), "{label}");
            assert!(
                rows.iter().map(|c| c.slide.len()).sum::<f64>() > 0.1,
                "{label}"
            );
        }
    }
}

fn centered(a: usize, b: usize) -> Constraint {
    Constraint::new(
        [a, b],
        [0; 2],
        Touch {
            time: 0.,
            normal: Vec3::X,
            arm_a: Vec3::X * 0.5,
            arm_b: Vec3::X * (-0.5),
            penetration: 0.,
        },
    )
}

#[test]
fn shared_vibration_can_drive_two_contacts_only_once() {
    // Two equal masses each move at 1 m/s in opposing directions.
    // The left one meets a stationary wall through two coincident rows.
    // Also strike the wall while translating fast enough to exhaust
    // the stored vibration, and with a tip moving away from the wall.
    for (speed, tip, expected_impulse, factor) in
        [(0., -1., 1., 0.5), (-3., -1., 6., 0.), (-3., 1., 4., 1.)]
    {
        let mut motion = [mover(0., 0.), mover(0.5, speed)];
        motion[1].mode = impulse::Mode::new(1.);
        let mut rows = [centered(0, 1), centered(0, 1)];
        for c in &mut rows {
            c.axes[1] = motion[1].mode.axis(Vec3::X * tip);
            c.prepare(
                Vec3::X,
                &motion,
                Material {
                    restitution: 0.,
                    ..ELASTIC
                },
            );
        }
        // Deliberately seed above the damping limit. Projection must
        // recover the same solution after withdrawing this impulse.
        rows[0].push = 9.;
        rows[0].apply(&mut motion, Vec3::X * 9.);
        solve(&mut rows, &mut motion, 16, &mut Vec::new());
        let push = rows.iter().map(|r| r.push).sum::<f64>();
        let transferred = rows.iter().map(|r| r.loss).sum::<f64>();
        assert!((push - expected_impulse).abs() < 1e-12);
        assert!((motion[1].mode.factor() - factor).abs() < 1e-12);
        assert!(rows[0].relative(&motion).len() < 1e-12);
        let after = motion[1].vel.dot(motion[1].vel) + factor * factor;
        assert!((after + transferred - speed * speed - 1.).abs() < 1e-12);
    }
}

#[test]
fn t05_two_carts_share_one_half_joule_across_the_whole_patch() {
    let mut motion = [mover(0.5, 1.), mover(0.5, 0.)];
    let mut rows = [centered(0, 1), centered(0, 1)];
    for (c, y) in rows.iter_mut().zip([-0.25, 0.25]) {
        c.hit.arm_a.y = y;
        c.hit.arm_b.y = y;
        c.prepare(Vec3::X, &motion, HARDWARE);
        c.push = 0.5;
    }
    for c in &rows {
        c.apply(&mut motion, c.impulse());
    }
    solve(&mut rows, &mut motion, 16, &mut Vec::new());
    assert_eq!(motion[0].vel, Vec3::X * 0.5);
    assert_eq!(motion[1].vel, motion[0].vel);
    assert_eq!(rows[0].push + rows[1].push, 1.);
    assert_eq!(rows[0].loss + rows[1].loss, 0.5);

    // A second, unrelated three-cart collision returns 0.5 J through
    // the initially separating contact. The other row absorbs 7.5 J.
    // Charging the positive terms in isolation would count 8 J overall.
    let mut motion = [
        mover(0.5, 1.),
        mover(0.5, 0.),
        mover(1., 5.),
        mover(1., 0.),
        mover(1., 1.),
    ];
    let mut rows = [centered(2, 3), centered(0, 1), centered(3, 4)];
    for c in &mut rows {
        c.prepare(
            Vec3::X,
            &motion,
            Material {
                restitution: 0.,
                ..HARDWARE
            },
        );
    }
    solve(&mut rows, &mut motion, 48, &mut Vec::new());
    assert!((rows[0].loss - 7.).abs() < 1e-8);
    assert_eq!(rows[1].loss, 0.5);
    assert_eq!(rows[2].loss, 0.);
}

#[test]
fn t05_opposite_walls_share_only_unavoidable_overlap() {
    // A loose part inside four walls of one assembly, 6.7 mm too
    // wide along X and 3.6 mm along Y. A duplicate witness on the
    // shallower Y wall must not move the part away from the midpoint.
    let wall = |normal: Vec3, depth: f64| {
        let mut c = centered(0, 1);
        c.hit.normal = normal;
        c.hit.penetration = depth;
        c.rebound = (depth - SLOP).max(0.);
        c.normal_mass = 1. / 1.25;
        c
    };
    let mut rows = [
        wall(Vec3::X, 0.0067),
        wall(Vec3::X * (-1.), 0.),
        wall(Vec3::Y, 0.00355),
        wall(Vec3::Y * (-1.), 0.00005),
        wall(Vec3::Y * (-1.), 0.),
    ];
    for _ in 0..2 {
        let mut bodies = [mover(1., 0.), mover(0.25, 0.)];
        center_wedges(&mut rows);
        iterate::<true>(&mut rows, &mut bodies, 12, &mut Vec::new());
        let [a, b] = bodies.map(|m| m.vel);
        assert!((b - a - Vec3::new(0.00335, 0.00175, 0.)).len() < 1e-12);
        assert!((a + b * 4.).len() < 1e-12);
        rows.reverse();
        for c in &mut rows {
            c.rebound = (c.hit.penetration - SLOP).max(0.);
            c.push = 0.;
        }
    }
    // A tapered opening still has a free direction. Leave its
    // constraints unchanged, even with the same penetration depths.
    let mut taper = [
        wall(Vec3::X, 0.0067),
        wall(Vec3::new(-1., 0.01, 0.).normalized(), 0.),
    ];
    center_wedges(&mut taper);
    assert_eq!(taper[0].rebound, 0.0067 - SLOP);
    assert_eq!(taper[1].rebound, 0.);
}

#[test]
fn t05_residual_compression_respects_clearance_and_spent_restitution() {
    // Stop the coupled solve after one pass. The second impulse then
    // drives the spacer back into the first support. Its original
    // elastic kick is already spent, so the correction may only stop it.
    for gap in [0., 0.00004] {
        let mut bodies = [mover(0., 0.), mover(1., -0.1), mover(0.1, -1.)];
        bodies[2].vel.y = 0.3;
        let mut rows = [centered(0, 1), centered(1, 2)];
        rows[0].hit.penetration = -gap;
        rows[0].prepare(Vec3::X, &bodies, ELASTIC);
        rows[1].prepare(Vec3::X, &bodies, HARDWARE);
        let bound = rows[0].rebound.min(0.);
        solve(&mut rows, &mut bodies, 1, &mut Vec::new());
        assert!(
            (bodies[1].vel.x - bound).abs() <= 1e-4,
            "gap {gap} {} target {bound}",
            bodies[1].vel.x
        );
        assert!((bodies[2].vel.x - bodies[1].vel.x).abs() <= 1e-4);
        assert!(rows[1].slide.len() > 0. && rows[1].slide.len() <= rows[1].push * HARDWARE.grip);
        let energy = bodies[1..]
            .iter()
            .map(|m| 0.5 * m.vel.dot(m.vel) / m.inv_mass)
            .sum::<f64>();
        let loss = rows.iter().map(|c| c.loss).sum::<f64>();
        assert!((energy + loss - 5.455).abs() < 1e-10);
    }
}

#[test]
fn t05_pressure_reaches_the_back_of_a_long_stack() {
    // One moving column against a wall. Only its front face is closing.
    // Each correction reveals one more contact carrying the same load.
    let mut bodies = [mover(1., -0.2); 17];
    bodies[0] = mover(0., 0.);
    // A separate pair is already within the scalar solver's tolerance.
    bodies[15] = mover(1., 0.);
    bodies[16] = mover(1., -0.00008);
    let mut rows: [Constraint; 15] = std::array::from_fn(|i| {
        let a = if i < 14 { i } else { 15 };
        let mut c = centered(a, a + 1);
        c.prepare(Vec3::X, &bodies, HARDWARE);
        c
    });
    assert!(contact_block::resolve(&mut rows, &mut bodies));
    for (i, c) in rows[..14].iter().enumerate() {
        let load = 0.2 * (14 - i) as f64;
        assert!((c.push - load).abs() < 1e-10);
        assert!(bodies[i + 1].vel.len() < 1e-10);
    }
    assert_eq!(rows[14].push, 0.);
    assert_eq!(bodies[16].vel.x, -0.00008);
}

#[test]
fn t05_pressure_can_move_to_another_face_after_the_early_check() {
    // Alternating light spacers and heavy loads against a fixed wall.
    // Residual approach falls to 22.64 mm/s after 16 scalar passes but
    // would rise to 32.28 mm/s by pass 128 as pressure moves left.
    let mut bodies = [
        mover(0., 0.),
        mover(1., -0.04),
        mover(0.01, -0.02),
        mover(10., -0.02),
        mover(0.0001, -0.04),
    ];
    let mut rows: [Constraint; 4] = std::array::from_fn(|i| centered(i, i + 1));
    for c in &mut rows {
        c.prepare(Vec3::X, &bodies, HARDWARE);
    }
    solve(&mut rows, &mut bodies, 0, &mut Vec::new());
    assert!(bodies.iter().all(|m| m.vel.len() < 1e-7));
    assert!(rows.iter().all(|c| c.push > 0.));
}

#[test]
fn t05_light_spacer_stays_centered_then_leaves_a_released_support() {
    // A trapped spacer with a vibration on the right support. Test a
    // fixed floor and a free support. With inclined normal rows, static
    // friction can still carry the impulse along the line of centers.
    for (left, slope) in [(0., 0.), (0.0001, 0.), (0., 0.2), (0.0001, 0.2)] {
        let mut bodies = [mover(left, 0.), mover(1., 0.), mover(0.0001, -1.5)];
        bodies[2].mode = impulse::Mode::new(0.5);
        let mut rows = [centered(1, 2), centered(0, 1)];
        bodies[1].inv_i = Tensor::symmetric(|x| x * 4.);
        rows[0].hit.normal = Vec3::new(1., slope, 0.).normalized();
        rows[1].hit.normal = Vec3::new(1., -slope, 0.).normalized();
        rows[0].axes[1] = Vec3::X * -1.;
        for c in &mut rows {
            c.prepare(
                Vec3::X,
                &bodies,
                Material {
                    restitution: 0.,
                    ..HARDWARE
                },
            );
        }
        solve(&mut rows, &mut bodies, 48, &mut Vec::new());
        let expected = if left == 0. { 0. } else { -15000. / 20001. };
        let limit = if slope == 0. { 1e-7 } else { 1e-4 };
        for m in bodies {
            assert!((m.vel - Vec3::X * expected).len() < limit && m.spin.len() < limit);
        }
        assert!(rows.iter().all(|c| c.slide.len() <= c.grip * c.push + 1e-8));
        assert_eq!(bodies[2].mode.factor(), 0.);
        let loss: f64 = rows.iter().map(|c| c.loss).sum();
        assert!((loss + 0.5 * 20001. * expected.powi(2) - 11250.5).abs() < 1e-4);
    }
    for mass in [1., 100., 10_000.] {
        for reverse in [false, true] {
            let mut bodies = [mover(1. / mass, 0.), mover(1., 0.), mover(1. / mass, 0.)];
            let mut x = [0_f64; 3];
            let mut accounts = Vec::new();
            let mut energy = 0.;
            let mut rms = 0.;
            for _ in 0..300 {
                // Two supports exert 10 N each on a 1 kg slider. Apply
                // the external load, constrain velocities, then drift.
                let kick = 10. * CONTROL_DT / mass;
                bodies[0].vel.x += kick;
                bodies[2].vel.x -= kick;
                let mut rows = [centered(0, 1), centered(1, 2)];
                if reverse {
                    rows.reverse();
                }
                for c in &mut rows {
                    c.prepare(Vec3::X, &bodies, HARDWARE);
                }
                solve(&mut rows, &mut bodies, 16, &mut accounts);
                for (pos, b) in x.iter_mut().zip(bodies) {
                    *pos += b.vel.x * CONTROL_DT;
                    energy += 0.5 * b.vel.dot(b.vel) / b.inv_mass;
                }
                rms += bodies[1].vel.x.powi(2);
            }
            let phase = x.iter().map(|x| x.abs()).fold(0., f64::max);
            let speed = (rms / 300.).sqrt();
            eprintln!(
                "mass {mass}: max displacement {phase:.3e} m, RMS {speed:.3e} m/s, residual {energy:.3e} J"
            );
            assert!(phase < 0.0002 && speed < 0.001 && energy < 1e-6);
            // Remove the right support. An impulse can only push, never
            // hold the slider on the released surface.
            bodies[0].vel.x += 1. / mass;
            bodies[2].vel.x = 2.;
            let mut rows = [centered(0, 1), centered(1, 2)];
            if reverse {
                rows.reverse();
            }
            for c in &mut rows {
                c.prepare(Vec3::X, &bodies, HARDWARE);
            }
            let (a, b) = rows.split_at_mut(1);
            a[0].oppose(&mut b[0], 1, &mut bodies);
            assert_eq!(rows[usize::from(!reverse)].push, 0.);
            solve(&mut rows, &mut bodies, 16, &mut accounts);
            assert!((bodies[1].vel.x - 1. / (mass + 1.)).abs() < 1e-8);
            assert_eq!(bodies[2].vel.x, 2.);
        }
    }
}

#[test]
fn t05_split_rails_preserve_clearance_and_report_the_yaw_limit() {
    let mut slider = fixed(
        Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.05, 0.03, 0.10)),
        Vec3::Z * (-0.5),
    );
    slider.velocity = Vec3::Z * 0.2;
    for gap in [0.002, 0.005, 0.010, 0.020] {
        for side in [-1., 1.] {
            for segments in [1, 10] {
                let length = 1. / segments as f64;
                let half = Vec3::new(0.01, 0.05, length * 0.5);
                for i in 0..segments {
                    let p = Vec3::new(side * (0.06 + gap), 0., -0.5 + (i as f64 + 0.5) * length);
                    let rail = fixed(Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, half), p);
                    assert!(matches!(encounter::sweep(slider, rail, 5.), Cast::Clear));
                }
            }
            let rail = fixed(
                Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.01, 0.05, 0.5)),
                Vec3::X * (side * (0.06 + gap)),
            );
            let turning = Path {
                center: Vec3::ZERO,
                velocity: Vec3::ZERO,
                spin: Vec3::Y,
                ..slider
            };
            let angle = ((0.05 + gap) / 0.05_f64.hypot(0.1)).asin() - 0.5_f64.atan();
            let Cast::Hit(hit) = encounter::sweep(turning, rail, 0.3) else {
                panic!("missed yaw limit at {gap} m")
            };
            assert!((hit.time - angle).abs() < 1e-6, "{gap} {hit:?} {angle}");
            assert!(hit.normal.x * side > 0.9999);
            for yaw in [0., angle * 0.5] {
                let width = 0.05 * yaw.cos() + 0.1 * yaw.sin();
                for origin in [Vec3::ZERO, Vec3::X * MOON_ORBIT] {
                    let moving = Path {
                        piece: turning.piece.transform(|v| v.rotated(Vec3::Y, yaw)),
                        center: origin,
                        velocity: Vec3::X * (side * 0.2),
                        spin: Vec3::ZERO,
                    };
                    let wall = Path {
                        center: origin + rail.center,
                        ..rail
                    };
                    // Subtract represented centres before comparing a millimetre gap.
                    let expected = ((wall.center - moving.center).x.abs() - 0.01 - width) / 0.2;
                    for (a, b, dir) in [(moving, wall, side), (wall, moving, -side)] {
                        let Cast::Hit(hit) = encounter::sweep(a, b, 0.2) else {
                            panic!("missed rail")
                        };
                        assert!((hit.time - expected).abs() < 1e-7 && hit.normal.x * dir > 0.9999);
                        assert!(
                            (hit.arm_a
                                + (a.center - b.center)
                                + (a.velocity - b.velocity) * hit.time
                                - hit.arm_b)
                                .len()
                                < 1e-8
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn t05_slider_supports_an_offset_load_and_glides_across_plate_seams() {
    for segments in [1, 10] {
        let sliding = segments > 1;
        let surface = Material {
            grip: if sliding { 0. } else { 0.45 },
            ..HARDWARE
        };
        let mut sled = fixed(
            Piece::cuboid(
                Vec3::ZERO,
                Vec3::X.rotated(Vec3::Y, 0.21),
                Vec3::Y,
                Vec3::new(0.05, 0.03, 0.10),
            ),
            Vec3::Y * 0.02999 - Vec3::Z * 0.5,
        );
        let start = sled.center;
        let mut bodies = [mover(1., 0.), mover(0., 0.)];
        bodies[0].inv_i.diag = Vec3::new(12. / 0.0436, 12. / 0.05, 12. / 0.0136);
        if sliding {
            bodies[0].vel.z = 0.2;
        }
        let length = 1.4 / segments as f64;
        let mut rows = Vec::new();
        let mut accounts = Vec::new();
        let mut rms = 0.;
        let mut angle = 0.;
        let mut peak = 0f64;
        let mut history = History::default();
        let f = Flight::try_new(&Craft::default()).unwrap();
        let frames = [0, 1].map(|_| manifold::Frame::new(&f.collider(0)));
        let mut warm = 0;
        for k in 1..=300 {
            bodies[0].vel.y -= 9.81 * CONTROL_DT;
            if !sliding {
                bodies[0].vel.x += 1.96 * CONTROL_DT;
            }
            rows.clear();
            for i in 0..segments {
                let plate = fixed(
                    Piece::cuboid(
                        Vec3::ZERO,
                        Vec3::X,
                        Vec3::Y,
                        Vec3::new(0.25, 0.01, length * 0.5),
                    ),
                    Vec3::new(0., -0.01, (i as f64 + 0.5) * length - 0.7),
                );
                let Cast::Hit(hit) = encounter::sweep(sled, plate, 0.) else {
                    continue;
                };
                for witness in encounter::patch(sled, plate, hit) {
                    peak = peak.max(witness.penetration);
                    let mut row = Constraint::new([0, 1], [0, i], witness);
                    row.prepare(plate.center - sled.center, &bodies, surface);
                    rows.push(row);
                }
            }
            assert!(rows.len() >= 3);
            let time = f64::from(k) * CONTROL_DT;
            warm += usize::from(history.seed(&mut rows, &frames, &mut bodies, time, CONTROL_DT));
            solve(&mut rows, &mut bodies, 16, &mut accounts);
            history.store(&rows, &frames, &bodies, time, CONTROL_DT);
            let v = bodies[0].vel;
            rms += if sliding { v.y * v.y } else { v.dot(v) };
            sled.center = sled.center + v * CONTROL_DT;
            let spin = bodies[0].spin;
            let theta = spin.len() * CONTROL_DT;
            if theta > 1e-15 {
                let axis = spin.normalized();
                sled.piece = sled.piece.transform(|v| v.rotated(axis, theta));
                angle += theta;
            }
        }
        let drift = (sled.center - start - if sliding { Vec3::Z } else { Vec3::ZERO }).len();
        let rms = (rms / 300.).sqrt();
        eprintln!(
            "plates {segments}: {warm} warm starts, drift {drift:.3e} m, penetration {peak:.3e} m, RMS {rms:.3e} m/s, angle {angle:.3e} rad"
        );
        assert!(drift < 0.0002 && peak < 0.0002 && rms < 0.001 && angle < 0.002);
        if !sliding {
            assert!(warm > 270);
            // Raise the tangent acceleration above the 0.45 static
            // coefficient. Reusing the same footprint cannot pin it.
            bodies[0].vel = Vec3::new(6., -9.81, 0.) * CONTROL_DT;
            for row in &mut rows {
                let mut fresh = Constraint::new(row.ids, row.slots, row.hit);
                fresh.prepare(row.hit.arm_a - row.hit.arm_b, &bodies, surface);
                *row = fresh;
            }
            let time = 301. * CONTROL_DT;
            assert!(!history.seed(&mut rows, &frames, &mut bodies, time, 0.5 * CONTROL_DT));
            rows[0].features[0] = super::ContactFeature::new(0, 0, true, None);
            assert!(!history.seed(&mut rows, &frames, &mut bodies, time, CONTROL_DT));
            rows[0].features[0] = super::ContactFeature::default();
            assert!(history.seed(&mut rows, &frames, &mut bodies, time, CONTROL_DT));
            solve(&mut rows, &mut bodies, 48, &mut accounts);
            assert!((bodies[0].vel.x - (6. - 0.45 * 9.81) * CONTROL_DT).abs() < 1e-5);
        } else {
            assert_eq!(warm, 0);
        }
    }
}
