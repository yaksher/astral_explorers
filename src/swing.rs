//! Continuous contact of accelerating bodies and moving linkages.
//! Carry each hinge in its fitting's frame and rotate the whole
//! assembly. An endpoint-only turn can miss an interior reversal.
use super::*;

/// A rigid coast can turn about more than one axis within a tick.
#[derive(Clone)]
pub(super) enum FreeTurn {
    Symmetric(rotation::FreeSpin),
    Asymmetric {
        extra: [Vec3; 3],
        speed: f64,
        accel: f64,
    },
}

impl FreeTurn {
    pub(super) fn new(
        old: &View<'_>,
        final_spin: Vec3,
        momentum: Vec3,
        spin: Vec3,
        dt: f64,
    ) -> Option<Self> {
        let i = old.props.inertia;
        if let Some(s) = rotation::FreeSpin::new(old.basis, momentum, i) {
            return (s.precession.cross(s.roll) != Vec3::ZERO).then_some(Self::Symmetric(s));
        }
        let x = old.basis;
        let l = x.local(momentum);
        let w = i.inverse.apply(l);
        let rate = l.cross(w);
        if rate == Vec3::ZERO {
            return None;
        }
        let alpha = i.inverse.apply(rate);
        let jerk = i.inverse.apply(rate.cross(w) + l.cross(alpha));

        // Write the rotation vector as t (spin + (1-u) P(u)), u=t/dt.
        // Its first three derivatives at zero follow the same Euler
        // equations as the numerical attitude update.
        let bend = old.spin - spin;
        let a = bend + x.world(alpha) * (0.5 * dt);
        let b = a + x.world(jerk + w.cross(alpha) * 0.5) * (dt * dt / 6.);
        // Convert the final spatial angular velocity to the derivative
        // of the log using the inverse left Jacobian.
        let r = spin * dt;
        let rr = r.dot(r);
        let cross = r.cross(final_spin);
        let last =
            final_spin - cross * 0.5 + r.cross(cross) * (1. / 12. + rr * (1. / 720. + rr / 30240.));
        let c = spin - last - bend - a - b;
        // For k = 0..3, u^(k+1)(1-u) has first derivative bounded
        // by 1 and second derivative bounded by 2(k+1) on [0,1].
        // Sum the bounds once here for every piece on this assembly.
        let (p, q, r, s) = (bend.len(), a.len(), b.len(), c.len());
        Some(Self::Asymmetric {
            extra: [a, b, c],
            speed: p + q + r + s,
            accel: 2. * (p + 2. * q + 3. * r + 4. * s) / dt,
        })
    }
}

struct Shape<'a> {
    proxy: &'a Proxy,
    view: &'a View<'a>,
    sweep: &'a BodySweep,
    gear: Gear,
    inv_dt: f64,
    bend: Vec3,
}

impl<'a> Shape<'a> {
    fn new(
        proxy: &'a Proxy,
        view: &'a View<'a>,
        end: &Flight,
        id: usize,
        dt: f64,
        sweep: &'a BodySweep,
    ) -> Self {
        let gear = if proxy.swinging {
            view.gears
                .at(proxy.slot)
                .through(end.collider(id).gears.at(proxy.slot), dt)
        } else {
            Gear::Missing
        };
        Self {
            proxy,
            view,
            sweep,
            bend: sweep.bend,
            gear,
            inv_dt: if dt > 0. { dt.recip() } else { 0. },
        }
    }

    fn at(&self, t: f64) -> Path {
        let mut path = self.proxy.path;
        if self.proxy.swinging && t > 0. {
            let v = self.view;
            let s = &v.hull.solids()[self.proxy.feature.index()];
            path.piece = placed(
                v.hull.member_piece(s, self.gear.after(t)),
                v.hull.pose(s.slot),
                v.props.center,
                v.basis,
            );
        }
        // A symmetric body rolls before precessing. An asymmetric
        // coast uses the full polynomial. For other motion keep the
        // quadratic correction matching the initial spin.
        match &self.sweep.free {
            Some(FreeTurn::Symmetric(free)) => {
                path.piece = path.piece.rotated(free.roll, t);
                path.spin = free.precession;
            }
            Some(FreeTurn::Asymmetric { extra, .. }) => {
                let [a, b, c] = *extra;
                let u = t * self.inv_dt;
                path.spin = path.spin + (self.bend + (a + (b + c * u) * u) * u) * (1. - u);
            }
            None if self.bend != Vec3::ZERO => {
                path.spin = path.spin + self.bend * (1. - t * self.inv_dt);
            }
            _ => {}
        }
        path.at(t)
    }

    fn bounds(&self, dt: f64) -> (f64, f64) {
        let p = self.proxy;
        let spin = p.path.spin.len();
        let (v, a) = if p.swinging {
            let scale = self.view.hull.linkage(p.slot).scale;
            (gear::LINK_SPEED * scale, gear::LINK_ACCELERATION * scale)
        } else {
            (0., 0.)
        };
        let r = p.center.len() + p.path.piece.bounds().1 + v * dt;
        // For a rotation exp(R(t)), differentiating its exponential
        // bounds the speed by |R'| * r and the acceleration by
        // (|R'|² + |R''|) * r. Add the two mixed terms of a moving link.
        let (speed, acceleration) = match &self.sweep.free {
            // omega(t) = p + exp(p t) r. Its magnitude and the
            // magnitude of its time derivative p cross r are fixed.
            Some(FreeTurn::Symmetric(free)) => {
                (self.view.spin.len(), free.precession.cross(free.roll).len())
            }
            Some(FreeTurn::Asymmetric { speed, accel, .. }) => (spin + speed, *accel),
            None => {
                let bend = self.bend.len();
                (spin + bend, 2. * bend * self.inv_dt)
            }
        };
        (
            speed * r + v,
            (speed * speed + acceleration) * r + 2. * speed * v + a,
        )
    }
}

pub(super) struct Pair<'a> {
    shapes: [Shape<'a>; 2],
    drift: Vec3,
    cubic: Vec3,
    quartic: Vec3,
}

