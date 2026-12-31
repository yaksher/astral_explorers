//! A preflight check of one logical control in a particular stage layout.
//! Move each physical copy separately against the other neutral, stowed parts.
use super::{ControlSurface, Gear, Vec3, contact::Hull};
use crate::{
    airframe::MAX_THROW,
    craft::{Instance, Part, Wing, WingControl},
    encounter::{self, Piece, Sweep},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HingeLimit {
    /// Unsigned angular travel from neutral, in radians.
    pub radians: f64,
    /// Moving and stationary physical slots in this layout.
    pub slots: [usize; 2],
    /// First touch in assembly coordinates. None means only the prefix
    /// was certified, with no confirmed contact to mark on the craft.
    pub point: Option<Vec3>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PanelClearance {
    /// Negative then positive about the outboard axis. None means full travel.
    pub limits: [Option<HingeLimit>; 2],
}

impl PanelClearance {
    pub const THROW: f64 = MAX_THROW;

    /// Returns None for a fixed panel or a part absent from this layout.
    pub fn check(parts: &[Instance], index: usize) -> Option<Self> {
        let mut copies = parts
            .iter()
            .enumerate()
            .filter(|(_, p)| p.index == index && p.wing.is_some_and(Wing::movable))
            .peekable();
        copies.peek()?;
        let hull = Hull::new(parts);
        let mut check = Self::default();
        for (slot, part) in copies {
            let hinge = ControlSurface::on_pad(slot, part);
            if hinge.aileron {
                for strip in aileron(*part) {
                    check.trace(&hull, parts, hinge, strip);
                }
            } else {
                for solid in hull.solids().iter().filter(|s| s.slot == slot) {
                    check.trace(&hull, parts, hinge, hull.member_piece(solid, Gear::Stowed));
                }
            }
        }
        Some(check)
    }

    fn trace(&mut self, hull: &Hull, parts: &[Instance], hinge: ControlSurface, strip: Piece) {
        let (origin, axis) = hinge.hinge();
        let (at, radius) = strip.bounds();
        // At one radian per second both point speed and acceleration are
        // bounded by distance from the hinge line, not its extrapolated root.
        let reach = (at - origin).cross(axis).len() + radius;
        for solid in hull.solids() {
            if solid.slot == hinge.slot {
                continue;
            }
            let other = hull.member_piece(solid, Gear::Stowed);
            let (center, bound) = other.bounds();
            if (center - at).len() > radius + bound + reach * MAX_THROW + encounter::LINK_SKIN {
                continue;
            }
            // Rotation preserves the projection on its own axis. A seated
            // root can remain flush throughout. Allow 10 microns for f32
            // socket positions, without exempting the entire host or column.
            let n = if (center - at).dot(axis) < 0. {
                axis * -1.
            } else {
                axis
            };
            if (other.support(n * -1.) - strip.support(n)).dot(n) >= -1e-5 {
                continue;
            }
            // The six contact boxes step past a tapered or swept edge.
            // Only discard them if the entire moving blade stays aft of
            // the actual fixed wing. Other neighbours still get checked.
            if parts[hinge.slot]
                .wing
                .is_some_and(|w| w.preset == Part::Aileron)
                && clears_trailing_edge(parts[solid.slot], strip, origin, axis)
            {
                continue;
            }
            for (limit, sign) in self.limits.iter_mut().zip([-1., 1.]) {
                let end = limit.map_or(MAX_THROW, |h| h.radians);
                if end > 0.
                    && let Some((radians, point)) =
                        sweep(strip, other, origin, axis * sign, reach, end)
                {
                    *limit = Some(HingeLimit {
                        radians,
                        slots: [hinge.slot, solid.slot],
                        point,
                    });
                }
            }
        }
    }
}

fn clears_trailing_edge(host: Instance, strip: Piece, pivot: Vec3, axis: Vec3) -> bool {
    let Some(wing) = host.wing.filter(|w| w.control == WingControl::Fixed) else {
        return false;
    };
    let vec = |[x, y, z]: [f32; 3]| Vec3::new(x.into(), y.into(), z.into());
    let chord = vec(host.direction([0., 1., 0.]));
    let span = vec(host.direction([0., 0., 1.]));
    let edge = vec(host.center()) - chord * (0.5 * wing.root()) - span * (0.5 * wing.span());
    let normal = (chord + span * wing.trailing_slope()).normalized();

    // Project each rotating offset on the inward edge normal. Its axial
    // term stays fixed. The other two terms multiply cos and ±sin. For
    // either 15° throw cos is positive, so the hypotenuse of the two
    // upper bounds covers every intermediate angle, even on a skew mount.
    let extent = |d: Vec3| (strip.support(d.normalized()) - pivot).dot(d);
    let axial = axis * normal.dot(axis);
    let side = normal.cross(axis);
    let forward = extent(normal - axial).max(0.);
    let reach = extent(axial) + forward.hypot(extent(side).max(extent(side * -1.)));
    (edge - pivot).dot(normal) > reach + 1e-5
}

// Restrict the neutral contact envelope to the moving trailing edge.
// Cover the tapered trapezoid between pairs of stations, including both
// boundaries. The fore panel and the two fixed tips stay on the mount.
fn aileron(part: Instance) -> [Piece; 6] {
    let wing = part.wing.unwrap();
    let pose = part.transform();
    let vec = |[x, y, z]: [f32; 3]| Vec3::new(x.into(), y.into(), z.into());
    let chord = vec(pose.direction([0., 1., 0.])).normalized();
    let span = vec(pose.direction([0., 0., 1.])).normalized();
    let right = vec(pose.direction([1., 0., 0.]));
    let step = (Wing::AILERON_END - Wing::AILERON_START) / 6.;
    let edges = |t: f64| {
        let mid = t * wing.sweep_offset();
        let width = wing.root() + t * (wing.tip() - wing.root());
        (mid + (Wing::AILERON_HINGE - 0.5) * width, mid + 0.5 * width)
    };
    std::array::from_fn(|i| {
        let t = Wing::AILERON_START + step * i as f64;
        let (a, b) = edges(t);
        let (c, d) = edges(t + step);
        let (fore, aft) = (a.min(c), b.max(d));
        let station = (t + 0.5 * step - 0.5) * wing.span();
        Piece::cuboid(
            vec(pose.center()) + span * station - chord * (0.5 * (fore + aft)),
            right,
            chord,
            Vec3::new(wing.width(), aft - fore, step * wing.span()) * 0.5,
        )
    })
}

fn sweep(
    strip: Piece,
    other: Piece,
    origin: Vec3,
    spin: Vec3,
    reach: f64,
    end: f64,
) -> Option<(f64, Option<Vec3>)> {
    let local = strip.translated(origin * -1.);
    let mut start = 0.;
    for _ in 0..8 {
        let hit = encounter::articulated(
            Vec3::ZERO,
            end - start,
            reach,
            reach,
            encounter::LINK_SKIN,
            |dt| {
                let moving = local.rotated(spin, start + dt).translated(origin);
                ([moving, other], Vec3::ZERO)
            },
        );
        match hit {
            Sweep::Clear => return None,
            Sweep::Hit(hit) => return Some((start + hit.time, Some(hit.arm_a))),
            Sweep::Unresolved(dt) if start + dt > start => start += dt,
            Sweep::Unresolved(_) => break,
        }
    }
    Some((start, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Craft, Part, Pose, WingControl};

    #[test]
    fn panel_sweep_finds_mid_travel_touch_with_two_clear_endpoints() {
        let strip = Piece::cuboid(
            Vec3::Y * -0.75,
            Vec3::X,
            Vec3::Y,
            Vec3::new(0.01, 0.75, 0.25),
        );
        let angle = MAX_THROW * 0.5;
        let pin = Piece::sphere((Vec3::Y * -1.).rotated(Vec3::Z, angle), 0.01);
        // At both ends the pin centre is sin(angle) from the centre plane.
        assert!(angle.sin() > 0.02);
        let (travel, point) = sweep(strip, pin, Vec3::ZERO, Vec3::Z, 2., MAX_THROW).unwrap();
        assert!(point.is_some());
        assert!(
            (travel - (angle - 0.02_f64.asin())).abs() < 1e-7,
            "{travel}"
        );
        assert!(sweep(strip, pin, Vec3::ZERO, Vec3::Z * -1., 2., MAX_THROW).is_none());
    }

    #[test]
    fn mounted_root_tangency_keeps_the_full_throw() {
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        let id = c.attach(Part::Elevon, 0, 43, 0, 2).unwrap();
        for mode in [
            WingControl::Fixed,
            WingControl::Movable,
            WingControl::Aileron,
        ] {
            let mut config = c.config(id).unwrap();
            config.wing.as_mut().unwrap().control = mode;
            c.set_config(id, config).unwrap();
            let check = PanelClearance::check(c.check().instances(), id);
            assert_eq!(
                check,
                (mode != WingControl::Fixed).then(PanelClearance::default)
            );
        }
        assert_eq!(PanelClearance::check(&[], id), None);
    }

    #[test]
    fn linked_copies_and_signs_follow_the_selected_stage() {
        let design = include_str!("../examples/hinge-fit.craft");
        let c = Craft::decode(design).unwrap();
        assert_eq!(c.encode().trim(), design.trim());
        // The preview is advisory. This still passes the neutral fit check.
        assert!(super::super::Flight::try_new(&c).is_ok());
        let report = c.check();
        let parts = report.instances();
        let blocked = PanelClearance::check(parts, 3).unwrap();
        let limit = blocked.limits[0].unwrap();
        assert!(limit.point.is_some());
        assert_eq!(limit.slots, [4, 5]);
        assert!((limit.radians - 0.11436168).abs() < 1e-6);
        assert_eq!(blocked.limits[1], None);
        assert_eq!(parts[3].index, parts[4].index);
        assert_eq!(parts[5].part, Part::Radial);
        assert_eq!(
            PanelClearance::check(&report.groups[0].instances, 3),
            Some(PanelClearance::default())
        );

        // Reflect the obstacle across the wing. Then move it to copy one.
        for (degrees, slot) in [(48, 4), (228, 3)] {
            let c = Craft::decode(&design.replace(",82,", &format!(",{degrees},"))).unwrap();
            let reflected = PanelClearance::check(c.check().instances(), 3).unwrap();
            let hit = reflected.limits[1].unwrap();
            assert!(hit.point.is_some());
            assert_eq!(hit.slots, [slot, 5]);
            assert!((hit.radians - limit.radians).abs() < 1e-5);
            assert_eq!(reflected.limits[0], None);
        }
    }

    #[test]
    fn reflected_mount_tests_the_physical_copy() {
        let design = include_str!("../examples/hinge-fit.craft").replace(",245,0,2,", ",295,0,m2,");
        let c = Craft::decode(&design).unwrap();
        let check = PanelClearance::check(c.check().instances(), 3).unwrap();
        let limit = check.limits[0].unwrap();
        assert_eq!(limit.slots, [4, 5]);
        assert!((limit.radians - 0.11436168).abs() < 1e-5);
        assert!(limit.point.is_some());
        assert_eq!(check.limits[1], None);
    }

    #[test]
    fn a_swept_custom_aileron_covers_both_moving_skins() {
        use crate::{craft::Airfoil, flight::PartPose};
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        let id = c.attach(Part::Elevon, 0, 36, 0, 1).unwrap();
        let mut cfg = c.config(id).unwrap();
        let foil = Airfoil::CAMBERED;
        let wing = Wing {
            control: WingControl::Aileron,
            tip_cm: 0,
            sweep_deg: -42,
            airfoil: Some(foil),
            ..cfg.wing.unwrap()
        };
        cfg.wing = Some(wing);
        c.set_config(id, cfg).unwrap();
        c.tilt(id, [9, -11, 7]).unwrap();
        let part = c.check().instances()[1];
        let mut hinge = ControlSurface::on_pad(1, &part);
        let (pivot, axis) = hinge.hinge();
        for angle in [-MAX_THROW, 0., MAX_THROW] {
            hinge.angle = angle;
            let motion = hinge.pose(PartPose::IDENTITY);
            let pieces = aileron(part).map(|piece| {
                piece
                    .translated(pivot * -1.)
                    .rotated(axis, angle)
                    .translated(pivot)
            });
            for t in [Wing::AILERON_START, 0.81, Wing::AILERON_END] {
                let chord = wing.root() * (1. - t);
                for x in [Wing::AILERON_HINGE, 0.9, 1.] {
                    for h in foil.surfaces(x) {
                        let at = [
                            h * chord,
                            -0.5 * wing.root() - t * wing.sweep_offset() + (0.5 - x) * chord,
                            (t - 0.5) * wing.span(),
                        ];
                        let [x, y, z] = part.point(at.map(|v| v as f32));
                        let point = motion.point(Vec3::new(x.into(), y.into(), z.into()));
                        assert!(pieces.iter().any(|p| p.nearest(point).0 < 1e-6));
                    }
                }
            }
        }
    }

    #[test]
    fn aileron_only_sweeps_the_outer_trailing_edge() {
        let mut c = Craft::decode(include_str!("../examples/hinge-fit.craft")).unwrap();
        let mut cfg = c.config(3).unwrap();
        cfg.wing.as_mut().unwrap().control = WingControl::Aileron;
        c.set_config(3, cfg).unwrap();
        let check = |c: &Craft| PanelClearance::check(c.check().instances(), 3).unwrap();
        assert_eq!(check(&c), PanelClearance::default());

        // Move the rail outboard next to the trailing edge.
        let mut c = c.removed(4).unwrap();
        let rail = c.attach(Part::Radial, 1, 86, 0, 1).unwrap();
        c.set_pose(
            rail,
            Pose {
                offset: [-63, 0, 140],
                ..Pose::default()
            },
        )
        .unwrap();
        let result = check(&c);
        assert_eq!(result.limits[0], None);
        let limit = result.limits[1].unwrap();
        assert_eq!(limit.slots, [4, 5]);
        assert!(
            (limit.radians.to_degrees() - 8.738).abs() < 0.001,
            "{limit:?}"
        );
        let point = limit.point.unwrap();
        let report = c.check();
        let parts = report.instances();
        let hull = Hull::new(parts);
        let rail = hull.solids().iter().find(|s| s.slot == 5).unwrap();
        assert!(hull.member_piece(rail, Gear::Stowed).nearest(point).0.abs() < 1e-7);
        let mut hinge = ControlSurface::on_pad(4, &parts[4]);
        hinge.angle = limit.radians;
        let motion = hinge.pose(crate::flight::PartPose::IDENTITY);
        let at = motion.inverse_direction(point - motion.point(Vec3::ZERO));
        assert!(
            aileron(parts[4])
                .iter()
                .any(|p| p.nearest(at).0.abs() < 1e-7)
        );
    }
}
