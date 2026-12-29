//! Convert between the local tangent frames used to draw hardware and
//! the detached observer's body-relative position and inertial directions.
use super::*;
use crate::{draw::rect, free_cam::Pose};

pub(super) struct Tangent {
    pub body: Body,
    pub origin: Vec3,
    pub east: Vec3,
    pub up: Vec3,
    pub south: Vec3,
}

impl Tangent {
    fn pilot(f: &Flight) -> Self {
        let east = f.east();
        let up = f.up();
        Self {
            body: f.body,
            origin: f.pos - f.body.position(f.time),
            east,
            up,
            south: east.cross(up),
        }
    }

    pub fn port(time: f64) -> Self {
        let (sn, cs) = (Body::Earth.angular_speed() * time).sin_cos();
        let up = Vec3::new(sn, cs, 0.);
        Self {
            body: Body::Earth,
            origin: up * flight::EARTH_RADIUS,
            east: Vec3::new(cs, -sn, 0.),
            up,
            south: Vec3::Z,
        }
    }

    fn surface(body: Body, eye: Vec3, time: f64) -> Self {
        let up = eye.normalized();
        let east = if up.z.abs() < 0.99 {
            up.clockwise().normalized()
        } else {
            up.cross(Vec3::Y).normalized()
        };
        // Center shadows on the ground nearby. In space the exhaust pass
        // needs a local origin near the eye, even far above the surface.
        let anchor = if eye.len() > body.radius() + body.terrain_bounds().1 + spaceport::RANGE {
            eye
        } else {
            up * body.radius()
        };
        // Hulls are published in Earth-relative coordinates. Use the same
        // representable origin on both sides, keeping the residual in the
        // camera offset instead of losing small movements at distant moons.
        let center = body.position(time);
        Self {
            body,
            origin: (center + anchor) - center,
            east,
            up,
            south: east.cross(up),
        }
    }

    pub fn local(&self, v: Vec3) -> Vec3 {
        Vec3::new(v.dot(self.east), v.dot(self.up), v.dot(self.south))
    }

    pub fn inertial(&self, v: Vec3) -> Vec3 {
        self.east * v.x + self.up * v.y + self.south * v.z
    }

    fn pose(&self, cam: &Camera) -> Pose {
        Pose {
            body: self.body,
            eye: self.origin + self.inertial(cam.eye),
            right: self.inertial(cam.right),
            up: self.inertial(cam.up),
            forward: self.inertial(cam.forward),
            center: cam.center,
            focal: cam.focal,
        }
    }

    fn camera(&self, pose: &Pose, tip: Vec3) -> Camera {
        Camera {
            eye: self.local(pose.eye - self.origin),
            right: self.local(pose.right),
            up: self.local(pose.up),
            forward: self.local(pose.forward),
            center: pose.center,
            focal: pose.focal,
            tip: self.local(tip),
        }
    }
}

impl Camera {
    pub(crate) fn pilot_pose(&self, f: &Flight) -> Pose {
        Tangent::pilot(f).pose(self)
    }

    pub(crate) fn center_pose(&self, time: f64) -> Pose {
        Tangent::port(time).pose(self)
    }
}

