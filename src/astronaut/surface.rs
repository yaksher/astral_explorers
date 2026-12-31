//! EVA probes use the collision solids at the current flight epoch.
use super::*;
use crate::encounter::Piece;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Kind {
    Hull,
    Site,
    Terrain,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Contact {
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f64,
}

/// Preserve the sign until projection. If the probe crosses a surface,
/// the most negative gap takes priority over nearby, still-clear features.
fn closest(pieces: impl Iterator<Item = Piece>, probe: Vec3, range: f64) -> Option<(f64, Vec3)> {
    pieces
        .map(|piece| piece.nearest(probe))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .filter(|(gap, _)| gap.abs() <= range)
}

fn terrain(f: &Flight, world: Vec3, range: f64) -> Option<Contact> {
    let body = f.body;
    if !body.is_solid() {
        return None;
    }
    let center = body.position(f.time);
    let probe = world - center;
    let altitude = probe.len() - body.radius();
    let (low, high) = body.terrain_bounds();
    if altitude < low - range || altitude > high + range {
        return None;
    }

    // A radial footpoint would drag a climber downhill at every step.
    // Project the original probe onto successive tangent planes, sampling
    // the actual height at each step. Bound the work on rough terrain.
    let mut up = probe.normalized();
    let mut surface = f.terrain.levels(body, up, f.time);
    let slope = ground::terrain_slope(body) + f.terrain.slope(body);
    if (altitude - surface.height).abs() > range * slope.hypot(1.) {
        return None;
    }
    let mut refinements = 4;
    loop {
        if surface.floor < surface.height {
            return None;
        }
        let point = up * (body.radius() + surface.height);
        let normal = f.terrain.normal(body, up, point, f.time);
        let delta = probe - point;
        let tangent = delta - normal * delta.dot(normal);
        if refinements == 0 || tangent.dot(tangent) < 1e-14 {
            let distance = delta.len();
            return (distance <= range).then_some(Contact {
                point: center + point,
                normal,
                distance,
            });
        }
        up = (point + tangent).normalized();
        surface = f.terrain.levels(body, up, f.time);
        refinements -= 1;
    }
}

/// The grip controller and the visual pads must use exactly the same
/// deformed pieces, gear positions and model-space origin.
pub(super) fn hull_near(
    f: &Flight,
    world: Vec3,
    range: f64,
) -> Option<(Vec3, impl Iterator<Item = Piece> + '_)> {
    let (hull, center) = f.geometry(f.airframe.properties(&f.stages));
    let basis = f.attitude.basis;
    let offset = world - f.pos;
    let (mid, half) = hull.enclosure(basis, center);
    let d = offset - mid;
    if d.x.abs() > half.x + range || d.y.abs() > half.y + range || d.z.abs() > half.z + range {
        return None;
    }
    let probe = basis.local(offset) + center;
    let gears = f.gears();
    let pieces = hull.solids().iter().filter_map(move |solid| {
        let gear = gears.at(solid.slot);
        if solid.leg() && gear == Gear::Missing {
            return None;
        }
        // Flexure can carry the entire part outside its rest bounds.
        // Test the posed sphere before rotating any feature axes.
        let pose = hull.pose(solid.slot);
        let piece = hull.member_piece(solid, gear);
        let (at, radius) = piece.bounds();
        let delta = probe - pose.point(at);
        (delta.dot(delta) <= (radius + range).powi(2)).then(|| piece.deformed(pose))
    });
    Some((probe, pieces))
}

/// World-space point and outward unit normal, with reach measured in metres.
pub(super) fn nearest(f: &Flight, world: Vec3, kind: Kind, range: f64) -> Option<Contact> {
    let (gap, normal) = match kind {
        Kind::Hull => {
            let (probe, pieces) = hull_near(f, world, range)?;
            let (gap, n) = closest(pieces, probe, range)?;
            (gap, f.attitude.basis.world(n))
        }
        Kind::Site => {
            if f.body != Body::Earth {
                return None;
            }
            let pieces = ground::site_solids(world, f.time, range);
            let (gap, n) = closest(pieces, ground::site_position(world, f.time), range)?;
            (gap, Body::Earth.rotation().carry(n, f.time))
        }
        Kind::Terrain => return terrain(f, world, range),
    };
    Some(Contact {
        point: world - normal * gap,
        normal,
        distance: gap.abs(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(f: &Flight, kind: Kind, point: Vec3, normal: Vec3) {
        let probe = point + normal * 0.2;
        assert!(nearest(f, probe, kind, 0.19).is_none());
        let hit = nearest(f, probe, kind, 0.21).unwrap();
        assert!((hit.point - point).len() < 1e-6, "{hit:?} vs {point:?}");
        assert!((hit.normal - normal).len() < 1e-6, "{hit:?} vs {normal:?}");
        assert!((hit.distance - 0.2).abs() < 1e-6);
    }

    #[test]
    fn rotating_canopy_grip_turns_from_ceiling_to_rim() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
        f.time = 20_000.;
        let bottom = Vec3::new(85., 4.375, -40.);
        let edge = bottom + Vec3::Z * 0.5;
        let down = Vec3::Y * -1.;
        for (p, n) in [
            (bottom, down),
            (edge, (down + Vec3::Z).normalized()),
            (edge + Vec3::Y * 0.2, Vec3::Z),
        ] {
            check(
                &f,
                Kind::Site,
                ground::site_world(p, f.time),
                f.body.rotation().carry(n, f.time),
            );
        }
        f.body = Body::Moon;
        assert!(nearest(&f, ground::site_world(bottom, f.time), Kind::Site, 1.).is_none());
    }

    #[test]
    fn the_grip_follows_a_moving_landing_pad() {
        let ring = Craft::decode("KSP7 0 Ca").unwrap();
        let mut f = Flight::formation(&ring, Site::Orbit).unwrap();
        let radial = (Vec3::X + Vec3::Z).normalized();
        let down = f.direction() * -1.;
        for gear in [
            Gear::Deployed,
            Gear::Stowed.reverse().after(gear::SECONDS * 0.5),
        ] {
            f.gear = gear;
            let leg = gear.pose();
            let sole =
                radial * leg.radius - Vec3::Y * (leg.depth + gear::SOLE_DROP + gear::SOLE_HEIGHT);
            let point = f.pos + f.model_tip_offset() + f.attitude.basis.world(sole);
            check(&f, Kind::Hull, point, down);
            f.gear = Gear::Missing;
            assert!(nearest(&f, point, Kind::Hull, 0.21).is_none());
        }
    }

    #[test]
    fn grip_follows_independently_deployed_landing_rings() {
        let craft = Craft::decode("KSP7 0 AaCaBaBaCaDa").unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.command_gear(Some(4));
        f.step(gear::SECONDS);
        assert_eq!(f.part_gear(1), Gear::Stowed);
        assert_eq!(f.part_gear(4), Gear::Deployed);

        let (hull, _) = f.geometry(f.airframe.properties(&f.stages));
        let deployed_sole = |slot| {
            let leg = hull
                .solids()
                .iter()
                .find(|s| s.slot == slot && s.leg())
                .unwrap();
            let (hinge, axis, radial) = hull.gear_frame(leg).unwrap();
            let sole = hinge + radial * gear::DEPLOYED_RADIUS
                - axis * (gear::FOOT_DEPTH - gear::HINGE_DEPTH);
            f.pos + f.model_tip_offset() + f.attitude.basis.world(hull.pose(slot).point(sole))
        };
        let down = f.direction() * -1.;
        check(&f, Kind::Hull, deployed_sole(4), down);
        let probe = deployed_sole(1) + down * 0.2;
        assert!(nearest(&f, probe, Kind::Hull, 0.21).is_none());
    }

    #[test]
    fn grip_on_a_taper_follows_flex_and_attitude() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
        f.attitude.basis = f.attitude.basis.turn(Vec3::new(-1.3, 0.6, 2.1));
        f.ground.hulls[0].deform(&[Deflection {
            translation: Vec3::new(0.14, 0.23, -0.18),
            rotation: Vec3::new(0.12, -0.03, 0.15),
        }]);
        let pose = f.part_poses()[0];
        let depth = f64::from(PartCrush::POD_SHOULDER) * 0.5;
        let slope = f64::from(PartCrush::CAP_SLOPE);
        let radius = f64::from(PartCrush::POD_TIP) + slope * depth;
        let p = pose.point(Vec3::new(radius, -depth, 0.));
        let n = pose.direction(Vec3::new(1., slope, 0.).normalized());
        check(
            &f,
            Kind::Hull,
            f.pos + f.model_tip_offset() + f.attitude.basis.world(p),
            f.attitude.basis.world(n),
        );
    }

    #[test]
    fn grip_follows_a_rotating_cut_but_rejects_water_and_high_orbits() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
        f.time = 21_000.;
        f.terrain.excavate(Body::Earth, Vec3::Y, 16., 4.).unwrap();
        let wet = ground::site_world(Vec3::ZERO, f.time);
        assert!(nearest(&f, wet, Kind::Terrain, 0.5).is_none());

        f.body = Body::Moon;
        let b = f.body;
        f.terrain.excavate(b, Vec3::Y, 32., 8.).unwrap();
        let fixed = (Vec3::Y * b.radius() + Vec3::Z * 16.).normalized();
        let up = b.rotation().carry(fixed, f.time);
        let survey = f.terrain.survey(b, up, f.time);
        let p = b.position(f.time) + up * (b.radius() + survey.surface.height);
        assert!(survey.normal.dot(up) < 0.99);
        check(&f, Kind::Terrain, p, survey.normal);
        assert!(nearest(&f, p + up * 100_000., Kind::Terrain, 0.5).is_none());
    }
}
