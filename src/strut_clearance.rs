//! Advisory checks against the neutral assembly mesh. The shaft is a
//! capsule between the visible sockets. Neither foot is a flight collider.
use super::{Model, Vec3, vector};
use crate::vehicle::{self, Brace, Shaft};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StrutHit {
    Part(usize),
    Shaft(usize),
    NewCopy,
}

fn near_segment(p: Vec3, a: Vec3, b: Vec3, r2: f64) -> bool {
    let d = b - a;
    let t = if d.dot(d) > 0. {
        ((p - a).dot(d) / d.dot(d)).clamp(0., 1.)
    } else {
        0.
    };
    let delta = (p - a) - d * t;
    delta.dot(delta) <= r2
}

fn close([a, b]: [Vec3; 2], [c, d]: [Vec3; 2], r2: f64) -> bool {
    // An interior closest pair lies on the common perpendicular.
    // Parallel and degenerate segments need only the endpoint tests.
    let (u, v, w) = (b - a, d - c, c - a);
    let n = u.cross(v);
    let n2 = n.dot(n);
    if n2 > 0. && (0. ..=n2).contains(&w.cross(v).dot(n)) && (0. ..=n2).contains(&w.cross(u).dot(n))
    {
        return w.dot(n).powi(2) <= r2 * n2;
    }
    near_segment(a, c, d, r2)
        || near_segment(b, c, d, r2)
        || near_segment(c, a, b, r2)
        || near_segment(d, a, b, r2)
}

fn touches_face(shaft: Shaft, [a, b, c]: [Vec3; 3]) -> bool {
    let [p, q] = shaft.ends;
    let n = (b - a).cross(c - a);
    let n2 = n.dot(n);
    let r2 = shaft.radius * shaft.radius;
    let edges = [[a, b], [b, c], [c, a]];
    if n2 > 0. {
        let (s, t) = ((p - a).dot(n), (q - a).dot(n));
        // Project the closest point of the segment onto the face. The
        // half-space tests are unchanged by translating along the normal.
        let closest = if s * t <= 0. && s != t {
            p + (q - p) * (s / (s - t))
        } else if s.abs().min(t.abs()).powi(2) > r2 * n2 {
            return false;
        } else if s.abs() < t.abs() {
            p
        } else {
            q
        };
        if edges
            .into_iter()
            .all(|[x, y]| (y - x).cross(closest - x).dot(n) >= 0.)
        {
            return true;
        }
    }
    edges.into_iter().any(|edge| close(shaft.ends, edge, r2))
}

fn touches_shaft(a: Shaft, b: Shaft) -> bool {
    let r2 = (a.radius + b.radius).powi(2);
    // Braces may fan out from a common fitting. A near-duplicate
    // can still run through the other rod beyond the socket.
    if let Some(joint) = a.ends.into_iter().find(|p| b.ends.contains(p)) {
        return a
            .beyond_socket(joint)
            .zip(b.beyond_socket(joint))
            .is_some_and(|(x, y)| close(x, y, r2));
    }
    close(a.ends, b.ends, r2)
}

impl Model {
    fn strut_hit(&self, slots: [usize; 2], shaft: Shaft, own: Option<usize>) -> Option<StrutHit> {
        let vertices = &self.mesh.vertices;
        let indices = self.hardware_triangles();
        let mut index = self.editor_pick.borrow_mut();
        index.prepare(self.revision, vertices, indices);
        let parked = self.instances.iter().take_while(|p| p.floating).count();
        for range in index.shaft_ranges(shaft) {
            let slot = vertices[indices[range.start] as usize].slot as usize;
            if slot < parked || slots.contains(&slot) {
                continue;
            }
            for tri in indices[range].as_chunks::<3>().0 {
                if touches_face(shaft, tri.map(|i| vector(vertices[i as usize].pos))) {
                    return Some(StrutHit::Part(slot - parked));
                }
            }
        }
        for (i, other) in self.strut_shafts.iter().enumerate() {
            if own != Some(i) && touches_shaft(shaft, *other) {
                return Some(StrutHit::Shaft(i));
            }
        }
        None
    }

