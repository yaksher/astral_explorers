//! Preflight travel from the installed pose. Move one physical copy
//! and one axis at a time, with all other drives stationary.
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
        Self::inspect::<true>(craft, report, row, index)
    }

    fn inspect<const PREPARE: bool>(
        craft: &Craft,
        report: &Report,
        row: usize,
        index: usize,
    ) -> Option<Self> {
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
        for (base, _) in copies {
            let step = match Step::axial(group, &structure, 0, base, hull.id(base), 1.) {
                Ok(step) => step,
                Err(DriveLock::NoOutput) => return Some(Self::NoOutput),
                Err(DriveLock::Braced) => return Some(Self::Braced),
            };
            result.trace::<PREPARE>(&hull, &step, SweepMode::Inspection);
        }
        Some(result)
    }

    fn trace<const PREPARE: bool>(&mut self, hull: &contact::Hull, step: &Step, mode: SweepMode) {
        let down = step.down;
        let solids = hull.solids();
        let moving = |s: &contact::Solid| step.ids.contains(hull.id(s.slot));
        let fixed = || solids.iter().filter(|s| !moving(s));
        // Large cuts can have hundreds of members on each side.
        // One projection per fixed piece can reject most pairs
        // before constructing a second path. Keep hull order for
        // simultaneous contacts, and allocate nothing on small arms.
        let mut floors = Vec::new();
        let mut first = f64::INFINITY;
        let large = PREPARE && solids.len() >= 24;
        if large && step.ids.len() >= 3 {
            for b in fixed() {
                let q = step.path(hull, Gear::Stowed, b, false);
                let floor = q.piece.support(down * -1.).dot(down);
                floors.push((floor, b));
                first = first.min(floor);
            }
        }
        for a in solids.iter().filter(|s| moving(s)) {
            let p = step.path(hull, Gear::Stowed, a, true);
            let limit = face_limit(p, down);
            let mut check = |b: &contact::Solid| {
                if a.slot == step.head && b.slot == step.base && hull.shaft(a) {
                    return;
                }
                let q = step.path(hull, Gear::Stowed, b, false);
                let end = match *self {
                    Self::Limited { fraction, .. } => fraction,
                    _ => 1.,
                };
                if large && clear_arc(p, q, end) {
                    return;
                }
                if let Some((fraction, point)) = cast(p, q, down, limit, end, mode) {
                    *self = Self::Limited {
                        fraction,
                        slots: [a.slot, b.slot],
                        contact: point
                            .map(|v| (v, hull.member_piece(b, Gear::Stowed).cross_section(v))),
                    };
                }
            };
            if floors.is_empty() {
                fixed().for_each(check);
            } else if limit + encounter::GRAZE_GAP >= first {
                for &(floor, b) in &floors {
                    if limit + encounter::GRAZE_GAP >= floor {
                        check(b);
                    }
                }
            }
        }
    }
}

/// Each throw stops at the earliest obstruction across all installed copies.
/// A locked copy prevents both axes moving on that copy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MountTravel {
    Unattached {
        copy: usize,
    },
    Braced {
        copy: usize,
    },
    /// Negative swivel, positive swivel, then pitch. None means full travel.
    Axes([Option<HingeLimit>; 3]),
}

impl MountTravel {
    // Axis bit and distance from the neutral command to each physical stop.
    const THROWS: [(usize, f64); 3] = [(0, -SWIVEL_ZERO), (0, 1. - SWIVEL_ZERO), (PITCH, 1.)];

    pub fn ranges() -> [f64; 3] {
        Self::THROWS.map(|(axis, amount)| stroke(Part::Turret, axis) * amount)
    }

    pub fn check(craft: &Craft, report: &Report, row: usize, index: usize) -> Option<Self> {
        let group = report.groups.iter().chain(&report.pad).nth(row)?;
        let mut copies = group
            .instances
            .iter()
            .enumerate()
            .filter(|(_, p)| p.index == index && p.part == Part::Turret)
            .peekable();
        copies.peek()?;
        let structure = Structure::for_group(craft, report, group);
        let hull = contact::Hull::linked(&group.instances, &structure, 0);
        let mut travel = [JointTravel::Clear; 3];
        for (ordinal, (base, _)) in copies.enumerate() {
            let copy = ordinal + 1;
            for (limit, (axis, amount)) in travel.iter_mut().zip(Self::THROWS) {
                let id = hull.id(base) | axis;
                let step = match Step::mount(group, &structure, 0, base, id, 0., amount) {
                    Ok(step) => step,
                    Err(DriveLock::NoOutput) => return Some(Self::Unattached { copy }),
                    Err(DriveLock::Braced) => return Some(Self::Braced { copy }),
                };
                // The moving shell is the mount itself. There is no axial
                // output seating on its base, even against its own host.
                limit.trace::<true>(&hull, &step, SweepMode::Powered { seat: false });
            }
        }
        let ranges = Self::ranges();
        Some(Self::Axes(std::array::from_fn(|i| match travel[i] {
            JointTravel::Limited {
                fraction,
                slots,
                contact,
            } => Some(HingeLimit {
                radians: ranges[i].abs() * fraction,
                slots,
                point: contact.map(|(point, _)| point),
            }),
            _ => None,
        })))
    }
}

