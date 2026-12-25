//! Closest simultaneous approach between two passive trajectory previews.
//! Operate on Kepler arcs, independently of chart sampling and camera scale.
//! This advisory query never authorizes a warp skip or a contact response.
use super::*;
use intercept::Formation;

/// Centre-to-centre minimum over the common vacuum window. The two
/// samples share an absolute time and are in the Earth inertial frame.
#[derive(Clone, Copy, Debug)]
pub struct ClosestPass {
    pub at: [Sample; 2],
    pub patches: [usize; 2],
    pub range: f64,
    pub speed: f64,
    pub window: [f64; 2],
    /// The entire interval varies less than the distance tolerance.
    pub steady: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassError {
    NoSharedCoast,
    SearchLimit,
    InvalidArc,
}

// Leave room for propagation error. A constant range has no unique epoch.
const TOL: f64 = 0.00025;
const BUDGET: usize = 4096;

#[derive(Clone, Copy)]
struct Leg {
    index: usize,
    body: Body,
    coast: Coast,
    end: f64,
    floor: f64,
}

impl Leg {
    fn state(&self, time: f64) -> Result<State, PassError> {
        self.coast.at(time).ok_or(PassError::InvalidArc)
    }

    fn sample(&self, time: f64) -> Result<Sample, PassError> {
        let world = self.state(time)?.translated_by(self.body.center(time));
        Ok(Sample {
            time,
            body: self.body,
            pos: world.r,
            vel: world.v,
        })
    }

    // In a frame rotating with omega, bound radial motion by mu e / |h|
    // and transverse motion by the extreme apsidal angular rates.
    fn drift(&self, omega: Vec3) -> f64 {
        let s = self.coast.initial;
        let h = s.r.cross(s.v);
        let mu = self.coast.mu;
        let e = s.eccentricity(mu).len() + 32. * f64::EPSILON;
        if e >= 0.5 {
            return f64::INFINITY;
        }
        let p = h.dot(h) / mu;
        let (near, far) = (p / (1. + e), p / (1. - e));
        let rate = |r: f64| (h * (r * r).recip() - omega).len();
        mu * e / h.len() + far * rate(near).max(rate(far))
    }
}

// Stop at the first non-conic part. In particular never interpolate a
// vacuum path across drag or a burn. A target on a closed ellipse entirely
// inside its primary's domain may also cover a planned later revolution.
fn legs(f: &Forecast, repeat: bool) -> impl Iterator<Item = Leg> + '_ {
    let mut done = false;
    f.patches.iter().enumerate().map_while(move |(index, p)| {
        if done {
            return None;
        }
        let samples = f.samples.get(p.samples.clone())?;
        let first = *samples.first()?;
        let body = first.body;
        let arc = Arc::new(body, first.time, first.pos, first.vel, None);
        let initial = arc.local;
        let mu = body.mu();
        let h = initial.r.cross(initial.v);
        let parameter = h.dot(h) / mu;
        let e = initial.eccentricity(mu).len();
        let mut end = samples.last()?.time;
        if body.atmosphere() > 0.
            && !f.closed
            && let Some(air) = samples
                .iter()
                .find(|s| Arc::new(body, s.time, s.pos, s.vel, None).in_air())
        {
            end = air.time;
            done = true;
        }
        if repeat && f.closed && e < 1. {
            let apo = parameter / (1. - e);
            if apo + 0.01 < body.soi()
                && body
                    .children()
                    .iter()
                    .all(|&b| apo + 0.01 < b.orbit_radius() - b.soi())
            {
                end = f64::INFINITY;
            }
        }
        Some(Leg {
            index,
            body,
            coast: Coast {
                epoch: first.time,
                initial,
                mu,
            },
            end,
            floor: (parameter / (1. + e) - 0.002).max(body.radius() - crate::terrain::MAX_HEIGHT),
        })
    })
}

#[derive(Clone, Copy)]
struct Probe {
    time: f64,
    delta: Vec3,
    velocity: Vec3,
}

impl Probe {
    // Derivative of half the squared separation.
    fn rate(self) -> f64 {
        self.delta.dot(self.velocity)
    }
}

