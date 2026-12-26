//! Ordered local excavations on the reference sphere. Sparse 3D grids in
//! planet-fixed metres span all render faces, including edges and poles.
//! The sparse index is derived and never written to the save.
use super::{APRON, Body, Surface, Vec3, smooth};
use std::{collections::HashMap, fmt, sync::Arc};

const CELL: f64 = 64.;
const SHORE: f64 = 8.;
const MAX_CUTS: usize = 16384;
const HEADER: &[u8; 4] = b"TER\x06";
const RECORD: usize = 2 + 5 * size_of::<f64>();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditError {
    NoGround,
    Position,
    Size,
    Capacity,
    Format,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoGround => "This body has no solid ground",
            Self::Position => "Expected a finite position on the reference sphere",
            Self::Size => "Use a positive radius (2–64 m for manual cuts) and positive depth up to one quarter of the radius",
            Self::Capacity => "Terrain edit log is full",
            Self::Format => "Unknown or incomplete terrain file",
        })
    }
}
impl std::error::Error for EditError {}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Cut {
    body: Body,
    center: Vec3,
    radius: f64,
    depth: f64,
    impact: bool,
}

impl Cut {
    fn validate(self) -> Result<(), EditError> {
        if !self.body.is_solid() {
            return Err(EditError::NoGround);
        }
        let distance = self.center.len();
        if !distance.is_finite() || (distance - self.body.radius()).abs() > 1e-6 {
            return Err(EditError::Position);
        }
        let valid = (self.impact || (2.0..=CELL).contains(&self.radius))
            && (2. * self.radius).is_finite()
            && self.depth > 0.
            && self.depth <= 0.25 * self.radius;
        if !valid {
            return Err(EditError::Size);
        }
        Ok(())
    }

    fn extent(self) -> f64 {
        if self.impact {
            1.5 * self.radius
        } else {
            self.radius
        }
    }

    // Signed excavation depth and radial material coordinate. Collision,
    // bathymetry, the mesh and the deposit all use the same footprint.
    fn sample(self, p: Vec3, spacing: f64) -> (f64, f64) {
        let d = p - self.center;
        let d2 = d.dot(d);
        if d2 >= self.extent().powi(2) || spacing >= 2. * self.radius {
            return (0., 0.);
        }
        let q = d2 / self.radius.powi(2);
        let weight = 1. - smooth(0.5 * self.radius, 2. * self.radius, spacing);
        if !self.impact {
            // Manual cuts keep a flat inner half for stable footings.
            return (self.depth * (1. - smooth(0.25, 1., q)) * weight, 0.);
        }
        let x = q.sqrt();
        let bowl = (1. - q).max(0.).powi(2);
        let rim = 0.28 * smooth(0.68, 1., x) * (1. - smooth(1., 1.5, x));
        (self.depth * (bowl - rim) * weight, (1. - x / 1.5) * weight)
    }
}

fn cell(body: Body, p: Vec3, size: f64) -> [i32; 4] {
    let axis = |x: f64| (x / size).floor() as i32;
    [body as i32, axis(p.x), axis(p.y), axis(p.z)]
}

#[derive(Default, Debug, Clone)]
struct Bucket {
    ids: Vec<u16>,
    slope: f64,
    depth: f64,
}

#[derive(Default, Debug, Clone)]
struct Grid {
    size: f64,
    cells: HashMap<[i32; 4], Bucket>,
    slope: [f64; Body::ALL.len()],
    depth: [f64; Body::ALL.len()],
}

#[derive(Default, Debug, Clone)]
struct Journal {
    cuts: Vec<Cut>,
    grids: Vec<Grid>,
    apron: Vec<u16>,
    deck_removed: bool,
    runway_removed: bool,
}

