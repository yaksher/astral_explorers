//! A retained triangular shell. Relief is sampled by unit direction so
//! adjacent facets meet even at a pole and across the original twenty faces.
use super::*;

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn texture([x, y, z]: V, f: f32, seed: f32) -> f32 {
    let u = (x * 1.7 + z * 0.8 - y) * f;
    let v = (x * 0.41 + y * 1.6 + z) * f;
    let w = (z * 1.8 - x * 0.9 + y * 0.12) * f;
    ((u + seed).sin() * (v + seed * 1.17).cos() + 0.6 * (w - seed * 0.17).sin()) / 1.6
}

struct Stone {
    r: f32,
    half: f32,
    seed: f32,
    dark: u32,
    pale: u32,
}

impl Stone {
    /// Broad depressions with a raised rim and fine grain over the lip.
    fn point(&self, n: V) -> (V, f32) {
        let broad = texture(n, 1.7, self.seed);
        let chips = texture(n, 8., self.seed + broad);
        let grain = texture(n, 33., self.seed - chips);
        let mut height = 1. + 0.104 * broad + 0.041 * chips + 0.014 * grain;
        let mut value = 0.55 + 0.24 * broad + 0.25 * chips + 0.21 * grain;
        for (axis, radius) in [
            ([0.4, 0.57, 0.82], 0.33),
            ([-0.9, -0.18, -0.32], 0.48),
            ([0.1, -0.5, -0.7], 0.27),
            ([-0.45, -0.12, 0.8], 0.21),
            ([0.69, 0.67, -0.33], 0.37),
        ] {
            let t = 2. * (1. - dot(n, unit(axis))) / (radius * radius);
            if t < 1.45 {
                let bowl = (1. - t).max(0.);
                let lip = (1. - (t - 0.93).abs() * 2.).max(0.);
                height += radius * (0.088 * lip - 0.31 * bowl);
                value += 0.27 * lip - 0.3 * bowl;
            }
        }
        (
            [
                n[0] * self.r * height,
                n[1] * self.half * height - self.half,
                n[2] * self.r * height,
            ],
            value.clamp(0., 1.),
        )
    }

    fn face(&self, b: &mut Builder<'_>, [p, q, r]: [V; 3], level: u32) {
        if level > 0 {
            let (a, c, d) = (unit(add(p, q)), unit(add(q, r)), unit(add(r, p)));
            for tri in [[p, a, d], [a, q, c], [d, c, r], [d, a, c]] {
                self.face(b, tri, level - 1);
            }
            return;
        }
        let points = [p, q, r].map(|v| self.point(v));
        let flat = unit(cross(
            sub(points[1].0, points[0].0),
            sub(points[2].0, points[0].0),
        ));
        let first = b.out.vertices.len() as u32;
        let vein = texture(unit(add(p, add(q, r))), 72., self.seed);
        for ((pos, value), n) in points.into_iter().zip([p, q, r]) {
            let smooth = unit([n[0], n[1] * self.r / self.half, n[2]]);
            let normal = unit(add(flat, scale(smooth, 0.35)));
            let color = crate::draw::mix(self.dark, self.pale, (value + 0.09 * vein).clamp(0., 1.));
            b.vertex(pos, normal, color);
        }
        b.out
            .indices
            .extend_from_slice(&[first, first + 1, first + 2]);
    }
}

impl Builder<'_> {
    pub(super) fn stone(&mut self, r: f32, h: f32) {
        let (dark, pale) = if r > 5. {
            (0x292427ff, 0xbcac97ff)
        } else if r > 1. {
            (0x282325ff, 0xb3886bff)
        } else {
            (0x181921ff, 0x9e9a94ff)
        };
        let s = Stone {
            r,
            half: 0.5 * h,
            seed: h * 2.92,
            dark,
            pale,
        };
        let t = 0.5 * (1. + 5_f32.sqrt());
        let v = [
            [-1., t, 0.],
            [1., t, 0.],
            [-1., -t, 0.],
            [1., -t, 0.],
            [0., -1., t],
            [0., 1., t],
            [0., -1., -t],
            [0., 1., -t],
            [t, 0., -1.],
            [t, 0., 1.],
            [-t, 0., -1.],
            [-t, 0., 1.],
        ]
        .map(unit);
        for tri in [
            [0, 11, 5],
            [0, 5, 1],
            [0, 1, 7],
            [0, 7, 10],
            [0, 10, 11],
            [1, 5, 9],
            [5, 11, 4],
            [11, 10, 2],
            [10, 7, 6],
            [7, 1, 8],
            [3, 9, 4],
            [3, 4, 2],
            [3, 2, 6],
            [3, 6, 8],
            [3, 8, 9],
            [4, 9, 5],
            [2, 4, 11],
            [6, 2, 10],
            [8, 6, 7],
            [9, 8, 1],
        ] {
            s.face(self, tri.map(|i| v[i]), if r > 5. { 4 } else { 3 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn natural_shells_have_consistent_winding_and_no_open_edges() {
        use std::collections::HashMap;
        let mut mesh = Mesh::default();
        let r = 14.;
        let h = 21.;
        Builder {
            out: &mut mesh,
            origin: [0.; 3],
            part: 0,
            sides: 0,
        }
        .stone(r, h);
        let mut edges = HashMap::new();
        for tri in mesh.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize].pos);
            let face = cross(sub(b, a), sub(c, a));
            assert!(dot(face, sub(a, [0., -0.5 * h, 0.])) > 0.);
            for (p, q) in [(a, b), (b, c), (c, a)] {
                let (p, q) = (p.map(f32::to_bits), q.map(f32::to_bits));
                *edges.entry((p.min(q), p.max(q))).or_insert(0) += 1;
            }
        }
        assert_eq!(mesh.indices.len(), 3 * 20 * 4_usize.pow(4));
        assert!(edges.values().all(|&n| n == 2));
    }
}
