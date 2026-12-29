//! A brace has two surface-mounted feet and a tube between their sockets.
use super::*;

pub type Brace = ([usize; 2], [Vec3; 2]);

fn vector([x, y, z]: V) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

// The vertices are relative to the anchor. Project the origin into the
// triangle, or onto the closest edge when the projection falls outside.
fn closest_weights(p: [Vec3; 3], normal: Vec3) -> [f64; 3] {
    let [a, b, c] = p;
    let areas = [b.cross(c), c.cross(a), a.cross(b)].map(|v| v.dot(normal));
    if areas.iter().all(|&w| w >= 0.) {
        return areas.map(|w| w / normal.dot(normal));
    }
    let mut best = f64::INFINITY;
    let mut weights = [0.; 3];
    for (i, j) in [(0, 1), (1, 2), (2, 0)] {
        let edge = p[j] - p[i];
        let t = (-p[i].dot(edge) / edge.dot(edge)).clamp(0., 1.);
        let delta = p[i] + edge * t;
        let d2 = delta.dot(delta);
        if d2 < best {
            best = d2;
            weights = [0.; 3];
            weights[i] = 1. - t;
            weights[j] = t;
        }
    }
    weights
}

// Recover the point and smooth normal of the nearest face on this copy,
// including trim and imported parts. Saved anchors have mm precision.
fn surface(vertices: &[Vertex], hull: &[[u32; 3]], slot: u32, point: Vec3) -> Option<(Vec3, Vec3)> {
    // generate() emits a contiguous run of triangles per slot. Each
    // detached body has its own numbering, starting again at zero.
    let host = |tri: &[u32; 3]| vertices[tri[0] as usize].slot;
    let start = hull.partition_point(|t| host(t) < slot);
    let mut best = f64::INFINITY;
    let mut hit = None;
    for tri in hull[start..].iter().take_while(|t| host(t) == slot) {
        let face = tri.map(|i| &vertices[i as usize]);
        if face[0].part & MOVING_FITTINGS != 0 {
            continue;
        }
        let p = face.map(|v| vector(v.pos) - point);
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        if n.dot(n) == 0. {
            continue;
        }
        let [u, v, w] = closest_weights(p, n);
        let blend = |[a, b, c]: [Vec3; 3]| a * u + b * v + c * w;
        let delta = blend(p);
        let d2 = delta.dot(delta);
        if d2 < best {
            best = d2;
            let smooth = blend(face.map(|v| vector(v.normal)));
            let axis = if smooth.dot(smooth) > 1e-12 {
                smooth
            } else {
                n
            };
            hit = Some((point + delta, axis.normalized()));
        }
    }
    hit
}

const SOCKET_HEIGHT: f32 = 0.125;
const SOCKET_RADIUS: f32 = 0.085;
const SHAFT_RADIUS: f32 = 0.046;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shaft {
    pub ends: [Vec3; 2],
    pub radius: f64,
}

impl Shaft {
    /// The first cross-section clear of the shared socket, including
    /// the round end of the clearance capsule.
    pub(crate) fn beyond_socket(self, joint: Vec3) -> Option<[Vec3; 2]> {
        let end = self.ends[usize::from(self.ends[0] == joint)];
        let offset = end - joint;
        let length = offset.len();
        let trim = self.radius * (1. + f64::from(SOCKET_RADIUS / SHAFT_RADIUS));
        (length > trim).then(|| [joint + offset * (trim / length), end])
    }
}

// The placement preview, installed warning and visible tube must agree
// on the raised sockets, including the reduced fittings on short braces.
struct Fittings {
    axes: [V; 2],
    sockets: [V; 2],
    size: f32,
    seated: bool,
}

fn xyz(p: Vec3) -> V {
    [p.x as f32, p.y as f32, p.z as f32]
}

