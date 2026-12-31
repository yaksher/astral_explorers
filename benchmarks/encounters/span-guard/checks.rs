#[cfg(test)]
mod guard_checks {
    use super::*;
    const T: f64 = 0.005843;

    #[test]
    fn prescribed() {
        // Two flush, unspun caps. Independent penetration D*u² or
        // 16*D*u²*(1-u)², with the latter returning to zero at the end.
        let tank = Craft::decode("KSP7 0 ~FF03a").unwrap();
        let mut f = Flight::try_new(&tank).unwrap();
        f.rendezvous_test(&tank, Approach::Formation).unwrap();
        let mut w = Workspace::default();
        w.reset_proxies(&f);
        for i in 0..2 {
            w.proxy(i, &f, &f, 0.);
        }
        let [x, y] = w.solids.as_mut_slice() else {
            panic!()
        };
        let width = x.path.piece.support(Vec3::X).x - y.path.piece.support(Vec3::X * -1.).x;
        let [a, b] = [f.collider(0), f.collider(1)];
        x.path.center = Vec3::ZERO;
        y.path.center = Vec3::X * width;
        x.path.velocity = Vec3::ZERO;
        x.path.spin = Vec3::ZERO;
        y.path.spin = Vec3::ZERO;
        let mut count = 0;
        for d in [20e-6, 200e-6] {
            for back in [false, true] {
                y.path.velocity = if back { Vec3::ZERO } else { Vec3::X * (-d / T) };
                w.sweeps[1].drift = y.path.velocity * -1.;
                for rev in [false, true] {
                    let (proxies, views, ids, sweeps, n) = if rev {
                        (
                            [&*y, &*x],
                            [&b, &a],
                            [1, 0],
                            [&w.sweeps[1], &w.sweeps[0]],
                            Vec3::X * -1.,
                        )
                    } else {
                        (
                            [&*x, &*y],
                            [&a, &b],
                            [0, 1],
                            [&w.sweeps[0], &w.sweeps[1]],
                            Vec3::X,
                        )
                    };
                    let p = Pair::new(
                        proxies,
                        views,
                        &f,
                        ids,
                        T,
                        sweeps,
                        [
                            Vec3::ZERO,
                            if back { n * (-16. * d / T) } else { Vec3::ZERO },
                        ],
                    );
                    let depth = |u: f64| {
                        if back {
                            16. * d * u * u * (1. - u).powi(2)
                        } else {
                            d * u * u
                        }
                    };
                    for i in 0..=64 {
                        let u = i as f64 / 64.;
                        let [l, r] = p.at(u * T);
                        assert!((l.overlap(r, n) - depth(u)).abs() < 1e-12);
                    }
                    for prior in [false, true] {
                        for u in [0.1, 0.25, 0.8, 1.] {
                            let mut proof = None;
                            let result = p.checked(
                                [T, T * u],
                                || prior.then_some(n),
                                |_| Vec3::ZERO,
                                |_| if back { Vec3::ZERO } else { n * (-2. * d / T) },
                                |q| {
                                    proof = Some(q);
                                    !q.safe
                                },
                            );
                            let q = proof.unwrap();
                            let peak = depth(if back { u.min(0.5) } else { u });
                            assert_eq!(q.route, if prior && !back { "loaded" } else { "slide" });
                            if peak > SLOP {
                                assert!(result.is_err(), "{q:?}");
                            }
                            if !back && peak < SLOP {
                                assert!(result.is_ok(), "{q:?}");
                            }
                            if result.is_ok() {
                                assert_eq!(q.through, u * T);
                            }
                            println!(
                                "d={d} back={back} rev={rev} prior={prior} u={u} peak={peak} {q:?}"
                            );
                            count += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(count, 64);
        // Exercise the section accounting with two distinct hard stops.
        // These static cap shapes isolate the partition from the link motion.
        let ship = Craft::decode(include_str!("../examples/gear-fit.craft")).unwrap();
        let mut gear = Flight::try_new(&ship).unwrap();
        gear.toggle_gear();
        let stop = gear.gear.obstruction_time();
        assert!(stop > T && stop.is_finite());
        let mut p = Pair::new(
            [x, y],
            [&a, &b],
            &f,
            [0, 1],
            T,
            [&w.sweeps[0], &w.sweeps[1]],
            [Vec3::ZERO; 2],
        );
        for (shape, t) in p.shapes.iter_mut().zip([0.25, 0.75]) {
            shape.gear = gear.gear.after(stop - t * T);
        }
        p.checked(
            [T, T],
            || None,
            |_| Vec3::ZERO,
            |_| Vec3::ZERO,
            |q| {
                assert_eq!(q.stops, 2);
                assert!(q.safe);
                assert_eq!(q.through, T);
                false
            },
        )
        .unwrap();
    }

    #[test]
    fn disjoint_arrival() {
        let tank = Craft::decode("KSP7 0 ~FF03a").unwrap();
        let mut f = Flight::try_new(&tank).unwrap();
        f.rendezvous_test(&tank, Approach::Formation).unwrap();
        f.pos.x = 0.;
        f.vel = Vec3::ZERO;
        let n = Vec3::X;
        let width = f.collider(0).reach(n) + f.collider(1).reach(n * -1.);
        for u in [0.25, 0.8] {
            let mut a = f.clone();
            a.debris[0].pos = a.pos + n * (width + T * u);
            a.debris[0].vel = n * -1.;
            for x in [0., width] {
                let mut cap = a.debris[0].clone();
                cap.pos = a.pos + n * x + Vec3::Z * 30.;
                cap.vel = Vec3::ZERO;
                a.debris.push(cap);
            }
            for rev in [true, false] {
                for prior in [true, false] {
                    let mut w = Workspace::default();
                    w.candidates(&a, T);
                    w.pairs.sort_unstable();
                    assert_eq!(w.pairs, vec![[0, 1], [2, 3]]);
                    if rev {
                        w.pairs.reverse();
                    }
                    if prior {
                        w.loaded.push(Loaded {
                            time: a.time,
                            ids: [2, 3],
                            features: [2, 3].map(|i| a.collider(i).contact_feature(0, 0)),
                            normal: n,
                        });
                    }
                    study::begin();
                    let mut span = T;
                    let mut arrived = false;
                    for _ in 0..=8 {
                        let mut b = a.clone();
                        b.time = span;
                        for c in &mut b.debris {
                            c.time = span;
                        }
                        b.debris[0].pos.x -= span;
                        b.debris[2].pos.x -= 200e-6 * (span / T).powi(2);
                        b.debris[2].vel = n * (-400e-6 * span / (T * T));
                        study::trial(&a, span);
                        match w.first_sweep(&a, &b, span, false, false, &mut None) {
                            Err(h) => {
                                assert!(0. < h && h < span);
                                span = h;
                            }
                            Ok(t) => {
                                assert!(
                                    t <= u * T + 1e-8 && 200e-6 * (t / T).powi(2) <= SLOP + 1e-12
                                );
                                if u == 0.25 {
                                    assert!((t - u * T).abs() < 1e-7);
                                }
                                println!(
                                    "prefix u={u} reversed={rev} prior={prior} t={t} rows={}",
                                    w.contacts.len()
                                );
                                arrived = true;
                                break;
                            }
                        }
                    }
                    assert!(arrived);
                }
            }
        }
    }
}
