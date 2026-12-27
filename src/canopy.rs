//! Retain a round parachute for vehicles and a ram-air wing for EVA.
//! Inflation and the changing airstream only update draw poses.
use super::*;
use std::f64::consts::PI;
use vehicle::yaktoron::paraglider;

#[derive(Clone, Copy)]
struct Inflation {
    radius: f64,
    length: f64,
}

impl Inflation {
    fn new(area: f64, opening: f64) -> Self {
        // The simulation publishes effective Cd*A. Assume Cd=1.5 for the
        // visual diameter. Lines extend before the skirt reaches full width.
        let size = (area / (1.5 * PI)).sqrt();
        Self {
            radius: size * opening,
            length: size * opening.sqrt(),
        }
    }

    fn pose(self, anchor: Vec3, trail: Vec3, spread: Vec3) -> [f32; 12] {
        let axis = (trail + spread).normalized();
        let across = if axis.x.abs() < 0.98 {
            Vec3::X
        } else {
            Vec3::Z
        };
        let z = across.cross(axis).normalized();
        self.aligned(anchor, [axis.cross(z), axis, z])
    }

    fn aligned(self, anchor: Vec3, [x, y, z]: [Vec3; 3]) -> [f32; 12] {
        let mut pose = [0.; 12];
        put(&mut pose, 0, anchor);
        put(&mut pose, 3, x * self.radius);
        put(&mut pose, 6, y * self.length);
        put(&mut pose, 9, z * self.radius);
        pose
    }
}

fn retain(model: &mut Model) {
    if model.canopy.is_empty() {
        model.canopy = vehicle::canopy(&mut model.mesh);
        model.revision += 1;
    }
}

fn personal(f: &Flight) -> Option<Inflation> {
    let pack = f.personal_chute()?;
    if f.eva_lost() || pack.opening <= 0. {
        return None;
    }
    let suit = f.suit()?.display_group().instances.first()?;
    Some(Inflation::new(suit.part.spec().chute_area, pack.opening))
}

pub(super) fn personal_length(f: &Flight) -> f64 {
    personal(f).map_or(0., |shape| shape.length)
}

/// The lines initially stream downstream. As the canopy takes the pilot's
/// weight the load becomes mostly vertical, with a bank into each turn.
pub(super) fn personal_axis(f: &Flight) -> Vec3 {
    let (Some(ship), Some(eva)) = (f.suit(), f.eva()) else {
        return f.up();
    };
    let up = ship.up();
    let c = eva.canopy;
    let right = c.heading.cross(up);
    let [left_pull, right_pull] = c.pulls();
    let glide = up
        + right * (0.39 * (right_pull - left_pull))
        + c.heading * (0.06 + 0.13 * c.pitch - 0.20 * c.flare);
    let opening = f.personal_chute().map_or(0., |p| p.opening);
    let stream = ship.surface_velocity().normalized() * -1.;
    let weight = 0.80 * (1. - opening).powi(2);
    (glide * (1. - weight) + stream * weight).normalized()
}

/// The Yaktoron's +Z faces the flight heading and +X is the pilot's left.
pub(super) fn personal_axes(f: &Flight) -> [Vec3; 3] {
    let ship = f.suit().unwrap_or(f);
    let y = personal_axis(f);
    let heading = f.eva().map_or(Vec3::ZERO, |eva| eva.canopy.heading);
    let mut x = y.cross(heading);
    if x.len() < 1e-6 {
        x = y.cross(ship.up().cross(ship.east()));
    }
    let x = x.normalized();
    [x, y, x.cross(y)]
}

/// Return the two lower line junctions so each riser meets its own fan
/// throughout inflation, even as the pilot leans in the harness.
pub(super) fn draw_personal(
    model: &mut Model,
    f: &Flight,
    anchor: Vec3,
    axes: [Vec3; 3],
) -> [Vec3; 2] {
    let shape = personal(f).unwrap();
    let rig = model.rig.as_mut().unwrap();
    if rig.wing.is_empty() {
        rig.wing = paraglider::build(&mut model.mesh);
        model.revision += 1;
    }
    let members = paraglider::pose(&mut model.flex, f.eva().unwrap().canopy.pulls());
    model.draws.push(DebrisDraw {
        first: rig.wing.start,
        count: rig.wing.len() as u32,
        pose: shape.aligned(anchor, axes),
        flex_start: members.start,
        flex_count: members.len() as u32,
    });
    [-1., 1.].map(|side| anchor + axes[0] * (side * shape.radius * f64::from(paraglider::RISER)))
}

