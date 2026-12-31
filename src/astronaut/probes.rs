//! Read-only support geometry for a single live EVA pose.
use super::*;
use crate::encounter::Piece;
use surface::Kind;

const RADIUS: f64 = 1.5;
const REACH_Y: f64 = 0.40;

/// A patch in metres about `Eva::feet`. X points right, Y away from the
/// support, and Z along the pilot's facing. Reuse for all pads of this pose.
pub struct EvaSupport<'a> {
    pieces: Vec<Piece>,
    ground: Option<Ground<'a>>,
}

struct Ground<'a> {
    flight: &'a Flight,
    origin: Vec3,
    basis: rotation::Basis,
}

impl Flight {
    /// Only walking and surface grips use individual contacts. The ladder
    /// and handrail have their own authored grips.
    pub fn eva_support(&self) -> Option<EvaSupport<'_>> {
        let eva = self.eva()?;
        let kind = match eva.motion {
            Motion::Gripping => Some(eva.support?),
            Motion::AccessArm | Motion::Walking => None,
            Motion::Jetpack | Motion::Falling | Motion::Climbing => return None,
        };
        let basis = self.suit()?.attitude.basis;
        let mut pieces = Vec::new();
        let range = RADIUS.hypot(REACH_Y);
        if eva.motion == Motion::AccessArm {
            let hatch = self.hatch()?;
            let (right, out) = hatch.surface_axes(basis.nose);
            let half = Vec3::new(ARM_WIDTH * 0.5, 0.085, ARM_LENGTH * 0.5);
            let mid = hatch.sill - eva.feet + out * half.z - basis.nose * half.y;
            pieces.push(Piece::cuboid(
                basis.local(mid),
                basis.local(right),
                Vec3::Y,
                half,
            ));
        } else if kind == Some(Kind::Hull) {
            if let Some((origin, near)) = surface::hull_near(self, eva.feet, range) {
                pieces.extend(
                    near.map(|p| p.placed(origin, |v| basis.local(self.attitude.basis.world(v)))),
                );
            }
        } else if self.body == Body::Earth && kind != Some(Kind::Terrain) {
            let origin = ground::site_position(eva.feet, self.time);
            let near = ground::site_solids(eva.feet, self.time, range);
            pieces.extend(near.map(|p| {
                p.placed(origin, |v| {
                    basis.local(self.body.rotation().carry(v, self.time))
                })
            }));
        }
        let ground = ((eva.motion == Motion::Walking || kind == Some(Kind::Terrain))
            && self.body.is_solid())
        .then(|| Ground {
            flight: self,
            origin: eva.feet - self.body.position(self.time),
            basis,
        });
        Some(EvaSupport { pieces, ground })
    }
}

impl EvaSupport<'_> {
    /// First exposed surface under the pad, as (local height, outward unit
    /// normal). Leave the limb unplanted over a void, a wall or a drop out
    /// of reach. The probe spans ±40 cm in Y within a 1.5 m stance radius.
    pub fn sample(&self, x: f64, z: f64) -> Option<(f64, Vec3)> {
        if !(0.0..=RADIUS * RADIUS).contains(&(x * x + z * z)) {
            return None;
        }
        let start = Vec3::new(x, REACH_Y, z);
        let hits = self.pieces.iter().filter_map(|piece| {
            let depth = piece.ray_entry(start, Vec3::Y * -1., 2. * REACH_Y, 0.)?;
            let point = start - Vec3::Y * depth;
            // Approach the face from outside so a coplanar seam doesn't
            // choose a sidewall on rounding. Starting inside blocks the
            // ray, but the clipped start itself isn't a supporting face.
            let (gap, normal) = piece.nearest(point + Vec3::Y * 1e-7);
            Some((point.y, if gap < 0. { Vec3::ZERO } else { normal }))
        });
        let ground = self.ground.as_ref().and_then(|g| g.sample(x, z));
        hits.chain(ground)
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.y.total_cmp(&b.1.y)))
            .filter(|(_, n)| n.y > 0.1)
    }
}

