use super::*;

fn tanks(count: usize, branch: bool, gauge: u8) -> Flight {
    let mut craft = Craft::decode(&format!("KSP7 0 {}", "Ba".repeat(count))).unwrap();
    if branch {
        craft.attach(Part::GR1, 0, 0, 0, 2).unwrap();
    }
    for i in 0..count {
        let mut config = crate::craft::Config {
            fuel: 0,
            oxidizer: 0,
            ..Default::default()
        };
        if gauge != 100 {
            let mut shape = config.tank_shape(Part::Tank).unwrap();
            shape.frame_pct = gauge;
            config.tank = Some(shape);
        }
        craft.set_config(i, config).unwrap();
    }
    let mut f = Flight::try_new(&craft).unwrap();
    f.launch();
    f.set_sas(false);
    f.ground.release();
    f.attitude.momentum = Vec3::ZERO;
    f.pos = Vec3::Y * (EARTH_RADIUS + 665_000.);
    f
}

fn end(ship: &Flight) -> (usize, Vec3) {
    let a = ship.collider(0);
    let slot = (0..a.hull.damage.len())
        .filter(|&i| a.hull.member(i).0 == Part::Tank)
        .min_by(|&i, &j| a.hull.load_center(i).y.total_cmp(&a.hull.load_center(j).y))
        .unwrap();
    let lip = a.hull.load_center(slot) - Vec3::Y * (0.5 * f64::from(Part::Tank.spec().height));
    (slot, a.basis.world(lip - a.props.center))
}

fn totals(pair: &Flight, origin: Vec3) -> (Vec3, Vec3, f64) {
    let mut linear = Vec3::ZERO;
    let mut angular = Vec3::ZERO;
    let mut energy = 0.;
    for i in 0..2 {
        let f = pair.collider(i);
        let p = f.vel * f.props.mass;
        let l = if let Some(ship) = pair.ship(i) {
            ship.angular_momentum()
        } else {
            pair.piece(i).angular_momentum()
        };
        linear = linear + p;
        angular = angular + l + (f.pos - origin).cross(p);
        energy += 0.5 * (p.dot(f.vel) + l.dot(pair.collider(i).spin));
    }
    (linear, angular, energy)
}

#[test]
fn local_yield_opposed() {
    for cast in [true, false] {
        for detached in [false, true] {
            for reverse in [false, true] {
                for (speed, offset, slip) in
                    [(50., 0.5, 0.), (18., 0., 0.), (50., 0.5, 7.), (1., 0.5, 0.)]
                {
                    let mut a = tanks(2, true, 100);
                    let mut b = tanks(1, false, 100);
                    let normal = a.attitude.basis.nose * -1.;
                    let right = a.attitude.basis.right;
                    b.attitude.basis.nose = normal;
                    a.vel = normal * (0.5 * speed) + right * slip;
                    b.vel = normal * (-0.5 * speed);
                    let (x, left) = end(&a);
                    let (y, other) = end(&b);
                    let gap = if cast { 0.04 } else { 0. };
                    b.pos = a.pos + left - other + right * offset + normal * gap;
                    let (mut pair, other, slots, arm_a, arm_b, normal) = if reverse {
                        (
                            b,
                            a,
                            [y, x],
                            other - right * (offset * 0.5),
                            left + right * (offset * 0.5),
                            normal * -1.,
                        )
                    } else {
                        (
                            a,
                            b,
                            [x, y],
                            left + right * (offset * 0.5),
                            other - right * (offset * 0.5),
                            normal,
                        )
                    };
                    if detached {
                        pair.debris.push(debris::release_whole(&other));
                    } else {
                        pair.companions.push(other.into());
                    }
                    let mut before = pair.clone();
                    if cast {
                        pair.time_warp_to(1., 1000.);
                    } else {
                        let mut w = Workspace::default();
                        w.contacts.push(Constraint::new(
                            [0, 1],
                            slots,
                            Touch {
                                time: 0.,
                                normal,
                                arm_a,
                                arm_b,
                                penetration: 0.,
                            },
                        ));
                        w.resolve(&mut pair, 0., false);
                    }
                    let hit = pair.last_collision.unwrap();
                    assert_eq!(hit.parts, [Part::Tank; 2]);
                    if cast {
                        assert!(before.unopposed(pair.time, None).is_none());
                    }
                    let origin = before.pos;
                    let (p, l, e) = totals(&before, origin);
                    let (q, k, after) = totals(&pair, origin);
                    let mut budget = [0, 1].map(|id| {
                        let v = pair.collider(id);
                        let (fold, pending, momentum) = if let Some(ship) = pair.ship(id) {
                            (
                                ship.ground.crush.axial_work(v.hull),
                                ship.pending_work(),
                                ship.angular_momentum(),
                            )
                        } else {
                            let d = pair.piece(id);
                            (d.axial_work(), d.pending_work(), d.angular_momentum())
                        };
                        let old = before.collider(id);
                        let local = old.basis.local(momentum);
                        let spin = 0.5
                            * (v.spin.dot(momentum)
                                - local.dot(old.props.inertia.inverse.apply(local)));
                        [fold, pending, spin]
                    });
                    if reverse {
                        budget.reverse();
                    }
                    let [a, b] = budget;
                    let gap = hit.dissipated + a[2] + b[2] - a[0] - a[1] - b[0] - b[1];
                    eprintln!(
                        "Y {cast} {detached} {reverse} {speed} {offset} {slip} {} {} {} {} {} {} {} {} {} {} {} {}",
                        hit.time,
                        hit.dissipated,
                        a[0],
                        a[1],
                        a[2],
                        b[0],
                        b[1],
                        b[2],
                        gap,
                        (q - p).len(),
                        (k - l).len(),
                        e - after - hit.dissipated
                    );
                    assert!((p - q).len() < 1e-5 && (l - k).len() < 1e-5);
                    assert!((e - after - hit.dissipated).abs() < 1e-4);
                    assert!(gap >= -1e-5 && (detached || gap.abs() < 1e-5));
                    if speed == 1. {
                        assert_eq!([a[0], b[0]], [0.; 2]);
                    }
                }
            }
        }
    }
}

include!("mixed.rs");
