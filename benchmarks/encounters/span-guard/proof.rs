// Included by the private copy of swing.rs only.
#[derive(Clone, Copy, Debug)]
pub(super) struct Proof {
    pub route: &'static str,
    pub initial: f64,
    pub last: f64,
    pub speed: [f64; 2],
    pub align: f64,
    pub limit: f64,
    pub fast: bool,
    pub planes: usize,
    pub splits: usize,
    pub stops: usize,
    pub through: f64,
    pub safe: bool,
}

impl Pair<'_> {
    fn proof(
        &self,
        route: &'static str,
        [dt, until]: [f64; 2],
        [first, last]: [Touch; 2],
        speed: [f64; 2],
        [v, a]: [f64; 2],
    ) -> Proof {
        // A closing surface velocity or a measured increase in intrusion.
        // Never qualify a tank on angular speed or a radius bound alone.
        let initial = first.penetration.max(0.);
        let damaged = self.shapes.iter().all(|s| {
            let k = s.proxy.slot;
            s.view.hull.member(k).0.tank() && s.view.hull.damage[k] > 0
        });
        let fast =
            damaged && initial > 0. && (speed[1] < -3. || last.penetration - initial > 3. * dt);
        let (growth, cap) = if fast {
            (0.05, 0.1)
        } else {
            (SLOP, encounter::SUPPORT_BAND)
        };
        let limit = (initial + growth).min(cap).max(initial);
        let align = first.normal.dot(last.normal);
        let mut proof = Proof {
            route,
            initial,
            last: last.penetration,
            speed,
            align,
            fast,
            limit,
            planes: 0,
            splits: 0,
            stops: 0,
            through: 0.,
            safe: false,
        };
        // Keep the same initial plane across every cell. Try interpolating
        // the two contact normals when the fixed face gives a loose bound.
        let plane = |t: f64| {
            let [x, y] = self.at(t);
            let n = first.normal;
            let m = (n + (last.normal - n) * (t / dt)).normalized();
            (t, m, -x.overlap(y, n), -x.overlap(y, m))
        };
        let end = until.min(dt);
        let mut left = plane(0.);
        proof.planes += 1;
        let mut section = self.section_end(0., end);
        let mut right = plane(section);
        proof.planes += 1;
        while left.0 < end {
            let h = right.0 - left.0;
            if !(h > 0.) {
                return proof;
            }
            let clear = |p: f64, q: f64, depth: f64, curvature: f64| {
                // Existing conservative rounding allowance from rolling_clear.
                let room = depth - encounter::TOL * 0.01;
                p + room > 0.
                    && q + room > 0.
                    && curvature.is_finite()
                    && encounter::chord_span(p + room, q + room, curvature, h).is_none()
            };
            // Unit endpoint normals interpolate to at least this length.
            // For any material difference d, (n.d)'' = n.d'' + 2 n'.d'.
            let scale = (0.5 * (1. + left.1.dot(right.1))).clamp(0., 1.).sqrt();
            if clear(left.2, right.2, limit, a)
                || clear(
                    left.3,
                    right.3,
                    limit * scale,
                    a + 2. * (right.1 - left.1).len() * v / h,
                )
            {
                proof.through = right.0;
                if right.0 == end {
                    proof.safe = true;
                    break;
                }
                left = right;
                if left.0 == section {
                    proof.stops += 1;
                    section = self.section_end(left.0, end);
                }
                right = plane(section);
                proof.planes += 1;
            } else {
                if proof.splits == 4 {
                    break;
                }
                let mid = left.0 + 0.5 * h;
                if mid <= left.0 || mid >= right.0 {
                    break;
                }
                right = plane(mid);
                proof.planes += 1;
                proof.splits += 1;
            }
        }
        proof
    }
}