impl Ground<'_> {
    fn sample(&self, x: f64, z: f64) -> Option<(f64, Vec3)> {
        let f = self.flight;
        let body = f.body;
        let at = self.origin + self.basis.world(Vec3::new(x, 0., z));
        // Follow suit Y even when gripping a slope. Bracket the surface
        // before refining so the pad cannot slide sideways or reach a
        // distant floor. Keep the short offsets in primary-relative axes.
        let probe = |y: f64| {
            let p = at + self.basis.nose * y;
            let up = p.normalized();
            let levels = f.terrain.levels(body, up, f.time);
            (p.len() - body.radius() - levels.floor, up, levels)
        };
        let (mut lo, mut hi) = (-REACH_Y, REACH_Y);
        let mut below = probe(lo).0;
        if below > 0. {
            return None;
        }
        let mut above = probe(hi).0;
        if above < 0. || above <= below {
            return None;
        }
        for _ in 0..6 {
            let y = lo - below * (hi - lo) / (above - below);
            let (gap, up, levels) = probe(y);
            if gap.abs() < 1e-5 {
                if levels.floor < levels.height {
                    return None;
                }
                let point = up * (body.radius() + levels.floor);
                let n = f.terrain.normal(body, up, point, f.time);
                return Some((y, self.basis.local(n)));
            }
            if gap < 0. {
                (lo, below) = (y, gap);
            } else {
                (hi, above) = (y, gap);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pilot() -> Flight {
        Flight::try_new(&Craft::decode("KSP7 0 AaBaDa").unwrap()).unwrap()
    }

    fn stance(f: &mut Flight, kind: Option<Kind>, feet: Vec3, up: Vec3, facing: Vec3) {
        let eva = f.crew.outside.as_mut().unwrap();
        eva.motion = if kind.is_some() {
            Motion::Gripping
        } else {
            Motion::Walking
        };
        eva.support = kind;
        eva.feet = feet;
        eva.facing = facing;
        eva.place(f.crew.supported.as_mut().unwrap(), up, Vec3::ZERO);
    }

    fn check((y, n): (f64, Vec3), height: f64, normal: Vec3) {
        assert!((y - height).abs() < 1e-5, "{y} vs {height}");
        assert!((n - normal).len() < 1e-5, "{n:?} vs {normal:?}");
    }

    #[test]
    fn deck_ends_at_the_sill_and_ladder_and_air_skip_probes() {
        let mut f = pilot();
        assert!(f.eva_support().is_none());
        f.disembark(false);
        let deck = f.eva_support().unwrap();
        check(deck.sample(0.89, 0.2).unwrap(), 0., Vec3::Y);
        assert!(deck.sample(0.91, 0.2).is_none());
        assert!(deck.sample(0., -0.01).is_none());
        assert!(deck.sample(0., 1.51).is_none());
        assert!(deck.sample(f64::NAN, 0.).is_none());
        f.step_suit(Vec3::Y * -1.);
        assert_eq!(f.eva().unwrap().motion, Motion::Climbing);
        assert!(f.eva_support().is_none());
        f.crew.outside.as_mut().unwrap().motion = Motion::Falling;
        assert!(f.eva_support().is_none());
    }

    #[test]
    fn separate_panels_reveal_the_near_face_without_bridging_the_gap() {
        let n = Vec3::new(-0.5, 1., 0.).normalized();
        let along = n.cross(Vec3::Z);
        let slab = |x: f64, y: f64| {
            Piece::cuboid(
                Vec3::new(x, y - 0.005, 0.),
                Vec3::X,
                Vec3::Y,
                Vec3::new(0.2, 0.005, 0.3),
            )
        };
        let ramp = Piece::cuboid(
            Vec3::Y * 0.05 + along * 0.3 - n * 0.005,
            along,
            n,
            Vec3::new(0.3, 0.005, 0.3),
        );
        let mut patch = EvaSupport {
            pieces: vec![slab(-0.21, 0.), slab(0.21, -0.15), ramp, slab(-0.7, -0.41)],
            ground: None,
        };
        for _ in 0..2 {
            check(patch.sample(-0.1, 0.).unwrap(), 0., Vec3::Y);
            check(patch.sample(0.2, 0.).unwrap(), 0.15, n);
            assert!(patch.sample(-0.005, 0.).is_none());
            assert!(patch.sample(-0.7, 0.).is_none());
            assert!(patch.sample(0.2, 0.31).is_none());
            patch.pieces.reverse();
        }
        // A wall covering the entire cast must not create a phantom step.
        patch.pieces.push(Piece::cuboid(
            Vec3::ZERO,
            Vec3::X,
            Vec3::Y,
            Vec3::new(0.3, 1., 0.1),
        ));
        assert!(patch.sample(0.2, 0.).is_none());
    }

    #[test]
    fn curved_flexed_hull_returns_distinct_local_normals_and_an_open_rim() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
        f.disembark(false);
        f.ground.release();
        f.status = Status::Flying;
        f.attitude.basis = f.attitude.basis.turn(Vec3::new(-1.3, 0.6, 2.1));
        f.ground.hulls[0].deform(&[Deflection {
            translation: Vec3::new(0.14, 0.23, -0.18),
            rotation: Vec3::new(0.12, -0.03, 0.15),
        }]);
        let pose = f.part_poses()[0];
        let basis = f.attitude.basis;
        let world = |v| basis.world(pose.direction(v));
        let depth = f64::from(PartCrush::POD_SHOULDER) * 0.5;
        let slope = f64::from(PartCrush::CAP_SLOPE);
        let tip = f64::from(PartCrush::POD_TIP);
        let anchor = Vec3::new(tip + slope * depth, -depth, 0.);
        let up = Vec3::new(1., slope, 0.).normalized();
        let facing = Vec3::Z.cross(up);
        let feet = f.pos + f.model_tip_offset() + basis.world(pose.point(anchor));
        stance(&mut f, Some(Kind::Hull), feet, world(up), world(facing));
        let patch = f.eva_support().unwrap();
        for x in [-0.16, 0.16] {
            for z in [-0.25, 0., 0.25] {
                let (y, normal) = patch.sample(x, z).unwrap();
                let p = anchor + Vec3::Z * x + up * y + facing * z;
                let rho = p.x.hypot(p.z);
                assert!(y < -0.01 && (rho + slope * p.y - tip).abs() < 1e-6);
                let n = Vec3::new(p.x / rho, slope, p.z / rho).normalized();
                assert!((normal - Vec3::new(n.z, n.dot(up), n.dot(facing))).len() < 1e-6);
            }
        }
        assert!(patch.sample(0., 1.2).is_none());
    }

    #[test]
    fn spinning_grip_carries_the_patch_without_writing_flight_state() {
        let mut f = pilot();
        f.orbit_test();
        f.attitude.momentum = Vec3::new(300., -65., 80.);
        f.disembark(false);
        assert!(f.eva_support().is_none());
        f.grip();
        assert!(f.eva().unwrap().on_rail() && f.eva_support().is_none());
        f.step_suit(Vec3::X);
        assert_eq!(f.eva().unwrap().support, Some(Kind::Hull));
        let pads = |f: &Flight| {
            let patch = f.eva_support().unwrap();
            [-0.1, 0.1].map(|x| [-0.15, 0., 0.15].map(|z| patch.sample(x, z).unwrap()))
        };
        let state = bincode::serialize(&f).unwrap();
        let before = pads(&f);
        assert_eq!(before, pads(&f));
        assert!(state == bincode::serialize(&f).unwrap());
        let start = f.eva().unwrap().feet;
        let up = f.suit().unwrap().direction();
        for _ in 0..20 {
            f.step_suit(Vec3::ZERO);
        }
        assert!((start - f.eva().unwrap().feet).len() > 100.);
        assert!((up - f.suit().unwrap().direction()).len() > 1e-4);
        for (hit, (y, n)) in pads(&f)
            .into_iter()
            .flatten()
            .zip(before.into_iter().flatten())
        {
            check(hit, y, n);
        }
    }

    #[test]
    fn inverted_grip_on_a_rotating_facility_stops_at_the_canopy_lip() {
        let mut f = pilot();
        f.disembark(false);
        for time in [0., 20_000.] {
            f.time = time;
            let feet = ground::site_world(Vec3::new(85., 4.375, -40.), time);
            let up = Body::Earth.rotation().carry(Vec3::Y * -1., time);
            stance(&mut f, Some(Kind::Site), feet, up, Vec3::Z);
            let patch = f.eva_support().unwrap();
            check(patch.sample(0.1, 0.49).unwrap(), 0., Vec3::Y);
            assert!(patch.sample(0.1, 0.51).is_none());
        }
        f.terrain.excavate(Body::Earth, Vec3::Y, 16., 4.).unwrap();
        let feet = ground::site_world(Vec3::ZERO, f.time);
        stance(&mut f, None, feet, feet.normalized(), Vec3::Z);
        assert!(f.eva_support().unwrap().sample(0., 0.).is_none());
    }

    #[test]
    fn lunar_cut_matches_the_rotating_survey_on_foot_and_on_a_grip() {
        let mut f = pilot();
        f.disembark(false);
        let b = Body::Moon;
        f.body = b;
        f.time = 21_000.;
        f.terrain.excavate(b, Vec3::Y, 32., 8.).unwrap();
        // At three quarters of the radius the probes straddle the cut's
        // sloping wall, clear of the flat inner half and the outer rim.
        let fixed = (Vec3::Y * b.radius() + Vec3::Z * 24.).normalized();
        let up = b.rotation().carry(fixed, f.time);
        let survey = f.terrain.survey(b, up, f.time);
        let center = b.position(f.time);
        let feet = center + up * (b.radius() + survey.surface.height);
        assert!(survey.normal.dot(up) < 0.99);
        for (kind, y_axis) in [(None, up), (Some(Kind::Terrain), survey.normal)] {
            let right = y_axis.cross(Vec3::Z).normalized();
            let facing = right.cross(y_axis);
            stance(&mut f, kind, feet, y_axis, facing);
            let patch = f.eva_support().unwrap();
            for z in [-0.25, 0., 0.25] {
                let (y, n) = patch.sample(0.1, z).unwrap();
                let p = feet - center + right * 0.1 + facing * z + y_axis * y;
                let s = f.terrain.survey(b, p.normalized(), f.time);
                assert!((p.len() - b.radius() - s.surface.height).abs() < 1e-5);
                assert!((right * n.x + y_axis * n.y + facing * n.z - s.normal).len() < 1e-7);
            }
            if kind.is_none() {
                let height = |z| patch.sample(0., z).unwrap().0;
                let rise = height(0.25) - height(-0.25);
                assert!(rise > 0.15, "{rise}");
            }
        }
    }
}
