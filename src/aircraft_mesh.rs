//! Smooth airframe skins and the enclosed Swift cockpit.
use super::{Builder, HULL, INK, PANEL, STEEL, TAU};

impl Builder<'_> {
    /// Intact cylindrical stock, subsequently shaped by taper_tank.
    pub(super) fn spar_fuselage(&mut self, r: f32, h: f32) {
        let sides = self.sides;
        self.sides = 24;
        let lip = (r * 0.045).min(h * 0.035);
        let band = (r * 0.018).min(h * 0.012);
        self.lathe(&[
            (0., 0., STEEL),
            (0., r, STEEL),
            (lip, r, HULL),
            (0.25 * h, r, PANEL),
            (0.25 * h + band, r, HULL),
            (0.75 * h, r, PANEL),
            (0.75 * h + band, r, HULL),
            (h - lip, r, STEEL),
            (h, r, STEEL),
            (h, 0., INK),
        ]);
        self.sides = sides;
    }

    /// Glazing follows the cylinder, with a pointed windscreen and a swept
    /// sill. Positive local Z is dorsal, and the forward mating face is +Y.
    pub(super) fn swift_cockpit(&mut self, r: f32, h: f32) {
        const GLASS: u32 = 0x173957ff;
        const GLINT: u32 = 0x477795ff;
        let rings = [
            (0., 0.),
            (0.055, 0.),
            (0.16, 0.22),
            (0.32, 0.77),
            (0.33, 0.79),
            (0.57, 0.94),
            (0.70, 0.87),
            (0.71, 0.86),
            (0.82, 0.38),
            (0.86, 0.),
            (0.97, 0.),
            (1., 0.),
        ];
        let sides = self.sides;
        self.sides = 24;
        self.lathe(&[(0., 0., STEEL), (0., r, HULL)]);
        for pair in rings.windows(2) {
            let [(a, aa), (b, bb)] = [pair[0], pair[1]];
            let (d, e) = (a * h, b * h);
            if aa == 0. && bb == 0. {
                let color = if a == 0. || a == 0.97 { STEEL } else { HULL };
                self.strip((d, r, 0., TAU, color), (e, r, 0., TAU, color), 24);
                continue;
            }
            let frame = b - a < 0.015;
            // Each boundary is expressed as a fraction of the canopy angle.
            // Narrow frames and the glint each occupy one angular cell.
            let bounds = [-1., -0.95, -0.37, -0.31, 0.95, 1.];
            for j in 0..bounds.len() - 1 {
                let l = bounds[j];
                let u = bounds[j + 1];
                let color = if frame || j == 0 || j == 4 {
                    STEEL
                } else if j == 2 {
                    GLINT
                } else {
                    GLASS
                };
                // A zero-angle tip is a point, so strip's join omits its
                // collapsed half of the first or last cell.
                self.strip(
                    (d, r, l * aa, (u - l) * aa, color),
                    (e, r, l * bb, (u - l) * bb, color),
                    [1, 3, 1, 6, 1][j],
                );
            }
            self.strip(
                (d, r, aa, TAU - 2. * aa, HULL),
                (e, r, bb, TAU - 2. * bb, HULL),
                24,
            );
        }
        self.lathe(&[(h, r, STEEL), (h, 0., INK)]);
        self.sides = sides;
    }
}

#[cfg(test)]
mod tests {
    use super::super::Mesh;
    use super::*;

    #[test]
    fn airframe_skins_have_mating_discs_and_finite_normals() {
        for (r, h, cockpit) in [(0.1, 0.25, false), (7.5, 65., false), (0.95, 3.15, true)] {
            let mut mesh = Mesh::default();
            let mut b = Builder {
                out: &mut mesh,
                origin: [0.; 3],
                part: 0,
                sides: 32,
            };
            if cockpit {
                b.swift_cockpit(r, h);
            } else {
                b.spar_fuselage(r, h);
            }
            for v in &mesh.vertices {
                assert!(v.normal.iter().all(|x| x.is_finite()));
                let radius = v.pos[0].hypot(v.pos[2]);
                assert!(radius <= r + 1e-5);
                assert!((-h - 1e-5..=1e-5).contains(&v.pos[1]));
            }
            assert!(
                mesh.vertices
                    .iter()
                    .any(|v| v.pos[1] == 0. && v.pos[0] == 0. && v.pos[2] == 0.)
            );
            assert!(
                mesh.vertices
                    .iter()
                    .any(|v| v.pos[1] == -h && v.pos[0] == 0. && v.pos[2] == 0.)
            );
            if cockpit {
                assert!(
                    mesh.vertices
                        .iter()
                        .any(|v| v.color == 0x173957ff && v.pos[2] > 0.)
                );
            }
        }
    }
}
