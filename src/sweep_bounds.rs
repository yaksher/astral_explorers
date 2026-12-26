//! Trim the two shape lists before a large Cartesian product. Keeping a
//! contiguous range preserves contact order and needs no scratch storage.
use super::{Proxy, Vec3, encounter};

#[inline]
pub(super) fn candidates(
    sides @ [a, b]: [&[Proxy]; 2],
    delta: Vec3,
    dt: f64,
    deviation: f64,
) -> [&[Proxy]; 2] {
    // A few direct box tests cost less than visiting both lists twice.
    if a.len().min(b.len()) < 4 || a.len() * b.len() < 512 {
        return sides;
    }
    trim(sides, delta, dt, deviation)
}

fn trim([a, b]: [&[Proxy]; 2], delta: Vec3, dt: f64, deviation: f64) -> [&[Proxy]; 2] {
    // On any one axis, a possible pair must reach across the gap between
    // body origins. Use the axis with the largest separation.
    let axis = if delta.x.abs() >= delta.y.abs().max(delta.z.abs()) {
        0
    } else if delta.y.abs() >= delta.z.abs() {
        1
    } else {
        2
    };
    let component = |v: Vec3| [v.x, v.y, v.z][axis];
    let distance = component(delta);
    let direction = distance.signum();
    let gap = distance.abs() - deviation - encounter::SUPPORT_BAND;
    // Measure both lists in the same translating frame. The sum of
    // their absolute speeds bounds the relative speed in Proxy::overlaps
    // without inflating each shape by the full orbital velocity.
    let reference = component(a[0].path.velocity);
    let reach = |p: &Proxy, sign: f64| {
        let center = component(p.center);
        let speed = (component(p.path.velocity) - reference).abs() + p.rotation_speed;
        let span = component(p.half) + p.sag + speed * dt;
        // Round outward, including cancellation near an end of a long hull.
        let guard = 16. * f64::EPSILON * (center.abs() + span + distance.abs() + deviation);
        sign * center + span + guard
    };
    let limit = |pieces: &[Proxy], sign| {
        pieces
            .iter()
            .map(|p| reach(p, sign))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let left = limit(a, direction);
    let right = limit(b, -direction);
    if left + right < gap {
        return [&[], &[]];
    }
    [
        retained(a, |x| reach(x, direction) + right >= gap),
        retained(b, |y| reach(y, -direction) + left >= gap),
    ]
}

fn retained(pieces: &[Proxy], possible: impl Fn(&Proxy) -> bool) -> &[Proxy] {
    let Some(first) = pieces.iter().position(&possible) else {
        return &[];
    };
    let last = pieces.iter().rposition(possible).unwrap();
    &pieces[first..=last]
}

#[cfg(test)]
mod tests {
    use super::super::{ContactFeature, Path};
    use super::*;

    #[test]
    fn every_potential_box_pair_survives_trimming() {
        let boost = Vec3::new(7_500., -16_000., 32_000.);
        let row = |axis: Vec3| {
            (0..32)
                .map(|slot| {
                    // A nose in the middle of the registration order. Several
                    // other members can reach it by translation or rotation.
                    let center = axis * (4. - (slot as f64 - 16.).abs() * 0.25);
                    let radius = 0.125;
                    Proxy {
                        path: Path {
                            piece: encounter::Piece::sphere(center, radius),
                            center: Vec3::ZERO,
                            velocity: boost + axis * ((slot % 3) as f64 * 5.),
                            spin: Vec3::ZERO,
                        },
                        feature: ContactFeature::new(slot, slot, false, None),
                        slot,
                        swinging: false,
                        vibrating: false,
                        center,
                        radius,
                        half: Vec3::new(radius, radius, radius),
                        sag: (slot % 4) as f64 * 0.03,
                        rotation_speed: (slot % 5) as f64 * 2.,
                    }
                })
                .collect::<Vec<_>>()
        };
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let a = row(axis);
            let b = row(axis * -1.);
            for (left, right, direction) in [(&a, &b, axis), (&b, &a, axis * -1.)] {
                for (dt, extra) in [(0., 0.), (0., 0.25), (0.04, 0.12)] {
                    let d = direction * (8.25 + encounter::SUPPORT_BAND + extra);
                    let [xs, ys] = candidates([left, right], d, dt, extra);
                    assert!(!xs.is_empty() && !ys.is_empty());
                    assert!(xs.len() * ys.len() < 128);
                    for x in left {
                        for y in right {
                            let delta = d + (y.center - x.center);
                            let v = y.path.velocity - x.path.velocity;
                            if x.overlaps(y, delta, v, dt, extra + x.sag + y.sag) {
                                assert!(xs.iter().any(|p| p.slot == x.slot));
                                assert!(ys.iter().any(|p| p.slot == y.slot));
                            }
                        }
                    }
                }
                let clear = candidates([left, right], direction * 10., 0.04, 0.12);
                assert!(clear.iter().all(|s| s.is_empty()));
            }
        }
    }
}
