//! Bounds for neutral assembly picking. The hardware mesh is retained until
//! an edit changes its revision. Traverse contiguous physical-copy index
//! runs in the original order, skipping only conservative bounding boxes.
use super::*;

#[derive(Default)]
pub(super) struct Index {
    revision: Option<u64>,
    ranges: Vec<Range>,
}

struct Range {
    first: usize,
    end: usize,
    low: [f64; 3],
    high: [f64; 3],
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

impl Range {
    fn new(vertices: &[Vertex], first: usize, end: usize, min: u32, max: u32) -> Self {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for vertex in &vertices[min as usize..=max as usize] {
            for (j, coord) in vertex.pos.into_iter().map(f64::from).enumerate() {
                low[j] = low[j].min(coord);
                high[j] = high[j].max(coord);
            }
        }
        for j in 0..3 {
            // The stored coordinates are f32; expanding by a small relative
            // amount avoids rejecting exact triangle-edge ties at a box face.
            let pad = 1e-6 * (1. + low[j].abs().max(high[j].abs()));
            low[j] -= pad;
            high[j] += pad;
        }
        Self {
            first,
            end,
            low,
            high,
        }
    }

    fn intersects(
        &self,
        origin: [f64; 3],
        direction: [f64; 3],
        mut near: f64,
        mut far: f64,
        pad: f64,
    ) -> bool {
        for j in 0..3 {
            let (o, d) = (origin[j], direction[j]);
            let (low, high) = (self.low[j] - pad, self.high[j] + pad);
            if d == 0. {
                if o < low || o > high {
                    return false;
                }
            } else {
                let a = (low - o) / d;
                let b = (high - o) / d;
                near = near.max(a.min(b));
                far = far.min(a.max(b));
                if near > far {
                    return false;
                }
            }
        }
        true
    }
}

impl Index {
    pub(super) fn prepare(&mut self, revision: u64, vertices: &[Vertex], indices: &[u32]) {
        if self.revision == Some(revision) {
            return;
        }
        self.revision = Some(revision);
        self.ranges.clear();
        let mut first = 0;
        let mut prior = None;
        let mut min = u32::MAX;
        let mut max = 0;
        for (i, tri) in indices.chunks_exact(3).enumerate() {
            let slot = vertices[tri[0] as usize].slot;
            if prior.is_some_and(|old| old != slot) {
                self.ranges
                    .push(Range::new(vertices, first, i * 3, min, max));
                first = i * 3;
                min = u32::MAX;
                max = 0;
            }
            prior = Some(slot);
            for &id in tri {
                min = min.min(id);
                max = max.max(id);
            }
        }
        if prior.is_some() {
            self.ranges
                .push(Range::new(vertices, first, indices.len(), min, max));
        }
    }

    pub(super) fn shaft_ranges(
        &self,
        shaft: vehicle::Shaft,
    ) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
        let [a, b] = shaft.ends;
        let d = b - a;
        self.ranges.iter().filter_map(move |r| {
            r.intersects([a.x, a.y, a.z], [d.x, d.y, d.z], 0., 1., shaft.radius)
                .then_some(r.first..r.end)
        })
    }

    pub(super) fn hit(
        &self,
        vertices: &[Vertex],
        indices: &[u32],
        o: Vec3,
        d: Vec3,
    ) -> Option<(usize, f64)> {
        self.face(vertices, indices, o, d).map(|(i, t, _)| (i, t))
    }