impl Journal {
    fn nearby(&self, body: Body, p: Vec3) -> impl Iterator<Item = u16> + '_ {
        self.grids
            .iter()
            .filter_map(move |g| g.cells.get(&cell(body, p, g.size)))
            .flat_map(|bucket| bucket.ids.iter().copied())
    }

    fn push(&mut self, cut: Cut) {
        debug_assert!(self.cuts.len() < MAX_CUTS && MAX_CUTS <= u16::MAX as usize);
        // Allocate only occupied scales. Even kilometre-wide rims use
        // at most four cells per axis, including on journal reload.
        let mut size = CELL;
        while size < cut.radius {
            size *= 2.;
        }
        let grid = match self.grids.iter_mut().find(|g| g.size == size) {
            Some(grid) => grid,
            None => {
                self.grids.push(Grid {
                    size,
                    ..Grid::default()
                });
                self.grids.last_mut().unwrap()
            }
        };
        let extent = cut.extent();
        let r = Vec3::new(extent, extent, extent);
        let [body, x, y, z] = cell(cut.body, cut.center - r, size);
        let [_, u, v, w] = cell(cut.body, cut.center + r, size);
        // The list is always in application order, independent of hashing.
        for i in x..=u {
            for j in y..=v {
                for k in z..=w {
                    let cell = grid.cells.entry([body, i, j, k]).or_default();
                    cell.ids.push(self.cuts.len() as u16);
                    // Manual: |smooth'| <= 1.5 / 0.75, |q'| <= 2 / radius.
                    // Impact: |bowl'| < 1.55 and |rim'| <= 0.28 * 1.5 / 0.32.
                    cell.slope += 4. * cut.depth / cut.radius;
                    let bound = &mut grid.slope[body as usize];
                    *bound = bound.max(cell.slope);
                    cell.depth += cut.depth;
                    let bound = &mut grid.depth[body as usize];
                    *bound = bound.max(cell.depth);
                }
            }
        }
        if cut.body == Body::Earth {
            let site = (cut.center - Vec3::Y * cut.body.radius()).len();
            if site < APRON + extent + SHORE {
                self.apron.push(self.cuts.len() as u16);
                self.deck_removed |= site < extent + 5.;
                use crate::facilities::{RUNWAY_HALF_LENGTH, RUNWAY_HALF_WIDTH, RUNWAY_Z};
                let dx = (cut.center.x.abs() - f64::from(RUNWAY_HALF_LENGTH)).max(0.);
                let dz = ((cut.center.z - f64::from(RUNWAY_Z)).abs()
                    - f64::from(RUNWAY_HALF_WIDTH))
                .max(0.);
                self.runway_removed |= dx.hypot(dz) <= extent;
            }
        }
        self.cuts.push(cut);
    }
}

/// A snapshot is cheap to retain across the physics / display handoff.
/// The common unmodified world has neither an allocation nor a grid lookup.
#[derive(Default, Clone, Debug)]
pub struct Terrain(Option<Arc<Journal>>);

/// Both tails matter when reverting, branching or loading a different save
/// with the same number of edits. The shared prefix needs no invalidation.
pub struct Changes<'a> {
    removed: &'a [Cut],
    added: &'a [Cut],
}

impl Changes<'_> {
    /// Test a sphere on the reference shell. Include the normal stencil
    /// or the render tile's ghost border in the caller's extent.
    pub fn affects(&self, body: Body, fixed_unit: Vec3, extent: f64) -> bool {
        self.affects_grid(body, fixed_unit, extent, 0.)
    }

    /// A coarser grid never sampled a fully faded stamp.
    pub fn affects_grid(&self, body: Body, fixed_unit: Vec3, extent: f64, spacing: f64) -> bool {
        let p = fixed_unit * body.radius();
        let extent = if body == Body::Earth && spacing > 0. {
            extent + SHORE
        } else {
            extent
        };
        self.removed.iter().chain(self.added).any(|cut| {
            let d = p - cut.center;
            cut.body == body
                && spacing < 2. * cut.radius
                && d.dot(d) <= (cut.extent() + extent).powi(2)
        })
    }
}

/// Retains only a fixed number of procedural Earth lattice cells for a
/// single body's immutable visual draw. Other worlds use the original path.
pub struct MeshSampler<'a> {
    terrain: &'a Terrain,
    body: Body,
    noise: super::vale::MeshNoise,
}

impl MeshSampler<'_> {
    /// Fine display tree cover on Earth, evaluated from the same exact
    /// procedural field as `terrain::grove` without repeating hash corners.
    pub fn grove(&mut self, unit: Vec3) -> f64 {
        debug_assert_eq!(self.body, Body::Earth);
        self.noise.grove(unit * Body::Earth.radius())
    }

    pub fn sample(&mut self, unit: Vec3, spacing: f64) -> Surface {
        let body = self.body;
        if body != Body::Earth {
            return self.terrain.mesh_sample(body, unit, spacing);
        }
        let base = self.noise.sample(unit * body.radius(), spacing);
        let s = self.terrain.edited(body, unit, spacing, base);
        self.terrain.mesh_material(body, unit, spacing, s)
    }
}

