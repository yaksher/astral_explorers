use astral_explorers::{
    encounter::{
        Piece,
        displacement::{Cell, Flow, Plane, Water},
    },
    flight::Vec3,
};

#[test]
fn tilted_shoreline_preserves_displacement_and_buoyancy_torque() {
    let axis = Vec3::new(1., 2., 3.).normalized();
    for (angle, translation) in [(0., Vec3::ZERO), (0.73, Vec3::new(12., -7., 4.))] {
        let turn = |v: Vec3| v.rotated(axis, angle);
        let point = |v: Vec3| turn(v) + translation;
        let plane = |normal: Vec3, offset: f64| {
            let normal = turn(normal);
            Plane::new(normal, offset + normal.dot(translation))
        };
        // x in [0, 2], y in [-3, 1], z in [-0.5, 0.5].
        // The bed is y = x - 2 and the surface is y = 0.
        let cell = Cell::new(Piece::cuboid(
            point(Vec3::new(1., -1., 0.)),
            turn(Vec3::X),
            turn(Vec3::Y),
            Vec3::new(1., 2., 0.5),
        ))
        .unwrap();
        let bed_normal = Vec3::new(-1., 1., 0.).normalized();
        let sea = plane(Vec3::Y, 0.);
        let bed = plane(bed_normal, -2.0_f64.sqrt());
        let wet = cell.submerged(sea, Some(bed));
        // Triangular prism: volume 2, centroid (2/3, -2/3, 0).
        let centroid = Vec3::new(2. / 3., -2. / 3., 0.);
        assert!((wet.volume - 2.).abs() < 1e-10);
        assert!((wet.center().unwrap() - point(centroid)).len() < 1e-10);

        let center = Vec3::new(0.25, 0., 0.3);
        let load = Water::new(sea, Some(bed), 1000.).load(
            &cell,
            Flow {
                center: point(center),
                velocity: Vec3::ZERO,
                spin: Vec3::ZERO,
            },
            10.,
        );
        let force = Vec3::Y * 20000.;
        let torque = (centroid - center).cross(force);
        assert!((load.force - turn(force)).len() < 1e-8);
        assert!((load.torque - turn(torque)).len() < 1e-8);
        assert!(load.drag_force.len() < 1e-12 && load.drag_torque.len() < 1e-12);
    }
}

#[test]
fn t07_water_shoreline_partition_and_drag_work() {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let p = Vec3::new(0.25, -1.5, 0.5);
    let flow = Flow {
        center: Vec3::new(0.3, -0.2, -0.1),
        velocity: Vec3::new(1.8, -0.7, 0.5),
        spin: Vec3::new(-0.4, 0.3, -0.25),
    };
    let heights = [-2., -1.5, -1., -0.002, 0., 0.002, 1., 1.5, 2.];
    let mut hash = DefaultHasher::new();
    let mut count = 0;
    let mut worst = 0_f64;
    for angle in [
        0.,
        0.42,
        1.2,
        std::f64::consts::FRAC_PI_2,
        2.13,
        std::f64::consts::PI,
    ] {
        let up = Vec3::Y.rotated(Vec3::Z, angle);
        for piece in [
            Piece::cuboid(p, Vec3::Z, up, Vec3::new(1., 1.5, 0.75)),
            Piece::tapered(p, up, 3., 1., 1.),
            Piece::tapered(p, up, 3., 1., 0.3),
            Piece::tapered(p, up, 3., 1., 0.),
            Piece::tapered(p, up, 3., 0., 1.),
        ] {
            let cell = Cell::new(piece).unwrap();
            for slope in [-1., -0.25, -0.0001, 0., 0.0001, 0.25, 1.] {
                let n = Vec3::new(slope, 1., 0.2 * slope).normalized();
                for a in heights {
                    let sea = Plane::new(Vec3::Y, p.y + a);
                    let below = cell.submerged(sea, None);
                    for b in heights {
                        let bed = Plane::new(n, p.dot(n) + b);
                        let wet = cell.submerged(sea, Some(bed));
                        // Below either plane is the same union, whether we
                        // add the exposed wedge to one side or the other.
                        let left = wet + cell.submerged(bed, None);
                        let right = cell.submerged(bed, Some(sea)) + below;
                        let dv = (left.volume - right.volume).abs();
                        let dm = (left.moment - right.moment).len();
                        assert!(dv < 1e-9 && dm < 1e-9, "{angle} {slope} {a} {b}: {dv} {dm}");
                        worst = worst.max(dv).max(dm);

                        let load = Water::new(sea, Some(bed), 1000.).load(&cell, flow, 9.81);
                        let power =
                            load.drag_force.dot(flow.velocity) + load.drag_torque.dot(flow.spin);
                        assert!(power <= 0. && wet.volume <= cell.volume() + 1e-9);
                        let mut observe = |v: f64| {
                            assert!(v.is_finite());
                            v.to_bits().hash(&mut hash);
                        };
                        for x in [
                            wet.volume,
                            load.volume,
                            load.fraction,
                            load.rate(0.001, 0.0004),
                        ] {
                            observe(x);
                        }
                        for v in [
                            wet.moment,
                            load.force,
                            load.torque,
                            load.drag_force,
                            load.drag_torque,
                        ] {
                            for x in [v.x, v.y, v.z] {
                                observe(x);
                            }
                        }
                        count += 1;
                    }
                }
            }
        }
    }
    eprintln!(
        "shoreline cases={count} hash={:016x} largest residual={worst:e}",
        hash.finish()
    );
}