impl Fittings {
    fn new(vertices: &[Vertex], indices: &[u32], (slots, points): Brace) -> Self {
        let faces = indices.as_chunks::<3>().0;
        let size = ((points[1] - points[0]).len() as f32 / 0.6).min(1.);
        let mut seated = true;
        let axes = [0, 1].map(|i| {
            if let Some((point, normal)) = surface(vertices, faces, slots[i] as u32, points[i]) {
                // Allow the two roundings of a copied millimetre anchor
                // and the final conversion through the mesh coordinates.
                seated &= (point - points[i]).len() <= 0.002;
                xyz(normal)
            } else {
                seated = false;
                xyz((points[1 - i] - points[i]).normalized())
            }
        });
        let sockets = [0, 1].map(|i| add(xyz(points[i]), scale(axes[i], SOCKET_HEIGHT * size)));
        Self {
            axes,
            sockets,
            size,
            seated,
        }
    }

    fn shaft(&self) -> Shaft {
        Shaft {
            ends: self.sockets.map(vector),
            radius: f64::from(SHAFT_RADIUS * self.size),
        }
    }
}

pub(crate) fn preview_shaft(vertices: &[Vertex], indices: &[u32], brace: Brace) -> (Shaft, bool) {
    let fit = Fittings::new(vertices, indices, brace);
    (fit.shaft(), fit.seated)
}

impl Builder<'_> {
    fn strut_foot(&mut self, point: V, axis: V, size: f32, slot: u32) {
        let first = self.out.vertices.len();
        self.lathe(&[
            (-0.025, 0., INK),
            (-0.025, 0.132, IRON),
            (0.024, 0.132, STEEL),
            (0.048, 0.112, INK),
            (0.048, 0.081, GOLD),
            (0.085, 0.081, INK),
            (0.085, 0.072, PANEL),
            (SOCKET_HEIGHT, SOCKET_RADIUS, PANEL),
            (0.167, 0.073, STEEL),
            (0.197, 0.042, STEEL),
            (0.209, 0., 0),
        ]);
        let reference = if axis[0].abs() < 0.9 {
            [1., 0., 0.]
        } else {
            [0., 0., 1.]
        };
        let u = unit(cross(axis, reference));
        let v = cross(u, axis);
        let orient = |[x, y, z]: V| add(add(scale(v, x), scale(axis, -y)), scale(u, z));
        for vertex in &mut self.out.vertices[first..] {
            vertex.slot = slot;
            vertex.pos = add(point, scale(orient(vertex.pos), size));
            vertex.normal = orient(vertex.normal);
        }
    }
}

/// Only search the current hull, before links or scenery are added.
/// Each end ring follows its own host under flex, including after staging.
pub fn append_strut(out: &mut Mesh, hull: std::ops::Range<usize>, (slots, points): Brace) -> Shaft {
    let start = out.vertices.len();
    let fit = Fittings::new(&out.vertices, &out.indices[hull], (slots, points));
    let tube = fit.shaft();
    let mut b = Builder {
        out,
        origin: [0.; 3],
        part: 0,
        sides: 10,
    };
    let tags = slots.map(|slot| slot as u32);
    for i in [0, 1] {
        b.strut_foot(xyz(points[i]), fit.axes[i], fit.size, tags[i]);
    }
    let shaft = b.out.vertices.len();
    let [a, z] = fit.sockets;
    b.tube(a, z, tube.radius as f32, PANEL);
    for pair in b.out.vertices[shaft..].chunks_exact_mut(2) {
        pair[0].slot = tags[0];
        pair[1].slot = tags[1];
    }
    for vertex in &mut b.out.vertices[start..] {
        vertex.logical = 1 << 30;
    }
    tube
}

