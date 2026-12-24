//! Trace an alternate route through the actual sockets and member
//! centres. Leave socket colours visible inside the blue rings.
use super::*;
use astral_explorers::{
    craft::Group,
    flight::{AttachmentLoad, PartPose, PathLink, Vec3},
};

type Point = (f32, f32);

pub fn kind(load: &AttachmentLoad) -> &'static str {
    if load.strut.is_some() {
        "STRUT"
    } else if load.weld {
        "WELD"
    } else {
        "MOUNT"
    }
}

/// A rod has different axial ratings in the two directions. Show which
/// one is carrying the load, reserving the full resultant for other joints.
pub fn force_kn(load: &AttachmentLoad) -> (f64, &'static str) {
    if load.strut.is_none() {
        return (load.force.len() * 0.001, "");
    }
    let axial = load.force.dot(load.normal) * 0.001;
    let label = if axial.abs() < 0.005 {
        ""
    } else if axial < 0. {
        " push"
    } else {
        " pull"
    };
    (axial.abs(), label)
}

pub fn strut_marker(g: &mut Canvas, x: f32, y: f32, hue: Color) {
    g.fill(rect(x - 4., y - 4., 8., 8.), hue);
}

pub fn geometry(link: PathLink, group: &Group, poses: &[PartPose]) -> (Vec3, [Vec3; 2]) {
    let [a, b] = link
        .slots
        .map(|slot| poses.get(slot).copied().unwrap_or(PartPose::IDENTITY));
    if let Some([p, q]) = link.strut {
        let ends = [a.point(p), b.point(q)];
        return ((ends[0] + ends[1]) * 0.5, ends);
    }
    let center = |slot: usize| {
        let [x, y, z] = group.instances[slot].center().map(f64::from);
        Vec3::new(x, y, z)
    };
    let [p, q] = link.slots.map(center);
    (
        (a.point(link.socket) + b.point(link.socket)) * 0.5,
        [a.point(p), b.point(q)],
    )
}

pub fn trace(
    g: &mut Canvas,
    selected: &AttachmentLoad,
    path: impl Iterator<Item = PathLink>,
    group: &Group,
    poses: &[PartPose],
    project: impl Fn(Vec3) -> Option<Point>,
) {
    let direct = PathLink::from(selected);
    for (link, color) in path.map(|p| (p, BLUE)).chain([(direct, GOLD)]) {
        let (joint, ends) = geometry(link, group, poses);
        let Some((x, y)) = project(joint) else {
            continue;
        };
        for end in ends {
            let Some(center) = project(end) else {
                continue;
            };
            let dx = center.0 - x;
            let dy = center.1 - y;
            let length = (dx * dx + dy * dy).sqrt();
            if length > 10. {
                let end = (x + 10. * dx / length, y + 10. * dy / length);
                g.line(center, end, 4.5, INK);
                g.line(center, end, 2.2, color);
            }
        }
        if color == BLUE {
            g.ring(x, y, 10., 3.8, INK);
            g.ring(x, y, 10., 1.8, BLUE);
        }
    }
}