impl Terrain {
    pub const MAX_SAVE_BYTES: usize = 8 + MAX_CUTS * RECORD;

    fn cuts(&self) -> &[Cut] {
        self.0.as_ref().map_or(&[], |journal| &journal.cuts)
    }

    /// Revision within this history. Compare snapshots when switching
    /// histories, since a different edit can have the same ordinal.
    pub fn revision(&self) -> usize {
        self.cuts().len()
    }

    pub fn same_snapshot(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// Omit exactly the impact sites still covered by expanding flashes.
    /// The previous frame normally already has that journal. A cold capture
    /// or seek can reconstruct it without undoing later unrelated edits.
    pub(crate) fn during_flashes(
        &self,
        previous: &Self,
        body: Body,
        sites: impl Iterator<Item = Vec3>,
    ) -> Self {
        let Some(journal) = &self.0 else {
            return self.clone();
        };
        let mut hidden = Vec::new();
        for site in sites {
            let p = site.normalized() * body.radius();
            if let Some(id) = journal
                .nearby(body, p)
                .filter(|&id| {
                    let cut = journal.cuts[id as usize];
                    cut.impact && (cut.center - p).len() < 1e-5 && !hidden.contains(&id)
                })
                .max()
            {
                hidden.push(id);
            }
        }
        if hidden.is_empty() {
            return self.clone();
        }
        let visible = journal
            .cuts
            .iter()
            .enumerate()
            .filter_map(|(i, cut)| (!hidden.contains(&(i as u16))).then_some(cut));
        if previous.revision() + hidden.len() == self.revision()
            && previous.cuts().iter().eq(visible.clone())
        {
            return previous.clone();
        }
        let mut preview = Journal::default();
        for &cut in visible {
            preview.push(cut);
        }
        Self(Some(Arc::new(preview)))
    }

    pub fn changes_since<'a>(&'a self, old: &'a Self) -> Changes<'a> {
        let (before, after) = (old.cuts(), self.cuts());
        let common = if self.same_snapshot(old) {
            before.len()
        } else {
            before.iter().zip(after).take_while(|(a, b)| a == b).count()
        };
        Changes {
            removed: &before[common..],
            added: &after[common..],
        }
    }

    /// Direction is relative to the primary in its rotating frame.
    pub fn excavate(
        &mut self,
        body: Body,
        fixed: Vec3,
        radius: f64,
        depth: f64,
    ) -> Result<(), EditError> {
        self.push(Cut {
            body,
            center: fixed.normalized() * body.radius(),
            radius,
            depth,
            impact: false,
        })
    }

    /// The radius is measured at the lip. Ejecta extend another half radius.
    pub(crate) fn crater(&mut self, body: Body, fixed: Vec3, radius: f64) -> Result<(), EditError> {
        self.push(Cut {
            body,
            center: fixed.normalized() * body.radius(),
            radius,
            depth: radius * 0.22,
            impact: true,
        })
    }

    fn push(&mut self, cut: Cut) -> Result<(), EditError> {
        cut.validate()?;
        if self.revision() == MAX_CUTS {
            return Err(EditError::Capacity);
        }
        Arc::make_mut(self.0.get_or_insert_with(Arc::default)).push(cut);
        Ok(())
    }

    /// Extra slope over this body's natural relief. The global bound
    /// sums the maximum from each occupied grid scale. Check only
    /// nearby cells for the fine sweep.
    pub(crate) fn slope(&self, body: Body) -> f64 {
        self.0
            .as_ref()
            .map_or(0., |j| j.grids.iter().map(|g| g.slope[body as usize]).sum())
    }

    pub(crate) fn local_slope(&self, body: Body, up: Vec3, reach: f64) -> f64 {
        let Some(journal) = &self.0 else {
            return 0.;
        };
        if reach > CELL {
            return self.slope(body);
        }
        let p = up * body.radius();
        let r = Vec3::new(reach, reach, reach);
        journal
            .grids
            .iter()
            .map(|g| {
                let [id, x, y, z] = cell(body, p - r, g.size);
                let [_, u, v, w] = cell(body, p + r, g.size);
                let mut slope = 0_f64;
                for i in x..=u {
                    for j in y..=v {
                        for k in z..=w {
                            if let Some(b) = g.cells.get(&[id, i, j, k]) {
                                slope = slope.max(b.slope);
                            }
                        }
                    }
                }
                slope
            })
            .sum()
    }

    /// Maximum extra relief that a finer mesh can expose inside a tile.
    /// The caller supplies a point on its central ray and the distance
    /// between coarse posts on the reference cube in metres.
    pub fn mesh_edit_margin(&self, body: Body, center: Vec3, step: f64) -> f64 {
        let Some(journal) = &self.0 else {
            return 0.;
        };
        // Even opposite endpoints of a cut cannot span more than its
        // depth plus the maximum impact rim. Take maxima per occupied
        // cell so disjoint excavations do not inflate every tile.
        let depth: f64 = journal.grids.iter().map(|g| g.depth[body as usize]).sum();
        if depth == 0. {
            return 0.;
        }
        // A 4 × 4 coarse quadrant has half-diagonal sqrt(8) steps.
        // A finer post is at most sqrt(1/2) steps from a coarse post.
        // The spacing fade adds at most another 1/4 step of equivalent
        // displacement (weight derivative <= 1/r, slope bound 4d/r).
        let reach = 2. * std::f64::consts::SQRT_2 * step;
        let slope = if reach <= CELL {
            self.local_slope(body, center.normalized(), reach)
        } else {
            self.slope(body)
        };
        (1.28 * depth).min(slope * step)
    }

    pub fn sample(&self, body: Body, unit: Vec3, spacing: f64) -> Surface {
        let base = super::sample(body, unit, spacing);
        self.edited(body, unit, spacing, base)
    }

    pub(super) fn point(&self, body: Body, unit: Vec3) -> Surface {
        self.edited(body, unit, 0., super::point(body, unit))
    }

    fn edited(&self, body: Body, unit: Vec3, spacing: f64, base: Surface) -> Surface {
        let Some(journal) = &self.0 else {
            return base;
        };
        let p = unit * body.radius();
        let mut depth = 0.;
        let mut scar = 0_f64;
        for i in journal.nearby(body, p) {
            let (cut, deposit) = journal.cuts[i as usize].sample(p, spacing);
            depth += cut;
            scar = scar.max(deposit);
        }
        if depth == 0. && scar == 0. {
            return base;
        }
        let floor = body.limit_height(base.floor(body) - depth);
        if body.has_ocean() {
            let vale_land = body == Body::Earth && floor >= 0.;
            Surface {
                height: floor.max(0.),
                material: if vale_land { floor + 32. } else { floor },
                scar,
                ..base
            }
        } else {
            Surface {
                height: floor,
                scar,
                ..base
            }
        }
    }

    pub(super) fn apron_edited(&self) -> bool {
        self.0.as_ref().is_some_and(|j| !j.apron.is_empty())
    }

    /// A cut into the strip closes it and removes its paint; the actual
    /// terrain underneath still supports a crossing or returning aircraft.
    pub fn has_runway(&self) -> bool {
        self.0.as_ref().is_none_or(|j| !j.runway_removed)
    }

    pub fn has_launch_deck(&self) -> bool {
        self.0.as_ref().is_none_or(|j| !j.deck_removed)
    }

    /// A bounded render-only sampler tied to this immutable terrain snapshot.
    /// Neighboring samples share noise corners but not heights or edit state.
    pub fn mesh_sampler(&self, body: Body) -> MeshSampler<'_> {
        MeshSampler {
            terrain: self,
            body,
            noise: Default::default(),
        }
    }

