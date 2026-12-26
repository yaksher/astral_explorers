//! Map lighting for the selected terrain surface. All positions here come
//! from the displayed ephemeris, including any interpolated camera pose.
use super::{BODIES, Body, Vec3};

// Two moon shadows can fall on the same planet. Keep the two largest
// apparent blockers whose cones can meet its surface or atmosphere.
pub(super) fn shadows(receiver: Body, eyes: &[Vec3; BODIES]) -> [f32; 12] {
    let origin = eyes[receiver as usize];
    let sun = origin - eyes[Body::Sun as usize];
    let distance = sun.len();
    let solar = Body::Sun.radius();
    let radius = receiver.radius();
    let extent = radius + receiver.atmosphere().max(receiver.terrain_bounds().1);
    if distance <= solar + extent {
        return [0.; 12];
    }
    let axis = sun * distance.recip();
    let spread = solar / (distance - solar - extent);
    let mut candidates = [(0., Vec3::ZERO, 0.); 2];
    for body in Body::ALL {
        if body == receiver || body == Body::Sun {
            continue;
        }
        let delta = origin - eyes[body as usize];
        let along = delta.dot(axis);
        let r = body.radius();
        let margin = extent + r;
        if along <= -margin || along >= distance + solar + r {
            continue;
        }
        // Any ray from within the receiver to the solar disc starts
        // within 'extent' of the axis. Bound its extra lateral travel
        // up to the far edge of this blocker before testing the cone.
        let limit = margin + (along + margin) * spread;
        let side = delta.cross(axis);
        if side.dot(side) > limit * limit {
            continue;
        }
        let d2 = delta.dot(delta);
        if d2 <= (r + radius).powi(2) {
            continue;
        }
        let mut candidate = (r * r / d2, delta, r);
        for best in &mut candidates {
            if candidate.0 > best.0 {
                std::mem::swap(best, &mut candidate);
            }
        }
    }
    let mut words = [0.; 12];
    if candidates[0].0 > 0. {
        // Translate in f64 first. Projecting two nearly coincident
        // directions in camera coordinates loses small moons at long range.
        let sphere = |v: Vec3, r: f64| [v.x, v.y, v.z, r].map(|x| (x / radius) as f32);
        words[..4].copy_from_slice(&sphere(sun, solar));
        for (out, (_, center, r)) in words[4..].chunks_exact_mut(4).zip(candidates) {
            out.copy_from_slice(&sphere(center, r));
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::landscape::{Sky, View, terrain_key};
    use Body::{Earth, Europa, Ganymede, Io, Jupiter, Moon, Sun};

    fn alignment(receiver: Body) -> [Vec3; BODIES] {
        let mut eyes = [Vec3::X * 1e14; BODIES];
        let eye = Vec3::Y * (3. * receiver.radius());
        eyes[receiver as usize] = eye;
        eyes[Sun as usize] = eye - Vec3::Y * Earth.orbit_radius();
        eyes
    }

    #[test]
    fn off_axis_penumbra_reaches_the_limb_and_clears_on_camera_cut() {
        let mut eyes = alignment(Earth);
        let view = View {
            axes: [Vec3::X, Vec3::Z, Vec3::Y * -1.],
            size: [1440., 900.],
            focal: 1200.,
            angle: 0.5_f64.to_radians(),
            map: true,
            time: 0.,
        };
        let mut scene = [0.; 92];
        // Both the line to the Sun's center and a parallel ray from
        // Earth's limb miss. A ray to the far solar limb still intersects.
        let offset = Earth.radius() + Moon.radius() + 1_000_000.;
        let moon = Vec3::new(offset, Moon.orbit_radius(), 0.);
        eyes[Moon as usize] = eyes[Earth as usize] - moon;
        Sky::new(&eyes, &view, None).submit_map(&mut scene);
        assert_eq!(scene[46], f32::from(terrain_key(Earth)));
        assert_eq!(scene[59], (Sun.radius() / Earth.radius()) as f32);
        assert_eq!(scene[60], (offset / Earth.radius()) as f32);
        assert_eq!(scene[63], (Moon.radius() / Earth.radius()) as f32);
        assert_eq!(scene[64..68], [0.; 4]);
        for delta in [
            moon + Vec3::X * 2_000_000.,
            Vec3::Y * -Moon.orbit_radius(),
            Vec3::Y * (Earth.orbit_radius() * 2.),
        ] {
            eyes[Moon as usize] = eyes[Earth as usize] - delta;
            Sky::new(&eyes, &view, None).submit_map(&mut scene);
            assert_eq!(scene[56..68], [0.; 12]);
        }
    }

    #[test]
    fn two_largest_moon_shadows_follow_the_globe_in_inertial_axes() {
        let mut eyes = alignment(Jupiter);
        for (body, offset) in [(Io, 0.17), (Europa, 0.4), (Ganymede, -0.3)] {
            let delta = Vec3::new(offset * Jupiter.radius(), body.orbit_radius(), 0.);
            eyes[body as usize] = eyes[Jupiter as usize] - delta;
        }
        let data = shadows(Jupiter, &eyes);
        assert_eq!(data[4], 0.17);
        assert_eq!(data[7], (Io.radius() / Jupiter.radius()) as f32);
        assert_eq!(data[8], -0.3);
        assert_eq!(data[11], (Ganymede.radius() / Jupiter.radius()) as f32);
        let translated = eyes.map(|p| p + Vec3::new(-6e12, 2e12, 1e12));
        assert_eq!(shadows(Jupiter, &translated), data);
        assert_eq!(shadows(Sun, &eyes), [0.; 12]);
        assert_eq!(shadows(Earth, &[Vec3::ZERO; BODIES]), [0.; 12]);
    }

    #[test]
    fn chart_keeps_every_central_transit_over_a_lunar_cycle() {
        let month = (Moon.period().recip() - Earth.period().recip()).recip();
        for (receiver, blocker) in [(Earth, Moon), (Moon, Earth)] {
            let mut crossings = 0;
            let mut clear = 0;
            for i in 0..2048 {
                let t = month * f64::from(i) / 2048.;
                let sun = Sun.relative_position(receiver, t).normalized();
                let eye = sun * (3. * receiver.radius());
                let eyes = Body::ALL.map(|b| eye - b.relative_position(receiver, t));
                let data = shadows(receiver, &eyes);
                let to_body = blocker.relative_position(receiver, t);
                let depth = to_body.dot(sun);
                if depth > 0. && (to_body - sun * depth).len() < blocker.radius() {
                    let r = (blocker.radius() / receiver.radius()) as f32;
                    assert!(data[7] == r || data[11] == r, "{receiver:?} at {t}");
                    crossings += 1;
                }
                clear += usize::from(data == [0.; 12]);
            }
            assert!(
                crossings > 0 && clear > 1900,
                "{receiver:?}, {crossings} central, {clear} clear"
            );
        }
    }
}
