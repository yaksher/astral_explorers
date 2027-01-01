//! Close Earth flight can put the eye below a coarse terrain triangle. Prepare
//! a small footprint under the lens first, using the normal view's grid budget.
use super::{Body, COUNT, GRID_SPLIT, N, Observer, Patch, ROW, Tile, TileCache, Vec3, Vertex};

const ORDINARY_RESERVE: usize = 24;
// The ordinary Earth spacing floor is reached at level 21. Only refine
// beyond that floor where the normal damage selector requests it.
const EDIT_LEVEL: u8 = 22;

#[derive(Clone, Copy)]
struct FootprintBox {
    lo: [u32; 2],
    hi: [u32; 2],
}

#[derive(Clone, Copy)]
pub(super) struct SurfaceFootprint {
    faces: [Option<FootprintBox>; 6],
    level: u8,
    ready: u8,
}

fn face_axes(p: Vec3, face: u8) -> (f64, f64, f64) {
    let (a, u, v) = match face / 2 {
        0 => (p.x, p.y, p.z),
        1 => (p.y, p.x, p.z),
        _ => (p.z, p.x, p.y),
    };
    (if face & 1 == 0 { a } else { -a }, u, v)
}

impl SurfaceFootprint {
    fn new(center: Vec3, half: f64, level: u8) -> Self {
        let side = 1u32 << level;
        let faces = std::array::from_fn(|i| {
            let (a, u, v) = face_axes(center, i as u8);
            if a <= half || u.abs().max(v.abs()) - a > 2. * half {
                return None;
            }
            // Conservative projection of a world-axis box onto this cube face.
            let interval = |x: f64| {
                let mid = x / a;
                let extent = half * (1. + mid.abs()) / (a - half);
                let lo = mid - extent;
                let hi = mid + extent;
                let cell = |x: f64| (((x + 1.) * (f64::from(side) / 2.)) as u32).min(side - 1);
                (lo <= 1. && hi >= -1.).then(|| (cell(lo), cell(hi)))
            };
            let (x0, x1) = interval(u)?;
            let (y0, y1) = interval(v)?;
            Some(FootprintBox {
                lo: [x0, y0],
                hi: [x1, y1],
            })
        });
        Self {
            faces,
            level,
            ready: 0,
        }
    }
    fn bounds(&self, face: u8, level: u8) -> Option<FootprintBox> {
        let b = self.faces[usize::from(face)]?;
        let shift = self.level - level;
        Some(FootprintBox {
            lo: b.lo.map(|n| n >> shift),
            hi: b.hi.map(|n| n >> shift),
        })
    }
    fn contains(&self, tile: Tile) -> bool {
        self.bounds(tile.face, tile.level).is_some_and(|b| {
            (b.lo[0]..=b.hi[0]).contains(&tile.x) && (b.lo[1]..=b.hi[1]).contains(&tile.y)
        })
    }
    pub(super) fn splits(&self, tile: Tile, patch: &Patch) -> bool {
        tile.level < self.ready
            && (tile.level + 1 != EDIT_LEVEL || patch.prepared & GRID_SPLIT != 0)
            && self.contains(tile)
    }
    fn adjacent(&self, tile: Tile, dx: i32, dy: i32) -> bool {
        let side = 1u32 << tile.level;
        if let Some((x, y)) = tile
            .x
            .checked_add_signed(dx)
            .zip(tile.y.checked_add_signed(dy))
            && x < side
            && y < side
        {
            return self.contains(Tile { x, y, ..tile });
        }
        // Project the exact edge midpoint onto the other face. Projecting
        // the neighbour's extended centre can move by almost a full cell
        // along an edge near a cube corner.
        let p = tile.cube(0.5 + 0.5 * f64::from(dx), 0.5 + 0.5 * f64::from(dy));
        let face = (0..6)
            .filter(|&face| face != tile.face)
            .max_by(|&l, &r| face_axes(p, l).0.total_cmp(&face_axes(p, r).0))
            .unwrap();
        let (a, u, v) = face_axes(p, face);
        let cell = |t| (((t / a + 1.) * (f64::from(side) / 2.)) as u32).min(side - 1);
        self.contains(Tile {
            face,
            level: tile.level,
            x: cell(u),
            y: cell(v),
        })
    }
}

impl Observer<'_> {
    // Keep the ordinary root and refinement pass moving even if the
    // footprint straddles several faces, or carries deep impact detail.
    pub(super) fn prepare_surface(
        &self,
        cache: &mut TileCache<Patch>,
        left: &mut usize,
        frame: u64,
    ) -> Option<SurfaceFootprint> {
        if self.body != Body::Earth
            || self.altitude * self.body.radius() > 100.
            || *left <= ORDINARY_RESERVE
        {
            return None;
        }

        // The narrower edited footprint resolves the lip and floor of a near cut.
        let edited = !self.damage.regions.is_empty();
        let mut region = SurfaceFootprint::new(
            self.eye + self.axes[2] * 10.,
            if edited { 14. } else { 64. },
            if edited { EDIT_LEVEL } else { 18 },
        );
        for level in 1..=region.level {
            for face in 0..6 {
                let Some(b) = region.bounds(face, level) else {
                    continue;
                };
                for y in b.lo[1]..=b.hi[1] {
                    for x in b.lo[0]..=b.hi[0] {
                        let t = Tile { face, level, x, y };
                        if level == EDIT_LEVEL && cache[&t.parent()].prepared & GRID_SPLIT == 0 {
                            continue;
                        }
                        let patch = match cache.entry(t) {
                            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                            std::collections::hash_map::Entry::Vacant(e) => {
                                if *left == ORDINARY_RESERVE {
                                    return Some(region);
                                }
                                *left -= 1;
                                e.insert(self.generate(t, self.body.radius() * t.size()))
                            }
                        };
                        patch.used = frame;
                        if level + 1 == EDIT_LEVEL {
                            // The ordinary pass may visit this tile later and
                            // recompute the same split, plus visible children.
                            patch.prepared = if self.splits(t, patch.center) {
                                GRID_SPLIT
                            } else {
                                0
                            };
                        }
                    }
                }
            }
            region.ready = level;
        }
        Some(region)
    }
}

impl SurfaceFootprint {
    pub(super) fn emit(
        &self,
        observer: &mut Observer<'_>,
        cache: &TileCache<Patch>,
        tile: Tile,
        parent: &[Vertex; COUNT],
        out: &mut Vec<Vertex>,
    ) {
        for child in tile.children() {
            let offset = child.offset();
            let parent_post = |x: usize, y: usize| parent[offset + x / 2 + ROW * (y / 2)];
            // Unsampled siblings keep the existing 5 × 5 parent quadrant.
            if !self.contains(child) {
                for y in 0..ROW {
                    for x in 0..ROW {
                        out.push(parent_post(x, y));
                    }
                }
                continue;
            }
            let start = out.len();
            observer.write_grid(child, &cache[&child], Some(&cache[&tile]), out);
            // Repeat exact parent posts only along the outer edge of the footprint.
            for (edge, dx, dy) in [(0, -1, 0), (N, 1, 0), (0, 0, -1), (N, 0, 1)] {
                if !self.adjacent(child, dx, dy) {
                    for k in 0..ROW {
                        let (x, y) = if dx != 0 { (edge, k) } else { (k, edge) };
                        out[start + x + ROW * y] = parent_post(x, y);
                    }
                }
            }
            if self.splits(child, &cache[&child]) {
                let grid: [Vertex; COUNT] = out[start..].try_into().unwrap();
                out.truncate(start);
                self.emit(observer, cache, child, &grid, out);
            }
        }
    }
}
