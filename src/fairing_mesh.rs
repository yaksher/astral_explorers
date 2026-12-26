//! Sheet-metal petals and the fixed adapter ring of a payload fairing.
use super::*;

const LINER: u32 = 0x697785ff;
const EDGE: u32 = 0x424f60ff;
const SKIN: u32 = 0xe1e5e1ff;
const SEAL: u32 = 0x364352ff;

impl Builder<'_> {
    pub(super) fn fairing_ring(&mut self, radius: f32) {
        // The annular socket remains attached after the petals are released.
        let inner = radius - 0.09;
        self.lathe(&[
            (0., inner, STEEL),
            (0., radius, STEEL),
            (0.035, radius, GOLD),
            (0.065, radius, IRON),
            (0.18, radius, STEEL),
            (0.24, radius, STEEL),
            (0.24, inner, EDGE),
            (0., inner, 0),
        ]);
        for i in 0..16 {
            self.block(
                i as f32 * TAU / 16.,
                0.125,
                radius - 0.002,
                [0.10, 0.082, 0.018],
                EDGE,
            );
            self.block(
                i as f32 * TAU / 16.,
                0.125,
                radius + 0.013,
                [0.048, 0.036, 0.009],
                STEEL,
            );
        }
    }

    pub(super) fn fairing_leaf(&mut self, f: Fairing, panel: u8, band: Option<u8>) {
        let count = u32::from(f.sides.clamp(2, 6));
        if u32::from(panel) >= count || band.is_some_and(|b| b > 1) {
            return;
        }
        let span = TAU / count as f32;
        let a = f32::from(panel) * span;
        let radius = f.radius();
        let barrel = f.barrel();
        let nose = f.nose();
        if radius <= 0. || barrel <= 0. || nose <= 0. {
            return;
        }
        // Profiles run from tip to base in depth coordinates. The first
        // quarter-metre blends the adapter into the selected barrel diameter.
        let mut rows = Vec::new();
        const NOSE_ROWS: u32 = 12;
        if band != Some(0) {
            for i in 0..=NOSE_ROWS {
                let t = 1. - i as f32 / NOSE_ROWS as f32;
                let r = if i == 0 {
                    0.
                } else {
                    f.radius_at(barrel + nose * t)
                };
                rows.push((-(barrel + nose * t), r));
            }
        } else {
            rows.push((-barrel, radius));
        }
        if band != Some(1) {
            let blend = f.collar();
            // Narrow paint rings are part of the skin, avoiding overlapping faces.
            rows.extend([
                (-barrel + (barrel - blend) * 0.012, radius),
                (-barrel + (barrel - blend) * 0.025, radius),
                (-blend, radius),
                (-blend * 0.55, f.radius_at(blend * 0.55)),
                (-blend * 0.25, f.radius_at(blend * 0.25)),
                (0., f.radius_at(0.)),
            ]);
        }
        let angular = (48 / count).max(8);
        let gap = if f.clamshell { 0.003 } else { 0.004 };
        let width = span - 2. * gap;
        let seam = (0.035 / radius).min(width * 0.12);
        for pair in rows.windows(2) {
            let [(d, r), (e, s)] = [pair[0], pair[1]];
            if d == e && r == s {
                continue;
            }
            let middle = 0.5 * (d + e);
            let blend = f.collar();
            let paint = if middle > -blend * 0.55 && middle < -blend * 0.25 {
                GOLD
            } else if middle > -barrel && middle < -barrel + (barrel - blend) * 0.025 {
                PANEL
            } else {
                SKIN
            };
            // Separate longitudinal seals, with a painted exterior between them.
            for (start, w, color, n) in [
                (a + gap, seam, SEAL, 1),
                (
                    a + gap + seam,
                    width - 2. * seam,
                    paint,
                    angular.saturating_sub(2).max(1),
                ),
                (a + span - gap - seam, seam, SEAL, 1),
            ] {
                self.strip((d, r, start, w, color), (e, s, start, w, color), n);
            }
            // Reverse the interior surface so its normal faces the payload.
            let thickness = 0.025_f32.min(0.12 * radius);
            let inner_r = (r - thickness).max(0.);
            let inner_s = (s - thickness).max(0.);
            self.strip(
                (e, inner_s, a + gap, width, LINER),
                (d, inner_r, a + gap, width, LINER),
                angular,
            );
            for (side, angle) in [a + gap, a + span - gap].into_iter().enumerate() {
                let mut points = [
                    at(angle, d, r),
                    at(angle, e, s),
                    at(angle, e, inner_s),
                    at(angle, d, inner_r),
                ];
                if side == 0 {
                    points.reverse();
                }
                // At the tip both radial positions coincide. Emit only a
                // non-degenerate face at the last interval.
                if r > thickness && s > thickness {
                    self.face(points, EDGE);
                } else if r > thickness || s > thickness {
                    let mut tri = points;
                    if cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]))
                        .into_iter()
                        .map(|v| v * v)
                        .sum::<f32>()
                        < 1e-20
                    {
                        tri.rotate_left(1);
                    }
                    self.face(tri, EDGE);
                }
            }
        }
    }
}

/// Append one petal in the ring-top coordinate frame. +Y is forward.
/// Panel zero begins at +Z, with increasing angle toward +X. Band 0 is
/// the barrel and band 1 the nose. None emits both bands.
pub fn fairing_panel(out: &mut Mesh, fairing: Fairing, panel: u8, band: Option<u8>) {
    let mut b = Builder {
        out,
        origin: [0.; 3],
        part: 0,
        sides: 48,
    };
    b.fairing_leaf(fairing, panel, band);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn petals_and_separate_bands_share_the_same_surface() {
        for sides in 2..=6 {
            let f = Fairing {
                sides,
                ..Fairing::default()
            };
            for panel in 0..sides {
                let mut whole = Mesh::default();
                let mut split = Mesh::default();
                fairing_panel(&mut whole, f, panel, None);
                fairing_panel(&mut split, f, panel, Some(1));
                fairing_panel(&mut split, f, panel, Some(0));
                assert!(!whole.indices.is_empty());
                assert_eq!(whole.vertices, split.vertices);
                assert_eq!(whole.indices, split.indices);
                assert!(
                    whole
                        .indices
                        .iter()
                        .all(|&i| (i as usize) < whole.vertices.len())
                );
                for v in whole.vertices {
                    assert!(v.pos.into_iter().chain(v.normal).all(f32::is_finite));
                    assert!((-1e-5..=f.height() + 1e-5).contains(&v.pos[1]));
                }
            }
        }
    }
}
