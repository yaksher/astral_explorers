//! A zero-height inland plain is not an ocean. Flood whole connected
//! depressions, so neither a cut nor a stroke gains a vertical water wall.
use super::{Body, Cut, Grid, Journal, Profile, Vec3, cell};

// The spaceport island's coast signal is at least 0.42 - d/68,000
// minus the sum of HILLS scales / 120,000. Even at 14 km that is
// positive, at every mesh spacing, before the atlas blend starts.
pub(super) const INLAND: f64 = 14_000.;

impl super::Terrain {
    // Exactly at the datum a sloped shore can still displace the edge of
    // a hull. Exclude the dry apron, including slopes from nearby rims.
    pub(crate) fn dry_interior(body: Body, up: Vec3, time: f64) -> bool {
        if body != Body::Earth {
            return false;
        }
        let fixed = body.rotation().carry(up, -time);
        (fixed - Vec3::Y).len() * body.radius() < INLAND
    }
}

impl Cut {
    // Outer zeros of the signed profiles in Cut::sample, rounded up.
    // The raised rim and displaced bank cannot carry water.
    pub(super) fn basin(self) -> f64 {
        self.radius
            * match self.profile {
                Profile::Manual => 1.,
                Profile::Impact => 0.817228992814739,
                Profile::Trough(_) => 0.610664887306717,
            }
    }

    fn end(self) -> Vec3 {
        match self.profile {
            Profile::Trough(end) => end,
            _ => self.center,
        }
    }

    fn connects(self, other: Self) -> bool {
        let reach = self.basin() + other.basin();
        let near = |a: Self, b: Self| {
            a.distance2(b.center) < reach * reach
                || matches!(b.profile, Profile::Trough(_)) && a.distance2(b.end()) < reach * reach
        };
        if near(self, other) || near(other, self) {
            return true;
        }
        // Two short great-circle arcs can also intersect between caps.
        let crosses = |a: Self, b: Self| {
            let normal = a.center.cross(a.end() - a.center);
            (b.center - a.center).dot(normal) * (b.end() - a.center).dot(normal) < 0.
        };
        matches!(self.profile, Profile::Trough(_))
            && matches!(other.profile, Profile::Trough(_))
            && crosses(self, other)
            && crosses(other, self)
    }

    // Use the same sparse buckets as the sampler. A very large impact
    // can enclose many empty cells, so visit only populated buckets then.
    fn visit(self, grids: &[Grid], mut found: impl FnMut(usize) -> bool) -> bool {
        let reach = (self.basin() + (self.end() - self.center).len()).min(2. * self.body.radius());
        let r = Vec3::new(reach, reach, reach);
        for grid in grids {
            let [body, x, y, z] = cell(self.body, self.center - r, grid.size);
            let [_, u, v, w] = cell(self.body, self.center + r, grid.size);
            let mut visit = |b: &super::Bucket| {
                b.candidates(self.center, reach)
                    .any(|id| found(id as usize))
            };
            if reach > 2. * grid.size {
                for (&[id, i, j, k], bucket) in &grid.cells {
                    if body == id
                        && (x..=u).contains(&i)
                        && (y..=v).contains(&j)
                        && (z..=w).contains(&k)
                        && visit(bucket)
                    {
                        return true;
                    }
                }
            } else {
                for i in x..=u {
                    for j in y..=v {
                        for k in z..=w {
                            if grid.cells.get(&[body, i, j, k]).is_some_and(&mut visit) {
                                return true;
                            }
                        }
                    }
                }
            }
        }
        false
    }
}

// High-energy contact ignores shallow stroke geometry. A pool connected
// through one of those strokes still covers every retained impact bowl.
fn flood_substrate(substrate: &mut Option<super::Terrain>, id: usize, cut: Cut) {
    if cut.profile == Profile::Impact
        && let Some(super::Terrain(Some(j))) = substrate
    {
        let slot = id - cut.skipped as usize;
        if !j.cuts[slot].flooded {
            let j = std::sync::Arc::make_mut(j);
            j.cuts[slot].flooded = true;
            j.dry_count -= 1;
            j.water_inland = true;
        }
    }
}

