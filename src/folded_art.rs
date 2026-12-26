//! Keep the authored exterior and its UV seams on a crushed tank. A long
//! cylinder may have no intermediate rings, so cut through its triangles at
//! the same material stations the procedural shell uses for its creases.
use super::{
    Buckle, Dent, PartCrush, TankBands, V, Vertex, add, cross, imported::TEXTURED, scale, sub, unit,
};

fn between(a: Vertex, b: Vertex, y: f32) -> Vertex {
    // Canonical edge order gives both triangles the same position and UV.
    let (a, b) = if a.pos[1] < b.pos[1] { (a, b) } else { (b, a) };
    let t = (y - a.pos[1]) / (b.pos[1] - a.pos[1]);
    let mut v = a;
    v.pos = add(a.pos, scale(sub(b.pos, a.pos), t));
    v.pos[1] = y;
    let normal = add(a.normal, scale(sub(b.normal, a.normal), t));
    if normal.iter().any(|n| n.abs() > 1e-6) {
        v.normal = unit(normal);
    }
    if a.part & TEXTURED != 0 {
        let uv = |word: u32, shift: u32| (word >> shift) as i16 as f32;
        let mix = |shift| {
            let x = uv(a.color, shift);
            (x + t * (uv(b.color, shift) - x)).round() as i16 as u16 as u32
        };
        v.color = mix(0) | (mix(16) << 16);
    }
    v
}

// Split off one strip at a time, before bending it. The remainder is a
// triangle or a quadrilateral. A strip through the middle corner can have
// five vertices. No division is needed on a coplanar edge.
fn slice(triangle: [Vertex; 3], rows: &[f32], mut emit: impl FnMut([Vertex; 3])) {
    let mut rest = [triangle[0]; 5];
    rest[..3].copy_from_slice(&triangle);
    let mut size = 3;
    let bottom = triangle
        .iter()
        .map(|v| v.pos[1])
        .fold(f32::INFINITY, f32::min);
    let top = triangle
        .iter()
        .map(|v| v.pos[1])
        .fold(f32::NEG_INFINITY, f32::max);
    for &y in rows {
        if y <= bottom {
            break;
        }
        if y >= top {
            continue;
        }
        let mut strip = [rest[0]; 5];
        let mut n = 0;
        let old = rest;
        let mut a = old[size - 1];
        let polygon = &old[..size];
        size = 0;
        for &b in polygon {
            let (p, q) = (a.pos[1] - y, b.pos[1] - y);
            if p * q < 0. {
                let edge = between(a, b, y);
                strip[n] = edge;
                n += 1;
                rest[size] = edge;
                size += 1;
            }
            if q >= 0. {
                strip[n] = b;
                n += 1;
            }
            if q <= 0. {
                rest[size] = b;
                size += 1;
            }
            a = b;
        }
        for i in 2..n {
            emit([strip[0], strip[i - 1], strip[i]]);
        }
    }
    for i in 2..size {
        emit([rest[0], rest[i - 1], rest[i]]);
    }
}

// Pick a point between consecutive stations, keeping any raised or inset
// detail at the same fraction of the local shell radius.
fn sample(depth: f32, top: f32, bottom: f32, point: impl Fn(usize) -> V) -> V {
    let t = ((depth - top) / (bottom - top)).clamp(0., 1.) * Buckle::LAYERS as f32;
    let i = (t as usize).min(Buckle::LAYERS - 1);
    let a = point(i);
    add(a, scale(sub(point(i + 1), a), t - i as f32))
}

pub(super) struct Wall {
    offset: [f32; 2],
    dent: Option<Dent>,
    buckle: Buckle,
    rows: Vec<f32>,
}