    pub(crate) fn installed_strut_hits(&self) -> &[Option<StrutHit>] {
        self.strut_hits.get_or_init(|| {
            self.struts
                .iter()
                .zip(&self.strut_shafts)
                .enumerate()
                .map(|(i, ((slots, _), shaft))| self.strut_hit(*slots, *shaft, Some(i)))
                .collect()
        })
    }

    /// The seed was picked from a triangle. Check every copied foot
    /// against fixed material on its own pad slot, including the shared
    /// end. The envelope alone includes holes and moving components.
    pub(crate) fn preview_struts(
        &self,
        proposed: impl Iterator<Item = Brace>,
    ) -> Result<Option<StrutHit>, &'static str> {
        let parked = self.instances.iter().take_while(|p| p.floating).count();
        let vertices = &self.mesh.vertices;
        let indices = self.hardware_triangles();
        let mut shafts = Vec::new();
        let mut warning = None;
        for (i, (slots, points)) in proposed.enumerate() {
            let slots = slots.map(|s| s + parked);
            let (shaft, seated) = vehicle::preview_shaft(vertices, indices, (slots, points));
            if i != 0 && !seated {
                return Err("No matching surface. Try Single copy");
            }
            warning = warning.or_else(|| self.strut_hit(slots, shaft, None));
            if warning.is_none() && shafts.iter().any(|&s| touches_shaft(shaft, s)) {
                warning = Some(StrutHit::NewCopy);
            }
            shafts.push(shaft);
        }
        Ok(warning)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_socket_allows_fanning_but_detects_overlapping_rods() {
        let a = Shaft {
            ends: [Vec3::ZERO, Vec3::X],
            radius: 0.046,
        };
        let mut b = Shaft {
            ends: [Vec3::Y, Vec3::ZERO],
            ..a
        };
        assert!(!touches_shaft(a, b));
        b.ends[0] = Vec3::X + Vec3::Y * 0.002;
        assert!(touches_shaft(a, b));
        assert!(touches_shaft(b, a));
    }

    #[test]
    fn segment_pairs_cover_tangency_reversal_and_collapse() {
        let v = Vec3::new;
        let a = [v(0., 0., 0.), v(1., 0., 0.)];
        for (b, r2, hit) in [
            ([v(0.5, -1., 1.), v(0.5, 1., 1.)], 1., true),
            ([v(0.5, -1., 1.), v(0.5, 1., 1.)], 0.999, false),
            ([v(0., -1e-7, 0.), v(1., 1e-7, 0.)], 0., true),
            ([v(0.5, 0.25, 0.); 2], 0.0625, true),
            ([v(2., 0., 0.); 2], 0.5, false),
        ] {
            for x in [a, [a[1], a[0]]] {
                for y in [b, [b[1], b[0]]] {
                    assert_eq!(close(x, y, r2), hit);
                    assert_eq!(close(y, x, r2), hit);
                }
            }
        }
    }

    #[test]
    fn shaft_faces_cover_piercing_edges_and_degeneracy() {
        let v = Vec3::new;
        let face = [v(0., 0., 0.), v(1., 0., 0.), v(0., 1., 0.)];
        let cases = [
            ([v(0.25, 0.25, -1.), v(0.25, 0.25, 1.)], 0., true),
            ([v(0.25, 0.25, 0.125), v(0.5, 0.25, 0.125)], 0.125, true),
            ([v(0.25, 0.25, 0.125), v(0.5, 0.25, 0.125)], 0.124, false),
            ([v(0.5, -0.125, 0.); 2], 0.125, true),
        ];
        let turn = |p: Vec3| v(p.z + 8., p.x - 4., p.y + 2.);
        for (ends, radius, hit) in cases {
            for ends in [ends, [ends[1], ends[0]]] {
                let shaft = Shaft { ends, radius };
                assert_eq!(touches_face(shaft, face), hit);
                assert_eq!(touches_face(shaft, [face[2], face[1], face[0]]), hit);
                assert_eq!(
                    touches_face(
                        Shaft {
                            ends: ends.map(turn),
                            radius
                        },
                        face.map(turn)
                    ),
                    hit
                );
            }
        }
        assert!(touches_face(
            Shaft {
                ends: [v(0.5, 0., 0.); 2],
                radius: 0.
            },
            [face[0], face[0], face[1]],
        ));
    }
}