    /// The flat apron is at sea level, so its uncut color marker is
    /// discontinuous with the depth of a shallow pool. Interpolate a
    /// signed edge distance there to avoid revealing the mesh grid.
    /// This display material must never be used as physical bathymetry.
    pub fn mesh_sample(&self, body: Body, unit: Vec3, spacing: f64) -> Surface {
        let s = self.sample(body, unit, spacing);
        self.mesh_material(body, unit, spacing, s)
    }

    fn mesh_material(&self, body: Body, unit: Vec3, spacing: f64, mut s: Surface) -> Surface {
        if let Some(journal) = &self.0
            && body == Body::Earth
            && !journal.apron.is_empty()
            && (unit - Vec3::Y).len() * body.radius() < APRON
        {
            let p = unit * body.radius();
            let mut distance = SHORE;
            for &i in &journal.apron {
                let cut = journal.cuts[i as usize];
                if !cut.impact && spacing < 2. * cut.radius {
                    distance = distance.min((p - cut.center).len() - cut.radius);
                }
            }
            if distance < SHORE {
                s.material = (32. / SHORE * distance).max(s.material.min(-1.));
            }
        }
        s
    }

    pub fn surface(&self, body: Body, up: Vec3, time: f64) -> Surface {
        self.point(body, body.rotation().carry(up, -time))
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(8 + RECORD * self.revision());
        data.extend_from_slice(HEADER);
        data.extend_from_slice(&(self.revision() as u32).to_le_bytes());
        for cut in self.cuts() {
            data.push(cut.body as u8);
            for value in [
                cut.center.x,
                cut.center.y,
                cut.center.z,
                cut.radius,
                cut.depth,
            ] {
                data.extend_from_slice(&value.to_le_bytes());
            }
            data.push(u8::from(cut.impact));
        }
        data
    }

