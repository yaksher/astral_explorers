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
                let limit = face_limit(p, down);
                for b in hull.solids().iter().filter(|s| !moving(s)) {
                    if a.slot == step.head && b.slot == base && hull.shaft(a) {
                        continue;
                    }
                    let q = step.path(&hull, Gear::Stowed, b, false);
                    let end = match result {
                        Self::Limited { fraction, .. } => fraction,
                        _ => 1.,
                    };
                    if let Some((fraction, point)) = cast(p, q, down, limit, end) {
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
fn face_limit(p: Path, n: Vec3) -> f64 {
    let limit = |d: Vec3| p.piece.support(d.normalized()).dot(d);
    if p.spin.cross(n).len() < 1e-12 {
        limit(n) + p.velocity.dot(n).max(0.)
    } else {
        if p.spin.len() > TAU * 0.25 + 1e-12 || p.velocity != Vec3::ZERO {
            return f64::INFINITY;
        }
        let axis = p.spin.normalized();
        let parallel = axis * n.dot(axis);
        limit(parallel) + limit(n - parallel).max(0.) + limit(n.cross(axis)).max(0.)
    }
}

fn cast(p: Path, q: Path, down: Vec3, limit: f64, end: f64) -> Option<(f64, Option<Vec3>)> {
    // A strict gap separates the whole motion. Only an initially
    // touching fitting gets the extra bearing allowance below.
    let floor = (q.center - p.center + q.piece.support(down * -1.)).dot(down);
    if limit + encounter::GRAZE_GAP < floor {
        return None;
    }
    let Some((mut face, gap)) = encounter::support(p, q, encounter::GRAZE_GAP) else {
        return free_cast(p, q, 0., end);
    };
    if limit <= floor + BEARING_SLOP {
        return None;
    }
    // An overhanging elbow can open only along the plane that turns
    // with the payload. In that frame the fixed fitting turns backwards.
    if p.velocity == Vec3::ZERO && p.spin != Vec3::ZERO {
        let other = Path {
            piece: q.piece.placed(p.center - q.center, |v| v),
            center: p.center,
            spin: p.spin * -1.,
            velocity: Vec3::ZERO,
        };
        if face_limit(other, down * -1.) <= BEARING_SLOP - p.piece.support(down).dot(down) {
            return None;
        }
    }

    let mut best = gap.min(0.);
    let mut start = 0.;
    let mut from = p;
    let mut step = end;
    // Report the last checked fraction if a persistent contact cannot
    // be bounded within the inspection budget.
    for _ in 0..4096 {
        let next = (start + step).min(end);
        let to = p.at(next);
        let n = face.normal;
        // Each material point stays within a·dt²/8 of its chord on
        // this plane. The two extreme projections bound every chord,
        // even when different corners support the endpoints.
        let curve = p.piece.acceleration(p.spin, n);
        let peak =
            from.overlap(q, n).max(to.overlap(q, n)) + curve * (next - start).powi(2) * 0.125;
        if peak > BEARING_SLOP - best {
            if next - start <= 1e-7
                && let Some((hit, gap)) = encounter::support(to, q, 0.)
                && gap < best - BEARING_SLOP
            {
                // Penetration witnesses can lie between the surfaces.
                // Mark the boundary of the fixed fitting in the editor.
                let (distance, normal) = q.piece.nearest(hit.arm_b);
                return Some((next, Some(q.center + hit.arm_b - normal * distance)));
            }
            if step < 1e-12 {
                break;
            }
            step *= 0.5;
            continue;
        }
        start = next;
        if start == end {
            return None;
        }
        let Some((hit, gap)) = encounter::support(to, q, encounter::GRAZE_GAP) else {
            return free_cast(p, q, start, end);
        };
        // Apply the tolerance once over a continuous contact. Small
        // inward steps can otherwise add up to a deep intersection.
        best = best.max(gap.min(0.));
        face = hit;
        from = to;
        step *= 2.;
    }
    Some((start, None))
}

fn free_cast(p: Path, q: Path, mut start: f64, end: f64) -> Option<(f64, Option<Vec3>)> {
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

    fn cast(p: Path, q: Path, down: Vec3, end: f64) -> Option<(f64, Option<Vec3>)> {
        super::cast(p, q, down, face_limit(p, down), end)
    }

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
    fn clear_start_does_not_inherit_the_bearing_allowance() {
        let fixed = Path {
            center: Vec3::ZERO,
            piece: Piece::sphere(Vec3::ZERO, 0.5),
            spin: Vec3::ZERO,
            velocity: Vec3::ZERO,
        };
        // The total stroke is smaller than the allowance on a bearing.
        // These parts begin 5 µm apart, so first touch still limits travel.
        let down = Vec3::X * -1.;
        let ram = Path {
            center: Vec3::X * 1.000005,
            velocity: down * 1e-5,
            ..fixed
        };
        assert!(cast(ram, fixed, down, 0.45).is_none());
        let (t, point) = cast(ram, fixed, down, 1.).unwrap();
        assert!(
            (t - 0.5).abs() * ram.velocity.len() <= encounter::TOL,
            "{t}"
        );
        assert!((point.unwrap() - Vec3::X * 0.5).len() < 1e-6);
    }

    #[test]
    fn brief_spherical_bearing_intrusion_between_samples() {
        use std::f64::consts::PI;
        for sign in [-1., 1.] {
            for closest in [0.0025_f64, 0.0005] {
                // Choose the outer radial distance that leaves the
                // spheres exactly touching at zero and 2 * closest.
                let a = PI * closest;
                let radius = a.cos() + (0.25 - a.sin().powi(2)).sqrt();
                let fixed_center = Vec3::new(radius * a.cos(), 0., -sign * radius * a.sin());
                let moving = Path {
                    center: Vec3::ZERO,
                    piece: Piece::sphere(Vec3::X, 0.25),
                    spin: Vec3::Y * (sign * PI),
                    velocity: Vec3::ZERO,
                };
                let fixed = Path {
                    center: fixed_center,
                    piece: Piece::sphere(Vec3::ZERO, 0.25),
                    spin: Vec3::ZERO,
                    velocity: Vec3::ZERO,
                };
                assert!(((fixed_center - Vec3::X).len() - 0.5).abs() < 1e-12);
                if closest == 0.0025 {
                    let distance = 0.5 - BEARING_SLOP;
                    let angle =
                        ((radius * radius + 1. - distance * distance) / (2. * radius)).acos();
                    let expected = closest - angle / PI;
                    let (fraction, point) =
                        cast(moving, fixed, Vec3::Y, 1.).expect("missed a brief bearing intrusion");
                    assert!(
                        (fraction - expected).abs() < 1e-6,
                        "{fraction} vs {expected}"
                    );
                    let point = point.expect("missing fixed-sphere witness");
                    let center =
                        Vec3::new((PI * fraction).cos(), 0., -sign * (PI * fraction).sin());
                    let expected_point = fixed_center + (center - fixed_center).normalized() * 0.25;
                    assert!((point - expected_point).len() < 1e-6);
                } else {
                    assert!(0.5 - (radius - 1.) < BEARING_SLOP);
                    assert!(cast(moving, fixed, Vec3::Y, 1.).is_none());
                }
            }
        }
    }

    #[test]
    fn rotating_box_corner_stops_at_the_rail_even_with_initial_overlap() {
        use std::f64::consts::PI;
        // The leading corner is flush at zero and at 0.5% of the
        // stroke. Its maximum extension in between is about 62 µm.
        let radius = 2_f64;
        let angle = PI * 0.0025;
        let depth = radius * angle.tan();
        let expected = (angle - ((radius + BEARING_SLOP) / radius.hypot(depth)).acos()) / PI;
        for overlap in [0., 0.0001] {
            let corner = Path {
                center: Vec3::new(7., -5., 2.),
                piece: Piece::cuboid(Vec3::X * 1.5, Vec3::X, Vec3::Y, Vec3::new(0.5, 0.05, depth)),
                spin: Vec3::Y * PI,
                velocity: Vec3::ZERO,
            };
            let rail = Path {
                piece: Piece::cuboid(
                    Vec3::X * (radius + 0.1 - overlap),
                    Vec3::X,
                    Vec3::Y,
                    Vec3::new(0.1, 0.1, 1.),
                ),
                spin: Vec3::ZERO,
                ..corner
            };
            assert!(cast(corner, rail, Vec3::Y, expected - 1e-6).is_none());
            for end in [expected + 1e-6, 0.005, 1.] {
                let (fraction, point) = cast(corner, rail, Vec3::Y, end).unwrap();
                assert!(
                    (fraction - expected).abs() < 1e-6,
                    "{fraction} vs {expected}"
                );
                let mark = point.unwrap() - rail.center;
                assert!((mark.x - (radius - overlap)).abs() < 1e-6, "{mark:?}");
            }
        }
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
