//! Long, uninterrupted coasts. Separate whole orbital shells by radius
//! first. Where shells overlap, bound drift in a common rotating frame.
//! This is only an exclusion test. Any possible meeting falls through
//! to the usual time-ordered intercept search.
use super::*;

pub(super) struct Band {
    position: Vec3,
    momentum: Vec3,
    near: f64,
    far: f64,
    radius: f64,
}

impl Band {
    fn orbit(key: Key, primary: Body, position: Vec3) -> Option<Self> {
        let Path::Conic(c) = key.path else {
            return None;
        };
        if key.body != primary {
            return None;
        }
        let e = c.initial.eccentricity(c.mu).len();
        // Keep the apsis calculation well-conditioned. The guard also
        // covers the difference between the epoch elements and a sampled
        // position at the start of the rotating sweep.
        if e > 0.5 {
            return None;
        }
        let momentum = c.initial.r.cross(c.initial.v);
        let p = momentum.dot(momentum) / c.mu;
        let guard = 0.002 + 1e-11 * p;
        let near = p / (1. + e) - guard;
        let far = p / (1. - e) + guard;
        let uninterrupted = near > primary.clear_radius(key.radius)
            && far < primary.soi()
            && primary
                .children()
                .iter()
                .all(|&b| far < b.orbit_radius() - b.soi() || near > b.orbit_radius() + b.soi());
        if !uninterrupted || !(near..=far).contains(&position.len()) {
            return None;
        }
        Some(Self {
            position,
            momentum,
            near,
            far,
            radius: key.radius + guard,
        })
    }

    fn rate(&self, r: f64) -> Vec3 {
        self.momentum * (r * r).recip()
    }

    fn clear_group(group: &mut [Self], dt: f64, swept: &mut usize) -> bool {
        let omega = group[0].rate(group[0].position.len());
        for b in group.iter_mut() {
            // The unit radius vector turns at specific angular momentum
            // divided by radius squared. In this frame its derivative
            // has norm <= |h/r² - omega|. Convexity in 1/r² puts the
            // maximum at one of the two apsides, even on tilted orbits.
            let fast = b.rate(b.near) - omega;
            let slow = b.rate(b.far) - omega;
            let speed = fast.dot(fast).max(slow.dot(slow)).sqrt();
            b.radius += b.far - b.near + b.far * (dt * speed).min(2.);
        }
        // A common rotation preserves simultaneous distances. Reuse
        // the radial sort fields once the connected group is complete.
        let axis = sweep_axis(group.iter().map(|b| (b.position, b.position, b.radius)));
        for b in group.iter_mut() {
            let p = coordinate(b.position, axis);
            b.near = p - b.radius;
            b.far = p + b.radius;
        }
        group.sort_unstable_by(|a, b| a.near.total_cmp(&b.near));
        let mut remaining = group.len().saturating_mul(32);
        for (i, a) in group.iter().enumerate() {
            for b in &group[i + 1..] {
                if b.near > a.far {
                    break;
                }
                if remaining == 0 {
                    return false;
                }
                remaining -= 1;
                *swept += 1;
                let d = a.position - b.position;
                if d.dot(d) <= (a.radius + b.radius).powi(2) {
                    return false;
                }
            }
        }
        true
    }
}

pub(super) fn clear(
    f: &Flight,
    dt: f64,
    keys: &[Key],
    bands: &mut Vec<Band>,
    swept: &mut usize,
) -> bool {
    bands.clear();
    let origin = f.body.center(f.time).r;
    let positions = std::iter::once(f.pos)
        .chain(f.companions.iter().map(|s| s.pos))
        .chain(f.debris.iter().map(|b| b.pos));
    for (&key, pos) in keys.iter().zip(positions) {
        let Some(band) = Band::orbit(key, f.body, pos - origin) else {
            return false;
        };
        bands.push(band);
    }
    let lower = |b: &Band| b.near - b.radius;
    bands.sort_unstable_by(|a, b| lower(a).total_cmp(&lower(b)));
    let mut i = 0;
    while i < bands.len() {
        let mut j = i + 1;
        let mut upper = bands[i].far + bands[i].radius;
        while j < bands.len() && lower(&bands[j]) <= upper {
            upper = upper.max(bands[j].far + bands[j].radius);
            j += 1;
        }
        if j > i + 1 && !Band::clear_group(&mut bands[i..j], dt, swept) {
            return false;
        }
        i = j;
    }
    true
}