    pub fn decode(data: &[u8]) -> Result<Self, EditError> {
        let bytes = data.strip_prefix(HEADER).ok_or(EditError::Format)?;
        let (count, rest) = bytes.split_first_chunk().ok_or(EditError::Format)?;
        let n = u32::from_le_bytes(*count) as usize;
        if n > MAX_CUTS {
            return Err(EditError::Capacity);
        }
        if rest.len() != n * RECORD {
            return Err(EditError::Format);
        }
        let mut terrain = Self::default();
        if n == 0 {
            return Ok(terrain);
        }
        let mut journal = Journal::default();
        journal.cuts.reserve_exact(n);
        for record in rest.chunks_exact(RECORD) {
            let body = Body::from_id(record[0]).ok_or(EditError::Format)?;
            let fields = record[1..].as_chunks::<8>().0;
            let [x, y, z, radius, depth] = std::array::from_fn(|i| f64::from_le_bytes(fields[i]));
            let cut = Cut {
                body,
                center: Vec3::new(x, y, z),
                radius,
                depth,
                impact: match record[RECORD - 1] {
                    0 => false,
                    1 => true,
                    _ => return Err(EditError::Format),
                },
            };
            cut.validate()?;
            journal.push(cut);
        }
        terrain.0 = Some(Arc::new(journal));
        Ok(terrain)
    }
}

