//! Clearance between fast turns on dry, unedited lunar ground. The exact
//! centre height, turn cap, pose, trajectory and radial events are unchanged.
use super::*;
use std::cell::Cell;

fn rigid(b: rotation::Basis) -> bool {
    (b.right.dot(b.right) - 1.).abs() < 1e-10
        && (b.nose.dot(b.nose) - 1.).abs() < 1e-10
        && b.right.dot(b.nose).abs() < 1e-10
}

impl Arc {
    // Use the same distant rejection as Location::patch. A singleton in
    // orbit can reach the response check on every tick, far above any bed.
    fn dry_sample(self, range: f64, terrain: &Terrain) -> Option<(Vec3, f64)> {
        let altitude = self.local.r.len() - self.body.radius();
        if altitude - self.body.terrain_bounds().1 > range {
            return None;
        }
        let up = self.local.r.normalized();
        Some((up, altitude - terrain.height(self.body, up, self.time)))
    }

    // Return a lower bound for the actual translated sphere only when
    // stock would build a solid patch. An absent patch has other effects.
    fn dry_gap(self, radius: f64, terrain: &Terrain) -> Option<f64> {
        let body = self.body;
        let r = self.local.r;
        let range = contact_range(body, radius, terrain);
        let (up, h) = self.dry_sample(range, terrain)?;
        if !(radius < 64. && h < 4000. && h > 2. * radius + 0.05 && h <= range) {
            return None;
        }
        let fixed = body.rotation().carry(up, -self.time);
        // Stay on the global survey, away from poles, basis switches and
        // the two western landing tiles. Exclude edits at all five sites
        // on the CURRENT selected snapshot, even for the same epoch.
        if !(fixed.y > 0.5 && fixed.z.abs() < 0.5 && terrain.sweep_slope(body, fixed, 0.5) == 0.) {
            return None;
        }
        // Every anchor describes only the immutable, uncut Moon. The
        // stencil axes rotate with the body about Z. At a fresh anchor
        // cos(tilt) > 0.8 means the two-slope vector has length < 0.75.
        thread_local! { static ANCHOR: Cell<Option<Vec3>> = const { Cell::new(None) }; }
        let d = ANCHOR
            .get()
            .map_or(f64::INFINITY, |p| (fixed - p).len() * body.radius());
        // Over this band the global field varies by <64 m/m, including
        // cubic survey, all 32 crater sites and five noise bands. Each
        // projected 1 m offset travels <1.01 d + 10 µm. A centred
        // difference therefore changes by <65 d + 1 mm on either axis.
        let tilt = 1.1 + 128. * d;
        let lower = h / (1. + tilt * tilt).sqrt() - radius - 0.01;
        if d <= 0.25 && lower > 0.01 {
            // For r - offset = R n + h up, the distance above the
            // tangent sphere is at least h (n·up). Allow 1 cm for
            // projection and local basis roundoff, leaving >1 cm.
            return Some(lower);
        }
        let patch = GroundPatch::at(self.into(), h, terrain);
        if patch.tangent(r - up * h).0.dot(up) > 0.8 {
            ANCHOR.set(Some(fixed));
            Some(0.79 * h - radius - 0.01)
        } else {
            None
        }
    }
}

impl Sweep<'_> {
    pub(super) fn clear_turn(&self, start: Arc, end: Arc) -> Option<rotation::Basis> {
        let torque = self.torque?;
        let dt = end.time - start.time;
        if start.body != Body::Moon
            || end.body != Body::Moon
            || dt > 0.0001
            || torque != Vec3::ZERO
            || self.attitude.water.is_some()
            || self.hull.damage.len() != 1
            || self.gear.summary() != Gear::Missing
            || self.gear.mixed()
            || !rigid(self.attitude.basis)
        {
            return None;
        }
        let a = start.dry_gap(self.radius, self.terrain)?;
        let b = end.dry_gap(self.radius, self.terrain)?;
        // Above skin, no support, gentle return or retry is possible.
        // This is the ordinary immediate Clear test over the whole arc.
        let (envelope, _) = self.envelope(start, end, false);
        let e = dt * (2. * envelope.rate + 0.5 * dt * envelope.curvature);
        if e < a.min(b) {
            let basis = self.attitude.pose_at(torque, self.inertia, dt);
            return rigid(basis).then_some(basis);
        }
        None
    }
}

