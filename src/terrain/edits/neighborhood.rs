//! Keep the original ordered cut IDs that could affect any point of a
//! small tile. Nearby normal samples can then share the sparse grid walk.
use super::{Body, Journal, Profile, Relief, Vec3, cell};

const SIDE: f64 = 4.;
const PAD: f64 = SIDE / 2. + 0.001;
const CAP: usize = 16;
const N: usize = 128;

#[derive(Clone, Copy)]
struct Tile {
    key: [i32; 4],
    ids: [u16; CAP],
    count: usize,
}

impl Tile {
    fn gather(journal: &Journal, body: Body, key: [i32; 4]) -> Self {
        let [_, x, y, z] = key;
        let center = Vec3::new(x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5) * SIDE;
        let mut tile = Self {
            key,
            ids: [0; CAP],
            count: 0,
        };
        // Grid edges are multiples of 64 m, doubled for larger craters.
        // The half-open tile is wholly in one cell per grid, even at
        // negative coordinates. Never union adjacent buckets or sort IDs.
        for grid in &journal.grids {
            let Some(bucket) = grid.cells.get(&cell(body, center, grid.size)) else {
                continue;
            };
            for id in bucket.candidates(center, PAD) {
                let cut = journal.cuts[id as usize];
                let possible = if matches!(cut.profile, Profile::Trough(_)) {
                    cut.may_reach(center, PAD)
                } else {
                    let d = center - cut.center;
                    d.x.abs().max(d.y.abs()).max(d.z.abs()) <= cut.extent() + PAD
                };
                if possible {
                    tile.count += 1;
                    if tile.count > CAP {
                        // Cache the overflow marker. Every point uses the
                        // original full walk, never a partial accumulation.
                        return tile;
                    }
                    tile.ids[tile.count - 1] = id;
                }
            }
        }
        tile
    }
}

pub(super) struct Neighborhoods([Option<Tile>; N]);

impl Neighborhoods {
    pub(super) const EMPTY: Self = Self([None; N]);

    pub(super) fn clear(&mut self) {
        self.0.fill(None);
    }

