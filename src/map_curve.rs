//! Subdivide only where the projected motion departs visibly from its chord.
//! Positions and derivatives stay in camera space until the final clip.
use super::*;

#[derive(Clone, Copy)]
pub struct CurvePoint {
    pub p: Vec3,
    pub v: Vec3,
    pub t: f64,
}

impl Projection {
    /// Express both the point and its tangent relative to the same primary.
    pub fn sample(&self, s: Sample) -> CurvePoint {
        CurvePoint {
            p: self.view_point(self.origin.position(s)),
            v: self.view_vector(self.origin.velocity(s)),
            t: s.time,
        }
    }

    /// Circle in camera space. Subdivision stays inside each angular dash,
    /// so zoom and foreshortening cannot change the dash sequence.
    pub fn circle(
        &self,
        viewport: Rect,
        center: Vec3,
        [a, b]: [Vec3; 2],
        dashes: Option<usize>,
        mut emit: impl FnMut(CurvePoint, CurvePoint),
    ) {
        let at = |t: f64| {
            let (s, c) = t.sin_cos();
            CurvePoint {
                p: center + a * c + b * s,
                v: b * c - a * s,
                t,
            }
        };
        let count = dashes.map_or(64, |n| n * 2);
        let mut previous = at(0.);
        for i in 1..=count {
            let next = at(TAU * i as f64 / count as f64);
            if dashes.is_none() || i % 2 == 1 {
                self.trace(viewport, [previous, next], |t| Some(at(t)), &mut emit);
            }
            previous = next;
        }
    }

    pub fn trace(
        &self,
        viewport: Rect,
        ends: [CurvePoint; 2],
        at: impl Fn(f64) -> Option<CurvePoint>,
        mut emit: impl FnMut(CurvePoint, CurvePoint),
    ) {
        self.subdivide(viewport, ends, &at, &mut emit, 0);
    }

    fn subdivide(
        &self,
        viewport: Rect,
        [a, b]: [CurvePoint; 2],
        at: &impl Fn(f64) -> Option<CurvePoint>,
        emit: &mut impl FnMut(CurvePoint, CurvePoint),
        depth: u8,
    ) {
        let dt = b.t - a.t;
        let chord = b.p - a.p;
        let da = a.v * dt - chord;
        let db = chord - b.v * dt;
        // The cubic Hermite deviation from a constant-speed chord is
        // u(1-u)((1-u)da + u db). Bound it before doing a Kepler solve.
        // Also constrain error along the chord for time-of-flight picking.
        let error2 = da.dot(da).max(db.dot(db)) / 16.;
        let z = a.p.z.min(b.p.z);
        let tolerance = 0.045 * z / self.focal;
        if depth >= 9 || (z >= self.near && error2 <= tolerance * tolerance) {
            emit(a, b);
            return;
        }
        // Cull an expanded chord against the view frustum before refining.
        // This also bounds work for a large orbit passing behind the eye.
        let margin = 1.1 * error2.sqrt();
        let (cx, cy) = self.center;
        let outside = |x: f64, y: f64, edge: f32| {
            let slope = f64::from(edge + 16.) / self.focal;
            (x - slope * a.p.z).min(y - slope * b.p.z) > margin * (1. + slope.abs())
        };
        if a.p.z.max(b.p.z) + margin < self.near
            || outside(-a.p.x, -b.p.x, cx)
            || outside(a.p.x, b.p.x, viewport.w - cx)
            || outside(a.p.y, b.p.y, cy)
            || outside(-a.p.y, -b.p.y, viewport.h - cy)
        {
            return;
        }
        let t = a.t + dt * 0.5;
        if t == a.t || t == b.t {
            emit(a, b);
            return;
        }
        // Vacuum and circular paths supply exact intermediate states. For
        // measured history and drag use the position and velocity at both ends.
        let mid = at(t).unwrap_or_else(|| CurvePoint {
            t,
            p: (a.p + b.p) * 0.5 + (da + db) * 0.125,
            v: (chord + (db - da) * 0.25) * dt.recip(),
        });
        self.subdivide(viewport, [a, mid], at, emit, depth + 1);
        self.subdivide(viewport, [mid, b], at, emit, depth + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEWPORT: Rect = rect(0., 0., 1340., 850.);

    fn projection() -> Projection {
        Projection {
            origin: Origin { body: Body::Vale },
            right: Vec3::X,
            up: Vec3::Y,
            forward: Vec3::Z,
            eye: Vec3::ZERO,
            focal: 1000.,
            lens: 1.,
            near: 1.,
            center: (VIEWPORT.cx(), VIEWPORT.cy()),
            scale: 1.,
            overview: false,
            show_paths: true,
        }
    }

    #[test]
    fn tilted_circle_stays_smooth_without_filling_angular_gaps() {
        let map = projection();
        let center = Vec3::Z * 1000.;
        let [a, b] = [Vec3::X * 400., Vec3::new(0., 240., 320.)];
        for dashes in [None, Some(24)] {
            let mut angle = 0.;
            map.circle(VIEWPORT, center, [a, b], dashes, |u, v| {
                let mid = (u.t + v.t) * 0.5;
                let truth = map.screen(center + a * mid.cos() + b * mid.sin());
                let chord = map.screen((u.p + v.p) * 0.5);
                assert!(distance_sq(truth, chord).sqrt() < 0.08);
                if let Some(n) = dashes {
                    assert_eq!((mid * n as f64 / PI) as usize % 2, 0);
                }
                angle += v.t - u.t;
            });
            let expected = if dashes.is_some() { PI } else { TAU };
            assert!((angle - expected).abs() < 1e-10);
        }
    }

    #[test]
    fn measured_arc_uses_both_tangents_and_culls_invisible_refinement() {
        let map = projection();
        let at = |t: f64| CurvePoint {
            p: Vec3::new(300. * t, 200. * (1. - t * t), 1000.),
            v: Vec3::new(300., -400. * t, 0.),
            t,
        };
        let mut count = 0;
        map.trace(
            VIEWPORT,
            [at(-1.), at(1.)],
            |_| None,
            |a, b| {
                let truth = at((a.t + b.t) * 0.5);
                assert!((truth.p - (a.p + b.p) * 0.5).len() < 0.08);
                count += 1;
            },
        );
        assert!(count > 1);
        let hidden = [-1., 1.].map(|t| {
            let mut p = at(t);
            p.p.z = -1000.;
            p
        });
        map.trace(
            VIEWPORT,
            hidden,
            |_| panic!("offscreen solve"),
            |_, _| panic!("behind eye"),
        );
    }
}