struct Search<'a> {
    a: &'a Leg,
    b: &'a Leg,
    acceleration: f64,
    best: Probe,
    left: &'a mut usize,
}

fn probe(a: &Leg, b: &Leg, t: f64, left: &mut usize) -> Result<Probe, PassError> {
    *left = left.checked_sub(1).ok_or(PassError::SearchLimit)?;
    let mut relative = a.state(t)?.relative_to(b.state(t)?);
    if a.body != b.body {
        relative = relative.translated_by(a.body.relative_state(b.body, t));
    }
    Ok(Probe {
        time: t,
        delta: relative.r,
        velocity: relative.v,
    })
}

impl Search<'_> {
    fn keep(&mut self, p: Probe) {
        if p.delta.dot(p.delta) < self.best.delta.dot(self.best.delta) {
            self.best = p;
        }
    }
    fn at(&mut self, t: f64) -> Result<Probe, PassError> {
        let p = probe(self.a, self.b, t, self.left)?;
        self.keep(p);
        Ok(p)
    }

    /// Strict convexity provides both a unique bracketed root and
    /// a time-error bound from the derivative at a trial point.
    fn refine(&mut self, mut a: Probe, mut b: Probe, slope: f64) -> Result<(), PassError> {
        let mut i = 0;
        loop {
            let h = b.time - a.time;
            let u = if i % 4 == 3 {
                0.5
            } else {
                -a.rate() / (b.rate() - a.rate())
            };
            let t = a.time + u * h;
            if t <= a.time || t >= b.time {
                if a.time + 0.5 * h == a.time || a.time + 0.5 * h == b.time {
                    return Ok(());
                }
                i = 3;
                continue;
            }
            let m = self.at(t)?;
            if m.rate().abs() <= slope * 1e-10 {
                return Ok(());
            }
            if m.rate() < 0. {
                a = m
            } else {
                b = m
            }
            i += 1;
        }
    }
    fn visit(&mut self, a: Probe, b: Probe) -> Result<(), PassError> {
        let h = b.time - a.time;
        let bend = h * h * 0.125;
        let mut acc = self.acceleration;
        if self.a.body == self.b.body
            && let Some(formation) =
                Formation::new(self.a.body, self.a.floor.min(self.b.floor), bend)
        {
            acc = acc.min(formation.bound(a.delta, b.delta));
        }
        // For each unit projection the interpolation remainder is no
        // larger than A h²/8. A projected chord minimum therefore gives
        // a lower bound on every distance in the interval.
        let sag = acc * bend;
        let d = b.delta - a.delta;
        let dd = d.dot(d);
        let u = if dd > 0. {
            (-a.delta.dot(d) / dd).clamp(0., 1.)
        } else {
            0.
        };
        let edge = a.delta.len().max(b.delta.len());
        let guard = 2e-7 + 32. * f64::EPSILON * edge;
        let lower = (a.delta + d * u).len() - sag - guard;
        let best = self.best.delta.len();
        if lower > best {
            return Ok(());
        }

        // The chord velocity is the average. Even at an endpoint the
        // actual velocity differs by at most A h/2. Bound q'' = v²+r·a
        // on the whole interval before treating q' as monotone.
        let speed = dd.sqrt() / h;
        let dv = acc * h * 0.5;
        let load = (edge + sag + guard) * acc;
        let slope = (speed - dv).max(0.).powi(2) - load;
        if slope > 0. {
            if a.rate() < 0. && b.rate() > 0. {
                self.refine(a, b, slope)?;
            }
            return Ok(());
        }
        let variation = 0.5 * h * ((speed + dv).powi(2) + load);
        if a.rate().min(b.rate()) > variation || a.rate().max(b.rate()) < -variation {
            return Ok(());
        }
        if lower >= best - TOL {
            return Ok(());
        }
        let t = a.time + 0.5 * h;
        if t <= a.time || t >= b.time {
            return Err(PassError::SearchLimit);
        }
        let mid = self.at(t)?;
        // Visit the half nearer the chord minimum first, so a close
        // pass can prune the more distant branch.
        if u < 0.5 {
            self.visit(a, mid)?;
            self.visit(mid, b)
        } else {
            self.visit(mid, b)?;
            self.visit(a, mid)
        }
    }
}