impl Hull {
    // Check the current hull and local coordinates again after committing
    // the motion. World round-tripping can change the pilot's stencil.
    pub(in crate::flight) fn clear_turn_contact(
        &mut self,
        arc: Arc,
        terrain: &Terrain,
        center: Vec3,
        attitude: &mut Attitude,
        gear: GearView<'_>,
    ) -> bool {
        if arc.body != Body::Moon
            || self.damage.len() != 1
            || attitude.water.is_some()
            || gear.summary() != Gear::Missing
            || gear.mixed()
            || !rigid(attitude.basis)
            // A torn collar can cross an edited wall away from the
            // centre stencil. Leave the whole response to the solver.
            || (terrain.revision() != 0
                && self.folds().iter().any(|f| f.section != contact::ShellSection::Whole))
            || arc.dry_gap(self.radius(center), terrain).is_none()
        {
            return false;
        }
        self.clear_airborne(attitude);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distant_rejection_is_strict_at_the_outer_shell() {
        let body = Body::Moon;
        let terrain = Terrain::default();
        let range = 64.;
        let high = body.terrain_bounds().1;
        let shell = body.radius() + high + range;
        for distance in [shell.next_down(), shell, shell.next_up()] {
            let mut arc = lunar(&terrain, Vec3::Y, 0., 0.);
            arc.local.r = Vec3::Y * distance;
            let bound = distance - body.radius() - high;
            let measured = arc.dry_sample(range, &terrain);
            let stock = Location::from(arc)
                .patch(range, true, &terrain)
                .err()
                .unwrap();
            if distance <= shell {
                let (_, h) = measured.unwrap();
                assert_eq!(stock, h);
                assert_ne!(stock, bound);
            } else {
                assert!(measured.is_none());
                assert_eq!(stock, bound);
            }
        }
    }

    #[test]
    fn global_band_uses_the_bounded_survey() {
        let atlas = crate::terrain::elevation_pyramid(Body::Moon).unwrap();
        assert!(atlas.coverage.is_empty() && atlas.scale <= 0.5);
        assert_eq!(atlas.width, 2048);
        let radius = Body::Moon.radius();
        assert!(radius * std::f64::consts::TAU / atlas.width as f64 > 5300.);
        for tile in crate::terrain::lunar_surveys() {
            let edge = 0.4 * tile.width as f64 * tile.step / radius;
            assert!(tile.east + edge < -1.05 && tile.east - edge > -3.);
        }
    }

    fn lunar(t: &Terrain, fixed: Vec3, time: f64, height: f64) -> Arc {
        let body = Body::Moon;
        let up = body.rotation().carry(fixed, time);
        let r = up * (body.radius() + t.height(body, up, time) + height);
        Arc {
            body,
            time,
            local: State {
                r,
                v: body.surface_velocity(r),
            },
            coast: None,
        }
    }

    #[test]
    fn anchors_respect_epoch_lattice_stencil_and_global_survey_limits() {
        let t = Terrain::default();
        let moon = Body::Moon;
        let at = |x: f64, z: f64| Vec3::new(x, moon.radius(), z).normalized();
        let mut covered = 0;
        let mut n = 0;
        for x in [
            -32_000., -155., -85., -1., 0., 1., 85., 155., 12_000., 65_536.,
        ] {
            for z in [-4200., -21., 0., 155., 2048.] {
                for dx in [0., 1e-8, 0.021, 0.249999, 0.250001] {
                    for time in [0., 0.1, 400_000., 43_000_000.] {
                        let arc = lunar(&t, at(x + dx, z), time, 39.);
                        if let Some(bound) = arc.dry_gap(1., &t) {
                            let exact = arc.contact_patch(1., &t).unwrap().tangent(arc.local.r).1;
                            assert!(bound <= exact - 1. && bound > 0.01);
                            covered += 1;
                        }
                        n += 1;
                    }
                }
            }
        }
        assert!(covered > n / 2);
        for fixed in [
            Vec3::Z,
            Vec3::X,
            Vec3::Y * -1.,
            Vec3::new(0., 0.43589, 0.9).normalized(),
            Vec3::new(0., 0.866, 0.501).normalized(),
            Vec3::new(-0.99, -0.143, 0.).normalized(),
        ] {
            assert!(lunar(&t, fixed, 0., 39.).dry_gap(1., &t).is_none());
        }
    }

    #[test]
    fn selected_snapshot_excludes_edits_at_center_rim_and_shifted_samples() {
        let moon = Body::Moon;
        let at = |x| Vec3::new(x, moon.radius(), 0.).normalized();
        let plain = Terrain::default();
        let arc = lunar(&plain, Vec3::Y, 0., 18.);
        assert!(arc.dry_gap(1., &plain).is_some());
        for x in [0., 1., 1.49, -1.49] {
            let mut cut = plain.clone();
            cut.trough(moon, at(x), at(x + 0.1), 0.55, 0.08).unwrap();
            assert!(arc.dry_gap(1., cut.for_contact(false)).is_none());
            assert!(arc.dry_gap(1., cut.for_contact(true)).is_some());
        }
        for x in [0., 2., 3.99, -3.99] {
            let mut cut = plain.clone();
            cut.crater(moon, at(x), 2.).unwrap();
            assert!(arc.dry_gap(1., cut.for_contact(true)).is_none());
            assert!(
                arc.dry_gap(1., &Terrain::decode(&cut.encode()).unwrap())
                    .is_none()
            );
        }
        let mut cut = plain.clone();
        cut.excavate(moon, at(0.), 2., 0.2).unwrap();
        assert!(arc.dry_gap(1., &cut).is_none());
    }

    #[test]
    fn torn_collars_keep_the_solver_on_edited_and_restored_beds() {
        let mut c = Craft::empty();
        c.insert(crate::craft::Part::Spine, 0).unwrap();
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
        let t = Terrain::default();
        let a = lunar(&t, Vec3::Y, 0., 18.);
        let mut cut = t.clone();
        // The contact stencil is clear. Only the independent wall
        // response makes the edited snapshot ineligible here.
        cut.crater(Body::Moon, Vec3::X, 2.).unwrap();
        let restored = Terrain::decode(&cut.encode()).unwrap();
        for fore in [false, true] {
            let mut hull = Hull::new(c.check().instances());
            let mut crush = contact::Crush::default();
            crush.divide(0, fore);
            hull.apply_wear(&[0.], &crush);
            assert_ne!(hull.folds()[0].section, contact::ShellSection::Whole);
            for bed in [&t, &cut, &restored, &t, &cut] {
                assert!(a.dry_gap(hull.radius(Vec3::ZERO), bed).is_some());
                let before = bincode::serialize(&(&hull, &f.attitude)).unwrap();
                let empty = hull.clear_turn_contact(
                    a,
                    bed,
                    Vec3::ZERO,
                    &mut f.attitude,
                    Gear::Missing.into(),
                );
                assert_eq!(empty, bed.revision() == 0);
                if !empty {
                    assert_eq!(before, bincode::serialize(&(&hull, &f.attitude)).unwrap());
                }
            }
        }
    }

    #[test]
    fn reject_approaches_load_gear_air_and_ambiguous_envelopes() {
        let pod = Craft::decode("KSP7 0 Aa").unwrap();
        let mut f = Flight::try_new(&pod).unwrap();
        f.ignite();
        f.ground.release();
        let t = Terrain::default();
        let a = lunar(&t, Vec3::Y, 0., 15.);
        let b = lunar(&t, Vec3::Y, 1e-6, 15.);
        let props = f.airframe.properties(&f.stages);
        let s = f.sweep(props, Some(Vec3::ZERO));
        assert!(s.clear_turn(a, b).is_some());
        let mut endpoint = Some(Endpoint {
            basis: s.attitude.basis,
            bed: Some((a.contact_patch(s.radius, &t).unwrap(), -1.)),
        });
        let (_, hit) = s
            .advance(a, b, |_| panic!("unexpected sample"), &mut endpoint)
            .unwrap();
        assert!(hit.is_none());
        let endpoint = endpoint.unwrap();
        assert_eq!(
            endpoint.basis,
            s.attitude.pose_at(Vec3::ZERO, s.inertia, b.time - a.time)
        );
        assert!(endpoint.bed.is_none());
        for h in [-3., -1e-9, 0., 0.00018, 0.01, 1., 2. * s.radius + 0.049] {
            let c = lunar(&t, Vec3::Y, 1e-6, h);
            assert!(s.clear_turn(a, c).is_none());
        }
        let mut c = b;
        c.local.v = Vec3::X * 1e8;
        assert!(s.clear_turn(a, c).is_none());
        assert!(
            s.clear_turn(
                a,
                Arc {
                    body: Body::Earth,
                    ..b
                }
            )
            .is_none()
        );
        assert!(f.sweep(props, Some(Vec3::X)).clear_turn(a, b).is_none());
        assert!(f.sweep(props, None).clear_turn(a, b).is_none());
        assert!(
            Sweep {
                gear: Gear::Deployed.into(),
                ..s
            }
            .clear_turn(a, b)
            .is_none()
        );
        let mut wet = Flight::try_new(&pod).unwrap();
        wet.drop_offshore();
        for _ in 0..120 {
            wet.step(1. / 60.);
            if let Some(w) = wet.immersion() {
                f.attitude.water = Some(w);
                break;
            }
        }
        assert!(f.attitude.water.is_some());
        assert!(f.sweep(props, Some(Vec3::ZERO)).clear_turn(a, b).is_none());
    }
}
