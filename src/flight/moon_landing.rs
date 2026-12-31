//! A short manual final approach over the surveyed ground used by the
//! guided flight. Only the initial pose is prescribed.
use super::*;

pub struct MoonLanding;

impl MoonLanding {
    pub fn craft() -> Craft {
        // Keep the same Eagle cabin, descent deck, leg ring and engine as
        // the guided mission. Cut the launcher and its empty staging rows.
        Craft::lunar()
            .remove_selection(4, false)
            .expect("Saturn V lander")
            .auto_staging()
    }

    pub(crate) fn place(f: &mut Flight) {
        // Body-fixed coordinates of the guided touchdown on the Kaguya
        // descent tile (tracker/51.md). At epoch zero these axes coincide.
        let (x, y) = (-98.21065_f64).to_radians().sin_cos();
        let (z, r) = 0.00843_f64.to_radians().sin_cos();
        let up = Vec3::new(x * r, y * r, -z);
        let right = up.clockwise().normalized();
        f.body = Body::Moon;
        f.attitude.basis = rotation::Basis {
            right,
            nose: up.rotated(right, 10_f64.to_radians()),
        };
        f.attitude.momentum = Vec3::ZERO;
        f.set_sas(true);
        f.set_throttle(0.);
        f.ground.release();

        let center = f.body.center(f.time);
        let ground = f.terrain.height(f.body, up, f.time);
        f.pos = center.r + up * (f.body.radius() + ground + 120.);
        f.ignite();
        // The altimeter reads hull clearance along the terrain normal.
        // Correct twice because we move along the radius on a slope.
        for _ in 0..2 {
            f.pos = f.pos + up * (120. - f.altitude());
        }
        f.vel = center.v + f.body.surface_velocity(f.pos - center.r) - up * 6.;
    }
}