fn minimum(
    a: &Leg,
    b: &Leg,
    start: f64,
    end: f64,
    left: &mut usize,
) -> Result<(Probe, bool), PassError> {
    let p = probe(a, b, start, left)?;
    if a.body == b.body {
        let r = a.coast.initial.r;
        let omega = r.cross(a.coast.initial.v) * r.dot(r).recip();
        if (a.drift(omega) + b.drift(omega)) * (end - start) < TOL {
            return Ok((p, true));
        }
    }
    let mut acceleration = a.coast.mu / a.floor.powi(2) + b.coast.mu / b.floor.powi(2) + 1e-8;
    if a.body != b.body {
        acceleration += a.body.center_acceleration() + b.body.center_acceleration();
    }
    let mut q = Search {
        a,
        b,
        best: p,
        acceleration,
        left,
    };
    let last = q.at(end)?;
    q.visit(p, last)?;
    Ok((q.best, false))
}

impl Forecast {
    /// Search the shared future vacuum prefix, starting no earlier than
    /// `from` (e.g. the first planned burn). Each conic pair contributes
    /// once, including a change of primary on just one track.
    pub fn closest_pass(&self, target: &Self, from: f64) -> Result<ClosestPass, PassError> {
        self.search_pass(target, from, BUDGET)
    }