    pub(super) fn relief(&mut self, journal: &Journal, body: Body, p: Vec3) -> Option<Relief> {
        // Fall back for saturating cell indices, invalid positions or a
        // tiny negative coordinate that could round to -0 on a coarser grid.
        let safe = |x: f64| x.abs() <= 4e9 && (x >= 0. || x <= -1e-12);
        if !safe(p.x) || !safe(p.y) || !safe(p.z) {
            return None;
        }
        let key = cell(body, p, SIDE);
        let k = key[1] as usize
            ^ (key[2] as usize).wrapping_mul(47)
            ^ (key[3] as usize).wrapping_mul(19);
        let slot = &mut self.0[k & (N - 1)];
        let tile = match slot {
            Some(tile) if tile.key == key => tile,
            _ => slot.insert(Tile::gather(journal, body, key)),
        };
        let mut relief = Relief::default();
        for &id in tile.ids.get(..tile.count)? {
            journal.cuts[id as usize].sample(p, 0., &mut relief);
        }
        Some(relief)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::Terrain;

    fn point(body: Body, x: f64, z: f64) -> Vec3 {
        let r = body.radius();
        Vec3::new(
            x / r,
            (1. - (x / r).powi(2) - (z / r).powi(2)).sqrt(),
            z / r,
        )
    }

    fn check(t: &Terrain, body: Body, unit: Vec3) {
        let d = t.relief(body, unit, 0.).lowering();
        for base in [0., -15., 200.] {
            assert_eq!(
                t.edited_floor(body, unit, base).to_bits(),
                body.limit_height(base - d).to_bits()
            );
        }
    }

    #[test]
    fn stencil_straddles_signed_cell_corners_in_grid_order() {
        let body = Body::Earth;
        for corner in [-256., -128., -64., -4., 0., 4., 64., 128., 256.] {
            let p = |x, z| point(body, corner + x, -corner + z);
            let mut t = Terrain::default();
            t.crater(body, p(1., -2.), 98.).unwrap();
            t.excavate(body, p(-1., 0.), 6., 0.7).unwrap();
            t.crater(body, p(0., 1.), 191.).unwrap();
            t.crater(body, p(2., 2.), 73.).unwrap();
            t.trough(body, p(-5., 0.), p(5., 0.), 1., 0.12).unwrap();
            let journal = t.0.as_ref().unwrap();
            assert_eq!(journal.grids.len(), 3);
            let mut pool = Neighborhoods::EMPTY;
            for x in [-1., -1e-8, 0., 1e-8, 1.] {
                for z in [-1., -1e-8, 0., 1e-8, 1.] {
                    let u = p(x, z);
                    let r = u * body.radius();
                    let tile = Tile::gather(journal, body, cell(body, r, SIDE));
                    assert_eq!(&tile.ids[..tile.count], &[0, 3, 1, 4, 2]);
                    assert_eq!(
                        pool.relief(journal, body, r).unwrap().lowering().to_bits(),
                        t.relief(body, u, 0.).lowering().to_bits()
                    );
                    check(&t, body, u);
                    check(&t, Body::Moon, u);
                }
            }
            for i in -80..=80 {
                for z in [0., 1.01, -0.67] {
                    check(&t, body, p(i as f64 * 0.1, z));
                }
            }
        }
    }

    #[test]
    fn sealed_runs_and_overfull_tiles_match_direct_samples() {
        let body = Body::Moon;
        let at = |x, z| point(body, x, z);
        let mut t = Terrain::default();
        for i in 0..40 {
            let x = if i % 8 == 0 { 6. } else { 25. };
            t.excavate(body, at(x, 6.), 2., 0.001 * (i + 1) as f64)
                .unwrap();
        }
        let journal = t.0.as_ref().unwrap();
        let mut pool = Neighborhoods::EMPTY;
        for _ in 0..2 {
            for (x, n) in [(6., 5), (25., CAP + 1), (44., 0)] {
                let u = at(x, 6.);
                let p = u * body.radius();
                let tile = Tile::gather(journal, body, cell(body, p, SIDE));
                assert_eq!(tile.count, n);
                assert_eq!(pool.relief(journal, body, p).is_none(), n > CAP);
                check(&t, body, u);
            }
        }
        for i in 0..512 {
            check(&t, body, at(i as f64 / 10., 6.001));
        }
        assert!(
            pool.relief(journal, body, Vec3::new(-1e-310, body.radius(), 0.))
                .is_none()
        );
        assert!(
            pool.relief(journal, body, Vec3::new(1e12, body.radius(), 0.))
                .is_none()
        );
        let bytes = size_of::<[Neighborhoods; 2]>();
        eprintln!("additional tile bytes per worker = {bytes}");
        assert!(bytes <= 16 * 1024);
    }

    #[test]
    fn extended_stroke_evicts_an_empty_tile_without_changing_revision() {
        let body = Body::Moon;
        let at = |x| point(body, x, -3.);
        let mut t = Terrain::default();
        t.trough(body, at(-12.), at(-6.), 1., 0.15).unwrap();
        let old = t.clone();
        let mut other = t.clone();
        other.trough(body, at(-6.), at(1.), 1., 0.15).unwrap();
        check(&t, body, at(5.));
        t.trough(body, at(-6.), at(9.), 1., 0.15).unwrap();
        assert_eq!(old.revision(), t.revision());
        assert_eq!(t.revision(), other.revision());
        assert!(t.edited_floor(body, at(5.01), 0.) < 0.);
        for terrain in [&t, &other, &old, t.for_contact(true), &t, &old, &t] {
            for x in [0., 5., 5.02, 6., 8., 8.1] {
                check(terrain, body, at(x));
            }
        }
    }
}
