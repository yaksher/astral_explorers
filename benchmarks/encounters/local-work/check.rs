//! Test-only observation of a strike, sampled before and after transfer.
use super::*;

// Give each original hull a unit normal impulse at its own contact point.
// Measure the resulting velocity at the same point before either hull folds.
fn response(a: &View<'_>, r: Vec3, n: Vec3) -> f64 {
    let twist = a.basis.local(r.cross(n));
    let spin = a.basis.world(a.props.inertia.inverse.apply(twist));
    (n * a.props.mass.recip() + spin.cross(r)).dot(n)
}

fn angular(f: &Flight, i: usize) -> Vec3 {
    f.ship(i)
        .map_or_else(|| f.piece(i).angular_momentum(), Flight::angular_momentum)
}

// Sample just this projection. Neither gravity nor the subsequent position
// correction belongs to the impulse and no material time has yet elapsed.
pub(super) fn observe(start: &Flight, end: &Flight, rows: &[Constraint], raw: &[f64]) {
    if !rows.iter().any(|r| r.push > 0.) {
        return;
    }
    let origin = start.pos + Vec3::new(13., 5., -7.);
    let (p, l, e) = totals(start, origin);
    let (q, h, k) = totals(end, origin);
    let gross = raw.iter().sum::<f64>();
    let loss = rows.iter().map(|r| r.loss).sum::<f64>();
    let mut signed = 0.;
    let mut spin = 0.;
    let mut deposited = 0.;
    let mut normal = 0.;
    for i in 0..2 {
        let a = start.collider(i);
        let b = end.collider(i);
        let mass = a.props.mass;
        let before = angular(start, i);
        let after = angular(end, i);
        // Apply the measured final angular momentum to the original
        // tensor to remove only the change in spin due to shortening.
        let fixed = a
            .basis
            .world(a.props.inertia.inverse.apply(a.basis.local(after)));
        let cost = 0.5 * after.dot(b.spin - fixed);
        spin += cost;
        let mut push = Vec3::ZERO;
        let mut torque = Vec3::ZERO;
        let mut axial = 0.;
        for (r, &allowance) in rows.iter().zip(raw) {
            assert_eq!(r.ids, [0, 1]);
            let arm = [r.hit.arm_a, r.hit.arm_b][i];
            let sign = if i == 0 { -1. } else { 1. };
            let n = r.hit.normal * sign;
            let impulse = n * r.push + r.slide * sign;
            push = push + impulse;
            torque = torque + arm.cross(impulse);
            let u = a.vel + a.spin.cross(arm);
            let v = b.vel + fixed.cross(arm);
            signed -= 0.5 * impulse.dot(u + v);
            if i == 0 {
                let other = start.collider(1);
                let last = end.collider(1);
                let omega = other.basis.world(
                    other
                        .props
                        .inertia
                        .inverse
                        .apply(other.basis.local(angular(end, 1))),
                );
                let incoming = u - other.vel - other.spin.cross(r.hit.arm_b);
                let outgoing = v - last.vel - omega.cross(r.hit.arm_b);
                let closing = -n.dot(incoming);
                let work = -0.5 * r.push * n.dot(incoming + outgoing);
                let mobility = [response(&a, arm, n), response(&other, r.hit.arm_b, n * -1.)];
                let cosine = [n.dot(a.basis.nose), -n.dot(other.basis.nose)];
                eprintln!(
                    "UNIT {} {} {} {}",
                    mobility[0], mobility[1], cosine[0], cosine[1]
                );
                if closing > 2. {
                    normal += allowance.min(work.max(0.) * (1. - 4. / closing.powi(2)));
                }
                eprintln!(
                    "ROW {} {} {} {} {} {} {} {}",
                    r.slots[0],
                    r.slots[1],
                    r.push,
                    closing,
                    work,
                    allowance,
                    r.slide.len(),
                    r.hit.penetration
                );
            }
            axial += n.dot(a.basis.nose) * r.push;
        }
        let force_error = ((b.vel - a.vel) * mass - push).len();
        let moment_error = (after - before - torque).len();
        let mut folded = 0.;
        let mut visible = 0.;
        let mut travel = 0.;
        for j in 0..a.hull.damage.len() {
            let id = a.hull.id(j);
            let (paid, spent) = if let Some(ship) = end.ship(i) {
                ship.ground.crush.measured(id)
            } else {
                end.piece(i).measured(id)
            };
            let stroke = b.hull.folds().get(j).map_or(0., |s| s.axial);
            if paid != 0. || spent != 0. || stroke != 0. {
                assert_eq!(a.hull.member(j).0, Part::Tank);
                let spec = Part::Tank.spec();
                let depth = f64::from(spec.crush_depth);
                let limit = (0.75 * f64::from(spec.height) / depth).min(2.5);
                assert!(0. <= spent && spent <= paid && paid <= limit + 1e-12);
                // Integrate the two pressure plateaus over the entire
                // committed stroke, including the still hidden part.
                let area = (paid * depth).min(depth) + ((paid - 1.) * depth).max(0.) / 3.;
                folded += (3. * spec.impact / depth) * area;
                let envelope = f64::from(stroke) / depth;
                assert!(envelope <= spent + 1e-6 && spent - envelope < 1. / 128. + 1e-6);
                travel += paid * depth;
                visible += f64::from(stroke);
            }
        }
        let pending = end
            .ship(i)
            .map_or_else(|| end.piece(i).pending_work(), Flight::pending_work);
        deposited += folded + pending;
        eprintln!(
            "SIDE {i} {mass} {axial} {folded} {pending} {cost} {travel} {visible} {force_error} {moment_error}"
        );
    }
    eprintln!(
        "WORK {} {gross} {normal} {signed} {loss} {spin} {} {} {} {}",
        start.time,
        e - k,
        gross - deposited,
        (q - p).len(),
        (h - l).len()
    );
}

