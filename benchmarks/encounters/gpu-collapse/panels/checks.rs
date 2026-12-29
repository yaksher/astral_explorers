use super::{CLEAR, Case, DISABLED, HIT, REFINE, ResultRow, V, oracle};

#[derive(Default, Debug)]
struct Peaks {
    bracket_s: f64,
    time_s: f64,
    gap_m: f64,
    weight: f64,
    normal: f64,
    impulse_relative: f64,
    momentum: f64,
    angular: f64,
    velocity_m_s: f64,
    energy_relative: f64,
}

impl Peaks {
    fn check(&mut self, c: &Case, r: &ResultRow, first: f64) {
        let q = c.q;
        let [lo, hi, t, j] = r.event.map(f64::from);
        let radius = q.bodies[0].radius + q.skin;
        assert!(lo <= t && t <= hi && hi <= q.end() && j > 0.);
        assert!(
            lo <= first && first <= hi,
            "CPU {first} outside [{lo},{hi}]"
        );
        assert!(
            oracle::projection(q, hi).1.len() < radius,
            "no interior witness"
        );
        self.bracket_s = self.bracket_s.max(hi - lo);
        self.time_s = self.time_s.max((t - first).abs());
        let (expected, offset) = oracle::projection(q, first);
        let normal = offset * offset.len().recip();
        let n = V::unpack(r.axis);
        let [a, b, d, inv] = r.bary.map(f64::from);
        assert!(a.min(b).min(d) >= 0. && (a + b + d - 1.).abs() < 1e-6);
        let weights = [a, b, d];
        let mut point = V::default();
        let mut change = V::default();
        let mut torque = V::default();
        let mut energy = 0.;
        let mut initial = 0.;
        let mut before = V::default();
        let mut after = V::default();
        let mut unit_response = V::default();
        for (i, body) in q.bodies.iter().enumerate() {
            let position = body.x + body.v * t;
            let velocity = V::unpack(r.after[i]);
            let delta = (velocity - body.v) * body.mass;
            change = change + delta;
            torque = torque + (position - q.bodies[0].x).cross(delta);
            initial += 0.5 * body.mass * body.v.dot(body.v);
            energy += 0.5 * body.mass * (velocity.dot(velocity) - body.v.dot(body.v));
            // Independent unit impulse at the oracle contact, measured back
            // through the material velocity. Include unequal node masses.
            let sign = if i == 0 { 1. } else { -expected[i - 1] };
            let applied = if i == 0 { 1. } else { -weights[i - 1] };
            if i > 0 {
                point = point + position * weights[i - 1];
                self.weight = self.weight.max((applied - sign).abs());
            }
            before = before + body.v * sign;
            after = after + velocity * applied;
            unit_response = unit_response + (normal * (sign / body.mass)) * sign;
            assert!((delta - n * (applied * j)).len() < 2e-6 * (1. + j + body.mass * body.v.len()));
        }
        let expected_inv = unit_response.dot(normal);
        let expected_j = -before.dot(normal) / expected_inv;
        assert!(expected_j > 0. && (inv / expected_inv - 1.).abs() < 1e-4);
        let projectile = q.bodies[0];
        let sphere_point = projectile.x + projectile.v * t - n * projectile.radius;
        let skin_point = point + n * q.skin;
        self.gap_m = self.gap_m.max((sphere_point - skin_point).len());
        self.normal = self.normal.max((n - normal).len());
        self.impulse_relative = self.impulse_relative.max((j / expected_j - 1.).abs());
        self.momentum = self.momentum.max(change.len());
        self.angular = self.angular.max(torque.len());
        self.velocity_m_s = self.velocity_m_s.max(after.dot(n).abs());
        self.energy_relative = self
            .energy_relative
            .max((energy + 0.5 * j * j * inv).abs() / initial);
    }
}

pub fn verify(cases: &[Case], rows: &[ResultRow]) {
    let mut totals = [0usize; 5];
    let mut features = [0usize; 4];
    let mut peak = Peaks::default();
    let (mut visits, mut cuts, mut most) = (0u64, 0u64, 0u32);
    let mut stalled = 0;
    for (i, (c, r)) in cases.iter().zip(rows).enumerate() {
        let [state, count, prunes, kind] = r.state;
        assert!(
            r.event
                .iter()
                .chain(&r.axis)
                .chain(&r.bary)
                .chain(r.after.iter().flatten())
                .all(|x| x.is_finite())
        );
        let first = oracle::contact(c.q);
        if !c.name.is_empty() {
            println!(
                "{} state={state}/{kind} work={count}/{prunes} cpu={:.10} gpu={:.10} lower={:.10} J={:.6} w={:.6?}",
                c.name,
                first.unwrap_or(f64::INFINITY),
                r.event[2],
                r.event[0],
                r.event[3],
                &r.bary[..3]
            );
        }
        if let Some(expected) = c.expected {
            assert_eq!((state, kind), expected, "{}", c.name);
        }
        totals[state as usize] += 1;
        assert!(count <= c.q.budget && prunes <= count);
        visits += u64::from(count);
        cuts += u64::from(prunes);
        most = most.max(count);
        if state == HIT {
            features[kind as usize] += 1;
            peak.check(
                c,
                r,
                first.unwrap_or_else(|| panic!("spurious impact at {i}")),
            );
        } else {
            assert_eq!(r.event[3], 0.);
            assert_eq!(r.after, c.q.bodies.map(|b| b.v.pack(0.)));
            match state {
                CLEAR => assert!(first.is_none(), "missed {first:?} at {i}"),
                DISABLED => assert_eq!(c.q.end(), 0.),
                REFINE => {
                    if c.expected.is_none() {
                        stalled += 1;
                        println!(
                            "unplanned refinement lane={i} kind={kind} work={count} lower={:.10} cpu={first:?}",
                            r.event[0]
                        );
                    }
                    if let Some(t) = first {
                        assert!(f64::from(r.event[0]) <= t, "advanced through impact");
                    }
                }
                _ => panic!("bad disposition at {i}"),
            }
        }
    }
    println!(
        "clear={} hits={} refine={} disabled={} unplanned_refine={stalled} vertex={} edge={} face={}",
        totals[1], totals[2], totals[3], totals[4], features[1], features[2], features[3]
    );
    println!("intervals={visits} pruned={cuts} max={most} peaks={peak:?}");
    assert!(peak.bracket_s <= 1e-6 && peak.time_s <= 1e-6 && peak.gap_m <= 1e-3);
    assert!(peak.weight < 1e-4 && peak.normal < 1e-4 && peak.impulse_relative < 1e-3);
    assert!(peak.momentum < 1e-3 && peak.angular < 0.01 && peak.velocity_m_s < 0.01);
    assert!(peak.energy_relative < 1e-5);
}
