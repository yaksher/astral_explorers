//! The two stock practice approaches. Keep the independent fast_ground
//! reference free to catch changes to placement as well as to flight.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LunarApproach {
    Vertical,
    Angled,
}

impl LunarApproach {
    pub fn craft() -> Craft {
        let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
        let mut dry = craft.config(1).unwrap();
        dry.fuel = 0;
        dry.oxidizer = 0;
        craft.set_config(1, dry).unwrap();
        craft
    }

    pub(crate) fn place(self, f: &mut Flight) {
        f.ignite();
        f.ground.release();
        f.set_throttle(0.);
        f.set_sas(false);
        f.attitude.momentum = Vec3::ZERO;
        f.body = Body::Moon;

        // Aim both at the same unmodified site in the rotating terrain
        // frame. Clearance is measured from the hull, not its mass centre.
        let survey = f.terrain.survey(f.body, Vec3::Y, 0.);
        let n = survey.normal;
        let lateral = n.cross(Vec3::Z).normalized();
        let (speed, side, gap): (f64, f64, f64) = match self {
            Self::Vertical => (8000., 0., 8.),
            Self::Angled => (4800., 6400., 4.8),
        };
        f.attitude.basis = rotation::Basis {
            right: lateral,
            nose: n,
        };
        let site = Vec3::Y * (f.body.radius() + survey.surface.floor(f.body));
        f.pos = f.body.position(0.) + site + lateral * (-side * gap / speed);
        for _ in 0..4 {
            let props = f.airframe.properties(&f.stages);
            let current = f.sweep(props, Some(Vec3::ZERO)).gap(f.arc(), 0.);
            f.pos = f.pos + n * (gap - current);
        }
        f.vel = f.body.velocity(0.)
            + f.body.surface_velocity(f.pos - f.body.position(0.))
            + lateral * side
            - n * speed;
    }
}