    fn search_pass(
        &self,
        target: &Self,
        from: f64,
        mut left: usize,
    ) -> Result<ClosestPass, PassError> {
        if !from.is_finite() {
            return Err(PassError::InvalidArc);
        }
        let mut pilot = legs(self, false).peekable();
        let mut other = legs(target, true).peekable();
        let mut result: Option<ClosestPass> = None;
        while let (Some(a), Some(b)) = (pilot.peek(), other.peek()) {
            let start = from.max(a.coast.epoch).max(b.coast.epoch);
            let end = a.end.min(b.end);
            if end > start {
                let (hit, steady) = minimum(a, b, start, end, &mut left)?;
                let range = hit.delta.len();
                if result.is_none_or(|old| range < old.range) {
                    result = Some(ClosestPass {
                        at: [a.sample(hit.time)?, b.sample(hit.time)?],
                        patches: [a.index, b.index],
                        range,
                        speed: hit.velocity.len(),
                        window: [result.map_or(start, |old| old.window[0]), end],
                        steady: steady && result.is_none(),
                    });
                } else if let Some(best) = &mut result {
                    best.window[1] = end;
                    best.steady = false;
                }
            }
            let (next_a, next_b) = (a.end <= end, b.end <= end);
            if next_a {
                pilot.next();
            }
            if next_b {
                other.next();
            }
        }
        result.ok_or(PassError::NoSharedCoast)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Craft;

    #[test]
    fn closest_pass_finds_curved_crossings_from_only_the_endpoints() {
        for body in [Body::Earth, Body::Moon] {
            let radius = body.radius() + body.test_altitude();
            let period = TAU * (radius.powi(3) / body.mu()).sqrt();
            let t = 0.23185 * period;
            let path = |sign: f64, offset: f64| {
                let r = radius + offset;
                let omega = sign * (body.mu() / r.powi(3)).sqrt();
                let at = |time: f64| {
                    let (s, c) = (omega * (time - t)).sin_cos();
                    let center = body.center(time);
                    Sample {
                        body,
                        time,
                        pos: center.r + Vec3::new(c, s, 0.) * r,
                        vel: center.v + Vec3::new(-s, c, 0.) * (omega * r),
                    }
                };
                Forecast {
                    samples: vec![at(0.), at(0.65 * period)],
                    patches: vec![Patch {
                        samples: 0..2,
                        apsides: Default::default(),
                        burns: 0,
                    }],
                    ..Default::default()
                }
            };
            let a = path(1., 0.);
            for miss in [0., 0.001, 500.001] {
                let b = path(-1., miss);
                let hit = a.closest_pass(&b, 0.).unwrap();
                eprintln!(
                    "{body:?} miss {miss} t error {:.3e} d error {:.3e}",
                    hit.at[0].time - t,
                    hit.range - miss
                );
                assert!((hit.at[0].time - t).abs() < 5e-8);
                assert_eq!(hit.at[0].time, hit.at[1].time);
                assert!((hit.range - miss).abs() < 1e-5);
                assert!(
                    (hit.speed
                        - (body.mu() / radius).sqrt()
                        - (body.mu() / (radius + miss)).sqrt())
                    .abs()
                        < 1e-6
                );
                assert!(matches!(
                    a.search_pass(&b, 0., 1),
                    Err(PassError::SearchLimit)
                ));
            }
            // A short, hyperbolic transverse crossing at 20 km/s in
            // the same translated frame. Only the endpoints are given.
            let fast = |sign: f64| {
                let peri = State {
                    r: Vec3::X * radius,
                    v: Vec3::Y * (10_000. * sign),
                };
                let epoch = 123.456789;
                let samples = [123., 124.].map(|time| {
                    let s = peri
                        .propagated(body.mu(), phase::Pair::sum(time, -epoch))
                        .unwrap()
                        .translated_by(body.center(time));
                    Sample {
                        body,
                        time,
                        pos: s.r,
                        vel: s.v,
                    }
                });
                Forecast {
                    samples: samples.into(),
                    patches: vec![Patch {
                        samples: 0..2,
                        apsides: Default::default(),
                        burns: 0,
                    }],
                    ..Default::default()
                }
            };
            let pass = fast(1.).closest_pass(&fast(-1.), 123.).unwrap();
            assert!((pass.at[0].time - 123.456789).abs() < 5e-8 && pass.range < 0.001);
            assert!((pass.speed - 20_000.).abs() < 1e-6);
        }
    }

    #[test]
    fn closest_pass_distinguishes_holding_closing_and_avoidance_burns() {
        let pilot = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        let lab = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut base = Forecast::default();
        let mut second = Forecast::default();
        let mut plan = Forecast::default();
        for mode in [Approach::Formation, Approach::Closing, Approach::Impact] {
            let mut f = Flight::try_new(&pilot).unwrap();
            f.rendezvous_test(&lab, mode).unwrap();
            f.forecast_into(&mut base, &[]);
            f.target().unwrap().forecast_into(&mut second, f.terrain());
            let result = base.closest_pass(&second, f.time).unwrap();
            eprintln!(
                "{mode:?} at {:.8}s range {:.8}m speed {:.8}m/s steady {}",
                result.at[0].time, result.range, result.speed, result.steady
            );
            if mode == Approach::Formation {
                assert!(result.steady);
                assert!((result.range - f.relative_motion().unwrap().range).abs() < 1e-7);
                continue;
            }
            assert!(!result.steady && result.range < 0.5);
            let t = result.at[0].time;
            let separation = |now| {
                (base.samples[0].coast_at(now).unwrap().pos
                    - second.samples[0].coast_at(now).unwrap().pos)
                    .len()
            };
            assert!(result.range < separation(t - 0.01) && result.range < separation(t + 0.01));
            let burn = Maneuver {
                time: 5.,
                normal: 1.,
                ..Default::default()
            };
            f.forecast_into(&mut plan, &[burn]);
            let changed = plan.closest_pass(&second, burn.time).unwrap();
            eprintln!(
                "{mode:?} planned at {:.8}s range {:.8}m",
                changed.at[0].time, changed.range
            );
            assert_eq!(changed.patches, [1, 0]);
            assert!(changed.range > if mode == Approach::Closing { 17. } else { 1. });
            assert_eq!(f.time, 0.);
            let late = Maneuver {
                time: second.samples.last().unwrap().time + 100.,
                ..burn
            };
            f.forecast_into(&mut plan, &[late]);
            let beyond = plan.closest_pass(&second, late.time);
            if mode == Approach::Impact {
                // The faster approach lowers periapsis into the air. Its
                // first lap is not a reusable conic beyond that point.
                assert!(!second.closed && result.window[1] < second.samples.last().unwrap().time);
                assert!(matches!(beyond, Err(PassError::NoSharedCoast)));
                continue;
            }
            let beyond = beyond.unwrap();
            assert!(beyond.at[0].time >= late.time);
            assert_eq!(beyond.patches, [1, 0]);
            assert!(matches!(
                base.closest_pass(&second, late.time),
                Err(PassError::NoSharedCoast)
            ));
        }
    }
}
