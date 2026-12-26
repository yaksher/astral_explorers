//! Preflight travel of an axial drive at its installed zero. Every copy
//! moves its whole output branch while the other drives remain stationary.
use super::*;
use crate::encounter::{CrossSection, Sweep};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JointTravel {
    NoOutput,
    Braced,
    Clear,
    Limited {
        /// Fraction of the nominal stroke from the stowed position.
        fraction: f64,
        /// Moving member and fixed obstruction in the selected staging row.
        slots: [usize; 2],
        /// Point and cross section on the fixed body. An unresolved
        /// cast has a checked fraction but no contact to display.
        contact: Option<(Vec3, CrossSection)>,
    },
}

impl JointTravel {
    /// Rows run from the last flying stage to the optional pad. Missing
    /// drives and ball mounts have no axial inspection in that row.
    pub fn check(craft: &Craft, report: &Report, row: usize, index: usize) -> Option<Self> {
        let group = report.groups.iter().chain(&report.pad).nth(row)?;
        let mut copies = group
            .instances
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                p.index == index && matches!(p.part, Part::Ram | Part::Slew | Part::Elbow)
            })
            .peekable();
        copies.peek()?;
        let structure = Structure::for_group(craft, report, group);
        let hull = contact::Hull::linked(&group.instances, &structure, 0);
        let mut result = Self::Clear;
        for (base, part) in copies {
            let step = match Step::axial(group, &structure, 0, base, hull.id(base), 1.) {
                Ok(step) => step,
                Err(DriveLock::NoOutput) => return Some(Self::NoOutput),
                Err(DriveLock::Braced) => return Some(Self::Braced),
            };
            let [x, y, z] = part.direction([0., -1., 0.]);
            let down = Vec3::new(x.into(), y.into(), z.into()).normalized();
            let moving = |s: &contact::Solid| step.ids.contains(hull.id(s.slot));
            for a in hull.solids().iter().filter(|s| moving(s)) {
                let p = step.path(&hull, Gear::Stowed, a, true);
                for b in hull.solids().iter().filter(|s| !moving(s)) {
                    if a.slot == step.head && b.slot == base && hull.shaft(a) {
                        continue;
                    }
                    let q = step.path(&hull, Gear::Stowed, b, false);
                    let end = match result {
                        Self::Limited { fraction, .. } => fraction,
                        _ => 1.,
                    };
                    if let Some((fraction, point)) = cast(p, q, down, end) {
                        result = Self::Limited {
                            fraction,
                            slots: [a.slot, b.slot],
                            contact: point
                                .map(|v| (v, hull.member_piece(b, Gear::Stowed).cross_section(v))),
                        };
                    }
                }
            }
        }
        Some(result)
    }
}

// A flat bearing may slide or open from zero gap. Bound the projection
// onto the mounting normal for the entire stroke. For an elbow, both
// sine and cosine lie in [0, 1] on its quarter turn.
fn clears_face(p: Path, q: Path, n: Vec3) -> bool {
    let limit = |d: Vec3| p.piece.support(d.normalized()).dot(d);
    let end = if p.spin.cross(n).len() < 1e-12 {
        limit(n) + p.velocity.dot(n).max(0.)
    } else {
        let axis = p.spin.normalized();
        let parallel = axis * n.dot(axis);
        limit(parallel) + limit(n - parallel).max(0.) + limit(n.cross(axis)).max(0.)
    };
    end <= q.piece.support(n * -1.).dot(n) + BEARING_SLOP
}

fn cast(p: Path, q: Path, down: Vec3, end: f64) -> Option<(f64, Option<Vec3>)> {
    let mut start = 0.;
    if let Some((_, gap)) = encounter::support(p, q, 1e-6) {
        if clears_face(p, q, down) {
            return None;
        }
        // Flight lets touching fittings open and rejects inward steps.
        // Inspect persistent contact every half percent of the stroke.
        // As soon as the bearing lifts, cast the remaining free arc.
        let mut best = gap.min(0.);
        for i in 1..=200 {
            start = (i as f64 / 200.).min(end);
            let Some((hit, gap)) = encounter::support(p.at(start), q, 1e-6) else {
                break;
            };
            if gap < best - BEARING_SLOP {
                return Some((start, Some(q.center + hit.arm_b)));
            }
            // Apply the tolerance once over a continuous contact. Small
            // inward steps can otherwise add up to a deep intersection.
            best = best.max(gap.min(0.));
            if start >= end {
                return None;
            }
        }
    }
    for _ in 0..8 {
        if start >= end {
            return None;
        }
        match encounter::sweep(p.at(start), q, end - start) {
            Sweep::Clear => return None,
            Sweep::Hit(hit) => return Some((start + hit.time, Some(q.center + hit.arm_b))),
            Sweep::Unresolved(dt) if start + dt > start => start += dt,
            Sweep::Unresolved(_) => break,
        }
    }
    Some((start, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encounter::Piece;

    #[test]
    fn touching_fitting_can_open_but_cannot_creep_into_its_neighbor() {
        let fixed = Path {
            center: Vec3::ZERO,
            piece: Piece::sphere(Vec3::ZERO, 0.5),
            spin: Vec3::ZERO,
            velocity: Vec3::ZERO,
        };
        let moving = |speed| Path {
            piece: Piece::sphere(Vec3::X, 0.5),
            velocity: Vec3::X * speed,
            ..fixed
        };
        assert!(cast(moving(0.001), fixed, Vec3::Y, 1.).is_none());
        assert!(cast(moving(-1e-4), fixed, Vec3::Y, 0.15).is_none());
        let (t, _) = cast(moving(-1e-4), fixed, Vec3::Y, 1.).unwrap();
        assert!((0.2..=0.205).contains(&t), "{t}");
    }

    #[test]
    fn slew_with_clear_endpoints_and_a_post_at_half_turn() {
        let pivot = Vec3::new(1.2, -0.54, 0.9);
        let p = Path {
            center: pivot,
            piece: Piece::sphere(Vec3::X, 0.07),
            spin: Vec3::Y * (0.5 * TAU),
            velocity: Vec3::ZERO,
        };
        let q = Path {
            piece: Piece::sphere(Vec3::Z * -1., 0.03),
            spin: Vec3::ZERO,
            ..p
        };
        for t in [0., 1.] {
            assert!(encounter::support(p.at(t), q, 0.).is_none());
        }
        let (fraction, point) = cast(p, q, Vec3::Y * -1., 1.).unwrap();
        let expected = 0.5 - 4. * 0.05_f64.asin() / TAU;
        assert!((fraction - expected).abs() < 1e-6, "{fraction}");
        assert!(q.piece.nearest(point.unwrap() - pivot).0.abs() < 1e-6);
    }
}