impl Journal {
    // Called for a new record or the extension of a still-dry stroke.
    // Recompute on load and on hidden-flash previews. Derived wet flags
    // participate in Cut equality for support wakes and mesh invalidation.
    pub(super) fn flood(&mut self, id: usize) {
        let cut = self.cuts[id];
        if cut.body != Body::Earth || cut.depth == 0. {
            return;
        }
        let origin = Vec3::Y * cut.body.radius();
        let distance = (cut.center - origin).len();
        let reach = cut.basin();
        let far = distance.max((cut.end() - origin).len());
        let source = cut.profile == Profile::Manual || far + reach >= INLAND;
        let connected = || {
            self.water_inland
                && cut.visit(&self.grids, |i| {
                    self.cuts[i].flooded && cut.connects(self.cuts[i])
                })
        };
        if !source && !connected() {
            return;
        }
        self.cuts[id].flooded = true;
        flood_substrate(&mut self.substrate, id, cut);
        self.dry_count -= 1;
        if distance - reach - (cut.end() - cut.center).len() >= INLAND {
            return;
        }
        self.water_inland = true;
        if self.dry_count == 0 {
            return;
        }
        let mut pending = vec![cut];
        while let Some(wet) = pending.pop() {
            wet.visit(&self.grids, |i| {
                let next = &mut self.cuts[i];
                if !next.flooded && wet.connects(*next) {
                    next.flooded = true;
                    flood_substrate(&mut self.substrate, i, *next);
                    self.dry_count -= 1;
                    pending.push(*next);
                }
                self.dry_count == 0
            });
            if self.dry_count == 0 {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{HILLS, Terrain};

    const EARTH: Body = Body::Earth;

    fn at(x: f64, z: f64) -> Vec3 {
        Vec3::new(x, EARTH.radius(), z).normalized()
    }

    // Check contact (cached), scalar and bulk rendering at each probe.
    fn wet(t: &Terrain, p: Vec3) -> bool {
        let levels = t.fixed_levels(EARTH, p);
        let s = t.sample(EARTH, p, 0.);
        assert_eq!((levels.floor, levels.height), (s.floor(EARTH), s.height));
        let mesh = t.mesh_sample(EARTH, p, 0.);
        let bulk = t.mesh_sampler(EARTH).sample(p, 0.);
        assert_eq!((bulk.height, bulk.material), (mesh.height, mesh.material));
        assert_eq!(mesh.height, levels.height);
        assert_eq!(mesh.material < 0., levels.height > levels.floor);
        levels.height > levels.floor
    }

    #[test]
    fn dry_bowl_reaches_below_the_palette_offset_and_across_the_apron() {
        let mut t = Terrain::default();
        let p = at(300., 0.);
        t.crater(EARTH, p, 220.).unwrap();
        for x in [299.99, 300., 300.01] {
            assert!(!wet(&t, at(x, 0.)));
            assert!(t.fixed_levels(EARTH, at(x, 0.)).height < -48.);
        }
        assert_eq!(t.dry_depth_bound(), 220. * 0.22);
        let coarse = t.mesh_sample(EARTH, p, 440.);
        assert_eq!(
            coarse.height,
            Terrain::default().sample(EARTH, p, 440.).height
        );
        assert_eq!(coarse.scar, 0.);
    }

    #[test]
    fn lowering_profiles_connect_but_rims_and_bounding_boxes_do_not() {
        let p = at(0., -120.);
        for (x, z, flooded) in [(10., 0., true), (12., 0., false), (9., 9., false)] {
            for manual_first in [false, true] {
                let mut t = Terrain::default();
                for manual in [manual_first, !manual_first] {
                    if manual {
                        t.excavate(EARTH, at(x, -120. + z), 5., 1.).unwrap();
                    } else {
                        t.crater(EARTH, p, 8.).unwrap();
                    }
                }
                assert_eq!(wet(&t, p), flooded);
                assert_eq!(wet(&Terrain::decode(&t.encode()).unwrap(), p), flooded);
            }
        }
    }

    #[test]
    fn crossing_strokes_carry_a_remote_pool_to_both_contact_views() {
        let start = at(-21., -5.);
        let mut t = Terrain::default();
        t.crater(EARTH, start, 3.).unwrap();
        t.trough(EARTH, at(-20., -5.), at(20., -5.), 0.5, 0.08)
            .unwrap();
        t.trough(EARTH, at(8., -12.), at(8., 11.), 0.5, 0.08)
            .unwrap();
        let end = at(8., 11.);
        t.crater(EARTH, end, 3.).unwrap();
        let dry = t.clone();
        t.excavate(EARTH, at(10., 11.), 2., 0.1).unwrap();
        let loaded = Terrain::decode(&t.encode()).unwrap();
        for current in [&t, &loaded] {
            for fast in [false, true] {
                let a = dry.for_contact(fast);
                let b = current.for_contact(fast);
                assert!(!wet(a, start));
                assert!(wet(b, start));
                assert_eq!(
                    a.fixed_levels(EARTH, start).floor,
                    b.fixed_levels(EARTH, start).floor
                );
                assert!(b.changes_since(a).affects(EARTH, start, 0.));
                assert!(a.changes_since(b).affects_grid(EARTH, start, 0., 0.1));
            }
        }
    }

    #[test]
    fn remote_strokes_still_coalesce() {
        let mut t = Terrain::default();
        let at = |x| at(90_000. + x, 0.);
        t.trough(EARTH, at(0.), at(3.), 0.5, 0.08).unwrap();
        t.trough(EARTH, at(3.), at(6.), 0.5, 0.08).unwrap();
        assert_eq!(t.revision(), 1);
        assert_eq!(t.dry_depth_bound(), 0.);
        assert_eq!(t.cuts(), Terrain::decode(&t.encode()).unwrap().cuts());
    }

    #[test]
    fn island_limit_does_not_slice_a_bowl_and_open_ocean_stays_wet() {
        let sum = HILLS.iter().map(|h| h.0).sum::<f64>();
        assert!(0.42 - INLAND / 68000. - sum / 120000. > 0.);
        let mut t = Terrain::default();
        let at_limit = |offset: f64| {
            let half = (INLAND + offset) / (2. * EARTH.radius());
            Vec3::Y.rotated(Vec3::Z, 2. * half.asin())
        };
        t.crater(EARTH, at_limit(0.), 12_000.).unwrap();
        for x in [-1., -0.001, 0., 0.001, 1.] {
            assert!(wet(&t, at_limit(x)));
        }
        let sea = (1..=72)
            .map(|i| Vec3::Y.rotated(Vec3::Z, (5. * i as f64).to_radians()))
            .find(|&p| Terrain::default().sample(EARTH, p, 0.).material < -100.)
            .unwrap();
        t.crater(EARTH, sea, 8.).unwrap();
        assert!(wet(&t, sea));
    }
}