impl<'a> Pair<'a> {
    pub(super) fn new(
        [x, y]: [&'a Proxy; 2],
        [a, b]: [&'a View<'a>; 2],
        end: &Flight,
        [i, j]: [usize; 2],
        dt: f64,
        [u, v]: [&'a BodySweep; 2],
        [cubic, quartic]: [Vec3; 2],
    ) -> Self {
        let mut shapes = [
            Shape::new(x, a, end, i, dt, u),
            Shape::new(y, b, end, j, dt, v),
        ];
        let mut drift = v.drift - u.drift;
        // Keep the per-fitting rates out of the ordinary proxy array.
        // Fetch them only for cast candidates with moving material.
        if x.vibrating || y.vibrating {
            for (shape, (id, sign)) in shapes.iter_mut().zip([(i, -1.), (j, 1.)]) {
                if shape.proxy.vibrating {
                    let (shift, turn) = shape
                        .view
                        .flex_curve(end.collider(id).field, shape.proxy.slot);
                    shape.bend = shape.bend + turn;
                    drift = drift + shift * sign;
                }
            }
        }
        Self {
            shapes,
            drift,
            cubic,
            quartic,
        }
    }

    pub(super) fn at(&self, t: f64) -> [Path; 2] {
        let [a, b] = &self.shapes;
        let [mut x, mut y] = [a.at(t), b.at(t)];
        // Apply the acceleration of the bases before adding any
        // common world motion. Preserve linear fitting travel.
        let d = b.proxy.path.center - a.proxy.path.center;
        let v = b.proxy.path.velocity - a.proxy.path.velocity;
        x.center = Vec3::ZERO;
        // The quartic correction preserves both positions and velocities.
        let u = t * a.inv_dt;
        let correction = self.drift - self.cubic * u + self.quartic * (u * (1. - u));
        y.center = d + (v + correction * (1. - u)) * t;
        [x, y]
    }

    /// No smooth acceleration bound crosses a hard stop. At most
    /// two such instants can occur in a pair of articulated bodies.
    fn section_end(&self, t: f64, mut end: f64) -> f64 {
        for shape in &self.shapes {
            let stop = shape.gear.obstruction_time();
            if stop > t && stop < end {
                end = stop;
            }
        }
        end
    }

    // A positive skin catches a grazing arc just before its turning
    // point. Do not kick a tangent. Certify the complete remaining
    // sweep on the contact plane within 10 nm. Bound the work on
    // nearly parallel surfaces and keep the hit on any uncertainty.
    fn shallow(&self, hit: Touch, end: f64, accel: f64, margin: f64) -> bool {
        let gap = |t: f64| {
            let n = hit.normal;
            let [x, y] = self.at(t);
            let reach = x.piece.support(n) - y.piece.support(n * -1.);
            margin + (y.center - reach).dot(n)
        };
        let mut t = hit.time;
        let mut until = self.section_end(t, end);
        let mut last = gap(until);
        if last <= 0. {
            return false;
        }
        for _ in 0..24 {
            let start = gap(t);
            if start <= 0. {
                return false;
            }
            if let Some(step) = encounter::chord_span(start, last, accel, until - t) {
                // A distant endpoint can make the curvature allowance
                // dwarf a nanometre gap. Try a shorter certified chord
                // while crossing the neighbourhood of a turning point.
                let mut advance = step;
                if step < (until - t) * 0.125 && accel > 0. {
                    let span = (4. * start / accel).sqrt().min((until - t) * 0.25);
                    if span > step * 2. {
                        let probe = gap(t + span);
                        if probe <= 0. {
                            return false;
                        }
                        advance = advance
                            .max(encounter::chord_span(start, probe, accel, span).unwrap_or(span));
                    }
                }
                t += advance;
            } else if until >= end {
                return true;
            } else {
                t = until;
                until = self.section_end(t, end);
                last = gap(until);
                if last <= 0. {
                    return false;
                }
            }
        }
        false
    }

    // A long part peeling away can sweep far across its original
    // tangent plane. Try a turning plane before making every body
    // retry the step. Hard stops invalidate a smooth curvature bound.
    fn rolling_clear(&self, h: Touch, dt: f64, speed: f64, accel: f64, margin: f64) -> bool {
        if self.section_end(0., dt) < dt {
            return false;
        }
        let [a, b] = self.at(0.);
        let mut left = (h.normal, -a.overlap(b, h.normal));
        const ROUNDING: f64 = encounter::TOL * 0.01;
        if left.1 + margin <= ROUNDING {
            return false;
        }
        let [x, y] = self.at(dt);
        let end = x.support_plane(y, h.normal);
        if end.1 <= encounter::TOL || h.normal.dot(end.0) < 0.995 {
            return false;
        }
        // For each pair of material points d, linear interpolation
        // of the normals gives (n·d)'' = n·d'' + 2 n'·d'. The shortest
        // interpolated normal occurs halfway through the interval.
        let clear = |(n, p): (Vec3, f64), (m, q): (Vec3, f64), span: f64| {
            // Keep the same roundoff allowance as the convex cast.
            let depth = margin * (0.5 * (1. + n.dot(m))).sqrt() - ROUNDING;
            let curvature = accel + 2. * (m - n).len() * speed / span;
            p + depth > 0.
                && q + depth > 0.
                && encounter::chord_span(p + depth, q + depth, curvature, span).is_none()
        };
        let mut t = 0.;
        let mut span = dt;
        // Try shorter spans near the start, where there is often
        // little clearance. A sample only supplies a new plane. Each
        // accepted interval needs a bound over the entire span.
        // Proving strict separation from a nanometre gap can need
        // more chords than following an existing load within its slop.
        let probes = if margin == 0. { 24 } else { 7 };
        for _ in 0..probes {
            if clear(left, end, dt - t) {
                return true;
            }
            span = span.min(dt - t) * 0.5;
            if margin == 0. {
                // Size the next probe for two equal gaps. Use the
                // mean turn rate only to choose the sample. The
                // measured normals must still certify the span.
                let rate = (end.0 - left.0).len() / (dt - t);
                let room = left.1 - ROUNDING;
                span = span.min((8. * room / (accel + 2. * rate * speed)).sqrt());
            }
            let [a, b] = self.at(t + span);
            let mid = a.support_plane(b, left.0);
            if mid.1 <= -margin || h.normal.dot(mid.0) < 0.995 {
                return false;
            }
            if clear(left, mid, span) {
                left = mid;
                t += span;
                span *= 4.;
            }
        }
        clear(left, end, dt - t)
    }

    pub(super) fn first(
        &self,
        [dt, until]: [f64; 2],
        prior: impl FnOnce() -> Option<Vec3>,
        initial: impl Fn(Touch) -> Vec3,
        finish: impl Fn(Touch) -> Vec3,
    ) -> Cast {
        let [a, b] = &self.shapes;
        let (av, aa) = a.bounds(dt);
        let (bv, ba) = b.bounds(dt);
        // A motor held back at last contact tries to regain its free
        // rate at the end of this step. Flex can open a small gap in
        // the meantime. Recheck both witnesses before renewing load.
        let under_load = [a, b]
            .iter()
            .any(|s| s.proxy.swinging && s.view.gears.at(s.proxy.slot).under_load());
        let normal = prior();
        let support = |skin| encounter::support(a.proxy.path, b.proxy.path, skin);
        let previous = if under_load || normal.is_some() {
            support(encounter::SUPPORT_BAND)
        } else {
            None
        };
        if let Some((first, _)) = previous
            && (under_load || normal.is_some_and(|n| n.dot(first.normal) > 0.995))
            && initial(first).dot(first.normal) >= -CLOSING
        {
            let [x, y] = self.at(dt);
            if let Some((last, gap)) = encounter::support(x, y, encounter::SUPPORT_BAND)
                && first.normal.dot(last.normal) > 0.995
                && finish(last).dot(last.normal) < 0.
            {
                return if until < dt {
                    Cast::Clear
                } else {
                    Cast::Hit(Touch {
                        time: dt,
                        penetration: -gap,
                        ..last
                    })
                };
            }
        }
        // On [0, 1] the cubic term's first two derivatives in u are
        // bounded by 1 and 4. Both u(1-u) and u²(1-u)² have bounds
        // of 1 and 2 for their first and second derivatives.
        let change = self.cubic.len();
        let speed = self.drift.len() + change + self.quartic.len();
        let accel = aa + ba + 2. * (speed + change) * a.inv_dt;
        let v = b.proxy.path.velocity - a.proxy.path.velocity;
        let mut t = 0.;
        // Resolve grazing precession at 1 mm/s to about 1 µs.
        // Retain the ordinary skin on approximate and driven paths.
        let skin = if a.sweep.free.is_some() || b.sweep.free.is_some() {
            1e-9
        } else {
            encounter::LINK_SKIN
        };
        let h = loop {
            let end = self.section_end(t, until);
            let result = encounter::articulated(v, end - t, av + bv + speed, accel, skin, |dt| {
                let [x, y] = self.at(t + dt);
                ([x.piece, y.piece], y.center)
            });
            match result {
                Cast::Clear if end < until => t = end,
                Cast::Clear => return Cast::Clear,
                Cast::Unresolved(span) => return Cast::Unresolved(t + span),
                Cast::Hit(h) => {
                    break Touch {
                        time: t + h.time,
                        ..h
                    };
                }
            }
        };
        let cast = Cast::Hit(h);
        if h.time > 0. {
            // A turning face just outside the articulated skin can
            // appear to close on the original plane while opening on
            // its own normal. Even without a prior load, try to prove
            // strict separation over the entire interval. Never use
            // the resting allowance for a new contact.
            if h.time < dt / 16.
                && h.penetration <= encounter::GRAZE_GAP
                && normal.is_none_or(|n| n.dot(h.normal) > 0.995)
                && initial(h).dot(h.normal) > 0.
                && let Some((first, gap)) = previous.or_else(|| support(encounter::TOL))
                && (0. ..=encounter::TOL).contains(&gap)
                && first.normal.dot(h.normal) > 0.995
                && initial(first).dot(first.normal) > 0.
                && self.rolling_clear(first, dt, v.len() + av + bv + speed, accel, 0.)
            {
                return Cast::Clear;
            }
            return if h.penetration == 0. && self.shallow(h, dt, accel, 1e-8) {
                Cast::Clear
            } else {
                cast
            };
        }
        let relative = initial(h);
        if relative.dot(h.normal) < -CLOSING {
            return cast;
        }
        let [x, y] = self.at(dt);
        if let Some(last) = slide_end(x, y, h, relative, dt) {
            if until < dt || (finish(last).dot(last.normal) >= -1e-5 && last.penetration <= SLOP) {
                return Cast::Clear;
            }
            return Cast::Hit(Touch { time: dt, ..last });
        }
        // A tip can punch through a thin object and leave it behind.
        // Follow a separating contact only when the penetration
        // remains bounded throughout, even as the normal rotates.
        if self.shallow(h, dt, accel, h.penetration + SLOP)
            || self.rolling_clear(
                h,
                dt,
                v.len() + av + bv + speed,
                accel,
                h.penetration + SLOP,
            )
        {
            Cast::Clear
        } else {
            Cast::Unresolved(0.)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t05_turning_caps_only_clear_when_the_whole_motion_is_shallow() {
        let tank = Craft::decode("KSP7 0 ~FF03a").unwrap();
        let mut f = Flight::try_new(&tank).unwrap();
        f.rendezvous_test(&tank, Approach::Formation).unwrap();
        let mut w = Workspace::default();
        w.reset_proxies(&f);
        for id in [0, 1] {
            w.proxy(id, &f, &f, 0.);
        }
        let [a, b] = w.solids.as_mut_slice() else {
            unreachable!()
        };
        let (x, y) = (&mut a.path, &mut b.path);
        let dt = CONTROL_DT;
        let turn = 0.006;
        let span = x.piece.support(Vec3::X).x - y.piece.support(Vec3::X * -1.).x;
        // Two initially flush reference caps rotate together. The second
        // centre follows the initial tangent. Along the turning normal
        // their gap is span * (cos(theta) + theta sin(theta) - 1).
        x.center = Vec3::ZERO;
        y.center = Vec3::X * span;
        x.spin = Vec3::Z * (turn / dt);
        y.spin = x.spin;
        x.velocity = Vec3::ZERO;
        y.velocity = x.spin.cross(y.center);
        let (av, bv) = (f.collider(0), f.collider(1));
        for speed in [0., -0.02] {
            // Add a brief approach that vanishes again by the end.
            let drift = Vec3::X * speed;
            w.sweeps[1].drift = drift;
            let pair = Pair::new(
                [a, b],
                [&av, &bv],
                &f,
                [0, 1],
                dt,
                [&w.sweeps[0], &w.sweeps[1]],
                [Vec3::ZERO; 2],
            );
            let gap = |t: f64| {
                let angle = turn * t;
                let (s, c) = angle.sin_cos();
                span * (c + angle * s - 1.) + c * speed * dt * t * (1. - t)
            };
            assert!(gap(1.) > SLOP);
            let [p, q] = pair.at(dt);
            assert!(p.overlap(q, Vec3::X) > 0.01);
            let result = pair.first([dt, dt], || None, |_| drift, |_| drift * -1.);
            if speed == 0. {
                assert!(matches!(result, Cast::Clear), "{result:?}");
            } else {
                assert!(gap(0.5) < -SLOP);
                assert!(matches!(result, Cast::Unresolved(_)), "{result:?}");
            }
        }

        // A face just outside the articulated skin must prove a
        // positive gap, even when its approach fits inside SLOP.
        b.path.center.x += 6e-9;
        let (first, _) = encounter::support(a.path, b.path, encounter::TOL).unwrap();
        for speed in [0., -0.003] {
            w.sweeps[1].drift = Vec3::X * speed;
            let pair = Pair::new(
                [a, b],
                [&av, &bv],
                &f,
                [0, 1],
                dt,
                [&w.sweeps[0], &w.sweeps[1]],
                [Vec3::ZERO; 2],
            );
            let [(v1, a1), (v2, a2)] = pair.shapes.each_ref().map(|s| s.bounds(dt));
            let velocity = v1 + v2 + b.path.velocity.len() + speed.abs();
            let accel = a1 + a2 + 2. * speed.abs() / dt;
            assert_eq!(
                pair.rolling_clear(first, dt, velocity, accel, 0.),
                speed == 0.
            );
        }

        // A tilted panel's edge turns past a cylindrical wall. Their
        // common spin and the panel center's tangent motion make the
        // projection on the turning normal available in closed form.
        let dt = CONTROL_DT / 96.;
        let (s, c) = 0.01_f64.sin_cos();
        let dir = Vec3::new(0., 1., -0.036).normalized();
        let x = Vec3::X * c + dir * s;
        let y = dir * c - Vec3::X * s;
        let half = Vec3::new(0.23, 0.06, 0.28);
        for (spin, radius, clearance) in [(4.5, 0.55, 13e-9), (12.5, 0.1, 8e-9)] {
            let d = Vec3::new(radius, -2.27, 0.);
            let edge = Vec3::new(1.325 + clearance, 0.89, 0.);
            b.center = edge + x * half.x - y * half.y + x.cross(y) * 0.012 - d;
            a.path.piece = encounter::Piece::tapered(Vec3::ZERO, Vec3::Y, 3.45, 1.325, 1.325);
            b.path.piece = encounter::Piece::cuboid(b.center, x, y, half);
            a.path.spin = Vec3::Y * spin;
            b.path.spin = a.path.spin;
            b.path.center = d;
            w.sweeps[1].drift = Vec3::ZERO;
            for speed in [1e-6, -0.001] {
                b.path.velocity = b.path.spin.cross(d) + Vec3::X * speed;
                let pair = Pair::new(
                    [a, b],
                    [&av, &bv],
                    &f,
                    [0, 1],
                    dt,
                    [&w.sweeps[0], &w.sweeps[1]],
                    [Vec3::ZERO; 2],
                );
                let gap = |t: f64| {
                    let theta = spin * t;
                    clearance
                        + d.x * (theta.cos() + theta * theta.sin() - 1.)
                        + speed * t * theta.cos()
                };
                assert!(gap(0.) > 0. && gap(dt) > 0.);
                let velocity = |h: Touch| b.path.velocity + b.path.spin.cross(h.arm_b - h.arm_a);
                let cast = pair.first([dt, dt], || None, velocity, velocity);
                if speed > 0. {
                    assert!(matches!(cast, Cast::Clear), "{cast:?}");
                } else {
                    assert!(gap(0.5 * dt) < 0.);
                    assert!(
                        matches!(cast, Cast::Hit(h) if h.time < 0.5 * dt),
                        "{cast:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn independent_gear_sweeps_follow_each_fitting_and_velocity() {
        let craft = Craft::decode("KSP15 0 AaCaBa[1.25:1.25:3:M]Da 2,0,-65,1,0,0,~0303a").unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        for slot in [1, 4] {
            f.command_gear(Some(slot));
            f.step(0.6);
            let before = f.clone();
            f.step(CONTROL_DT);
            let dt = f.time - before.time;
            let mut w = Workspace::default();
            w.reset_proxies(&before);
            w.proxy(0, &before, &f, dt);
            let old = before.collider(0);
            let new = f.collider(0);
            let mut seen = Slots::new();
            for p in &w.solids {
                let solid = &old.hull.solids()[p.feature.index()];
                if !solid.leg() {
                    continue;
                }
                seen.insert(p.slot);
                let moving = p.slot == 1 || slot == 4;
                assert_eq!(p.swinging, moving);
                // The trunnion centre lies exactly on the hinge.
                let witness = p.center + old.basis.world(Vec3::Y) * 0.02;
                assert_eq!(old.drive(p.feature, witness).len() > 0., moving);
                let shape = Shape::new(p, &old, &f, 0, dt, &w.sweeps[0]);
                let cast = shape.at(dt);
                let actual = new.contact_piece(p.feature).unwrap().0;
                for n in [Vec3::X, Vec3::Y, Vec3::Z] {
                    let delta = cast.center - actual.center + cast.piece.support(n)
                        - actual.piece.support(n);
                    assert!(delta.dot(n).abs() < 1e-5, "{delta:?}");
                }
            }
            assert_eq!(seen, (1 << 1) | (1 << 4));
        }
    }

    #[test]
    fn gear_sweep_includes_the_tick_when_the_ram_releases_the_feet() {
        let craft = Craft::decode(include_str!("../examples/reach-gear.craft")).unwrap();
        let mut end = Flight::try_new(&craft).unwrap();
        end.orbit_test();
        end.toggle_gear();
        end.step(3.);
        assert!(end.gear.blocked());
        assert!(end.command_joint(2, Some(100)));
        let mut before = end.clone();
        for _ in 0..180 {
            before.clone_from(&end);
            end.step(CONTROL_DT);
            if end.gear.fraction() > before.gear.fraction() {
                break;
            }
        }
        assert!(before.gear.blocked(), "{:?}", before.gear);
        assert!(end.gear.fraction() > before.gear.fraction());
        let dt = end.time - before.time;
        let mut w = Workspace::default();
        w.reset_proxies(&before);
        w.proxy(0, &before, &end, dt);
        let old = before.collider(0);
        let new = end.collider(0);
        let mut links = 0;
        for p in w.solids.iter().filter(|p| p.swinging) {
            let shape = Shape::new(p, &old, &end, 0, dt, &w.sweeps[0]);
            let cast = shape.at(dt);
            let actual = new.contact_piece(p.feature).unwrap().0;
            for n in [Vec3::X, Vec3::Y, Vec3::Z] {
                let delta =
                    cast.center - actual.center + cast.piece.support(n) - actual.piece.support(n);
                assert!(delta.dot(n).abs() < 1e-5, "{delta:?}");
            }
            links += 1;
        }
        assert_eq!(links, 8);
    }

    #[test]
    fn t02_both_moving_links_stop_at_the_ground_limit() {
        let craft = Craft::decode("KSP7 0 AaBaBaBaBaBaCaDa").unwrap();
        let mut end = Flight::try_new(&craft).unwrap();
        end.launch();
        end.set_throttle(0.);
        end.ground.release();
        end.pos.y += 0.015;
        end.vel = end.body.surface_velocity(end.pos) - Vec3::Y * 0.2;
        end.step(4.);
        end.toggle_gear();
        // Locate the first step on which motor torque runs out.
        let mut before = end.clone();
        for _ in 0..160 {
            before.clone_from(&end);
            end.step(CONTROL_DT);
            if end.gear.stalled() {
                break;
            }
        }
        assert!(end.gear.stalled() && before.gear.moving());
        let dt = end.time - before.time;
        assert!(before.gear.after(dt).pose().depth - end.gear.pose().depth > 0.001);
        let mut w = Workspace::default();
        w.reset_proxies(&before);
        w.proxy(0, &before, &end, dt);
        let old = before.collider(0);
        let new = end.collider(0);
        let mut links = 0;
        for p in w.solids.iter().filter(|p| p.swinging) {
            let s = Shape::new(p, &old, &end, 0, dt, &w.sweeps[0]);
            let cast = s.at(dt);
            let actual = new.contact_piece(p.feature).unwrap().0;
            let down = Vec3::Y * -1.;
            let delta =
                cast.center - actual.center + cast.piece.support(down) - actual.piece.support(down);
            assert!(delta.len() < 1e-5);
            links += 1;
        }
        assert_eq!(links, 8);
    }

    // Split a prescribed relative cubic between two 0.5 m spheres.
    // Velocities are in units of 1/16 m per tick. Initial gaps must be
    // exactly representable at both origins.
    fn check_cubic_spheres(
        [start, chord, finish]: [f64; 3],
        initial: f64,
        middle: f64,
        prefix: f64,
        first: Option<f64>,
    ) {
        let dt = CONTROL_DT;
        let speed = (1. / 16.) / dt;
        let craft = Craft::decode("KSP7 0 ~FF03a").unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.rendezvous_test(&craft, Approach::Formation).unwrap();
        let views = [f.collider(0), f.collider(1)];
        let mut w = Workspace::default();
        w.reset_proxies(&f);
        for (id, fraction) in [(0, -0.5), (1, 0.5)] {
            w.proxy(id, &f, &f, 0.);
            let rate = Vec3::X * (fraction * speed);
            w.sweeps[id].drift = rate * (start - chord);
            w.sweeps[id].burn = rate * (start + finish - 2. * chord);
        }
        for (origin, boost) in [(0., 0.), (2_f64.powi(38), 7500.)] {
            for (id, fraction) in [(0, -0.5), (1, 0.5)] {
                w.solids[id].path = Path {
                    piece: encounter::Piece::sphere(Vec3::ZERO, 0.5),
                    center: Vec3::X
                        * if id == 0 {
                            origin
                        } else {
                            origin + 1. + initial
                        },
                    velocity: Vec3::X * (boost + fraction * speed * chord),
                    spin: Vec3::ZERO,
                };
            }
            for ids in [[0, 1], [1, 0]] {
                let pair = Pair::new(
                    ids.map(|i| &w.solids[i]),
                    ids.map(|i| &views[i]),
                    &f,
                    ids,
                    dt,
                    ids.map(|i| &w.sweeps[i]),
                    [w.sweeps[ids[1]].burn - w.sweeps[ids[0]].burn, Vec3::ZERO],
                );
                let axis = Vec3::X * if ids[0] == 0 { 1. } else { -1. };
                let gap = |t| pair.at(t)[1].center.dot(axis) - 1.;
                assert_eq!(gap(0.), initial);
                assert!(gap(0.) > 0. && gap(dt) > 0.);
                assert!((gap(dt * 0.5) - middle).abs() < 1e-12);
                let cast = |end| {
                    pair.first(
                        [dt, end],
                        || None,
                        |_| axis * (start * speed),
                        |_| axis * (finish * speed),
                    )
                };
                assert!(matches!(cast(dt * prefix), Cast::Clear));
                if let Some(u) = first {
                    for result in [cast(dt), cast(dt * 2. * u)] {
                        let Cast::Hit(hit) = result else {
                            panic!("{result:?}")
                        };
                        assert!((hit.time - u * dt).abs() < 5e-8, "{hit:?}");
                        assert!(gap(hit.time).abs() <= encounter::TOL);
                        assert!(hit.normal.dot(axis) > 0.999999);
                    }
                } else {
                    let result = cast(dt);
                    assert!(matches!(result, Cast::Clear), "{result:?}");
                }
            }
        }
    }

    #[test]
    fn t02_reversal_with_linearly_increasing_acceleration() {
        // g(u) = m + L (u - 1/2)² (1 + u), L = 1/16 m. The chord and
        // the initial-velocity parabola both miss the root at 3/8.
        // The near miss leaves one ULP at 2^38 m.
        for m in [-11. / 8192., 0., 1. / 16384.] {
            check_cubic_spheres(
                [-0.75, 0.25, 2.25],
                1. / 64. + m,
                m,
                0.25,
                (m < 0.).then_some(3. / 8.),
            );
        }
    }

    #[test]
    fn t02_cubic_sweep_with_reversing_acceleration() {
        // g(u) = g0 - L u(1-u)(1-2u), L = 1/16 m. Acceleration changes
        // sign at 1/2. The first root precedes the minimum at (3-√3)/6.
        let rates = [-1., 0., -1.];
        let hit = 21. / 4096.;
        check_cubic_spheres(rates, hit, hit, 1. / 16., Some(1. / 8.));
        // The maximum of u(1-u)(1-2u) is √3/18.
        let miss = 25. / 4096.;
        assert!(miss > 3_f64.sqrt() / (16. * 18.));
        check_cubic_spheres(rates, miss, miss, 1. / 16., None);
    }

    #[test]
    fn t02_thrust_reverses_a_rocket_between_clear_endpoints() {
        let target = Craft::decode("KSP7 0 Ba").unwrap();
        let rocket = Craft::decode("KSP7 0 BaDa").unwrap();
        let mut launch = Flight::try_new(&rocket).unwrap();
        launch
            .rendezvous_test(&target, Approach::Formation)
            .unwrap();
        launch.set_sas(false);
        launch.set_throttle(1.);
        let dt = CONTROL_DT;
        let span = |g: &Flight| g.collider(0).reach(Vec3::X * -1.) + g.collider(1).reach(Vec3::X);
        for running in [false, true] {
            let mut f = launch.clone();
            if running {
                // Start the second case with the nozzle already under load.
                f.step_to(dt);
            }
            let a = Part::Engine.spec().thrust / f.mass();
            let peak = a * dt * dt * 0.125;
            let contact = span(&f);
            for depth in [0.0002, if running { 0. } else { 0.00005 }, -0.0002] {
                // At ignition the nozzle withdraws by about 72 micrometres.
                // The second approach is clear despite a possible early hit.
                let offset = f.pos - Vec3::X * (contact + peak - depth) - f.debris[0].pos;
                f.debris[0].displace(offset);
                f.debris[0].vel = f.vel + Vec3::X * (0.5 * dt * a);
                let mut w = Workspace::default();
                let end = f.time + dt;
                let trial = w.trial(&f, end, None);
                let gap = |g: &Flight| (g.pos - g.debris[0].pos).x - span(g);
                assert!(gap(&f) > 0. && gap(&trial) > 0.);
                let hit = depth > 0.0001;
                let mid = gap(&w.trial(&f, f.time + 0.5 * dt, None));
                assert_eq!(mid < 0., hit);
                if running && hit {
                    w.candidates(&f, dt);
                    let t = w.first(&f, &trial, dt, false).unwrap();
                    let expected = 0.5 * dt - (2. * depth / a).sqrt();
                    assert!((t - expected).abs() < 1e-6);
                }
                let mut reference = None::<f64>;
                for count in [1, 2, 8, 32] {
                    let mut g = f.clone();
                    for i in 1..=count {
                        let t = f.time + dt * f64::from(i) / f64::from(count);
                        g.step_to(t);
                        assert!(g.time == t && !g.encounters.limited);
                    }
                    let kick = (trial.debris[0].vel - g.debris[0].vel).x;
                    assert!(
                        if hit { kick > 0.03 } else { kick.abs() < 1e-6 },
                        "running={running} depth={depth} n={count} kick={kick}"
                    );
                    assert!((kick - *reference.get_or_insert(kick)).abs() < 1e-6);
                }
            }
        }
    }

    fn off_center_thrust_reversal(fraction: f64, depth: f64) {
        let target = Craft::decode("KSP7 0 ~FF03a").unwrap();
        let rocket = Craft::decode("KSP7 0 BaDa").unwrap();
        let mut launch = Flight::try_new(&rocket).unwrap();
        launch
            .rendezvous_test(&target, Approach::Formation)
            .unwrap();
        launch.set_sas(false);
        launch.set_throttle(1.);
        let dt = CONTROL_DT;
        launch.step_to(dt);
        let span = |g: &Flight| g.collider(0).reach(Vec3::X * -1.) + g.collider(1).reach(Vec3::X);
        let a = Part::Engine.spec().thrust / launch.mass();
        let closest = fraction * dt;
        let mut f = launch.clone();
        let gap0 = 0.5 * a * closest * closest - depth;
        let offset = f.pos - Vec3::X * (span(&f) + gap0) - f.debris[0].pos;
        f.debris[0].displace(offset);
        f.debris[0].vel = f.vel + Vec3::X * (a * closest);
        let end = f.time + dt;
        let mut w = Workspace::default();
        let trial = w.trial(&f, end, None);
        let gap = |g: &Flight| (g.pos - g.debris[0].pos).x - span(g);
        assert!(
            gap(&f) > 0. && gap(&trial) > 0.,
            "fraction={fraction} depth={depth}"
        );
        w.candidates(&f, dt);
        let first = w.first(&f, &trial, dt, false);
        if depth > 0. {
            let expected = closest - (2. * depth / a).sqrt();
            let actual = first.expect("missed off-center hit");
            assert!(
                (actual - expected).abs() < 1e-6,
                "fraction={fraction} expected={expected} actual={actual}"
            );
        } else {
            assert!(
                first == Ok(dt) && w.contacts.is_empty(),
                "near miss became contact: {first:?}, fraction={fraction}"
            );
        }
        let mut reference = None::<f64>;
        let mut response_mismatches = Vec::new();
        for count in [1, 2, 8, 32] {
            let mut g = f.clone();
            let mut arrival = None;
            for i in 1..=count {
                let t = f.time + dt * f64::from(i) / f64::from(count);
                if arrival.is_none() {
                    let span = t - g.time;
                    let shadow = w.trial(&g, t, None);
                    w.candidates(&g, span);
                    let hit = w.first(&g, &shadow, span, false).unwrap();
                    if !w.contacts.is_empty() {
                        arrival = Some(g.time - f.time + hit);
                    }
                }
                g.step_to(t);
                assert!(g.time == t && !g.encounters.limited);
            }
            if depth > 0. {
                let expected = closest - (2. * depth / a).sqrt();
                let at = arrival.expect("first hit missing under subdivided schedule");
                assert!(
                    (at - expected).abs() < 1e-6,
                    "fraction={fraction} n={count} expected={expected} actual={at}"
                );
            } else {
                assert_eq!(arrival, None);
            }
            let kick = (trial.debris[0].vel - g.debris[0].vel).x;
            assert!(
                if depth > 0. {
                    kick > 0.01
                } else {
                    kick.abs() < 1e-6
                },
                "fraction={fraction} depth={depth} n={count} kick={kick}"
            );
            let expected_kick = *reference.get_or_insert(kick);
            if !kick.is_finite()
                || !expected_kick.is_finite()
                || (kick - expected_kick).abs() >= 1e-6
            {
                response_mismatches.push((count, kick, expected_kick));
            }
        }
        assert!(
            response_mismatches.is_empty(),
            "fraction={fraction} depth={depth}: (steps, kick, one-step kick) {response_mismatches:?}"
        );
    }

    #[test]
    fn t02_off_center_quarter_hit() {
        off_center_thrust_reversal(0.25, 0.00004);
    }

    #[test]
    fn t02_off_center_quarter_miss() {
        off_center_thrust_reversal(0.25, -0.00004);
    }

    #[test]
    fn t02_off_center_three_quarter_hit() {
        off_center_thrust_reversal(0.75, 0.00004);
    }

    #[test]
    fn t02_off_center_three_quarter_miss() {
        off_center_thrust_reversal(0.75, -0.00004);
    }

    // A 1.325 m tank cap spans the 0.625 m rocket even as it tips.
    // For these axial passes, projection onto X gives a signed gap
    // without consulting the swept pairs or the impulse solver.
    fn nozzle_gap(f: &Flight) -> f64 {
        (f.pos - f.debris[0].pos).x
            - f.collider(0).reach(Vec3::X * -1.)
            - f.collider(1).reach(Vec3::X)
    }

    fn slewing_rocket(fraction: f64, depth: f64, release: bool) -> Flight {
        let target = Craft::decode("KSP7 0 ~FF03a").unwrap();
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 BaDa").unwrap()).unwrap();
        f.rendezvous_test(&target, Approach::Formation).unwrap();
        f.set_sas(false);
        f.set_throttle(1.);
        if release {
            f.steer(1., 0., 0.);
        }
        f.step_to(CONTROL_DT); // settle the initial load
        f.steer(if release { 0. } else { 1. }, 0., 0.);
        let closest = fraction * CONTROL_DT;
        let a = Part::Engine.spec().thrust / f.mass();
        let span = f.collider(0).reach(Vec3::X * -1.) + f.collider(1).reach(Vec3::X);
        let distance = span + (0.5 * a * closest * closest - depth);
        let offset = f.pos - Vec3::X * distance - f.debris[0].pos;
        f.debris[0].displace(offset);
        f.debris[0].vel = f.vel + Vec3::X * (a * closest);
        assert!(nozzle_gap(&f) > 0.);
        f
    }

    fn nozzle_reference(start: &Flight, count: u32) -> (Option<f64>, f64, f64) {
        let mut f = start.clone();
        let mut low = nozzle_gap(&f);
        let mut gap = low;
        let mut first = None;
        for i in 1..=count {
            let t = start.time + CONTROL_DT * f64::from(i) / f64::from(count);
            let before = f.time;
            assert_eq!(f.unopposed(t, None), None);
            let next = nozzle_gap(&f);
            if gap > 0. && next <= 0. && first.is_none() {
                first = Some(before + (t - before) * gap / (gap - next));
            }
            low = low.min(next);
            gap = next;
        }
        assert!(gap > 0.);
        (first, low, f.debris[0].vel.x)
    }

    #[test]
    fn t02_slewing_rocket_at_closest_approach() {
        let mut timing = 0_f64;
        let mut response_delta = 0_f64;
        for fraction in [0.25, 0.5, 0.75] {
            // Releasing pitch starts with a tipped rocket and angular
            // momentum. At ¼ tick the returning nozzle carries its rim
            // only 4 µm into the cap, below the resting speed limit.
            for (release, depth, hit) in [
                (false, 40e-6, true),
                (false, -40e-6, false),
                (true, -40e-6, true),
                (true, -180e-6, false),
            ] {
                let f = slewing_rocket(fraction, depth, release);
                let (coarse, _, _) = nozzle_reference(&f, 1024);
                let (expected, low, free) = nozzle_reference(&f, 2048);
                assert_eq!(expected.is_some(), hit);
                assert_eq!(coarse.is_some(), expected.is_some());
                if let Some(t) = expected {
                    assert!((t - coarse.unwrap()).abs() < 0.25e-6);
                } else {
                    assert!(low > 25e-6);
                }
                let mut response = None;
                for count in [1, 2, 7, 8, 32, 64] {
                    let mut g = f.clone();
                    let mut first = None;
                    for i in 1..=count {
                        let end = f.time + CONTROL_DT * f64::from(i) / f64::from(count);
                        g.step_to(end);
                        assert_eq!(g.time, end);
                        assert!(!g.encounters.limited);
                        first = first.or(g.contacts.first_push);
                    }
                    let kick = free - g.debris[0].vel.x;
                    let tilt = g.gimbal_reading(1).unwrap().angle.to_degrees();
                    assert!((tilt - if release { 0. } else { 2. }).abs() < 1e-6);
                    if let Some(t) = expected {
                        timing = timing.max((first.expect("missed grazing hit") - t).abs());
                        assert!(
                            timing < 1e-6,
                            "fraction {fraction} over {count} calls, error {timing} s"
                        );
                        assert!(kick > 0.004);
                    } else {
                        assert!(
                            first.is_none() && kick.abs() < 1e-6,
                            "false hit at {fraction} over {count} calls, kick {kick} m/s"
                        );
                    }
                    response_delta =
                        response_delta.max((kick - *response.get_or_insert(kick)).abs());
                    assert!(
                        response_delta < 1e-6,
                        "response {response_delta} at {fraction} {depth} {release}"
                    );
                }
                // A companion can be the one to shorten the trial.
                // Put the pilot well clear and keep the same geometry.
                let mut guest = f.clone_vehicle();
                guest.target = None;
                let mut pilot =
                    Flight::formation(&Craft::decode("KSP7 0 Ba").unwrap(), Site::Orbit).unwrap();
                pilot.set_sas(false);
                pilot.step_to(f.time);
                pilot.displace(Vec3::Z * 1000.);
                pilot.companions.push(guest.into());
                pilot.debris = f.debris.clone();
                let end = f.time + CONTROL_DT;
                pilot.step_to(end);
                assert!(pilot.ships().all(|s| s.time == end));
                assert!(!pilot.encounters.limited);
                assert_eq!(pilot.contacts.first_push.is_some(), expected.is_some());
                if let Some(t) = expected {
                    timing = timing.max((pilot.contacts.first_push.unwrap() - t).abs());
                    assert!(timing < 1e-6);
                }
                response_delta =
                    response_delta.max((free - pilot.debris[0].vel.x - response.unwrap()).abs());
                assert!(
                    response_delta < 1e-6,
                    "response {response_delta} at {fraction} {depth} {release}"
                );
            }
        }
        eprintln!(
            "Max first-load error {:.4} µs, max response change {:.4} µm/s",
            timing * 1e6,
            response_delta * 1e6
        );
    }

    #[test]
    fn t02_slewing_settled_nozzle_keeps_the_full_interval() {
        let mut f = slewing_rocket(0.5, 0., false).clone_vehicle();
        f.target = None;
        for _ in 0..4 {
            f.step(CONTROL_DT);
        }
        let reading = f.gimbal_reading(1).unwrap();
        assert!(reading.target > 0. && reading.remaining < 1e-8);
        let end = f.time + CONTROL_DT;
        let mut stop = end;
        f.advance_forces(VehicleStep::Sweep(&mut stop), None, true);
        assert_eq!(stop, end, "{:?}", f.gimbal_reading(1));
    }

    #[test]
    fn t02_slewing_bystanders_keep_their_free_step() {
        let mut far = slewing_rocket(0.75, -40e-6, false).clone_vehicle();
        far.target = None;
        far.displace(Vec3::Z * 1000.);
        let end = far.time + CONTROL_DT;
        let mut free = far.clone_vehicle();
        free.step_to(end);
        let tank = Craft::decode("KSP7 0 ~FF03a").unwrap();
        let mut near = Flight::formation(&tank, Site::Orbit).unwrap();
        near.set_sas(false);
        near.step_to(far.time);
        let mut next = near.clone_vehicle();
        next.displace(Vec3::X * 3.46);
        for id in [0, 1] {
            let mut ships = [far.clone_vehicle(), near.clone_vehicle()];
            ships.swap(0, id);
            let [mut f, guest] = ships;
            f.companions.push(guest.into());
            f.companions.push(next.clone_vehicle().into());
            f.step_to(end);
            assert_eq!(f.encounters.trials, 1);
            assert!(!f.encounters.limited);
            let untouched = f.ship(id).unwrap();
            assert_eq!(untouched.time, end);
            assert_eq!(untouched.gimbal_axes(), free.gimbal_axes());
            assert_eq!(untouched.thrust_delta_v, free.thrust_delta_v);
        }
    }

    // Twin tanks meet a flat cap at the maximum reach of the outer
    // rim. Choose the midpoint angular velocity in the span of the
    // rim vector and plane normal, making the normal speed zero.
    fn twin_tanks(axial: f64, across: f64) -> (Flight, Vec3) {
        let tank = Craft::decode("KSP7 0 ~FF03a").unwrap();
        let mut pair = tank.clone();
        pair.attach(Part::ReferenceTank, 0, 90, 0, 1).unwrap();
        let mut f = Flight::try_new(&pair).unwrap();
        f.rendezvous_test(&tank, Approach::Formation).unwrap();
        f.set_sas(false);
        let v = f.collider(0);
        let i = v.props.inertia;
        let offset = (v.hull.member(1).1.x - v.props.center.x).abs();
        let n = Vec3::new(0.72, 0.37, 0.587).normalized();
        let y = Vec3::Z.cross(n).normalized();
        let z = n.cross(y);
        let mid = Basis {
            right: Vec3::new(n.x, y.x, z.x),
            nose: Vec3::new(n.y, y.y, z.y),
        };
        let spec = Part::ReferenceTank.spec();
        let h = f64::from(spec.height) * 0.5;
        let r = f64::from(spec.width) * 0.5;
        let tip = Vec3::new(offset, h, 0.) + Vec3::new(n.x, 0., n.z).normalized() * r;
        let tangent = (tip - n * tip.dot(n)).normalized();
        let l = mid.world(i.body.apply(n * axial + tangent * across));
        // Wind back half a tick with the reverse momentum.
        f.attitude.basis = mid;
        f.attitude.momentum = l * -1.;
        for _ in 0..16 {
            f.attitude.integrate(Vec3::ZERO, i, CONTROL_DT / 32.);
        }
        f.attitude.momentum = l;
        f.debris[0].vel = f.vel;
        let cap = f.pos + mid.world(tip) + Vec3::X * h;
        (f, cap)
    }

    #[test]
    fn t02_tumbling_tanks_brush_a_flat_cap() {
        // Isolate the rigid turn from gravity and elastic deflection.
        // Reference times in microseconds from independent integration
        // of all three axes and analytic projection of the cylinder.
        for (axial, across, expected) in [
            (
                -2.7,
                5.6,
                [6787.471636, 7844.244496, 8178.645196, 8284.414175],
            ),
            (
                4.7,
                4.1,
                [4194.651245, 7039.325128, 7925.554565, 8204.523017],
            ),
        ] {
            let (mut f, cap) = twin_tanks(axial, across);
            f.vel = Vec3::ZERO;
            f.debris[0].vel = f.vel;
            let mut end = f.clone();
            end.time = CONTROL_DT;
            end.coast = Some(Coast {
                epoch: 0.,
                initial: f.arc().local,
                mu: EARTH_MU,
            });
            end.attitude
                .integrate(Vec3::ZERO, f.collider(0).props.inertia, CONTROL_DT);
            let mut w = Workspace::default();
            for (k, depth) in [1e-4, 1e-5, 1e-6, 1e-7, 0., -1e-7, -1e-6]
                .into_iter()
                .enumerate()
            {
                f.debris[0].pos = cap - Vec3::X * depth;
                end.debris[0].pos = f.debris[0].pos;
                w.candidates(&f, CONTROL_DT);
                let hit = w.first(&f, &end, CONTROL_DT, false).unwrap();
                if let Some(&at) = expected.get(k) {
                    assert_eq!(w.contacts.len(), 1);
                    assert!((hit * 1e6 - at).abs() < 1., "{depth:e} at {hit} vs {at} µs");
                } else {
                    assert!(w.contacts.is_empty(), "spurious strike at {depth:e}");
                }
            }
        }
    }

    #[test]
    fn t02_vibrating_stack_can_touch_and_withdraw_within_one_frame_step() {
        let stack = Craft::decode("KSP7 0 ~FF03a~FF03a").unwrap();
        let tank = Craft::decode("KSP7 0 ~FF03a").unwrap();
        let gap = |f: &Flight| {
            f.debris[0].pos.x
                - f.pos.x
                - f.collider(0).reach(Vec3::X)
                - f.collider(1).reach(Vec3::X * -1.)
        };
        for detached in [false, true] {
            let (a, b) = if detached {
                (&tank, &stack)
            } else {
                (&stack, &tank)
            };
            let mut f = Flight::try_new(a).unwrap();
            f.rendezvous_test(b, Approach::Formation).unwrap();
            f.set_sas(false);
            if detached {
                f.debris[0].strike(Strike {
                    slot: 0,
                    arm: Vec3::ZERO,
                    impulse: Vec3::X * -15000.,
                    joules: 500.,
                    work: 0.,
                });
            } else {
                f.ground.pending[0].force = Vec3::Y * 15000.;
                f.ground.pending[0].joules = 500.;
                f.ground.transmitting = true;
            }
            // Give the two stacks the same bulk motion in either role.
            f.debris[0].vel = f.vel + Vec3::X * 0.022;
            f.debris[0].pos.x += 210e-6 - gap(&f);

            // Unopposed motion has positive clearance at both ends of
            // the fifth material step and overlap near its midpoint.
            let h = crate::craft::structure::RESPONSE_STEP;
            let mut w = Workspace::default();
            let mut free = f.clone();
            for _ in 0..4 {
                free = *w.trial(&free, free.time + h, None);
            }
            assert!(gap(&free) > 1e-6);
            assert!(gap(&w.trial(&free, free.time + h * 0.5, None)) < -1e-6);
            assert!(gap(&w.trial(&free, free.time + h, None)) > 1e-6);

            let mut clear = f.clone();
            clear.debris[0].pos.x += 10e-6;
            for scene in [&mut f, &mut clear] {
                scene.step(CONTROL_DT);
                assert_eq!(scene.time, CONTROL_DT);
                assert!(!scene.encounters.limited && gap(scene) > 0.);
            }
            assert!(f.debris[0].vel.x - f.vel.x > 0.026);
            assert!((clear.debris[0].vel.x - clear.vel.x - 0.022).abs() < 2e-6);
        }
    }

    #[test]
    fn t02_weld_flex_on_the_first_turn() {
        let dt = CONTROL_DT;
        let mut w = Workspace::default();
        let gap = |f: &Flight| {
            f.debris[0].pos.x
                - f.pos.x
                - f.collider(0).reach(Vec3::X)
                - f.collider(1).reach(Vec3::X * -1.)
        };
        // Locate the cap using a shortened physics step at maximum
        // reach. Flex extends the first assembly and retracts the second.
        for (axial, across, peak) in [(-2.7, 5.6, 0.00832766), (4.7, 4.1, 0.00833668)] {
            let (mut f, cap) = twin_tanks(axial, across);
            f.debris[0].pos = cap;
            let clearance = gap(&w.trial(&f, peak, None));
            for depth in [1e-5, 1e-7, -1e-7] {
                let mut pair = f.clone();
                pair.debris[0].pos.x -= clearance + depth;
                let mut single = Flight::try_new(&Craft::decode("KSP7 0 ~FF03a").unwrap()).unwrap();
                single.orbit_test();
                single.set_sas(false);
                single.attitude.basis = pair.collider(1).basis;
                single.pos = pair.debris[0].pos;
                single.vel = pair.vel;
                // The same flexing hull can be a second pilot's ship.
                // Its sweep must use that ship's inertia even without debris.
                let mut fleet = single.clone();
                let mut guest = pair.clone();
                guest.debris.clear();
                guest.target = None;
                fleet.companions.push(guest.into());
                let end = w.trial(&fleet, dt, None);
                w.candidates(&fleet, dt);
                w.first(&fleet, &end, dt, false).unwrap();
                assert_eq!(w.contacts.len(), usize::from(depth > 0.));

                single.debris.push(debris::release_whole(&pair));
                let mut transfer = Vec3::ZERO;
                for (mut world, mass) in [(pair, 1.), (single, 2.)] {
                    let end = w.trial(&world, dt, None);
                    w.candidates(&world, dt);
                    let at = w.first(&world, &end, dt, false).unwrap();
                    assert_eq!(w.contacts.len(), usize::from(depth > 0.));
                    if depth > 0. && mass == 1. {
                        assert!(gap(&w.trial(&world, at - 1e-6, None)) > 0.);
                        assert!(gap(&w.trial(&world, at + 1e-6, None)) < 0.);
                    }
                    world.step_to(dt);
                    assert!(world.time == dt && !world.encounters.limited);
                    let dv = world.debris[0].vel - end.debris[0].vel;
                    assert_eq!(dv.len() > 1e-5, depth > 0.);
                    transfer = transfer + dv * mass;
                }
                assert!(transfer.len() < 1e-6, "{transfer:?}");
            }
            if clearance < 0. {
                // The initial deflection alone spans a 10 µm gap.
                f.debris[0].pos.x += 1e-5 - gap(&f);
                let end = w.trial(&f, dt, None);
                w.candidates(&f, dt);
                let short = w.first(&f, &end, dt, false).unwrap_err();
                assert!(short <= 1e-6);
                let near = w.trial(&f, short, None);
                let at = w.first(&f, &near, short, false).unwrap();
                assert!(at > 0. && at < short);
                f.step_to(dt);
                assert!(f.time == dt && !f.encounters.limited);
                assert!((f.debris[0].vel - end.debris[0].vel).x > 0.1);
            }
        }
    }

    #[test]
    fn t02_precession_grazes_a_second_tank() {
        let tank = Craft::decode("KSP7 0 ~FF03a").unwrap();
        let mut f = Flight::try_new(&tank).unwrap();
        f.rendezvous_test(&tank, Approach::Formation).unwrap();
        f.set_sas(false);
        let dt = CONTROL_DT;
        let rate = 4.5;
        let half = 0.5 * dt;
        let (s, c) = (rate * half).sin_cos();
        f.attitude.basis = Basis {
            nose: Vec3::new(0.6 * c, -0.6 * s, 0.8),
            right: Vec3::new(s, c, 0.),
        };
        f.attitude.momentum = Vec3::Z * (f.collider(0).props.inertia.body.diag.x * rate);
        let spec = Part::ReferenceTank.spec();
        let h = f64::from(spec.height) * 0.5;
        let r = f64::from(spec.width) * 0.5;
        // The first tank's axis precesses about +Z. At its largest
        // extension in X the rim is well inside the stationary cap.
        // Both ends of the tick are clear, even for the deepest hit.
        let peak = 0.6 * h + 0.8 * r;
        let reach = |x: f64| h * x + r * (1. - x * x).sqrt();
        // Cancel the leading differential gravity at the midpoint
        // so the 0 depth case is a tangent, not a nanometre strike.
        let gradient = EARTH_MU / f.pos.len().powi(3);
        for depth in [
            0.0001, 0.00001, 0.000001, 0.0000001, 0., -0.0000001, -0.000001,
        ] {
            let plane = peak - depth;
            let d = (plane + h) / (1. + 0.5 * gradient * half * half);
            assert!(d > reach(0.6 * c) + h);
            f.debris[0].pos = f.pos + Vec3::X * d;
            f.debris[0].vel = f.vel + Vec3::X * (d * gradient * half);
            // Solve h x + r sqrt(1-x²) = plane on the approach.
            let x = (plane * h - r * (r * r + h * h - plane * plane).sqrt()) / (r * r + h * h);
            let expected = half - (x / 0.6).min(1.).acos() / rate;
            let mut w = Workspace::default();
            let trial = w.trial(&f, dt, None);
            let mut response = None::<f64>;
            for count in [1, 2, 8, 32] {
                let mut g = f.clone();
                let mut first = None;
                for i in 1..=count {
                    let end = dt * f64::from(i) / f64::from(count);
                    if first.is_none() {
                        let span = end - g.time;
                        let shadow = w.trial(&g, end, None);
                        w.candidates(&g, span);
                        let hit = w.first(&g, &shadow, span, false).unwrap();
                        if !w.contacts.is_empty() {
                            first = Some(g.time + hit);
                        }
                    }
                    if count == 1 {
                        g.time_warp_to(end, 50.);
                    } else {
                        g.step_to(end);
                    }
                    assert!(g.time == end && !g.encounters.limited);
                }
                let kick = (g.debris[0].vel - trial.debris[0].vel).len();
                if depth > 0. {
                    let at = first.expect("a short crossing between clear poses");
                    assert!(
                        (at - expected).abs() < 1e-6,
                        "{depth:e} at {count} steps, {at} vs {expected}"
                    );
                    assert!(kick > 0.0005);
                    assert!((kick - *response.get_or_insert(kick)).abs() < 2e-6);
                } else {
                    assert_eq!(first, None);
                    assert!(kick < 1e-9);
                }
            }
        }
    }

    #[test]
    fn t02_reversing_spin_reaches_a_second_tank_between_equal_poses() {
        // The test cylinder has an integrated wheel with a known torque.
        let tank = Craft::decode("KSP7 0 ~FF01a").unwrap();
        // Equal and opposite initial and final rates under constant
        // pitch torque. The two cylinders return to parallel at dt.
        let mut f = Flight::try_new(&tank).unwrap();
        f.rendezvous_test(&tank, Approach::Formation).unwrap();
        f.set_sas(false);
        let dt = CONTROL_DT;
        let torque = 35_000.;
        let inertia = f.collider(0).props.inertia.body.diag.x;
        let a = torque / inertia;
        let spec = Part::ReferenceTank.spec();
        let r = f64::from(spec.width) * 0.5;
        let h = f64::from(spec.height) * 0.5;
        let tip = |t: f64| {
            let (s, c) = (0.5 * a * t * (dt - t)).sin_cos();
            h * s + r * (c - 1.)
        };
        let peak = tip(0.5 * dt);
        f.steer(-1., 0., 0.);
        f.attitude.momentum = f.attitude.basis.right * (0.5 * dt * torque);
        f.debris[0].vel = f.vel;
        for depth in [0.0001, 0., -0.0001] {
            let gap = peak - depth;
            f.debris[0].pos = f.pos + Vec3::Z * (2. * r + gap);
            let mut w = Workspace::default();
            let trial = w.trial(&f, dt, None);
            w.candidates(&f, dt);
            assert!((trial.direction() - f.direction()).len() < 1e-12);
            let at = w.first(&f, &trial, dt, false).unwrap();
            if depth > 0. {
                assert!(!w.contacts.is_empty() && at < 0.5 * dt);
                assert!((tip(at) - gap).abs() < 1e-7);
            } else {
                assert!(w.contacts.is_empty());
            }
            let mut coarse = None::<f64>;
            for count in [1, 2, 8, 32] {
                let mut g = f.clone();
                for i in 1..=count {
                    let target = dt * f64::from(i) / f64::from(count);
                    g.step_to(target);
                    assert!(g.time == target && !g.encounters.limited);
                }
                let push = (g.debris[0].vel - g.vel).z;
                assert!(if depth > 0. {
                    push > 0.018
                } else {
                    push.abs() < 1e-6
                });
                assert!((push - *coarse.get_or_insert(push)).abs() < 1e-6);
            }
        }

        // Opposite ends tilt toward different neighbours. Processing
        // the 3 ms strike first must not hide the 2.5 ms strike.
        f.debris.push(f.debris[0].clone());
        let mut w = Workspace::default();
        f.debris[0].pos = f.pos + Vec3::Z * (2. * r + tip(0.18 * dt));
        f.debris[1].pos = f.pos - Vec3::Z * (2. * r + tip(0.15 * dt));
        let trial = w.trial(&f, dt, None);
        w.candidates(&f, dt);
        for _ in 0..2 {
            let at = w.first(&f, &trial, dt, false).unwrap();
            assert!((at - 0.15 * dt).abs() < 1e-6);
            assert_eq!(w.contacts[0].ids, [0, 2]);
            w.pairs.reverse();
        }
    }

    #[test]
    fn t02_moving_target_clears_both_ends_but_touches_as_the_gear_stops() {
        let ship = Craft::decode(include_str!("../examples/gear-fit.craft")).unwrap();
        let mut f = Flight::try_new(&ship).unwrap();
        f.rendezvous_test(&Craft::decode("KSP7 0 Ba").unwrap(), Approach::Formation)
            .unwrap();
        f.toggle_gear();
        let dt = CONTROL_DT;
        let stop = 0.5 * dt;
        f.gear = f.gear.after(f.gear.obstruction_time() - stop);
        let blocked = f.gear.after(dt);
        let a = f.collider(0);
        let nose = a.basis.nose;
        // Use the foot opposite the side tank. The target retreats at
        // 1 m/s, slower than the descending shoe until the motor stops.
        let sole = a.hull.solids().iter().filter(|s| s.leg()).nth(4).unwrap();
        let base = a.hull.member_piece(sole, blocked).support(Vec3::Y * -1.);
        let top = f.collider(1).test_piece(0).piece.support(nose);
        let contact = f.pos + a.basis.world(base - a.props.center) - top;
        f.debris[0].vel = f.vel - nose;
        for depth in [0.0001, 0., -0.0001] {
            f.debris[0].pos = contact + nose * (stop + depth);
            let mut w = Workspace::default();
            let trial = w.trial(&f, dt, None);
            w.candidates(&f, dt);
            let at = w.first(&f, &trial, dt, false).unwrap();
            if depth > 0. {
                assert!(!w.contacts.is_empty() && (stop - 0.0001..stop).contains(&at));
                let approach = f.gear.after(at).pose().depth - blocked.pose().depth;
                assert!((approach + depth + (stop - at)).abs() < 1e-6);
            } else {
                assert!(w.contacts.is_empty());
            }
        }
    }

    #[test]
    fn t02_moving_sole_grazes_a_tank_between_clear_endpoints() {
        let ship = Craft::decode("KSP7 0 AaCa").unwrap();
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let mut origin = Flight::try_new(&ship).unwrap();
        origin.rendezvous_test(&tank, Approach::Formation).unwrap();
        let (a, b) = (origin.collider(0), origin.collider(1));
        let sole = a.hull.solids().iter().position(|s| s.leg()).unwrap();
        let x = gear::FOLDED_RADIUS - gear::HINGE_RADIUS;
        let y = gear::HINGE_DEPTH - gear::FOLDED_DEPTH;
        let reach = x.hypot(y);
        // Invert the angular law independently. The tank is centered
        // at maximum radial reach midway between two flight ticks.
        let when = |angle: f64| {
            let (mut lo, mut hi) = (0., 1.);
            for _ in 0..52 {
                let p = 0.5 * (lo + hi);
                if p * p * (3. - 2. * p) * gear::ARC < angle {
                    lo = p;
                } else {
                    hi = p;
                }
            }
            2.4 * lo
        };
        let apex = y.atan2(x);
        let radial = a.basis.world((Vec3::X + Vec3::Z).normalized());
        let center = a.test_piece(sole).piece.bounds().0;
        let at = center + radial * (reach - x) - a.basis.nose * y;
        let width = gear::SOLE_RADIUS - b.test_piece(0).piece.support(radial * -1.).dot(radial);
        origin.debris[0].vel = origin.vel;
        for direction in [1., -1.] {
            let start = when(apex) - direction * 0.5 * CONTROL_DT;
            origin.gear = Gear::Stowed.reverse().after(start);
            if direction < 0. {
                origin.gear = origin.gear.reverse();
            }
            for depth in [0.00010, 0.00001, 0., -0.00001] {
                origin.debris[0].pos = origin.pos + at + radial * (width - depth);
                let expected = direction
                    * (when(apex - direction * (1. - depth.max(0.) / reach).acos()) - start);
                for n in [1, 2, 8] {
                    let mut f = origin.clone();
                    let mut first = None;
                    let mut w = Workspace::default();
                    for i in 1..=n {
                        let end = CONTROL_DT * i as f64 / n as f64;
                        if first.is_none() {
                            let dt = end - f.time;
                            let trial = w.trial(&f, end, None);
                            w.candidates(&f, dt);
                            let t = w.first(&f, &trial, dt, false).unwrap();
                            if !w.contacts.is_empty() {
                                first = Some(f.time + t);
                            }
                        }
                        f.step_to(end);
                        assert_eq!(f.time, end);
                        assert!(!f.encounters.limited);
                    }
                    let push = (f.debris[0].vel - f.vel).dot(radial);
                    if depth > 0. {
                        assert!((first.unwrap() - expected).abs() < 1e-6);
                        assert!(push > 0.002);
                    } else {
                        assert_eq!(first, None);
                        assert!(push.abs() < 1e-6);
                    }
                }
            }
        }

        // Two identical craft swing opposing feet simultaneously.
        // The reachable gap now closes at twice the single-leg rate.
        let start = when(apex) - 0.5 * CONTROL_DT;
        origin.gear = Gear::Stowed.reverse().after(start);
        origin.set_sas(false);
        let mut second = Flight::try_new(&ship).unwrap();
        second.gear = origin.gear;
        origin.debris[0] = Debris::unfired(&second, origin.attitude.basis);
        origin.debris[0].vel = origin.vel;
        for depth in [0.00010_f64, 0.00001, 0., -0.00001] {
            let expected = when(apex - (1. - depth.max(0.) / (2. * reach)).acos()) - start;
            origin.debris[0].pos = origin.pos
                + radial * (2. * (gear::HINGE_RADIUS + reach + gear::SOLE_RADIUS) - depth);
            let mut w = Workspace::default();
            let trial = w.trial(&origin, CONTROL_DT, None);
            w.candidates(&origin, CONTROL_DT);
            let at = w.first(&origin, &trial, CONTROL_DT, false).unwrap();
            if depth > 0. {
                assert!(!w.contacts.is_empty() && (at - expected).abs() < 1e-6);
            } else {
                assert!(w.contacts.is_empty());
            }
        }
    }
}
