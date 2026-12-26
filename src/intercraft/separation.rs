//! A position correction can move a sliding pair's orbital angular
//! momentum into spin. Preserve their linear velocities and the total
//! rotational energy. No additional contact impulse or structural pulse.
use super::*;

pub(super) const MAX_SHIFT: f64 = 0.1;
const MIN_SHIFT_SQUARED: f64 = 1e-22;

pub(super) fn shift(delta: Vec3) -> Option<Vec3> {
    let d = delta.dot(delta);
    if d <= MIN_SHIFT_SQUARED {
        None
    } else if d > MAX_SHIFT * MAX_SHIFT {
        Some(delta * (MAX_SHIFT / d.sqrt()))
    } else {
        Some(delta)
    }
}

// Split the two rates into a common rotation and equal, opposite
// momenta. The two modes are orthogonal in the kinetic energy metric.
// Fixing the total fixes the new common rotation. Adjust only the
// magnitude of the relative rotation, keeping its original direction.
fn split([a, b]: [Tensor; 2], [u, v]: [Vec3; 2], delta: Vec3) -> Option<[Vec3; 2]> {
    let mut sum = a;
    sum.accumulate(b, 1.);
    let inverse = sum.inverse();
    let change = inverse.apply(delta);
    let relative = u - v;
    let from_b = inverse.apply(a.apply(relative));
    let exchange = b.apply(from_b);
    // Twice the kinetic energy in relative spin and twice the change
    // in common spin energy. Equal rates have no relative reserve.
    let available = exchange.dot(relative);
    let cost = delta.dot((v + from_b) * 2. + change);
    // When both bodies turn together, even a small decrease in common
    // energy can create a large counter-rotation. Bound either direction
    // of transfer by the energy already in the relative mode.
    if available <= 0. || cost.abs() > available {
        return None;
    }
    let ratio = cost / available;
    if !ratio.is_finite() {
        return None;
    }
    // Rationalize sqrt(1 - ratio) - 1 for very small transfers.
    let scale_minus_one = -ratio / (1. + (1. - ratio).sqrt());
    let left = a.apply(change) + exchange * scale_minus_one;
    Some([left, delta - left])
}

pub(super) fn preserve_spin(
    world: &mut Flight,
    contacts: &[Constraint],
    mutual: usize,
    motion: &mut [Motion],
) {
    let Some(h) = world.manifold.handoff else {
        return;
    };
    // Only the two faces leaving pressure contact share this correction.
    // Other simultaneous hits may proceed independently, but any third
    // neighbour, floor or wall constraining these shifts rules it out.
    let ids = h.bodies;
    if h.time != world.time
        || !contacts[..mutual]
            .iter()
            .any(|row| row.ids == ids && row.features == h.features && row.hit.penetration > SLOP)
        || contacts
            .iter()
            .any(|row| row.ids != ids && row.ids.iter().any(|id| ids.contains(id)))
    {
        return;
    }
    let [a2, b2] = ids.map(|id| motion[id].vel.dot(motion[id].vel));
    if a2.min(b2) <= MIN_SHIFT_SQUARED {
        return;
    }
    let [a, b] = ids.map(|id| world.collider(id));
    if a.rest || b.rest || a.body != b.body || a.gear.moving() || b.gear.moving() {
        return;
    }
    // A corner can produce a longer shift than any single normal
    // correction. Cap the pair together so the lighter body cannot
    // hit the limit alone and translate the mass centre.
    let longest = a2.max(b2);
    if longest > MAX_SHIFT * MAX_SHIFT {
        let scale = MAX_SHIFT / longest.sqrt();
        for id in ids {
            motion[id].vel = motion[id].vel * scale;
        }
    }
    let [Some(da), Some(db)] = ids.map(|id| shift(motion[id].vel)) else {
        return;
    };
    // Evaluate the shift that is representable at each actual position.
    // Only the relative speed enters, even in a fast common orbit.
    let reduced = (a.props.mass.recip() + b.props.mass.recip()).recip();
    let actual = ((a.pos + da) - a.pos) - ((b.pos + db) - b.pos);
    let delta = actual.cross(b.vel - a.vel) * reduced;
    if delta == Vec3::ZERO {
        return;
    }
    let inertia = [&a, &b].map(|view| {
        Tensor::symmetric(|r| {
            view.basis
                .world(view.props.inertia.body.apply(view.basis.local(r)))
        })
    });
    let Some(turns) = split(inertia, [a.spin, b.spin], delta) else {
        // No bounded transfer on this relative spin axis preserves
        // the energy at fixed linear velocities.
        return;
    };
    for (id, turn) in ids.into_iter().zip(turns) {
        if let Some(ship) = world.ship_mut(id) {
            ship.attitude.momentum = ship.attitude.momentum + turn;
        } else {
            world.piece_mut(id).add_turn(turn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t04_oblique_spin_transfer_keeps_energy_and_exchanges_sides() {
        let mut a = Tensor::cylinder(Vec3::new(3., 4., 0.) * 0.2, 0.5, 2.);
        a.accumulate(Tensor::shift(Vec3::new(-0.2, 0.1, 0.3)), 0.7);
        let b = Tensor::cylinder(Vec3::new(0., -4., 3.) * 0.2, 1.1, 0.6);
        let u = Vec3::new(2., -0.5, 1.);
        let v = Vec3::new(-1., 2., 0.25);
        let l = a.apply(u);
        let r = b.apply(v);
        let initial = l.dot(u) + r.dot(v);
        for scale in [-0.2, -0.001, 1e-13, 0.001, 0.2] {
            let delta = Vec3::new(0.25, -0.75, 0.3) * scale;
            let [p, q] = split([a, b], [u, v], delta).unwrap();
            let [x, y] = split([b, a], [v, u], delta).unwrap();
            assert!((p + q - delta).len() < 1e-14);
            assert!((x - q).len() + (y - p).len() < 1e-14);
            let after =
                (l + p).dot(a.inverse().apply(l + p)) + (r + q).dot(b.inverse().apply(r + q));
            assert!((initial - after).abs() < 1e-13);
        }
        assert!(split([a, b], [u, u], u).is_none());
        // Releasing stages with almost the same rate should not
        // generate a large counter-rotation as the overlap clears.
        assert!(split([a, b], [u, u * 1.0001], u * -0.001).is_none());
        assert!(split([a, b], [u, v], Vec3::X * 100.).is_none());
    }
}
