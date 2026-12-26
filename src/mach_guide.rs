//! Small-disturbance Mach geometry. The tunnel fixes the comparison plane.
//! The flight view follows the two visible tangents as the camera turns.
use super::*;
use crate::draw::handle::Perspective;
use astral_explorers::flight::Vec3;

/// Both arguments are in view space. The cone extends in the direction
/// opposite to the airspeed vector. There is no silhouette looking up or
/// down its axis from inside the cone or its backward extension.
pub fn silhouette(origin: Vec3, along: Vec3, mach: f64) -> Option<[Vec3; 2]> {
    if mach <= 1. || origin.z <= 0.2 {
        return None;
    }
    let axis = along * -1.;
    let sine = mach.recip();
    let cosine = (1. - sine * sine).sqrt();
    let axial = axis.dot(origin);
    let transverse = origin - axis * axial;
    let radius = transverse.len();
    if radius * cosine <= axial.abs() * sine {
        return None;
    }
    // For a generator g = axis cos(mu) + n sin(mu), its normal
    // n cos(mu) - axis sin(mu) must be perpendicular to the sight line.
    let base = transverse * radius.recip();
    let fraction = axial * sine / (radius * cosine);
    let center = axis * cosine + base * (sine * fraction);
    let side = axis.cross(base) * (sine * (1. - fraction * fraction).max(0.).sqrt());
    Some([center + side, center - side])
}

pub fn draw(
    g: &mut Canvas,
    cam: &impl Perspective,
    area: Rect,
    origin: Vec3,
    rays: [Vec3; 2],
) -> bool {
    let (x, y) = cam.screen(origin);
    if origin.z <= 0.2 || !area.has(x, y) {
        return false;
    }
    for d in rays {
        // Terminate rays at the near plane or their perspective limit.
        // Projected straight lines have a constant screen direction.
        let t = (origin.z - 0.1) / (-d.z).max(0.001);
        let (u, v) = cam.screen(origin + d * t);
        let len = (u - x).hypot(v - y);
        if len < 1. {
            continue;
        }
        let point = |s: f32| (x + (u - x) / len * s, y + (v - y) / len * s);
        let mut s = 4.;
        while s + 10. < len {
            let b = point(s + 10.);
            if !area.has(b.0, b.1) {
                break;
            }
            g.line(point(s), b, 3., 0x0c111691);
            g.line(point(s), b, 1.5, GOLD);
            s += 17.;
        }
    }
    g.circle(x, y, 3., GOLD);
    true
}

#[test]
fn aero_probe_mach_rays_are_tangent_and_do_not_cross_the_camera() {
    let origin = Vec3::new(6., -4., 24.);
    for mach in [0., 0.8, 1.] {
        assert!(silhouette(origin, Vec3::X, mach).is_none());
    }
    for mach in [1.05, 1.2, 2., 5., 10.] {
        for sign in [-1., 1.] {
            let axis = origin.normalized() * sign;
            assert!(silhouette(origin, axis, mach).is_none());
            let along = Vec3::new(0.5, 1., 0.2 * sign).normalized();
            let [left, right] = silhouette(origin, along, mach).unwrap();
            assert!((left - right).len() > 0.01);
            for ray in [left, right] {
                assert!(ray.dot(along) < 0. && (ray.len() - 1.).abs() < 1e-12);
                assert!((ray.cross(along).len() * mach - 1.).abs() < 1e-12);
                let normal = along - ray * along.dot(ray);
                assert!(normal.dot(origin).abs() < 1e-11);
            }
        }
    }
}