#[cfg(test)]
#[path = "edit_benchmark.rs"]
mod edit_benchmark;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_mesh_noise_matches_original_bits_across_cells_and_snapshots() {
        fn bits(s: Surface) -> [u64; 3] {
            [s.height.to_bits(), s.material.to_bits(), s.biome.to_bits()]
        }
        let clean = Terrain::default();
        let mut edited = clean.clone();
        edited.excavate(Body::Earth, Vec3::Y, 32., 0.75).unwrap();
        edited.excavate(Body::Moon, Vec3::X, 16., 0.5).unwrap();
        let mut branch = clean.clone();
        branch
            .excavate(
                Body::Earth,
                Vec3::new(19., Body::Earth.radius(), -150.).normalized(),
                32.,
                0.5,
            )
            .unwrap();
        for body in [Body::Earth, Body::Moon, Body::Titan] {
            for terrain in [&clean, &edited, &branch, &clean] {
                let mut reader = terrain.mesh_sampler(body);
                for spacing in [0_f64, 1., 41., 160., 539., 540., 5200., 15000., 120000.] {
                    for axis in [
                        Vec3::X,
                        Vec3::X * -1.,
                        Vec3::Y,
                        Vec3::Y * -1.,
                        Vec3::Z,
                        Vec3::Z * -1.,
                        Vec3::new(1., 1., 1.).normalized(),
                    ] {
                        // Sweep back and forth across lattice planes and the
                        // apron/cube seams. Revisit the same coordinate
                        // after large camera cuts and changed grid spacing.
                        for i in -16..=16 {
                            let d = f64::from(i) * (spacing.max(1.) * 0.5);
                            let unit = (axis * body.radius() + Vec3::new(d, -0.3 * d, 0.7 * d))
                                .normalized();
                            assert_eq!(
                                bits(reader.sample(unit, spacing)),
                                bits(terrain.mesh_sample(body, unit, spacing)),
                                "{body:?}, {spacing}, {i}"
                            );
                            if body == Body::Earth {
                                assert_eq!(
                                    reader.grove(unit).to_bits(),
                                    super::super::grove(unit).to_bits()
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn survey_runway_and_launch_deck_close_independently() {
        let mut terrain = Terrain::default();
        terrain.excavate(Body::Earth, Vec3::Y, 3., 0.4).unwrap();
        assert!(!terrain.has_launch_deck() && terrain.has_runway());
        let mut strip = Terrain::default();
        strip
            .excavate(
                Body::Earth,
                Vec3::new(-100., Body::Earth.radius(), 65.),
                4.,
                0.5,
            )
            .unwrap();
        assert!(strip.has_launch_deck() && !strip.has_runway());
        let restored = Terrain::decode(&strip.encode()).unwrap();
        assert!(restored.has_launch_deck() && !restored.has_runway());
    }

    #[test]
    fn excavations_round_trip_only_on_their_own_solid_world() {
        let mut terrain = Terrain::default();
        let up = Vec3::new(1., 2., 3.).normalized();
        for body in Body::ALL {
            let edit = terrain.excavate(body, up, 16., 0.125 * (body as u8 + 1) as f64);
            if body.is_solid() {
                edit.unwrap();
            } else {
                assert_eq!(edit, Err(EditError::NoGround));
            }
        }
        let mut bytes = terrain.encode();
        let loaded = Terrain::decode(&bytes).unwrap();
        assert_eq!(loaded.encode(), bytes);
        for body in Body::ALL {
            let before = super::super::sample(body, up, 0.).floor(body);
            let after = loaded.sample(body, up, 0.);
            if body.is_solid() {
                let depth = 0.125 * (body as u8 + 1) as f64;
                assert_eq!(after.floor(body), body.limit_height(before - depth));
                if body.has_ocean() {
                    assert!(after.height >= 0.);
                }
            } else {
                assert_eq!(before, after.height);
            }
        }
        bytes[8] = u8::MAX;
        assert!(matches!(Terrain::decode(&bytes), Err(EditError::Format)));
        bytes[8] = Body::Sun as u8;
        assert!(matches!(Terrain::decode(&bytes), Err(EditError::NoGround)));
        bytes[3] = 1;
        assert!(matches!(Terrain::decode(&bytes), Err(EditError::Format)));
    }

    #[test]
    fn t07_reloaded_cuts_share_seams_and_invalidate_both_branches() {
        let body = Body::Moon;
        let seam = (Vec3::X + Vec3::Y).normalized();
        let mut terrain = Terrain::default();
        terrain.excavate(body, seam, 16., 0.5).unwrap();
        let old = terrain.clone();
        terrain.excavate(body, seam, 4., 0.125).unwrap();
        let mut branch = old.clone();
        branch.excavate(body, Vec3::Z, 8., 0.5).unwrap();
        assert_eq!(branch.revision(), terrain.revision());
        let bytes = terrain.encode();
        assert_eq!(bytes.len(), 8 + 2 * RECORD);
        let loaded = Terrain::decode(&bytes).unwrap();
        assert_eq!(bytes, loaded.encode());
        let changed = loaded.changes_since(&branch);
        assert!(changed.affects(body, seam, 0.));
        assert!(changed.affects(body, Vec3::Z, 0.));
        assert!(!changed.affects(Body::Earth, seam, 0.));
        assert!(!loaded.changes_since(&terrain).affects(body, seam, 64.));
        let time = 54321.75;
        for side in [-1., 1.] {
            // Cross z=0 in the cell index and x=y in the render mesh.
            let across = (Vec3::new(1., -1., 1.) * side).normalized();
            for (run, expected) in [
                (0., 0.625),
                (6., 0.5),
                (16. * 0.625_f64.sqrt(), 0.25),
                (20., 0.),
            ] {
                let fixed = (seam * body.radius() + across * run).normalized();
                let up = body.rotation().carry(fixed, time);
                let actual = loaded.surface(body, up, time);
                let original = super::super::sample(body, fixed, 0.);
                assert!((original.height - actual.height - expected).abs() < 1e-7);
            }
        }
        let center = |t: &Terrain| t.sample(body, seam, 0.).height;
        assert!((center(&old) - center(&loaded) - 0.125).abs() < 1e-10);
        assert_eq!(center(&old), center(&branch));
        // Reuse one exact direction across snapshot branches, different
        // bodies and a lower-resolution mesh request. Force slot evictions.
        for i in 0..80 {
            let dir = (seam + Vec3::Z * (f64::from(i) * 1e-9)).normalized();
            for b in [body, Body::Earth, body] {
                for t in [&loaded, &branch, &old, &loaded] {
                    let expected = t.sample(b, dir, 0.);
                    let _mesh = t.mesh_sample(b, dir, 1024.);
                    let actual = t.point(b, dir);
                    assert_eq!(actual.height, expected.height);
                    assert_eq!(actual.material, expected.material);
                    assert_eq!(actual.biome, expected.biome);
                }
            }
        }
        assert!(Terrain::decode(&bytes[..89]).is_err());
        let mut corrupt = bytes;
        corrupt[9..17].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(matches!(
            Terrain::decode(&corrupt),
            Err(EditError::Position)
        ));
        assert!(terrain.excavate(body, Vec3::ZERO, 4., 0.1).is_err());
        assert!(terrain.excavate(body, seam, 4., f64::NAN).is_err());
        assert_eq!(terrain.revision(), 2);
    }

    #[test]
    fn overlapping_flashes_leave_old_bowls_and_manual_cuts_visible() {
        let body = Body::Earth;
        let mut visible = Terrain::default();
        let second = Vec3::new(50., body.radius(), 0.).normalized();
        visible.crater(body, Vec3::Y, 20.).unwrap();
        let mut all = visible.clone();
        all.crater(body, Vec3::Y, 40.).unwrap();
        all.crater(body, second, 36.).unwrap();
        for terrain in [&mut visible, &mut all] {
            terrain.excavate(body, Vec3::Y, 8., 0.5).unwrap();
        }
        let sites = [second, Vec3::Y];
        let cold = all.during_flashes(&Terrain::default(), body, sites.into_iter());
        assert_eq!(cold.encode(), visible.encode());
        assert!(
            all.during_flashes(&cold, body, sites.into_iter())
                .same_snapshot(&cold)
        );
        assert_eq!(
            all.during_flashes(&cold, body, [second].into_iter())
                .revision(),
            3
        );
        assert_eq!(all.revision(), 4);
    }

    #[test]
    fn mesh_bound_covers_overlapping_edits_but_keeps_separate_sites_distinct() {
        let mut terrain = Terrain::default();
        let body = Body::Moon;
        let center = Vec3::Y * body.radius();
        assert_eq!(terrain.mesh_edit_margin(body, center, 1.), 0.);
        terrain.excavate(body, Vec3::Y, 8., 2.).unwrap();
        let first = terrain.mesh_edit_margin(body, center, 10.);
        terrain.excavate(body, Vec3::X, 8., 2.).unwrap();
        assert_eq!(terrain.mesh_edit_margin(body, center, 10.), first);
        terrain.excavate(body, Vec3::Y, 8., 2.).unwrap();
        let restored = Terrain::decode(&terrain.encode()).unwrap();
        assert_eq!(restored.mesh_edit_margin(body, center, 10.), first * 2.);
        assert!(restored.mesh_edit_margin(body, center, 10.) >= 4.);
        assert_eq!(restored.mesh_edit_margin(body, center, 0.5), 1.);
        assert_eq!(restored.mesh_edit_margin(body, center * -1., 10.), 0.);
        assert_eq!(restored.mesh_edit_margin(Body::Ceres, center, 10.), 0.);
    }

    #[test]
    fn large_craters_use_sparse_scales_with_bounded_reload_and_local_slopes() {
        let body = Body::Moon;
        let mut terrain = Terrain::default();
        let at = |run: f64| (Vec3::Y * body.radius() + Vec3::X * run).normalized();
        assert_eq!(
            terrain.excavate(body, Vec3::Y, 65., 1.),
            Err(EditError::Size)
        );
        for bad in [0., -1., f64::INFINITY, f64::NAN] {
            assert_eq!(terrain.crater(body, Vec3::Y, bad), Err(EditError::Size));
        }
        terrain.crater(body, Vec3::Y, 1600.).unwrap();
        let large = terrain.clone();
        terrain.crater(body, Vec3::Y, 16.).unwrap();
        let restored = Terrain::decode(&terrain.encode()).unwrap();
        let grids = &restored.0.as_ref().unwrap().grids;
        assert_eq!(grids.len(), 2);
        assert!(grids.iter().all(|g| g.cells.len() <= 64));
        let rim = at(-1600.);
        assert!(restored.sample(body, rim, 0.).height > super::super::sample(body, rim, 0.).height);
        assert!(restored.sample(body, at(2300.), 0.).scar > 0.);
        assert_eq!(restored.sample(body, at(2450.), 0.).scar, 0.);
        assert!(restored.local_slope(body, rim, 1.) > 0.);
        assert!(restored.local_slope(body, Vec3::Y, 1.) > large.slope(body));
        assert_eq!(restored.local_slope(body, Vec3::X, 1.), 0.);
        // The coarsest margin must include both bowls and their raised rims.
        let span = restored.mesh_edit_margin(body, Vec3::Y, 4096.);
        assert!((span - 1.28 * 0.22 * (1600. + 16.)).abs() < 1e-10);
        let first = restored.during_flashes(&large, body, [Vec3::Y].into_iter());
        assert!(first.same_snapshot(&large));
        assert!(
            large
                .changes_since(&Terrain::default())
                .affects(body, rim, 0.)
        );
    }

    #[test]
    fn impact_rim_crosses_index_cells_and_round_trips() {
        let body = Body::Moon;
        let clean = Terrain::default();
        let mut terrain = clean.clone();
        terrain.crater(body, Vec3::X, 40.).unwrap();
        let at = |run: f64| (Vec3::X * body.radius() + Vec3::Z * run).normalized();
        let rim = at(-44.);
        assert_ne!(
            cell(body, rim * body.radius(), CELL),
            cell(body, Vec3::X * body.radius(), CELL)
        );
        let base = clean.sample(body, rim, 0.);
        let sample = terrain.sample(body, rim, 0.);
        assert!(sample.height > base.height);
        assert!(sample.scar > 0. && sample.scar < 1.);
        assert_eq!(terrain.sample(body, Vec3::X, 0.).scar, 1.);
        assert_eq!(terrain.sample(body, at(-61.), 0.).scar, 0.);
        let coarse = terrain.mesh_sample(body, rim, 80.);
        let base_coarse = clean.mesh_sample(body, rim, 80.);
        assert_eq!(coarse.height, base_coarse.height);
        assert_eq!(coarse.scar, 0.);
        let changes = terrain.changes_since(&clean);
        assert!(changes.affects(body, rim, 0.));
        assert!(!changes.affects_grid(body, rim, 0., 80.));
        assert!(clean.changes_since(&terrain).affects(body, rim, 0.));
        let mut bytes = terrain.encode();
        let loaded = Terrain::decode(&bytes).unwrap();
        assert_eq!(loaded.encode(), bytes);
        assert_eq!(loaded.sample(body, rim, 0.).height, sample.height);
        assert_eq!(loaded.sample(body, rim, 0.).scar, sample.scar);
        *bytes.last_mut().unwrap() = 2;
        assert!(matches!(Terrain::decode(&bytes), Err(EditError::Format)));
    }

    #[test]
    fn impact_floods_flat_ground_and_manual_cuts_have_no_scar() {
        let body = Body::Earth;
        let mut impact = Terrain::default();
        impact.crater(body, Vec3::Y, 40.).unwrap();
        let flat = Surface {
            height: 0.,
            material: 32.,
            biome: 0.4,
            scar: 0.,
        };
        let center = impact.edited(body, Vec3::Y, 0., flat);
        assert_eq!(center.height, 0.);
        assert!(center.material < 0.);
        assert_eq!(center.scar, 1.);
        let rim = (Vec3::Y * body.radius() + Vec3::X * 40.).normalized();
        assert!(impact.edited(body, rim, 0., flat).height > 0.);
        let mut manual = Terrain::default();
        manual.excavate(body, Vec3::Y, 40., 8.).unwrap();
        assert_eq!(manual.edited(body, Vec3::Y, 0., flat).scar, 0.);
        assert_eq!(manual.edited(body, rim, 0., flat).height, 0.);
    }
}