fn run(
    label: &str,
    two: usize,
    reverse: bool,
    released: bool,
    speed: f64,
    slide: f64,
    offset: f64,
) {
    eprintln!("CASE {label} {two} {reverse} {released} {speed} {slide} {offset}");
    let mut long = tanks(two, true, 100);
    let mut single = if label == "rigid" {
        let mut ship = Flight::try_new(&Craft::decode("KSP7 0 Ia").unwrap()).unwrap();
        ship.launch();
        ship.set_sas(false);
        ship.ground.release();
        ship.attitude.momentum = Vec3::ZERO;
        ship
    } else {
        tanks(1, false, 100)
    };
    let n = long.attitude.basis.nose * if label == "top" { 1. } else { -1. };
    let right = long.attitude.basis.right;
    single.attitude.basis.nose = long.attitude.basis.nose * -1.;
    let relative = n * speed + right * slide;
    long.vel = relative * 0.5;
    single.vel = relative * -0.5;
    let (x, left) = end(&long);
    let (y, right_end) = if label == "rigid" {
        (0, n * -single.collider(0).reach(n * -1.))
    } else {
        end(&single)
    };
    let gap = if label == "point" { 0. } else { 0.04 };
    let shift = right * offset;
    let distance = if label == "top" {
        n * (long.collider(0).reach(n) + single.collider(0).reach(n * -1.))
    } else {
        left - right_end
    };
    single.pos = long.pos + distance + shift + n * gap;
    let (mut f, other) = if reverse {
        (single, long)
    } else {
        (long, single)
    };
    if released {
        f.debris.push(debris::release_whole(&other));
    } else {
        f.companions.push(other.into());
    }
    if label == "point" {
        let (a, b, slots, normal) = if reverse {
            (right_end - shift * 0.5, left + shift * 0.5, [y, x], n * -1.)
        } else {
            (left + shift * 0.5, right_end - shift * 0.5, [x, y], n)
        };
        let mut w = Workspace::default();
        w.contacts.push(Constraint::new(
            [0, 1],
            slots,
            Touch {
                time: 0.,
                arm_a: a,
                arm_b: b,
                normal,
                penetration: 0.,
            },
        ));
        w.resolve(&mut f, 0., false);
    } else {
        f.time_warp_to((gap / speed.max(1.) + 0.0001).max(0.001), 1_000.);
    }
    if let Some(hit) = f.last_collision {
        eprintln!(
            "HIT {} {} {} {} {:?} {:?}",
            f.collision_count,
            hit.time,
            hit.closing_speed,
            hit.dissipated,
            hit.parts[0],
            hit.parts[1]
        );
    } else {
        eprintln!("MISS {}", f.time);
    }
}

#[test]
fn singleton_work() {
    let dir = std::path::PathBuf::from(std::env::var_os("LOCAL_WORK").unwrap());
    assert_eq!(dir.to_str().unwrap(), env!("LOCAL_WORK"));
    assert_eq!(
        std::env::current_dir().unwrap().to_str().unwrap(),
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::copy(std::env::current_exe().unwrap(), dir.join("tests")).unwrap();
    let s = Part::Tank.spec();
    eprintln!(
        "SPEC {} {} {} {} {}",
        s.impact,
        f64::from(s.crush_depth),
        f64::from(s.height),
        s.dry,
        f64::from(s.crush_depth / s.height)
    );
    for reverse in [false, true] {
        for label in ["point", "sweep"] {
            for released in [false, true] {
                run(label, 2, reverse, released, 50., 0., 0.5);
            }
        }
        for (label, count, speed, slip, offset) in [
            ("axis", 2, 50., 0., 0.),
            ("mirror", 2, 50., 0., -0.5),
            ("edge", 2, 50., 0., 1.),
            ("glance", 2, 15., 32., 0.5),
            ("skim", 2, 1.5, 20., 0.5),
            ("gentle", 2, 1.5, 0., 0.5),
            ("top", 2, 50., 0., 0.5),
            ("wide", 2, 50., 0., 3.),
            ("back", 2, -50., 0., 0.5),
            ("rupture", 2, 125., 0., 0.5),
            ("full", 2, 260., 0., 0.),
            ("fastedge", 2, 300., 0., 1.),
            ("rigid", 2, 50., 0., 0.5),
            ("fallback", 12, 50., 0., 0.5),
        ] {
            run(label, count, reverse, false, speed, slip, offset);
        }
    }
}