/// Add a short structural stand-off to the visible skin. The jet's
/// valve housing can turn sideways to fire axially or tangentially.
/// Leave hand-translated hardware and detached nozzles alone.
pub(crate) fn append_jet_mounts(out: &mut Mesh, hull: std::ops::Range<usize>, parts: &[Instance]) {
    for (slot, &jet) in parts.iter().enumerate() {
        if !jet.part.jet() || jet.floating || !jet.part.spec().model.is_empty() {
            continue;
        }
        let Some((host, seat)) = parts[..slot]
            .iter()
            .enumerate()
            .find_map(|(i, &p)| p.jet_seat(jet).map(|seat| (i, vector(seat))))
        else {
            continue;
        };
        let faces = out.indices[hull.clone()].as_chunks::<3>().0;
        let Some((foot, _)) = surface(&out.vertices, faces, host as u32, seat) else {
            continue;
        };

        let head = vector(jet.point([0., -0.34 * jet.part.spec().jet_shoulder(), 0.]));
        let r = 0.5 * jet.width();
        let shaft = head - foot;
        let len = shaft.len() as f32;
        if len < 0.005 * r || len > jet.height() + parts[host].width() * 0.5 {
            continue;
        }
        let axis = shaft.normalized();
        let foot = foot - axis * f64::from(0.22 * r);
        let xyz = |p: Vec3| [p.x as f32, p.y as f32, p.z as f32];
        let mut b = Builder {
            out,
            origin: [0.; 3],
            part: 0,
            sides: 10,
        };
        let start = b.out.vertices.len();
        b.tube(xyz(foot), xyz(head), 0.48 * r, IRON);
        // The two end rings ride their own copies under bending.
        for ring in b.out.vertices[start..].chunks_exact_mut(2) {
            ring[0].slot = host as u32;
            ring[1].slot = slot as u32;
            for v in ring {
                v.logical = jet.index as u32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::{Craft, Pose};

    #[test]
    fn strut_feet_face_the_rotated_taper_and_tank_cap() {
        let mut craft = Craft::decode("KSP7 0 IaFa").unwrap();
        let report = craft.check();
        let parts = report.instances();
        // Halfway between stiffeners on the 55° taper, then the flat tank end.
        let angle = PI / 16.;
        let h = parts[0].part.spec().height;
        let r = 0.9375 * (PI / 48.).cos();
        let points = [
            vector(parts[0].point(at(angle, 0.5 * h, r))),
            vector(parts[1].point([0.25, -parts[1].part.spec().height, 0.])),
        ];
        craft = craft.with_strut([0, 1], points).unwrap();
        craft
            .set_pose(
                0,
                Pose {
                    rotation: [17, 33, 48],
                    ..Pose::default()
                },
            )
            .unwrap();
        let report = craft.check();
        let parts = report.instances();
        let points = craft.struts()[0].points(parts);
        let (s, c) = 55_f32.to_radians().sin_cos();
        let expected = [
            vector(parts[0].direction([angle.sin() * s, c, angle.cos() * s])),
            vector(parts[1].direction([0., -1., 0.])),
        ];
        let mut mesh = Mesh::default();
        build(&mut mesh, parts, false, &[], &[], None);
        let first = mesh.vertices.len();
        let hull = 0..mesh.indices.len();
        let (preview, _) = preview_shaft(&mesh.vertices, &mesh.indices, ([0, 1], points));
        let shaft = append_strut(&mut mesh, hull, ([0, 1], points));
        assert_eq!(preview, shaft);
        let sockets = shaft.ends;
        for i in [0, 1] {
            let offset = sockets[i] - points[i];
            // The tessellated taper interpolates normals across 7.5° sectors.
            assert!(offset.normalized().dot(expected[i]) > 1_f64.to_radians().cos());
            // The circular underside is perpendicular to the host normal.
            let base = mesh.vertices[first..]
                .iter()
                .filter(|v| v.slot == i as u32 && v.color == INK);
            assert!(
                base.clone()
                    .any(|v| vector(v.normal).dot(expected[i]) < -0.999)
            );
        }
    }

    #[test]
    fn strut_on_parallel_walls_raises_both_ends_of_the_tube() {
        let craft = Craft::decode("KSP7 0 BaBa").unwrap();
        let report = craft.check();
        let parts = report.instances();
        let angle = 1.1;
        let points = [0, 1].map(|i| vector(parts[i].point(at(angle, 0.85, 0.625))));
        let mut mesh = Mesh::default();
        build(&mut mesh, parts, false, &[], &[], None);
        let hull = 0..mesh.indices.len();
        let sockets = append_strut(&mut mesh, hull, ([0, 1], points)).ends;
        let radial = vector(at(angle, 0., 1.));
        for i in [0, 1] {
            let raised = sockets[i] - points[i];
            assert!((raised - radial * f64::from(SOCKET_HEIGHT)).len() < 0.0001);
        }
        assert!((sockets[1] - sockets[0] - (points[1] - points[0])).len() < 1e-5);
    }
}