/// Keep the piloted mesh, effects and crew at close range. Beyond it the
/// observer can visit other ships, the campus or a body with no occupants.
pub(crate) fn free_scene(
    g: &mut Canvas,
    pose: &Pose,
    world: Option<&Flight>,
    occupied: bool,
    pilot: bool,
) -> Option<Camera> {
    let time = world.map_or(0., |f| f.time);
    g.scene(1, rect(0., 0., g.w, g.h), time.rem_euclid(4096.) as f32);
    if pilot
        && let Some(f) = world
        && f.body == pose.body
        && !f.pressure_loss()
    {
        let frame = Tangent::pilot(f);
        if (pose.eye - frame.origin).len() < spaceport::RANGE {
            let cam = frame.camera(pose, f.model_tip_offset());
            return Some(draw_pilot(g, cam, f.display_group(), f, PilotTerrain::Flight, None).1);
        }
    }
    if g.i.dt > 0. {
        g.f.terrain.stream_flight();
    }
    let port = Tangent::port(time);
    let near = pose.body == Body::Earth && (pose.eye - port.origin).len() < spaceport::RANGE;
    let frame = if near {
        port
    } else {
        Tangent::surface(pose.body, pose.eye, time)
    };
    let cam = frame.camera(pose, Vec3::ZERO);
    frame.draw_passive(g, &cam, world, occupied, near);
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, test_input};

    #[test]
    fn detached_pilot_keeps_the_off_center_lens_as_the_ship_moves() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test_at(Body::Triton);
        let input = test_input();
        let mut frame = Frame::default();
        let mut g = Canvas::new(&mut frame, &input);
        let area = rect(0., 77., g.w, g.h - 330.);
        let mut camera = FlightCamera::default();
        camera.set_view("orbital", 1.7).unwrap();
        let (_, attached) = pilot_scene(&mut g, area, &mut camera, f.display_group(), &f);
        let pose = attached.pilot_pose(&f);
        assert_eq!(pose.body, Body::Triton);
        assert_ne!(pose.center.1, g.h / 2.);
        let before = f.sample();
        let mut g = Canvas::new(&mut frame, &input);
        let detached = free_scene(&mut g, &pose, Some(&f), true, true).unwrap();
        assert_eq!(before, f.sample());
        assert!((attached.eye - detached.eye).len() < 1e-8);
        assert_eq!(attached.tip, detached.tip);
        f.step_to(0.1);
        let mut g = Canvas::new(&mut frame, &input);
        let moved = free_scene(&mut g, &pose, Some(&f), true, true).unwrap();
        assert!((moved.eye - attached.eye).len() > 10.);
        let fixed = moved.pilot_pose(&f);
        assert!((fixed.eye - pose.eye).len() < 1e-8);
        assert!((fixed.forward - pose.forward).len() < 1e-12);
        assert!((fixed.up - pose.up).len() < 1e-12);
        assert_eq!((fixed.center, fixed.focal), (pose.center, pose.focal));
    }

    #[test]
    fn free_center_tracks_the_campus_and_can_visit_a_remote_ship() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test_at(Body::Pluto);
        f.step_to(45.);
        let input = test_input();
        let mut frame = Frame::default();
        let mut g = Canvas::new(&mut frame, &input);
        let cam = SpaceportCamera::default().draw(&mut g, Some(&f), true, false);
        let campus = cam.center_pose(f.time);
        assert!(cam.center_range() > 100.);
        let attached = g.f.scene;
        let mut g = Canvas::new(&mut frame, &input);
        assert!(free_scene(&mut g, &campus, Some(&f), true, false).is_none());
        assert_eq!(g.f.scene[20..35], attached[20..35]);
        assert!(g.f.model.active_count > 0);

        let mut pose = Pose {
            body: f.body,
            eye: (f.pos - f.body.position(f.time)) + Vec3::Z * 150.,
            forward: Vec3::Z * -1.,
            up: Vec3::Y,
            right: Vec3::X,
            ..campus
        };
        let mut at = |pose: &Pose| {
            let mut g = Canvas::new(&mut frame, &input);
            free_scene(&mut g, pose, Some(&f), true, false);
            assert_eq!(g.f.scene[9], f.body.radius() as f32);
            assert_eq!(g.f.model.active_count, 0);
            // The wider view may also include released stages. The live
            // vessel precedes those fragments in the passive draw list.
            assert_eq!(g.f.model.peers[0].sample(), f.sample());
            assert_eq!(g.f.model.debris[0].draw, Some(0));
            let draw = g.f.model.draws[0];
            let axis = |i| vector(g.f.scene[i..i + 3].try_into().unwrap());
            axis(43) * f64::from(draw.pose[0])
                + axis(46) * f64::from(draw.pose[1])
                + axis(49) * f64::from(draw.pose[2])
        };
        let tip = at(&pose);
        pose.eye = pose.eye + Vec3::X * 0.01;
        assert!((tip - at(&pose) - Vec3::X * 0.01).len() < 2e-5);
        pose.eye = pose.eye + Vec3::Z * 20_000.;
        assert!((at(&pose) - tip).len() > 19_999.);
    }
}