impl Wall {
    pub(super) fn new(bands: &TankBands, r: f32, fold: PartCrush, phase: f32) -> Self {
        let inset = fold.radial();
        let top = bands.shoulder + 0.095 * bands.k;
        let (plain, foot) = (bands.plain, bands.foot);
        let dent = (inset > 0.).then(|| Dent {
            top,
            bottom: plain,
            r,
            inward: fold.inset.map(|x| x / inset),
            depth: (1.2 * inset).min(0.25 * r),
        });
        let buckle = Buckle::new((plain, r), (foot, r), fold.axial, phase);
        let mut rows = Vec::with_capacity(2 * Buckle::LAYERS + 1);
        let mut span = |a: f32, b: f32| {
            for i in 0..=Buckle::LAYERS {
                let y = if i == Buckle::LAYERS {
                    -b
                } else {
                    -a - (b - a) * (i as f32 / Buckle::LAYERS as f32)
                };
                if rows.last().is_none_or(|&last| y < last) {
                    rows.push(y);
                }
            }
        };
        if dent.is_some() {
            span(top, plain);
        }
        if plain < foot {
            span(plain, foot);
        }

        Self {
            offset: fold.inset,
            dent,
            buckle,
            rows,
        }
    }

    pub(super) fn bend(&self, v: &mut Vertex) {
        let [ox, oz] = self.offset;
        let (plain, foot, r) = (self.buckle.start.0, self.buckle.end.0, self.buckle.start.1);
        let [x, y, z] = v.pos;
        let (x, z) = (x - ox, z - oz);
        let d = -y;
        // Leave both pinned edges bit-identical to the adjoining rings.
        let p = if d > plain && d < foot {
            let column = self.buckle.column(x.atan2(z));
            sample(d, plain, foot, |i| column[i])
        } else if let Some(dent) = &self.dent
            && d > dent.top
            && d < plain
        {
            let angle = x.atan2(z);
            sample(d, dent.top, plain, |i| dent.point(angle, i as u32).0)
        } else {
            return;
        };
        let fraction = x.hypot(z) / r;
        v.pos = [ox + p[0] * fraction, p[1], oz + p[2] * fraction];
    }

    // A crease has separate normals on both sides.
    pub(super) fn facets(
        &self,
        vertices: &[Vertex],
        source: &[u32],
        limit: usize,
    ) -> Option<Vec<Vertex>> {
        // Each source triangle needs at least three independent vertices.
        if source.len() > limit {
            return None;
        }
        let (plain, foot) = (self.buckle.start.0, self.buckle.end.0);
        let top = self.dent.as_ref().map_or(plain, |dent| dent.top);
        let mut facets = Vec::with_capacity(source.len());
        for tri in source.chunks_exact(3) {
            let points = std::array::from_fn(|i| vertices[tri[i] as usize]);
            slice(points, &self.rows, |mut face| {
                let depth = -(face[0].pos[1] + face[1].pos[1] + face[2].pos[1]) / 3.;
                if (top..foot).contains(&depth) {
                    for v in &mut face {
                        self.bend(v);
                    }
                    let [a, b, c] = face.map(|v| v.pos);
                    let normal = cross(sub(b, a), sub(c, a));
                    if normal.iter().any(|v| v.abs() > 1e-12) {
                        let normal = unit(normal);
                        for v in &mut face {
                            v.normal = normal;
                        }
                    }
                }
                facets.extend(face);
            });
            if facets.len() > limit {
                return None;
            }
        }
        Some(facets)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crease_cuts_keep_winding_area_and_signed_tiling_across_shared_edges() {
        let vertex = |x: f32, y: f32| Vertex {
            pos: [x, y, 0.],
            normal: [0., 0., 1.],
            color: (x * 1024.) as i16 as u16 as u32 | (((y * 1024.) as i16 as u16 as u32) << 16),
            part: TEXTURED | (7 << 8),
            logical: 9,
            slot: 3,
        };
        let a = vertex(-2., -2.);
        let b = vertex(2., -1.);
        let c = vertex(-1., 2.);
        let mut area = 0.;
        slice([a, b, c], &[2., 1., 0., -0.5, -1., -1.5, -2.], |face| {
            let [p, q, r] = face.map(|v| v.pos);
            let twice = cross(sub(q, p), sub(r, p))[2];
            assert!(twice > 0.);
            area += twice;
            for v in face {
                let [x, y, _] = v.pos;
                assert!((v.color as i16 as f32 - 1024. * x).abs() <= 1.);
                assert_eq!((v.color >> 16) as i16 as f32, 1024. * y);
                assert_eq!((v.part, v.logical, v.slot), (a.part, a.logical, a.slot));
            }
        });
        assert!((area - 15.).abs() < 1e-5);
        assert_eq!(between(b, c, 0.), between(c, b, 0.));
    }
}
