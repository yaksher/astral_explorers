// Synthetic row tests. Only the feature tags and distribution of
// normal work are under test here. No claim that a sweep finds this rim.
#[test]
fn local_yield_mixed_fin() {
    use contact::Fin::{Control0, Control1};
    for reverse in [false, true] {
        for (speed, flags) in [
            (40., [Control0, Control0]),
            (40., [Control0, Control1]),
            (40., [Control1, Control0]),
            (40., [Control1, Control1]),
            (170., [Control0, Control0]),
            (1., [Control0, Control0]),
        ] {
            let mut a = tanks(2, true, 100);
            let mut craft = Craft::empty();
            craft.insert(Part::TestFinnedEngine, 0).unwrap();
            let mut b = Flight::try_new(&craft).unwrap();
            b.launch();
            b.ground.release();
            b.set_sas(false);
            b.set_throttle(0.);
            b.attitude.momentum = Vec3::ZERO;
            let tip = b.attitude.basis.world(Vec3::new(1., 0., 1.).normalized());
            let right = b.attitude.basis.nose;
            let normal = tip * -1.;
            a.attitude.basis = rotation::Basis {
                nose: normal,
                right,
            };
            let left = normal * a.collider(0).reach(normal);
            let other = tip * b.collider(0).reach(tip);
            b.pos = a.pos + left - other;
            a.vel = normal * (speed * 0.5);
            b.vel = normal * (-speed * 0.5);
            let (mut pair, mate, n, u, v, i) = if reverse {
                (b, a, tip, other, left, 0)
            } else {
                (a, b, normal, left, other, 1)
            };
            pair.companions.push(mate.into());
            let before = pair.clone();
            let mut w = Workspace::default();
            for (sign, fin) in [-1., 1.].into_iter().zip(flags) {
                let shift = right * (sign * 0.1);
                let mut c = Constraint::new(
                    [0, 1],
                    [0, 0],
                    Touch {
                        time: 0.,
                        normal: n,
                        arm_a: u + shift,
                        arm_b: v + shift,
                        penetration: 0.,
                    },
                );
                c.features[i].fin = Some(fin);
                w.contacts.push(c);
            }
            w.resolve(&mut pair, 0., false);
            let hit = pair.last_collision.unwrap();
            let origin = before.pos;
            let (p, l, e) = totals(&before, origin);
            let (q, k, after) = totals(&pair, origin);
            let active = pair.ship(1 - i).unwrap();
            let engine = pair.ship(i).unwrap();
            let capacity = Part::TestFinnedEngine.spec().impact * 0.5;
            let mut offer = 0.;
            for c in &w.contacts {
                if c.features[i].fin != Some(Control0) || speed <= 2. {
                    continue;
                }
                let mobility = [0, 1].map(|id| {
                    let b = before.collider(id);
                    let arm = [c.hit.arm_a, c.hit.arm_b][id];
                    let turn = b.basis.local(arm.cross(n));
                    b.props.mass.recip() + turn.dot(b.props.inertia.inverse.apply(turn))
                });
                let loss = (-c.push * c.mean_for_work(&w.motion).dot(n)).max(0.)
                    * (1. - 4. / (speed * speed));
                offer += loss.min(c.loss) * mobility[i] / (mobility[0] + mobility[1]);
            }
            let spent = offer.min(capacity);
            let depth = engine.part_crush().first().map_or([0; 4], |p| p.fins);
            let paid = hit.dissipated - active.pending_work() - engine.pending_work();
            eprintln!(
                "FIN {reverse} {speed} {flags:?} {offer} {paid} {depth:?} {} {} {}",
                hit.dissipated,
                active.pending_work(),
                engine.pending_work()
            );
            assert!(
                (q - p).len() < 1e-5
                    && (k - l).len() < 1e-5
                    && (e - after - hit.dissipated).abs() < 1e-4
            );
            assert!(active.pending_work() > 0. && engine.pending_work() < 1e-6);
            assert!((paid - spent).abs() < 1e-5);
            assert_eq!(depth, [5 * (spent * 51. / capacity).round() as u8, 0, 0, 0]);
        }
    }
}
