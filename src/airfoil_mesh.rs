//! Smooth, closed airfoil surfaces for custom lifting panels.
use super::{Builder, GOLD, HULL, INK, IRON, PANEL, STEEL, V, cross, scale, unit};
use astral_explorers::craft::Wing;

impl Builder<'_> {
    pub(super) fn airfoil_panel(&mut self, wing: Wing) {
        let foil = wing.airfoil.unwrap();
        let root = wing.root() as f32;
        let tip = wing.tip() as f32;
        let span = wing.span() as f32;
        let sweep = wing.sweep_offset() as f32;
        // Cosine spacing resolves the leading edge and the narrow trailing edge.
        let stations: [f32; 25] = std::array::from_fn(|i| {
            if i == 0 {
                0.
            } else if i == 24 {
                1.
            } else {
                0.5 * (1. - (std::f32::consts::PI * i as f32 / 24.).cos())
            }
        });
        let heights = stations.map(|x| foil.surfaces(x as f64).map(|h| h as f32));
        let point = |t: f32, j: usize, side: usize| -> V {
            let chord = root * (1. - t) + tip * t;
            [
                heights[j][side] * chord,
                -0.5 * root - t * sweep + (0.5 - stations[j]) * chord,
                (t - 0.5) * span,
            ]
        };
        // The surface is ruled between similar sections. Its normal is
        // independent of span position, even when the tip collapses.
        let normals: [[V; 2]; 25] = std::array::from_fn(|j| {
            let lo = j.saturating_sub(1);
            let hi = (j + 1).min(24);
            std::array::from_fn(|side| {
                let slope = (heights[hi][side] - heights[lo][side]) / (stations[hi] - stations[lo]);
                let delta = tip - root;
                let spanwise = [
                    heights[j][side] * delta,
                    -sweep + (0.5 - stations[j]) * delta,
                    span,
                ];
                let n = cross(spanwise, [slope, -1., 0.]);
                unit(if side == 0 { n } else { scale(n, -1.) })
            })
        });
        for (ta, tb, paint) in [
            (0., 0.09, IRON),
            (0.09, 0.82, if wing.movable { PANEL } else { HULL }),
            (0.82, 0.93, GOLD),
            (0.93, 1., INK),
        ] {
            for side in 0..2 {
                for j in 0..24 {
                    let x = stations[j];
                    let color = if x < 0.035 { STEEL } else { paint };
                    let i = self.out.vertices.len() as u32;
                    // Winding follows span then chord on the upper surface.
                    if tb == 1. && tip == 0. {
                        for (t, k) in [(ta, j), (tb, j), (ta, j + 1)] {
                            self.vertex(point(t, k, side), normals[k][side], color);
                        }
                        let indices = if side == 0 {
                            [i, i + 1, i + 2]
                        } else {
                            [i, i + 2, i + 1]
                        };
                        self.out.indices.extend_from_slice(&indices);
                    } else {
                        for (t, k) in [(ta, j), (tb, j), (tb, j + 1), (ta, j + 1)] {
                            self.vertex(point(t, k, side), normals[k][side], color);
                        }
                        let indices = if side == 0 {
                            [i, i + 1, i + 2, i, i + 2, i + 3]
                        } else {
                            [i, i + 2, i + 1, i, i + 3, i + 2]
                        };
                        self.out.indices.extend_from_slice(&indices);
                    }
                }
            }
        }
        // The leading and trailing stations meet, so each cap ends in triangles.
        for t in [0., 1.] {
            if t == 1. && tip == 0. {
                continue;
            }
            for j in 0..24 {
                let a = point(t, j, 0);
                let b = point(t, j + 1, 0);
                let c = point(t, j + 1, 1);
                let d = point(t, j, 1);
                let mut triangle = |mut pts: [V; 3]| {
                    if t == 1. {
                        pts.swap(1, 2);
                    }
                    let n = [0., 0., if t == 0. { -1. } else { 1. }];
                    let i = self.out.vertices.len() as u32;
                    for p in pts {
                        self.vertex(p, n, if t == 0. { IRON } else { INK });
                    }
                    self.out.indices.extend_from_slice(&[i, i + 1, i + 2]);
                };
                if j != 23 {
                    triangle([a, b, c]);
                }
                if j != 0 {
                    triangle([a, c, d]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::sub;
    use super::*;
    use astral_explorers::craft::{Airfoil, Part};

    #[test]
    fn custom_sections_are_closed_and_have_valid_triangles() {
        for foil in [Airfoil::SYMMETRIC, Airfoil::CAMBERED] {
            for (root_cm, tip_cm, sweep_deg) in
                [(120, 0, 60), (120, 1, -60), (120, 120, 45), (20, 280, 60)]
            {
                let wing = Wing {
                    airfoil: Some(foil),
                    root_cm,
                    tip_cm,
                    sweep_deg,
                    movable: false,
                    ..Wing::for_preset(Part::Wing).unwrap()
                };
                let mut mesh = super::super::Mesh::default();
                Builder {
                    out: &mut mesh,
                    origin: [0.; 3],
                    part: 0,
                    sides: 48,
                }
                .lifting_panel(wing);
                assert!(!mesh.indices.is_empty());
                let surface_indices = 2 * 24 * (3 * 6 + if tip_cm == 0 { 3 } else { 6 });
                for tri in mesh.indices[..surface_indices].chunks_exact(3) {
                    let vertices = [tri[0], tri[1], tri[2]].map(|i| &mesh.vertices[i as usize]);
                    let [a, b, c] = vertices.map(|v| v.pos);
                    let n = cross(sub(b, a), sub(c, a));
                    let normal = vertices[0].normal;
                    assert!(n.into_iter().zip(normal).map(|(a, b)| a * b).sum::<f32>() > 0.);
                    for v in vertices {
                        let length = v.normal.into_iter().map(|n| n * n).sum::<f32>();
                        assert!((length - 1.).abs() < 1e-5);
                        let t = v.pos[2] / wing.span() as f32 + 0.5;
                        let chord = wing.root() as f32 * (1. - t) + wing.tip() as f32 * t;
                        if chord > 0.001 {
                            let center = -0.5 * wing.root() as f32 - t * wing.sweep_offset() as f32;
                            let x = (0.5 - (v.pos[1] - center) / chord).clamp(0., 1.);
                            // Recover the nearest cosine station before
                            // testing height. Rounding near a vertical nose can
                            // turn a 1 um axial error into a much larger offset.
                            let angle = (1. - 2. * x).acos();
                            let j = (angle * 24. / std::f32::consts::PI).round();
                            let expected = 0.5 * (1. - (j * std::f32::consts::PI / 24.).cos());
                            assert!((x - expected).abs() * chord < 3e-6);
                            let heights = foil.surfaces(f64::from(expected));
                            let h = v.pos[0] / chord;
                            assert!(
                                heights.into_iter().any(|y| (h - y as f32).abs() < 0.0001),
                                "x={x} h={h} chord={chord} heights={heights:?} pos={:?}",
                                v.pos
                            );
                        }
                    }
                }
                for tri in mesh.indices.chunks_exact(3) {
                    let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize].pos);
                    let n = cross(sub(b, a), sub(c, a));
                    assert!(n.iter().all(|v| v.is_finite()));
                    assert!(n.iter().any(|v| *v != 0.));
                }
                assert!(
                    mesh.vertices
                        .iter()
                        .all(|v| v.normal.iter().all(|n| n.is_finite()))
                );
            }
        }
    }
}
