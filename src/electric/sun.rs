//! The power model traces a segment to the center of the Sun. Use the
//! orbit hierarchy to reject a planet and all its moons in one test.
use super::{Body, Vec3};

// Each orbit is circular. A parent's bounding sphere contains the whole
// orbit of every child, including any bodies that orbit that child.
const REACH: [f64; Body::ALL.len()] = {
    let mut radius = [0.0_f64; Body::ALL.len()];
    let mut i = Body::ORBIT_ORDER.len();
    while i > 1 {
        i -= 1;
        let body = Body::ORBIT_ORDER[i];
        let b = body as usize;
        let p = body.parent().unwrap() as usize;
        radius[b] = radius[b].max(body.radius());
        radius[p] = radius[p].max(body.orbit_radius() + radius[b]);
    }
    radius
};

struct Ray {
    eye: Vec3,
    time: f64,
    direction: Vec3,
    length: f64,
}

impl Ray {
    fn blocked(&self, body: Body, center: Vec3) -> bool {
        let delta = center - self.eye;
        let along = delta.dot(self.direction);
        let side = delta.cross(self.direction).len();
        // Keep the same strict segment and tangency checks at the surface.
        if along > 0. && along < self.length && side < body.radius() {
            return true;
        }
        let children = body.children();
        if children.is_empty() {
            return false;
        }
        let reach = self.reach(body);
        if along < -reach || along > self.length + reach || side > reach {
            return false;
        }
        children
            .iter()
            .any(|&moon| self.blocked(moon, moon.position(self.time)))
    }

    fn reach(&self, body: Body) -> f64 {
        // Round broad bounds outwards for both Earth-relative subtractions.
        REACH[body as usize] + 64. * f64::EPSILON * (self.length + Body::Earth.orbit_radius())
    }
}

pub(super) fn flux(eye: Vec3, time: f64) -> f64 {
    let star = Body::Sun.position(time);
    let delta = star - eye;
    let length = delta.len().max(Body::Sun.radius());
    let ray = Ray {
        eye,
        time,
        direction: delta * (1. / length),
        length,
    };
    if ray.blocked(Body::Earth, Vec3::ZERO) {
        return 0.;
    }
    for &body in Body::Sun.children() {
        // Every point on the segment is at most 'length' from the Sun.
        // Inside its surface the original direction is shorter than one.
        if body == Body::Earth
            || (length > Body::Sun.radius() && body.orbit_radius() > length + ray.reach(body))
        {
            continue;
        }
        // For a direct child of the Sun the normal Earth-relative position
        // is its local offset minus Earth's orbit. We already have -Earth.
        if ray.blocked(body, body.orbit_offset(time) + star) {
            return 0.;
        }
    }
    (Body::Earth.orbit_radius() / length).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent of traversal order, orbit bounds and reuse of Earth's
    // position. This is the original all-body electrical shadow query.
    fn full_scan(eye: Vec3, time: f64) -> f64 {
        let delta = Body::Sun.position(time) - eye;
        let length = delta.len().max(Body::Sun.radius());
        let direction = delta * (1. / length);
        for body in Body::ALL {
            if body == Body::Sun {
                continue;
            }
            let r = body.position(time) - eye;
            let along = r.dot(direction);
            if along <= 0. || along >= length || r.cross(direction).len() >= body.radius() {
                continue;
            }
            return 0.;
        }
        (Body::Earth.orbit_radius() / length).powi(2)
    }

    fn compare(eye: Vec3, time: f64) -> bool {
        let expected = full_scan(eye, time);
        assert_eq!(
            flux(eye, time).to_bits(),
            expected.to_bits(),
            "{eye:?}, t={time}"
        );
        expected == 0.
    }

    #[test]
    fn solar_rays_on_both_sides_of_every_limb_match_the_full_scan() {
        for body in Body::ALL {
            if body == Body::Sun {
                continue;
            }
            let r = body.radius();
            let mut dark = 0;
            let mut lit = 0;
            for time in [-1e12, -7.5, 0., 1.25, 86_400., 924_333., 2_206_630., 1e12] {
                let sun = Body::Sun.position(time);
                let center = body.position(time);
                let forward = (center - sun).normalized();
                let right = forward.cross(Vec3::Z).normalized();
                let distance = (center - sun).len();
                let cos = (1. - (r / distance).powi(2)).sqrt();
                // A ray tangent to a body has sin(angle) = r / distance.
                // Try both limbs, two elevations and either side of contact.
                for side in [right, forward.cross(right)] {
                    for sign in [-1., 1.] {
                        for step in [-1e-5, -1e-10, 0., 1e-10, 1e-5] {
                            let ray = forward * cos + side * (sign * (1. + step) * r / distance);
                            let eye = sun + ray * (distance * cos + 2. * r);
                            if compare(eye, time) {
                                dark += 1;
                            } else {
                                lit += 1;
                            }
                        }
                    }
                }
                // A blocker behind the craft must never hide an unobscured Sun.
                compare(center - forward * (2. * r), time);
                compare(center + forward * (2. * r), time);
            }
            assert!(lit > 0 && dark > 0, "{body:?}");
        }
    }

    #[test]
    fn solar_rays_across_orbits_and_inside_the_photosphere_match_the_full_scan() {
        for i in 0..256 {
            let t = f64::from(i) * 3_827_913.125;
            let axis = Vec3::Y.rotated(Vec3::Z, f64::from(i) * 0.27);
            let star = Body::Sun.position(t);
            for body in Body::ALL {
                let eye = body.position(t) + axis * (body.radius() + body.test_altitude());
                compare(eye, t);
            }
            for scale in [0., 0.001, 0.99999, 1., 1.00001] {
                compare(star + axis * (scale * Body::Sun.radius()), t);
            }
        }
    }
}