/// Return the maximum reach of the cloth and lines from the craft origin.
pub(super) fn draw(
    model: &mut Model,
    cam: &mut Camera,
    camera: Option<&mut FlightCamera>,
    group: &Group,
    f: &Flight,
) -> f64 {
    let open = group.instances.iter().enumerate().filter_map(|(slot, v)| {
        if !v.part.chute() {
            return None;
        }
        let fraction = f.chute_opening(slot);
        (fraction > 0.).then(|| (slot, v, Inflation::new(v.part.spec().chute_area, fraction)))
    });
    let (count, length) = open.clone().fold((0, 0_f64), |(n, max), (_, _, deployed)| {
        (n + 1, max.max(deployed.length))
    });
    if count == 0 {
        return 0.;
    }
    retain(model);

    // The co-rotating atmosphere's velocity is inertial. Put the relative
    // wind, the deformed mounts and the camera in one local tangent frame.
    let up = f.up();
    let east = f.east();
    let south = east.cross(up);
    let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
    let right = local(f.right());
    let nose = local(f.direction());
    let body = |v: Vec3| right * v.x + nose * v.y + right.cross(nose) * v.z;
    let wind = f.surface_velocity() * -1.;
    let trail = if wind.len() > 0.1 {
        local(wind.normalized())
    } else {
        Vec3::Y
    };

    // A small capsule's normal framing crops out a full-size canopy.
    // Keep manual modes unchanged and retain the player's zoom in Auto.
    if let Some(camera) = camera.filter(|c| c.mode == Follow::Auto && f.eva().is_none()) {
        let h = f64::from(group.size.height());
        let scale = ((h + 2.35 * length) / h.max(9.)).max(1.);
        let target = cam.eye + cam.forward * camera.distance + trail * (0.87 * length);
        let eye = target - cam.forward * (camera.distance * scale);
        // Preserve the original camera's terrain clearance from below.
        if eye.y < cam.eye.y {
            cam.eye = Vec3 {
                y: cam.eye.y,
                ..eye
            };
            cam.forward = (target - cam.eye).normalized();
            cam.right = cam.forward.cross(cam.up).normalized();
            cam.up = cam.right.cross(cam.forward);
        } else {
            cam.eye = eye;
        }
        camera.distance = (cam.eye - target).len();
    }

    let mut reach = 0_f64;
    for (i, (slot, v, shape)) in open.enumerate() {
        let offset = if v.part.radial_module() {
            v.part.spec().mount_depth * 0.5
        } else {
            0.
        };
        let [x, y, z] = v.point([0., 0., offset]);
        let p = Vec3::new(x.into(), y.into(), z.into());
        let mount = f.part_poses().get(slot).map_or(p, |pose| pose.point(p));
        let point = cam.tip + body(mount);
        // The scaled reference dome and lines fit within two lengths.
        reach = reach.max(point.len() + 2. * shape.length);
        let anchor = point - cam.eye;
        // Fan out a group of packs so their domes do not occupy one point.
        // Prefer each wall fitting's own azimuth around the relative wind.
        let mut spread = Vec3::ZERO;
        if count > 1 {
            let [x, y, z] = v.direction([0., 0., 1.]);
            let radial = body(Vec3::new(x.into(), y.into(), z.into()));
            let side = radial - trail * trail.dot(radial);
            let angle = 2. * PI * i as f64 / count as f64;
            let outward = if v.part.radial_module() && side.len() > 0.1 {
                side.normalized()
            } else {
                let reference = if trail.x.abs() < 0.98 {
                    Vec3::X
                } else {
                    Vec3::Z
                };
                reference.cross(trail).normalized().rotated(trail, angle)
            };
            spread = outward * (0.65 / (PI / count as f64).sin()).min(1.5);
        }
        model.draws.push(DebrisDraw {
            first: model.canopy.start,
            count: model.canopy.end - model.canopy.start,
            pose: shape.pose(anchor, trail, spread),
            flex_start: 0,
            flex_count: 0,
        });
    }
    reach
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        draw::rect,
        platform::{Frame, test_input},
    };
    use astral_explorers::craft::{Craft, Part};

    fn drop_test(side: bool) -> Flight {
        let mut craft = Craft::empty();
        craft.insert(Part::Capsule, 0).unwrap();
        if side {
            craft.attach(Part::SideChute, 0, 90, 0, 2).unwrap();
        } else {
            craft.insert(Part::Parachute, 0).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.drop_offshore();
        f.pos = f.up() * (flight::EARTH_RADIUS + 600.);
        f.vel = f.body.surface_velocity(f.pos) - f.up() * 24.;
        assert!(f.stage());
        f
    }

    fn view(frame: &mut Frame, f: &Flight) {
        let input = test_input();
        let mut g = Canvas::new(frame, &input);
        let area = rect(0., 77., g.w, g.h - 330.);
        g.scene(1, area, 0.);
        pilot(
            &mut g,
            area,
            &mut FlightCamera::default(),
            f.display_group(),
            f,
        );
        frame
            .model
            .draws
            .retain(|d| frame.model.canopy.contains(&d.first));
    }

    #[test]
    fn inflating_cloth_keeps_the_mesh_and_follows_relative_wind() {
        let mut f = drop_test(false);
        let mut frame = Frame::default();
        view(&mut frame, &f);
        assert!(frame.model.draws.is_empty());
        f.step(0.6);
        view(&mut frame, &f);
        let revision = frame.model.revision;
        let narrow = frame.model.draws[0].pose;
        assert!(narrow[3] > 0. && narrow[3] < narrow[7]);
        f.step(5.5);
        view(&mut frame, &f);
        assert_eq!(revision, frame.model.revision);
        let draw = frame.model.draws[0];
        assert!(draw.pose[3] > 9. * narrow[3]);
        assert!((draw.pose[3] - draw.pose[7]).abs() < 0.02);
        assert!(draw.first as usize >= frame.model.active_count);
        for &i in &frame.model.mesh.indices[frame.model.canopy.start as usize..] {
            let v = frame.model.mesh.vertices[i as usize];
            assert!(v.normal.into_iter().chain(v.pos).all(f32::is_finite));
        }
        f.vel = f.body.surface_velocity(f.pos) + f.east() * 5.;
        view(&mut frame, &f);
        let pose = frame.model.draws[0].pose;
        assert!(pose[6] < -9. && pose[7].abs() < 0.001);
        assert_eq!(revision, frame.model.revision);
    }

    #[test]
    fn radial_packs_use_one_mesh_with_separate_anchors() {
        let mut f = drop_test(true);
        f.step(1.);
        let mut frame = Frame::default();
        view(&mut frame, &f);
        let [a, b] = frame.model.draws.as_slice() else {
            panic!("expected two canopies")
        };
        assert_eq!(a.first, b.first);
        assert_eq!(a.count, b.count);
        assert!((a.pose[0] - b.pose[0]).abs() > Part::Capsule.spec().width);
        assert!(a.pose[6] * b.pose[6] < 0.);
    }
}