    pub(super) fn face(
        &self,
        vertices: &[Vertex],
        indices: &[u32],
        o: Vec3,
        d: Vec3,
    ) -> Option<(usize, f64, Vec3)> {
        let mut best = f64::INFINITY;
        let mut hit = None;
        let origin = [o.x, o.y, o.z];
        let direction = [d.x, d.y, d.z];
        for range in &self.ranges {
            if !range.intersects(origin, direction, 0.1, best, 0.) {
                continue;
            }
            for tri in indices[range.first..range.end].chunks_exact(3) {
                // Exactly the two-sided test and strict nearest-hit tie rule
                // used by Model::nearest_tag for articulated flight picking.
                let a = vector(vertices[tri[0] as usize].pos);
                let b = vector(vertices[tri[1] as usize].pos) - a;
                let c = vector(vertices[tri[2] as usize].pos) - a;
                let h = d.cross(c);
                let det = b.dot(h);
                if det.abs() < 1e-10 {
                    continue;
                }
                let to = o - a;
                let u = to.dot(h) / det;
                if !(0. ..=1.).contains(&u) {
                    continue;
                }
                let q = to.cross(b);
                let w = d.dot(q) / det;
                if w < 0. || u + w > 1. {
                    continue;
                }
                let distance = c.dot(q) / det;
                if distance > 0.1 && distance < best {
                    best = distance;
                    let normal = b.cross(c);
                    hit = Some((
                        tri[0] as usize,
                        distance,
                        if normal.dot(d) > 0. {
                            normal * -1.
                        } else {
                            normal
                        },
                    ));
                }
            }
        }
        hit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::rect;
    use crate::platform::{Frame, test_input};

    fn exact(model: &Model, o: Vec3, d: Vec3) {
        let canonical = |hit: Option<(&Vertex, f64)>| {
            hit.map(|(v, t)| (v as *const Vertex as usize, v.logical, v.slot, t.to_bits()))
        };
        assert_eq!(
            canonical(model.surface_hit(o, d)),
            canonical(model.nearest_tag(o, d, |i| vector(model.mesh.vertices[i as usize].pos))),
            "{o:?}, {d:?}"
        );
    }

    #[test]
    fn neutral_mesh_index_retains_edge_parallel_degenerate_and_tie_semantics() {
        let mut model = Model::default();
        for (slot, z, points) in [
            (0, 0., [[0., 0.], [0., 0.], [0., 0.]]), // degenerate
            (1, 0., [[-1., -1.], [1., -1.], [0., 1.]]),
            (2, 0., [[0., 1.], [1., -1.], [-1., -1.]]), // coincident opposite winding
            (3, -1., [[-1., -1.], [1., -1.], [0., 1.]]),
        ] {
            for [x, y] in points {
                model.mesh.vertices.push(Vertex {
                    pos: [x, y, z],
                    normal: [0., 0., 1.],
                    color: 0,
                    part: 0,
                    logical: slot,
                    slot,
                });
            }
        }
        model.mesh.indices.extend(0..12);
        model.pick_count = 12;
        model.revision = 1;
        for p in [
            Vec3::new(0., 0., 2.),
            Vec3::new(0., 1., 2.),
            Vec3::new(-1., -1., 2.),
            Vec3::new(1., -1., 2.),
            Vec3::new(0.5, 0., 2.),
            Vec3::new(1.0000001, -1., 2.),
            Vec3::new(0., 0., -2.),
        ] {
            for d in [
                Vec3::Z * -1.,
                Vec3::Z,
                Vec3::X,
                Vec3::ZERO,
                Vec3::new(0., 1e-14, -1.),
            ] {
                exact(&model, p, d);
            }
        }
        let (first, _) = model
            .surface_hit(Vec3::new(0., 0., 2.), Vec3::Z * -1.)
            .unwrap();
        assert_eq!(first.slot, 1);
        // Replacing the mesh with a new revision must not retain its old box.
        for v in &mut model.mesh.vertices {
            v.pos[0] += 20.;
        }
        model.revision += 1;
        assert!(
            model
                .surface_hit(Vec3::new(0., 0., 2.), Vec3::Z * -1.)
                .is_none()
        );
        exact(&model, Vec3::new(20., 0., 2.), Vec3::Z * -1.);
    }

    #[test]
    fn actual_assembly_index_matches_exhaustive_picks_in_both_hangars() {
        let designs = [
            Craft::default(),
            Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(96))).unwrap(),
        ];
        let mut frame = Frame::default();
        let input = test_input();
        let bay = rect(0., 64., input.width, input.height - 104.);
        for craft in &designs {
            let report = craft.check();
            let mut visible = vec![Instance {
                index: 1 << 23,
                floating: true,
                x: 8.,
                ..report.instances()[0]
            }];
            visible.extend_from_slice(report.instances());
            for horizontal in [false, true] {
                for yaw in [0., 0.39, 1.6] {
                    let orbit = Orbit {
                        horizontal,
                        yaw,
                        elevation: 0.3,
                        ..Orbit::assembly(horizontal)
                    };
                    let camera = BayView::on_deck(report.size).draw(
                        &mut Canvas::new(&mut frame, &input),
                        bay,
                        &orbit,
                        &visible,
                        std::iter::empty(),
                        false,
                    );
                    for i in (0..visible.len()).step_by((visible.len() / 12).max(1)) {
                        let [x, y, z] = visible[i].center();
                        let (mx, my) = camera.project(x, -y, z);
                        for (dx, dy) in [(0., 0.), (1., 0.), (0., 1.), (12., -12.)] {
                            let (o, d) = camera.ray(mx + dx, my + dy);
                            exact(&frame.model, o, d);
                        }
                    }
                }
            }
        }
    }
}