// For an overhanging piece, try a plane facing the midpoint of
// the center chord. An earlier obstruction shortens that chord.
fn clear_arc(p: Path, q: Path, end: f64) -> bool {
    let to = p.at(end);
    let mid = (p.piece.bounds().0 + to.piece.bounds().0) * 0.5;
    let n = (q.piece.bounds().0 - mid).normalized();
    peak_overlap(p, to, q, n, end) < -encounter::GRAZE_GAP
}

// Each material point stays within a·dt²/8 of its chord on this
// plane. The two extreme projections bound every chord, even when
// different corners support the endpoints.
fn peak_overlap(from: Path, to: Path, q: Path, n: Vec3, dt: f64) -> f64 {
    let curve = from.piece.acceleration(from.spin, n);
    from.overlap(q, n).max(to.overlap(q, n)) + curve * dt.powi(2) * 0.125
}

// A flat bearing may slide or open from zero gap. Bound the projection
// onto the mounting normal for the entire stroke. For an elbow, both
// sine and cosine lie in [0, 1] on its quarter turn.
pub(super) fn face_limit(p: Path, n: Vec3) -> f64 {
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

#[derive(Clone, Copy)]
pub(super) enum SweepMode {
    Inspection,
    Powered { seat: bool },
}

impl SweepMode {
    fn depth(self, gap: f64) -> f64 {
        match self {
            // The inspection begins at the installed pose. An embedded
            // mount can open without ever returning to its original depth.
            Self::Inspection => BEARING_SLOP - gap.min(0.),
            // A flight step can start partway through the same contact.
            // Do not grant another 20 µm on each subdivision. An already
            // deeper fitting may open or slide with only roundoff to spare.
            Self::Powered { .. } => BEARING_SLOP.max(encounter::LINK_SKIN - gap),
        }
    }
}

pub(super) fn cast(
    p: Path,
    q: Path,
    down: Vec3,
    limit: f64,
    end: f64,
    motion: SweepMode,
) -> Option<(f64, Option<Vec3>)> {
    // A strict gap separates the whole motion. A retracting head may
    // also seat on its own base within the bearing tolerance.
    let floor = (q.center - p.center + q.piece.support(down * -1.)).dot(down);
    let seat = matches!(motion, SweepMode::Powered { seat: true });
    if limit + encounter::GRAZE_GAP < floor || (seat && limit <= floor + BEARING_SLOP) {
        return None;
    }
    // A returning elbow can approach its own base from a gap all
    // the way to the detent. Include the bow of the short final arc.
    if seat && peak_overlap(p, p.at(end), q, down, end) <= BEARING_SLOP {
        return None;
    }
    let (mut face, gap) = match encounter::proximity(p, q, encounter::GRAZE_GAP) {
        encounter::Proximity::Apart(gap) => {
            // Reuse the separating plane from the initial support query.
            // The obstacle is fixed and no point on the moving piece can
            // cross this much clear space during the remaining stroke.
            if gap > encounter::GRAZE_GAP + (p.velocity.len() + p.piece.reach(p.spin)) * end {
                return None;
            }
            return free_cast(p, q, 0., end);
        }
        encounter::Proximity::Near(face, gap) => (face, gap),
    };
    if limit <= floor + BEARING_SLOP {
        return None;
    }
    let mut depth = motion.depth(gap);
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
        // In flight the output can already be turned. The touching
        // plane then follows its current face instead of the base.
        if peak_overlap(other, other.at(end), p, face.normal * -1., end) <= depth {
            return None;
        }
    }

    let mut start = 0.;
    let mut from = p;
    let mut step = end;
    // Report the last checked fraction if a persistent contact cannot
    // be bounded within the inspection budget.
    for _ in 0..4096 {
        let next = (start + step).min(end);
        let to = p.at(next);
        let n = face.normal;
        let peak = peak_overlap(from, to, q, n, next - start);
        if peak > depth {
            if next - start <= 1e-7
                && let Some((hit, gap)) = encounter::support(to, q, 0.)
                && gap < -depth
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
        depth = depth.min(motion.depth(gap));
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
        super::cast(p, q, down, face_limit(p, down), end, SweepMode::Inspection)
    }

    #[test]
    fn prepared_cuts_match_every_pair() {
        let check = |text: &str, index| {
            let craft = Craft::decode(text).unwrap();
            let report = craft.check();
            let actual = JointTravel::check(&craft, &report, 0, index).unwrap();
            let exhaustive = JointTravel::inspect::<false>(&craft, &report, 0, index).unwrap();
            assert_eq!(actual, exhaustive, "{text}");
            actual
        };
        for n in [23, 24, 25, 32, 63, 64, 65, 128, 500] {
            let index = n / 2;
            let top = "Ba".repeat(index - 1);
            let bottom = "Ba".repeat(n - index - 2);
            for code in ["~01C1a", "~01C2a", "~01C3a"] {
                let text = format!("KSP7 0 {top}Ba{code}{bottom}~02F0a");
                assert_eq!(check(&text, index), JointTravel::Clear);
            }
            let text = format!("KSP7 0 {top}~02F1a~01C2a~02F2a{bottom}");
            let JointTravel::Limited { slots, contact, .. } = check(&text, index) else {
                panic!("missed cabin on {n} part stack");
            };
            assert_eq!(slots, [index - 1, index + 1]);
            assert!(contact.is_some());
        }
        // The same elbow with a longer payload and several fixed
        // outboard columns extending back above the pivot.
        for (version, side) in [
            (8, "90,0,m2,0,0,Ba"),
            (7, "0,0,8,0,2,BaBaBa"),
            (7, "0,0,8,0,3,BaBaBaBa"),
        ] {
            let tower = "Ba".repeat(24);
            let text = format!("KSP{version} 0 {tower}~02F1a~01C2a~02F2a 26,{side}");
            let JointTravel::Limited { contact, .. } = check(&text, 25) else {
                panic!("missed cabin with columns");
            };
            assert!(contact.is_some());
        }
    }

    #[test]
    fn radial_obstacles_on_both_sides_of_a_stage_cut_match_every_pair() {
        let column = "Ba".repeat(8);
        for joint in ["~01C1a", "~01C2a", "~01C3a"] {
            for degrees in [0, 15, 30, 45, 90, 165] {
                let text = format!(
                    "KSP7 0 {column}{joint}{column}~02F0aEaBa 7,0,0,4,0,0,Ba 9,{degrees},0,4,0,0,Ba"
                );
                let craft = Craft::decode(&text).unwrap();
                let report = craft.check();
                assert_eq!(report.groups.len(), 2);
                for row in [0, 1] {
                    let expected = JointTravel::inspect::<false>(&craft, &report, row, 8).unwrap();
                    let actual = JointTravel::check(&craft, &report, row, 8).unwrap();
                    assert_eq!(actual, expected, "{text} row {row}");
                }
            }
        }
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
    fn a_turning_rim_can_close_the_gap_even_when_its_centre_stays_put() {
        let p = Path {
            center: Vec3::ZERO,
            piece: Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.12, 1., 0.1)),
            spin: Vec3::Z * (0.5 * TAU),
            velocity: Vec3::ZERO,
        };
        let q = Path {
            piece: Piece::sphere(Vec3::X * 0.8, 0.08),
            spin: Vec3::ZERO,
            ..p
        };
        // The near face reaches the sphere when 0.8 cos(angle) = 0.2.
        let expected = 0.25_f64.acos() / (0.5 * TAU);
        assert!(encounter::support(p.at(1.), q, 0.).is_none());
        for mode in [SweepMode::Inspection, SweepMode::Powered { seat: false }] {
            let (t, _) = super::cast(p, q, Vec3::Z, face_limit(p, Vec3::Z), 1., mode).unwrap();
            assert!((t - expected).abs() < 1e-6);
        }
    }

    #[test]
    fn powered_contact_uses_the_remaining_allowance() {
        let q = Path {
            center: Vec3::ZERO,
            piece: Piece::sphere(Vec3::ZERO, 0.5),
            spin: Vec3::ZERO,
            velocity: Vec3::ZERO,
        };
        for seat in [false, true] {
            let clear = |initial: f64, travel: f64| {
                let p = Path {
                    piece: Piece::sphere(Vec3::X * (1. - initial), 0.5),
                    velocity: Vec3::X * travel,
                    ..q
                };
                let mode = SweepMode::Powered { seat };
                super::cast(p, q, Vec3::Y, face_limit(p, Vec3::Y), 1., mode).is_none()
            };
            assert!(clear(15e-6, -4e-6));
            assert!(!clear(15e-6, -6e-6));
            // A deflection can already have driven two members deeper.
            // Allow motion out of that condition, including a partial opening.
            assert!(clear(100e-6, 0.));
            assert!(clear(100e-6, 5e-6));
            assert!(clear(100e-6, 200e-6));
            assert!(!clear(100e-6, -1e-6));
        }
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
