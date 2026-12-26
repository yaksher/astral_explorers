//! Smooth, closed airfoil surfaces for custom lifting panels.
use super::{Builder, GOLD, HULL, INK, IRON, PANEL, STEEL, V, cross, scale, sub, unit};
use astral_explorers::craft::Wing;

impl Builder<'_> {
    pub(super) fn aileron_panel(&mut self, wing: Wing, tag: u32) {
        // Each piece has its own closed boundary. The narrow clearance at
        // the hinge and span ends remains visible when the flap is neutral.
        let root = wing.root() as f32;
        let tip = wing.tip() as f32;
        let span = wing.span() as f32;
        let sweep = wing.sweep_offset() as f32;
        let hinge = Wing::AILERON_HINGE as f32;
        let start = Wing::AILERON_START as f32;
        let end = Wing::AILERON_END as f32;
        // Sample each section ordinate once per rebuild. The cosine grid
        // meets 75% chord at station 16. Stock skins need only the corners.
        let gap = 0.0015;
        let mut stations = [(0., [0.; 2]); 26];
        let (split, len) = if let Some(foil) = wing.airfoil {
            let surface = foil.interpolator();
            for (i, station) in stations.iter_mut().enumerate() {
                let x = match i {
                    16 => hinge,
                    17 => hinge + gap,
                    _ => {
                        let j = i - usize::from(i > 17);
                        0.5 * (1. - (std::f32::consts::PI * j as f32 / 24.).cos())
                    }
                };
                *station = (x, surface(f64::from(x)).map(|y| y as f32));
            }
            (16, 26)
        } else {
            let half = wing.width() as f32 * 0.5;
            for (station, (x, h)) in stations.iter_mut().zip([
                (0., 0.22),
                (0.12, 1.),
                (hinge, 1.),
                (hinge + gap, 1.),
                (0.8, 1.),
                (1., 0.12),
            ]) {
                *station = (x, [half * h, -half * h]);
            }
            (2, 6)
        };
        let point = |t: f32, (x, heights): (f32, [f32; 2]), side: usize| -> V {
            let chord = root * (1. - t) + tip * t;
            let scale = if wing.airfoil.is_some() {
                chord
            } else {
                (chord / root).min(1.)
            };
            [
                heights[side] * scale,
                -0.5 * root - t * sweep + (0.5 - x) * chord,
                (t - 0.5) * span,
            ]
        };
        // A pointed tip or closed section edge collapses one side.
        fn quad(b: &mut Builder<'_>, p: [V; 4], color: u32) {
            let mut tri = [p[0], p[1], p[2]];
            if p[0] == p[1] || p[1] == p[2] {
                tri = [p[0], p[2], p[3]];
            } else if p[2] != p[3] && p[3] != p[0] {
                b.face(p, color);
                return;
            }
            let n = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
            if n != [0.; 3] {
                let n = unit(n);
                let i = b.out.vertices.len() as u32;
                for v in tri {
                    b.vertex(v, n, color);
                }
                b.out.indices.extend_from_slice(&[i, i + 1, i + 2]);
            }
        }
        let mut aft = [(0., [0.; 2]); 9];
        let aft = &mut aft[..len - split - 1];
        aft.copy_from_slice(&stations[split + 1..len]);
        aft[0] = stations[split];
        let fixed = self.part;
        for (spans, stations, moving) in [
            (
                &[0., 0.09, start, 0.82, end, 1.][..],
                &stations[..=split],
                false,
            ),
            (&[0., 0.09, start][..], &aft[..], false),
            (&[end, 1.][..], &aft[..], false),
            (
                &[start + gap, end - gap][..],
                &stations[split + 1..len],
                true,
            ),
        ] {
            let (ta, tb) = (spans[0], spans[spans.len() - 1]);
            let (xa, xb) = (stations[0], stations[stations.len() - 1]);
            if moving {
                self.part |= tag;
            }
            for pair in spans.windows(2) {
                let [a, b] = [pair[0], pair[1]];
                for x in stations.windows(2) {
                    let [u, v] = [x[0], x[1]];
                    let color = if moving {
                        PANEL
                    } else if a >= end {
                        INK
                    } else if a >= 0.82 {
                        GOLD
                    } else if a < 0.09 {
                        IRON
                    } else if u.0 == 0. {
                        STEEL
                    } else {
                        HULL
                    };
                    quad(
                        self,
                        [
                            point(a, u, 0),
                            point(b, u, 0),
                            point(b, v, 0),
                            point(a, v, 0),
                        ],
                        color,
                    );
                    quad(
                        self,
                        [
                            point(a, u, 1),
                            point(a, v, 1),
                            point(b, v, 1),
                            point(b, u, 1),
                        ],
                        color,
                    );
                }
                quad(
                    self,
                    [
                        point(a, xa, 0),
                        point(a, xa, 1),
                        point(b, xa, 1),
                        point(b, xa, 0),
                    ],
                    IRON,
                );
                quad(
                    self,
                    [
                        point(a, xb, 0),
                        point(b, xb, 0),
                        point(b, xb, 1),
                        point(a, xb, 1),
                    ],
                    INK,
                );
            }
            for x in stations.windows(2) {
                let [u, v] = [x[0], x[1]];
                quad(
                    self,
                    [
                        point(ta, u, 0),
                        point(ta, v, 0),
                        point(ta, v, 1),
                        point(ta, u, 1),
                    ],
                    IRON,
                );
                quad(
                    self,
                    [
                        point(tb, u, 0),
                        point(tb, u, 1),
                        point(tb, v, 1),
                        point(tb, v, 0),
                    ],
                    INK,
                );
            }
            self.part = fixed;
        }
        let hinge_at = |t: f32| {
            let chord = root * (1. - t) + tip * t;
            [
                0.,
                -0.5 * root - t * sweep + (0.5 - hinge) * chord,
                (t - 0.5) * span,
            ]
        };
        let radius = (root * 0.015).min(span * 0.01);
        for t in [start, end - 0.025] {
            self.tube(hinge_at(t), hinge_at(t + 0.025), radius, GOLD);
        }
    }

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
        let surface = foil.interpolator();
        let heights = stations.map(|x| surface(x as f64).map(|h| h as f32));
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
            (0.09, 0.82, if wing.movable() { PANEL } else { HULL }),
            (0.82, 0.93, GOLD),
            (0.93, 1., INK),
        ] {
            for side in [0, 1] {
                for (j, &x) in stations[..24].iter().enumerate() {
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
    use super::super::{GIMBAL, sub};
    use super::*;
    use astral_explorers::craft::{Airfoil, Part};

    #[test]
    fn aileron_marks_only_the_trailing_span() {
        for airfoil in [None, Some(Airfoil::CAMBERED)] {
            for tip_cm in [0, 120] {
                let wing = Wing {
                    airfoil,
                    tip_cm,
                    control: astral_explorers::craft::WingControl::Aileron,
                    ..Wing::for_preset(Part::Wing).unwrap()
                };
                let mut mesh = super::super::Mesh::default();
                Builder {
                    out: &mut mesh,
                    origin: [0.; 3],
                    part: 0,
                    sides: 48,
                }
                .aileron_panel(wing, GIMBAL);
                let mut moving = 0;
                let mut fixed = 0;
                for v in &mesh.vertices {
                    if v.part & GIMBAL != 0 {
                        moving += 1;
                        let t = v.pos[2] / wing.span() as f32 + 0.5;
                        assert!(t > Wing::AILERON_START as f32 && t < Wing::AILERON_END as f32);
                    } else {
                        fixed += 1;
                    }
                    assert!(v.normal.iter().all(|n| n.is_finite()));
                }
                assert!(moving > 0 && fixed > moving);
                for tri in mesh.indices.chunks_exact(3) {
                    let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize].pos);
                    assert_ne!(cross(sub(b, a), sub(c, a)), [0.; 3]);
                }
            }
        }
    }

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
                    control: astral_explorers::craft::WingControl::Fixed,
                    ..Wing::for_preset(Part::Wing).unwrap()
                };
                let mut mesh = super::super::Mesh::default();
                Builder {
                    out: &mut mesh,
                    origin: [0.; 3],
                    part: 0,
                    sides: 48,
                }
                .lifting_panel(wing, 0);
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
