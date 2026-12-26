//! Eagle's pressure cabin, equipment bays and insulated descent platform.
//! The front hatch faces +Z. The engine and folding legs have their own parts.
use super::*;

const FOIL: u32 = 0xf4ae38ff;
const BRONZE: u32 = 0xbb631eff;
const GLASS: u32 = 0x173957ff;

// A horizontal section with clipped corners, starting at the front left.
fn section(d: f32, x: f32, z: f32, cut: f32) -> [V; 8] {
    [
        [cut - x, -d, z],
        [x - cut, -d, z],
        [x, -d, z - cut],
        [x, -d, cut - z],
        [x - cut, -d, -z],
        [cut - x, -d, -z],
        [-x, -d, cut - z],
        [-x, -d, z - cut],
    ]
}

impl Builder<'_> {
    fn facet(&mut self, [a, b, c]: [V; 3], color: u32) {
        let n = unit(cross(sub(b, a), sub(c, a)));
        let i = self.out.vertices.len() as u32;
        for p in [a, b, c] {
            self.vertex(p, n, color);
        }
        self.out.indices.extend_from_slice(&[i, i + 1, i + 2]);
    }

    fn eagle_shell(&mut self, sections: &[([V; 8], u32)]) {
        let (top, paint) = sections[0];
        let (base, under) = sections[sections.len() - 1];
        for i in 1..7 {
            self.facet([top[0], top[i], top[i + 1]], paint);
            self.facet([base[0], base[i + 1], base[i]], under);
        }
        for pair in sections.windows(2) {
            let (a, color) = pair[0];
            let (b, _) = pair[1];
            for i in 0..8 {
                let j = (i + 1) % 8;
                self.face([a[i], b[i], b[j], a[j]], color);
            }
        }
    }

    pub(super) fn eagle_cabin(&mut self, h: f32) {
        // Central tunnel, broad shoulders and a narrower forward crew station.
        self.eagle_shell(&[
            (section(0.54, 0.61, 0.76, 0.29), PANEL),
            (section(0.92, 1.03, 1.17, 0.45), IRON),
            (section(2.85, 1.16, 1.16, 0.44), BLACK),
            (section(h, 1.02, 1.04, 0.34), INK),
        ]);
        self.origin = [0., 0., 0.80];
        self.eagle_shell(&[
            (section(0.88, 0.64, 0.44, 0.16), HULL),
            (section(1.42, 1.12, 0.71, 0.19), PANEL),
            (section(2.45, 1.16, 0.71, 0.23), HULL),
            (section(3.38, 0.63, 0.71, 0.10), IRON),
            (section(3.60, 0.54, 0.48, 0.10), BLACK),
        ]);
        self.origin = [0.; 3];
        self.sides = 16;
        self.lathe(&[
            (0., 0., IRON),
            (0., 0.40, HULL),
            (0.09, 0.40, INK),
            (0.10, 0.33, STEEL),
            (0.48, 0.33, BLACK),
            (0.56, 0.51, BLACK),
        ]);
        // Aft electronics rack and its radiator slats.
        self.origin = [0., 0., -1.03];
        self.eagle_shell(&[
            (section(1.06, 1.11, 0.51, 0.22), PANEL),
            (section(1.33, 1.36, 0.67, 0.22), INK),
            (section(2.91, 1.36, 0.67, 0.22), BRONZE),
            (section(3.27, 1.02, 0.55, 0.19), BLACK),
        ]);
        for i in 0..8 {
            self.box_at(
                [0., -1.55 - 0.15 * i as f32, -0.69],
                [1.79, 0.095, 0.066],
                STEEL,
            );
        }
        self.origin = [0.; 3];
        for sign in [-1., 1.] {
            // The fuel and oxidizer bay covers differ in both height and finish.
            let (drop, cover) = if sign < 0. { (0., PANEL) } else { (0.32, INK) };
            self.origin = [sign * 1.33, -drop, -0.06];
            self.eagle_shell(&[
                (section(0.99, 0.24, 0.43, 0.14), STEEL),
                (section(1.55, 0.64, 0.81, 0.28), cover),
                (section(2.33, 0.64, 0.81, 0.28), BRONZE),
                (section(2.86, 0.47, 0.64, 0.22), FOIL),
                (section(3.10, 0.33, 0.46, 0.19), BLACK),
            ]);
            self.origin = [0.; 3];
            // Triangulate the pod supports down to the descent deck.
            for z in [-1., 1.] {
                self.tube(
                    [sign * 0.91, -h + 0.04, z * 0.76],
                    [sign * 1.66, -2.55 - drop, z * 0.54],
                    0.04,
                    HULL,
                );
                let x = sign * 1.54;
                let y = -1.77 - drop;
                self.tube([sign * 1.04, -3.19, z * 0.69], [x, y, z], 0.038, STEEL);
                self.box_at([x, y, z * 0.92], [0.39, 0.37, 0.44], HULL);
                for dir in [-1., 1.] {
                    self.tube([x, y, z], [x, y + dir * 0.41, z], 0.087, BLACK);
                    self.tube([x, y + dir * 0.31, z], [x, y + dir * 0.41, z], 0.116, IRON);
                }
                self.tube([x, y, z], [x, y, z * 1.33], 0.092, BLACK);
            }
            // Triangular glazing with an eyebrow and metal surround.
            let pane = [
                [0.10, -1.53, 1.52],
                [0.30, -2.41, 1.52],
                [0.92, -1.78, 1.52],
            ];
            let middle = scale(add(add(pane[0], pane[1]), pane[2]), 1. / 3.);
            for (inset, lift, paint) in
                [(1., 0., BLACK), (0.86, 0.009, STEEL), (0.76, 0.018, GLASS)]
            {
                let mut tri = pane.map(|p| {
                    let [x, y, z] = add(middle, scale(sub(p, middle), inset));
                    [sign * x, y, z + lift]
                });
                if sign < 0. {
                    tri.reverse();
                }
                self.facet(tri, paint);
            }
            let mut glint = [
                [0.224, -1.704, 1.543],
                [0.259, -1.80, 1.543],
                [0.666, -1.84, 1.543],
            ];
            if sign < 0. {
                glint.reverse();
            }
            self.facet(glint.map(|[x, y, z]| [sign * x, y, z]), 0x54809eff);
            self.tube(
                [sign * 0.10, -1.53, 1.56],
                [sign * 0.92, -1.78, 1.56],
                0.047,
                INK,
            );
            self.tube(
                [sign * 0.51, -2.59, 1.55],
                [sign * 0.51, -3.32, 1.55],
                0.027,
                STEEL,
            );
        }
        // Forward hatch and the porch above the descent ladder.
        self.box_at([0., -2.91, 1.54], [0.93, 0.86, 0.10], INK);
        self.box_at([0., -2.91, 1.60], [0.81, 0.74, 0.05], PANEL);
        self.box_at([0.23, -2.90, 1.66], [0.20, 0.058, 0.08], BLACK);
        for offset in [-0.23, 0.23] {
            self.box_at([-0.40, -2.91 + offset, 1.64], [0.14, 0.081, 0.08], IRON);
        }
        self.box_at([0., -3.44, 1.68], [1.06, 0.09, 0.66], STEEL);
        self.box_at([0., -3.54, 1.54], [0.86, 0.11, 0.74], FOIL);
        for sign in [-1., 1.] {
            self.tube(
                [sign * 0.26, -3.47, 1.99],
                [sign * 0.26, -h + 0.01, 2.07],
                0.028,
                STEEL,
            );
        }
        self.eagle_antennae();
    }

    fn eagle_antennae(&mut self) {
        // High-gain dish on a tilted mast, with separate front and back faces.
        let hub = [-1.19, -0.61, 0.31];
        let axis = unit([-0.24, 0.43, 0.91]);
        let across = unit(cross([0., 1., 0.], axis));
        let up = cross(axis, across);
        for z in [-0.33, 0.47] {
            self.tube([-1.04, -1.43, z], hub, 0.038, IRON);
        }
        let rim = |i: usize| {
            let (s, c) = (TAU * i as f32 / 20.).sin_cos();
            add(
                add(hub, scale(axis, 0.13)),
                add(scale(across, 0.43 * c), scale(up, 0.43 * s)),
            )
        };
        for i in 0..20 {
            self.facet([hub, rim(i), rim(i + 1)], HULL);
            self.facet([hub, rim(i + 1), rim(i)], IRON);
        }
        let feed = add(hub, scale(axis, 0.38));
        self.tube(hub, feed, 0.026, BLACK);
        self.box_at(feed, [0.094; 3], IRON);
        self.tube([1.29, -1.53, 0.], [1.29, -0.10, 0.], 0.026, STEEL);
        self.box_at([1.29, -0.15, 0.], [0.62, 0.056, 0.064], HULL);
        self.box_at([1.29, -0.66, 0.], [0.25, 0.27, 0.19], FOIL);
    }

    pub(super) fn eagle_deck(&mut self, r: f32, h: f32) {
        let flat = r * (FRAC_PI_4 * 0.5).cos();
        let ring = |d, k| {
            let side = flat * k;
            section(h * d, side, side, side * (2. - 2_f32.sqrt()))
        };
        self.eagle_shell(&[
            (ring(0., 0.94), INK),
            (ring(0.06, 1.), FOIL),
            (ring(0.10, 1.), BRONZE),
            (ring(0.89, 1.), FOIL),
            (ring(0.93, 1.), BLACK),
            (ring(1., 0.96), INK),
        ]);
        // Slightly raised creases break up the highlights on each blanket.
        for i in 0..8 {
            let angle = i as f32 * FRAC_PI_4;
            // Equipment access panels interrupt the insulation on the side bays.
            if i % 2 == 1 {
                self.block(
                    angle,
                    0.31 * h,
                    0.950 * r,
                    [0.49 * r, 0.32 * h, 0.036 * r],
                    INK,
                );
                self.block(
                    angle,
                    0.31 * h,
                    0.970 * r,
                    [0.43 * r, 0.26 * h, 0.010 * r],
                    if i == 1 { PANEL } else { IRON },
                );
                for j in 0..3 {
                    self.block(
                        angle,
                        (0.24 + 0.063 * j as f32) * h,
                        0.977 * r,
                        [0.31 * r, 0.021 * h, 0.008 * r],
                        BLACK,
                    );
                }
            }
            let tangent = at(angle + FRAC_PI_2, 0., 0.37 * r);
            let point = |x: f32, y: f32, lift: f32| {
                add(at(angle, y * h, flat + r * lift), scale(tangent, x))
            };
            for row in 0..4 {
                for col in 0..4 {
                    let x = col as f32 * 0.5 - 1.;
                    let y = 0.10 + row as f32 * 0.195;
                    let corners = [
                        point(x, y, 0.002),
                        point(x, y + 0.195, 0.002),
                        point(x + 0.5, y + 0.195, 0.002),
                        point(x + 0.5, y, 0.002),
                    ];
                    let seed = (row * 7 + col * 3 + i * 5 + row * col) % 11;
                    let mid = point(
                        x + 0.10 + 0.03 * seed as f32,
                        y + 0.045 + 0.025 * (seed % 5) as f32,
                        0.006 + 0.005 * (seed % 4) as f32,
                    );
                    for j in 0..4 {
                        let tint = [FOIL, 0xe09224ff, 0xffc354ff, 0xe69c32ff][(j + seed) % 4];
                        self.facet([corners[j], corners[(j + 1) % 4], mid], tint);
                    }
                }
            }
            self.block(
                angle,
                0.49 * h,
                flat + 0.02 * r,
                [0.56 * r, 0.034 * h, 0.022 * r],
                BRONZE,
            );
            self.block(
                angle + 0.5 * FRAC_PI_4,
                0.50 * h,
                0.976 * r,
                [0.05 * r, 0.87 * h, 0.042 * r],
                INK,
            );
        }
        for sign in [-1., 1.] {
            self.box_at(
                [sign * 0.12 * r, -0.49 * h, 0.969 * r],
                [0.024 * r, 0.98 * h, 0.031 * r],
                STEEL,
            );
        }
        for i in 0..8 {
            self.block(
                0.,
                h * (0.06 + 0.126 * i as f32),
                0.976 * r,
                [0.235 * r, 0.022 * h, 0.019 * r],
                PANEL,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::Craft;

    #[test]
    fn eagle_facets_fit_their_sockets_with_and_without_a_pilot() {
        let report = Craft::lunar().check();
        for &part in &report.instances()[..2] {
            assert!(crate::visual_art::model(part.part).is_none());
            let instance = Instance { depth: 0., ..part };
            let mut mesh = Mesh::default();
            for pilot in [None, Some(0)] {
                build(&mut mesh, &[instance], false, &[], &[], pilot);
                let mut span = [0_f32; 2];
                for &i in &mesh.indices {
                    let v = mesh.vertices[i as usize];
                    let [x, y, z] = v.pos;
                    assert!(
                        (-instance.height() - 1e-5..=1e-5).contains(&y),
                        "{:?}",
                        v.pos
                    );
                    assert!(x.hypot(z) <= 0.5 * instance.width() + 1e-5, "{:?}", v.pos);
                    let length = v.normal.into_iter().map(|n| n * n).sum::<f32>();
                    assert!((length - 1.).abs() < 1e-4);
                    let end = usize::from(-y > 0.24 * instance.height());
                    span[end] = span[end].max(x.abs());
                }
                if instance.part == Part::EagleCommand {
                    // A narrow roof over a wider, asymmetric pair of side bays.
                    assert!(span[0] < 1.8 && span[1] > 1.9);
                    assert_eq!(mesh.vertices.iter().filter(|v| v.color == GLASS).count(), 6);
                } else {
                    // The octagon has flat sides inside the circumscribed diameter.
                    assert!(
                        span.iter()
                            .all(|&reach| (0.90..0.99).contains(&(2. * reach / instance.width())))
                    );
                }
            }
        }
    }
}
