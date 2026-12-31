//! Ordered local excavations on the reference sphere. Sparse 3D grids in
//! planet-fixed metres span all render faces, including edges and poles.
//! The sparse index is derived and never written to the save.
use super::{APRON, Body, Levels, Surface, Vec3, smooth};
use std::{collections::HashMap, fmt, sync::Arc};

mod basins;
mod neighborhood;
mod patch;
mod sweep;
#[cfg(test)]
mod sweep_tests;

const CELL: f64 = 64.;
const SHORE: f64 = 8.;
const MAX_CUTS: usize = 16384;
const HEADER: &[u8; 4] = b"TER\x07";
const RECORD: usize = 2 + 5 * size_of::<f64>();
const ENDPOINT: usize = 3 * size_of::<f64>();
const MAX_SPAN: f64 = 64.;
const MERGE_SPAN: f64 = 24.;
const MERGE_WINDOW: usize = 16;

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
            Self::Size => "Check the terrain edit size (manual radius 2–64 m, trough half-width 0.25–4 m and length up to 64 m)",
            Self::Capacity => "Terrain edit log is full",
            Self::Format => "Unknown or incomplete terrain file",
        })
    }
}
impl std::error::Error for EditError {}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Profile {
    Manual,
    Impact,
    Trough(Vec3),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Cut {
    body: Body,
    // On a trough this is the start. Both endpoints are in fixed metres.
    center: Vec3,
    radius: f64,
    depth: f64,
    profile: Profile,
    flooded: bool,
    // The high-energy index omits these preceding grooves.
    skipped: u16,
}

#[derive(Default)]
struct Relief {
    depth: f64,
    scar: f64,
    bed: f64,
    lip: f64,
    flooded: bool,
}

impl Relief {
    fn lowering(&self) -> f64 {
        self.depth + (self.bed - self.lip)
    }
}

impl Levels {
    fn edited(body: Body, base: f64, depth: f64, flooded: bool) -> Self {
        let floor = body.limit_height(base - depth);
        let water = body.has_ocean() && (body != Body::Earth || base < 0. || flooded);
        Levels {
            floor,
            height: if water { floor.max(0.) } else { floor },
        }
    }
}

impl Cut {
    fn validate(self) -> Result<(), EditError> {
        if !self.body.is_solid() {
            return Err(EditError::NoGround);
        }
        let on_surface = |p: Vec3| (p.len() - self.body.radius()).abs() <= 1e-6;
        if !on_surface(self.center) {
            return Err(EditError::Position);
        }
        let valid = match self.profile {
            Profile::Trough(end) => {
                if !on_surface(end) {
                    return Err(EditError::Position);
                }
                (0.25..=4.).contains(&self.radius)
                    && (0.0..=0.2 * self.radius).contains(&self.depth)
                    && (end - self.center).len() <= MAX_SPAN + 1e-6
            }
            Profile::Manual | Profile::Impact => {
                (self.profile == Profile::Impact || (2.0..=CELL).contains(&self.radius))
                    && (2. * self.radius).is_finite()
                    && self.depth > 0.
                    && self.depth <= 0.25 * self.radius
            }
        };
        if !valid {
            return Err(EditError::Size);
        }
        Ok(())
    }

    fn extent(self) -> f64 {
        if self.profile == Profile::Impact {
            1.5 * self.radius
        } else {
            self.radius
        }
    }

    fn slope(self) -> f64 {
        4. * self.depth / self.radius
    }

    // Reject remote strokes before computing the great-circle distance.
    // Both p and the arc lie on the reference sphere. Even on Deimos,
    // a 64 m chord bows away from the arc by less than 0.083 m.
    fn may_reach(self, p: Vec3, travel: f64) -> bool {
        let Profile::Trough(end) = self.profile else {
            return true;
        };
        // Double the chord box to compare against its midpoint without division.
        let pad = 2. * (self.radius + travel + 0.1);
        let inside = |x: f64, a: f64, b: f64| (2. * x - (a + b)).abs() <= (a - b).abs() + pad;
        inside(p.x, self.center.x, end.x)
            && inside(p.z, self.center.z, end.z)
            && inside(p.y, self.center.y, end.y)
    }

    fn distance2(self, p: Vec3) -> f64 {
        let mut d = p - self.center;
        if let Profile::Trough(end) = self.profile {
            let span = end - self.center;
            // Between the endpoint tangents measure offset from the great
            // circle plane. A 64 m chord dips 8 cm below Deimos's surface.
            let normal = self.center.cross(span);
            if d.dot(normal.cross(self.center)) > 0. && (p - end).dot(normal.cross(end)) < 0. {
                // Match the chord metric of the rounded caps without
                // subtracting two nearly equal planet-sized distances.
                let h2 = d.dot(normal).powi(2) / normal.dot(normal);
                let cos = (1. - h2 / self.body.radius().powi(2)).max(0.).sqrt();
                return 2. * h2 / (1. + cos);
            }
            if d.dot(span) > 0.5 * span.dot(span) {
                d = p - end;
            }
        }
        d.dot(d)
    }

    fn extend(self, next: Self) -> Option<Self> {
        let (Profile::Trough(end), Profile::Trough(to)) = (self.profile, next.profile) else {
            return None;
        };
        if self.body != next.body
            || (self.radius - next.radius).abs() > 0.1 * self.radius
            || (self.depth - next.depth).abs() > 0.1 * self.depth
        {
            return None;
        }
        // Retracing the same line or resting in its bed does not spend a
        // record. Test both ends so a turn or crossing makes its own cut.
        let tolerance = 0.05 * self.radius;
        let length = (to - self.center).len();
        let axis = end - self.center;
        if length <= axis.len() + 1e-6
            && self.distance2(next.center) <= tolerance.powi(2)
            && self.distance2(to) <= tolerance.powi(2)
        {
            return Some(self);
        }
        let step = to - next.center;
        if (end - next.center).len() > tolerance
            || length > MERGE_SPAN
            || length <= axis.len()
            || axis.dot(step) < 0.998 * axis.len() * step.len()
        {
            return None;
        }
        let extended = Self {
            profile: next.profile,
            ..self
        };
        // Keep both ends of the join within 5% of the new center line.
        (extended.distance2(end) <= tolerance.powi(2)
            && extended.distance2(next.center) <= tolerance.powi(2))
        .then_some(extended)
    }

    fn closes_deck(self) -> bool {
        self.distance2(Vec3::Y * self.body.radius()) < (self.extent() + 5.).powi(2)
    }

    fn closes_runway(self) -> bool {
        use crate::facilities::{RUNWAY_HALF_LENGTH, RUNWAY_HALF_WIDTH, RUNWAY_Z};
        let l = f64::from(RUNWAY_HALF_LENGTH);
        let w = f64::from(RUNWAY_HALF_WIDTH);
        let project = |p: Vec3| Vec3::new(p.x, 0., p.z - f64::from(RUNWAY_Z));
        let touches =
            |p: Vec3| (p.x.abs() - l).max(0.).hypot((p.z.abs() - w).max(0.)) <= self.extent();
        let start = project(self.center);
        if touches(start) {
            return true;
        }
        let Profile::Trough(end) = self.profile else {
            return false;
        };
        let end = project(end);
        let v = end - start;
        // Check edge crossings and the nearest point to each corner. A
        // parallel span can graze the paint with both ends off the strip.
        for x in [-l, l] {
            for z in [-w, w] {
                let d = Vec3::new(x, 0., z) - start;
                for t in [d.x / v.x, d.z / v.z, d.dot(v) / v.dot(v)] {
                    if (0.0..=1.).contains(&t) && touches(start + v * t) {
                        return true;
                    }
                }
            }
        }
        touches(end)
    }

    // Signed excavation depth and radial material coordinate. Collision,
    // bathymetry, the mesh and the deposit all use the same footprint.
    fn sample(self, p: Vec3, spacing: f64, out: &mut Relief) {
        if spacing >= 2. * self.radius || !self.may_reach(p, 0.) {
            return;
        }
        let d2 = self.distance2(p);
        if d2 >= self.extent().powi(2) {
            return;
        }
        if self.flooded && d2 < self.basin().powi(2) {
            out.flooded = true;
        }
        let q = d2 / self.radius.powi(2);
        let weight = 1. - smooth(0.5 * self.radius, 2. * self.radius, spacing);
        match self.profile {
            Profile::Manual => {
                // Manual cuts keep a flat inner half for stable footings.
                out.depth += self.depth * (1. - smooth(0.25, 1., q)) * weight;
            }
            Profile::Impact => {
                let x = q.sqrt();
                let bowl = (1. - q).max(0.).powi(2);
                let rim = 0.28 * smooth(0.68, 1., x) * (1. - smooth(1., 1.5, x));
                out.depth += self.depth * (bowl - rim) * weight;
                out.scar = out.scar.max((1. - x / 1.5) * weight);
            }
            Profile::Trough(_) => {
                // Union the two smooth profiles separately. Where a stroke
                // continues through another's cap, neither depth nor lip
                // should accumulate. Keep loose soil below the glass band.
                let x = q.sqrt();
                let depth = self.depth * weight;
                out.bed = out.bed.max(1.1 * depth * (1. - smooth(0., 0.75, x)));
                out.lip = out.lip.max(0.1 * depth * (1. - smooth(0.6, 1., x)));
                out.scar = out
                    .scar
                    .max((0.4 - 0.15 * x) * (1. - smooth(0.8, 1., x)) * weight);
            }
        }
    }
}

fn cell(body: Body, p: Vec3, size: f64) -> [i32; 4] {
    let axis = |x: f64| (x / size).floor() as i32;
    [body as i32, axis(p.x), axis(p.y), axis(p.z)]
}

#[derive(Default, Debug, Clone)]
struct Bucket {
    ids: Vec<u16>,
    blocks: Vec<Bounds>,
    slope: f64,
    depth: f64,
    trough_slope: f64,
    trough_depth: f64,
}

// Seal runs of adjacent cuts once they can no longer be extended.
// Their footprints often cover only a few metres of the 64 m cell.
const RUN: usize = 8;

#[derive(Debug, Clone)]
struct Bounds {
    lo: Vec3,
    hi: Vec3,
}
impl Bounds {
    fn new(cuts: impl Iterator<Item = Cut>) -> Self {
        let inf = f64::INFINITY;
        let mut lo = Vec3::new(inf, inf, inf);
        let mut hi = Vec3::new(-inf, -inf, -inf);
        for cut in cuts {
            let end = match cut.profile {
                Profile::Trough(end) => end,
                _ => cut.center,
            };
            // Cover the 10 cm pad in Cut::may_reach plus roundoff.
            let r = cut.extent() + 0.101;
            for p in [cut.center, end] {
                lo.x = lo.x.min(p.x - r);
                lo.y = lo.y.min(p.y - r);
                lo.z = lo.z.min(p.z - r);
                hi.x = hi.x.max(p.x + r);
                hi.y = hi.y.max(p.y + r);
                hi.z = hi.z.max(p.z + r);
            }
        }
        Self { lo, hi }
    }
    fn touches(&self, lo: Vec3, hi: Vec3) -> bool {
        self.lo.x <= hi.x
            && self.hi.x >= lo.x
            && self.lo.z <= hi.z
            && self.hi.z >= lo.z
            && self.lo.y <= hi.y
            && self.hi.y >= lo.y
    }
}

impl Bucket {
    fn push(&mut self, cuts: &[Cut]) {
        self.ids.push(cuts.len() as u16);
        // The last MERGE_WINDOW records in this bucket include every
        // stroke in the journal that can still be extended.
        let start = self.blocks.len() * RUN;
        if self.ids.len() == start + MERGE_WINDOW + RUN {
            self.blocks.push(Bounds::new(
                self.ids[start..start + RUN]
                    .iter()
                    .map(|&i| cuts[i as usize]),
            ));
        }
    }

    fn candidates(&self, p: Vec3, reach: f64) -> impl Iterator<Item = u16> + '_ {
        let d = Vec3::new(reach, reach, reach);
        let (lo, hi) = (p - d, p + d);
        let (sealed, tail) = self.ids.split_at(self.blocks.len() * RUN);
        self.blocks
            .iter()
            .zip(sealed.chunks_exact(RUN))
            .filter(move |(b, _)| b.touches(lo, hi))
            .flat_map(|(_, ids)| ids)
            .chain(tail)
            .copied()
    }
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
    // Created on the first skid. This second index contains every
    // excavation except troughs, so it never has a child of its own.
    // Extending a stroke leaves it shared across terrain snapshots.
    substrate: Option<Terrain>,
    grids: Vec<Grid>,
    apron_edited: bool,
    manual_shores: Vec<u16>,
    water_inland: bool,
    dry_count: usize,
    deck_removed: bool,
    runway_removed: bool,
}

impl Journal {
    fn nearby(&self, body: Body, p: Vec3) -> impl Iterator<Item = u16> + '_ {
        self.grids
            .iter()
            .filter_map(move |g| g.cells.get(&cell(body, p, g.size)))
            .flat_map(move |b| b.candidates(p, 0.))
    }

    fn push(&mut self, mut cut: Cut) {
        cut.flooded = false;
        cut.skipped = 0;
        debug_assert!(self.cuts.len() < MAX_CUTS && MAX_CUTS <= u16::MAX as usize);
        if matches!(cut.profile, Profile::Trough(_)) {
            if self.substrate.is_none() {
                self.substrate = Some(Terrain(
                    (!self.cuts.is_empty()).then(|| Arc::new(self.clone())),
                ));
            }
        } else if let Some(terrain) = &mut self.substrate {
            cut.skipped = (self.cuts.len() - terrain.revision()) as u16;
            Arc::make_mut(terrain.0.get_or_insert_with(Arc::default)).push(cut);
        }
        // A zero-depth record in a file is inert, just as in a live stroke.
        if cut.depth == 0. {
            self.cuts.push(cut);
            return;
        }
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
        // Reserve the full reach of an extendible stroke in advance. Its
        // endpoint can advance without rebuilding or invalidating the grid.
        let extent = cut.extent()
            + match cut.profile {
                Profile::Trough(end) => (end - cut.center).len().max(MERGE_SPAN),
                _ => 0.,
            };
        let r = Vec3::new(extent, extent, extent);
        let [body, x, y, z] = cell(cut.body, cut.center - r, size);
        let [_, u, v, w] = cell(cut.body, cut.center + r, size);
        // The list is always in application order, independent of hashing.
        for i in x..=u {
            for j in y..=v {
                for k in z..=w {
                    let cell = grid.cells.entry([body, i, j, k]).or_default();
                    cell.push(&self.cuts);
                    // Manual: |smooth'| <= 1.5 / 0.75, |q'| <= 2 / radius.
                    // Impact: |bowl'| < 1.55 and |rim'| <= 0.28 * 1.5 / 0.32.
                    // Trough: maxima preserve the slope bound for each
                    // profile, 1.1 * 1.5 / 0.75 + 0.1 * 1.5 / 0.4 < 4.
                    let slope = cut.slope();
                    if matches!(cut.profile, Profile::Trough(_)) {
                        cell.trough_slope = cell.trough_slope.max(slope);
                        cell.trough_depth = cell.trough_depth.max(cut.depth);
                    } else {
                        cell.slope += slope;
                        cell.depth += cut.depth;
                    }
                    let bound = &mut grid.slope[body as usize];
                    *bound = bound.max(cell.slope + cell.trough_slope);
                    let bound = &mut grid.depth[body as usize];
                    *bound = bound.max(cell.depth + cell.trough_depth);
                }
            }
        }
        if cut.body == Body::Earth {
            let site = (cut.center - Vec3::Y * cut.body.radius()).len();
            if site < APRON + extent + SHORE {
                self.apron_edited = true;
                // Only flat manual cuts need the extra shoreline pass.
                // Repeated impacts must not slow every vertex at the port.
                if cut.profile == Profile::Manual {
                    self.manual_shores.push(self.cuts.len() as u16);
                }
                self.deck_removed |= cut.closes_deck();
                self.runway_removed |= cut.closes_runway();
            }
        }
        let id = self.cuts.len();
        self.cuts.push(cut);
        if cut.body == Body::Earth {
            self.dry_count += 1;
            self.flood(id);
        }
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
            cut.body == body
                && spacing < 2. * cut.radius
                && cut.distance2(p) <= (cut.extent() + extent).powi(2)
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
    pub const MAX_SAVE_BYTES: usize = 8 + MAX_CUTS * (RECORD + ENDPOINT);

    /// High-energy motion uses the ground underneath shallow skid marks.
    /// Both views retain manual excavations, impact bowls and their rims.
    pub(crate) fn for_contact(&self, high_energy: bool) -> &Self {
        if high_energy && let Some(t) = self.0.as_ref().and_then(|j| j.substrate.as_ref()) {
            t
        } else {
            self
        }
    }

    fn cuts(&self) -> &[Cut] {
        self.0.as_ref().map_or(&[], |journal| &journal.cuts)
    }

    /// Record count within this history. Compare snapshots for change
    /// detection since extending a trough preserves the record count.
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
                    cut.profile == Profile::Impact
                        && (cut.center - p).len() < 1e-5
                        && !hidden.contains(&id)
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
            flooded: false,
            skipped: 0,
            profile: Profile::Manual,
        })
    }

    /// The radius is measured at the lip. Ejecta extend another half radius.
    pub(crate) fn crater(&mut self, body: Body, fixed: Vec3, radius: f64) -> Result<(), EditError> {
        self.push(Cut {
            body,
            center: fixed.normalized() * body.radius(),
            radius,
            depth: radius * 0.22,
            flooded: false,
            skipped: 0,
            profile: Profile::Impact,
        })
    }

    /// Drag a shallow, round-ended groove between two body-fixed directions.
    /// Radius is the half-width, including the displaced soil on either side.
    pub(crate) fn trough(
        &mut self,
        body: Body,
        from: Vec3,
        to: Vec3,
        radius: f64,
        depth: f64,
    ) -> Result<(), EditError> {
        let cut = Cut {
            body,
            center: from.normalized() * body.radius(),
            radius,
            depth,
            flooded: false,
            skipped: 0,
            profile: Profile::Trough(to.normalized() * body.radius()),
        };
        cut.validate()?;
        if depth == 0. {
            return Ok(());
        }
        // The latest contacts may interleave as several pieces slide at
        // once. Bound the search independently of the journal length.
        for (i, &old) in self.cuts().iter().enumerate().rev().take(MERGE_WINDOW) {
            let Some(merged) = old.extend(cut) else {
                continue;
            };
            if old == merged {
                return Ok(());
            }
            // A refitted centerline could disconnect a flooded branch.
            // Keep the existing bed and append a new stroke in that case.
            if old.flooded
                && (old.center - Vec3::Y * body.radius()).len()
                    <= basins::INLAND + MERGE_SPAN + old.radius
            {
                continue;
            }
            // Preserve existing closures when simplifying a slight bend.
            let at_site = body == Body::Earth
                && (old.center - Vec3::Y * body.radius()).len() < APRON + MERGE_SPAN;
            if at_site
                && ((old.closes_deck() && !merged.closes_deck())
                    || (old.closes_runway() && !merged.closes_runway()))
            {
                continue;
            }
            let journal = Arc::make_mut(self.0.as_mut().unwrap());
            journal.cuts[i] = merged;
            if !old.flooded {
                journal.flood(i);
            }
            if at_site {
                journal.deck_removed |= merged.closes_deck();
                journal.runway_removed |= merged.closes_runway();
            }
            return Ok(());
        }
        self.push(cut)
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
        self.grid_slope(body, up, reach, |bucket, _| {
            bucket.slope + bucket.trough_slope
        })
    }

    fn grid_slope(
        &self,
        body: Body,
        up: Vec3,
        reach: f64,
        bound: impl Fn(&Bucket, &[Cut]) -> f64,
    ) -> f64 {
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
                                slope = slope.max(bound(b, &journal.cuts));
                            }
                        }
                    }
                }
                slope
            })
            .sum()
    }

    /// Body-fixed bounding balls for damage that needs extra mesh detail.
    /// Return the body, centre, footprint radius and resolving scale in metres.
    pub fn damage_regions(&self) -> impl Iterator<Item = (Body, Vec3, f64, f64)> + '_ {
        self.cuts().iter().filter_map(|cut| {
            if cut.depth == 0. {
                return None;
            }
            match cut.profile {
                Profile::Manual => None,
                Profile::Impact => Some((cut.body, cut.center, cut.extent(), cut.radius)),
                Profile::Trough(end) => {
                    let mid = (cut.center + end).normalized() * cut.body.radius();
                    Some((cut.body, mid, (end - mid).len() + cut.radius, cut.radius))
                }
            }
        })
    }

    /// Bound the visible terrain below Earth's reference sphere. The grid
    /// already bounds additive cuts and the deepest stroke per cell.
    pub fn dry_depth_bound(&self) -> f64 {
        let Some(j) = &self.0 else { return 0. };
        if j.dry_count == 0 {
            return 0.;
        }
        j.grids
            .iter()
            .map(|g| g.depth[Body::Earth as usize])
            .sum::<f64>()
            .min(-Body::Earth.terrain_bounds().0)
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

    fn relief(&self, body: Body, unit: Vec3, spacing: f64) -> Relief {
        let Some(journal) = &self.0 else {
            return Relief::default();
        };
        let p = unit * body.radius();
        let mut relief = Relief::default();
        for i in journal.nearby(body, p) {
            journal.cuts[i as usize].sample(p, spacing, &mut relief);
        }
        relief
    }

    #[cfg(test)]
    fn edited_floor(&self, body: Body, unit: Vec3, base: f64) -> f64 {
        self.edited_levels(body, unit, base).floor
    }

    pub(super) fn edited_levels(&self, body: Body, unit: Vec3, base: f64) -> Levels {
        use std::cell::RefCell;
        use std::sync::Weak;

        // Workers revisit the same terrain at each trial. Share one weak
        // handle across all depths for a snapshot so a miss does not write
        // to a reference count shared by the whole pool. Keep both the
        // detailed terrain and the high-energy substrate warm.
        #[derive(Clone, Copy)]
        struct Entry {
            body: Body,
            bits: [u64; 3],
            depth: f64,
            flooded: bool,
        }
        const N: usize = 256;
        struct Table {
            snapshot: Weak<Journal>,
            entries: [Option<Entry>; N],
            tiles: neighborhood::Neighborhoods,
        }
        struct Cache {
            tables: [Table; 2],
            recent: usize,
        }
        thread_local! {
            static CACHE: RefCell<Cache> = const { RefCell::new(Cache {
                tables: [const { Table {
                    snapshot: Weak::new(),
                    entries: [None; N],
                    tiles: neighborhood::Neighborhoods::EMPTY,
                } }; 2],
                recent: 0,
            }) };
        }
        let Some(journal) = self.0.as_ref() else {
            return Levels::edited(body, base, 0., false);
        };
        let bits = [unit.x, unit.y, unit.z].map(f64::to_bits);
        let key = bits[0] ^ bits[1].rotate_left(22) ^ bits[2].rotate_left(43);
        let i = (key ^ (key >> 24) ^ (key >> 48)) as usize & (N - 1);
        let edit = CACHE.with_borrow_mut(|cache| {
            let ptr = Arc::as_ptr(journal);
            if cache.tables[cache.recent].snapshot.as_ptr() != ptr {
                cache.recent ^= 1;
            }
            let table = &mut cache.tables[cache.recent];
            if table.snapshot.as_ptr() != ptr {
                // The weak handle keeps the old address reserved even if
                // make_mut extended a stroke without adding a new record.
                table.entries.fill(None);
                table.tiles.clear();
                table.snapshot = Arc::downgrade(journal);
            }
            if let Some(entry) = &table.entries[i]
                && entry.body == body
                && entry.bits == bits
            {
                return *entry;
            }
            let relief = table
                .tiles
                .relief(journal, body, unit * body.radius())
                .unwrap_or_else(|| self.relief(body, unit, 0.));
            let entry = Entry {
                body,
                bits,
                depth: relief.lowering(),
                flooded: relief.flooded,
            };
            table.entries[i] = Some(entry);
            entry
        });
        Levels::edited(body, base, edit.depth, edit.flooded)
    }

    fn edited(&self, body: Body, unit: Vec3, spacing: f64, base: Surface) -> Surface {
        let relief = self.relief(body, unit, spacing);
        if relief.lowering() == 0. && relief.scar == 0. {
            return base;
        }
        let Levels { floor, height } =
            Levels::edited(body, base.floor(body), relief.lowering(), relief.flooded);
        let material = if body == Body::Earth && height == floor {
            // Dry bowls can be deeper than the terrestrial palette offset.
            floor.max(0.) + 32.
        } else if body.has_ocean() {
            floor
        } else {
            base.material
        };
        Surface {
            height,
            material,
            scar: relief.scar,
            ..base
        }
    }

    pub(super) fn apron_edited(&self) -> bool {
        self.0.as_ref().is_some_and(|j| j.apron_edited)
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
            && s.scar == 0.
            && !journal.manual_shores.is_empty()
            && (unit - Vec3::Y).len() * body.radius() < APRON
        {
            let p = unit * body.radius();
            let mut distance = SHORE;
            for &i in &journal.manual_shores {
                let cut = journal.cuts[i as usize];
                if spacing < 2. * cut.radius {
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
        let troughs = self
            .cuts()
            .iter()
            .filter(|cut| matches!(cut.profile, Profile::Trough(_)))
            .count();
        let mut data = Vec::with_capacity(8 + RECORD * self.revision() + ENDPOINT * troughs);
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
            match cut.profile {
                Profile::Manual => data.push(0),
                Profile::Impact => data.push(1),
                Profile::Trough(end) => {
                    data.push(2);
                    for value in [end.x, end.y, end.z] {
                        data.extend_from_slice(&value.to_le_bytes());
                    }
                }
            }
        }
        data
    }

    pub fn decode(data: &[u8]) -> Result<Self, EditError> {
        let bytes = data.strip_prefix(HEADER).ok_or(EditError::Format)?;
        let (count, mut rest) = bytes.split_first_chunk().ok_or(EditError::Format)?;
        let n = u32::from_le_bytes(*count) as usize;
        if n > MAX_CUTS {
            return Err(EditError::Capacity);
        }
        if !(n * RECORD..=n * (RECORD + ENDPOINT)).contains(&rest.len()) {
            return Err(EditError::Format);
        }
        let mut terrain = Self::default();
        if n == 0 {
            return Ok(terrain);
        }
        let mut journal = Journal::default();
        journal.cuts.reserve_exact(n);
        for _ in 0..n {
            let record = rest.split_off(..RECORD).ok_or(EditError::Format)?;
            let body = Body::from_id(record[0]).ok_or(EditError::Format)?;
            let fields = record[1..].as_chunks::<8>().0;
            let [x, y, z, radius, depth] = std::array::from_fn(|i| f64::from_le_bytes(fields[i]));
            let cut = Cut {
                body,
                center: Vec3::new(x, y, z),
                radius,
                depth,
                flooded: false,
                skipped: 0,
                profile: match record[RECORD - 1] {
                    0 => Profile::Manual,
                    1 => Profile::Impact,
                    2 => {
                        let end = rest.split_off(..ENDPOINT).ok_or(EditError::Format)?;
                        let fields = end.as_chunks::<8>().0;
                        let [x, y, z] = std::array::from_fn(|i| f64::from_le_bytes(fields[i]));
                        Profile::Trough(Vec3::new(x, y, z))
                    }
                    _ => return Err(EditError::Format),
                },
            };
            cut.validate()?;
            journal.push(cut);
        }
        if !rest.is_empty() {
            return Err(EditError::Format);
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
    fn trough_rounds_the_ends_and_exposes_soil_along_the_full_span() {
        for body in [Body::Moon, Body::Deimos] {
            let at = |x: f64, z: f64| Vec3::new(x, body.radius(), z).normalized();
            let clean = Terrain::default();
            let mut cut = clean.clone();
            cut.trough(body, at(-32., 0.), at(32., 0.), 1., 0.15)
                .unwrap();
            let depth = |p| clean.sample(body, p, 0.).height - cut.sample(body, p, 0.).height;
            for x in [-32., -17., -1., 0., 1., 17., 32.] {
                let p = at(x, 0.);
                assert!((depth(p) - 0.15).abs() < 1e-8);
                assert!((0.2..0.55).contains(&cut.sample(body, p, 0.).scar));
                assert!(depth(at(x, 0.75)) < -0.005);
                assert!(depth(at(x, -0.75)) < -0.005);
                assert_eq!(depth(at(x, 1.01)), 0.);
            }
            assert!((depth(at(32.5, 0.)) - depth(at(0., 0.5))).abs() < 1e-5);
            assert_eq!(depth(at(-33.01, 0.)), 0.);
            let changes = cut.changes_since(&clean);
            assert!(changes.affects(body, at(32., 0.7), 0.));
            assert!(!changes.affects(body, at(15., 1.1), 0.));
            assert!(!changes.affects_grid(body, at(0., 0.), 0., 2.));
            assert_eq!(cut.mesh_sample(body, at(0., 0.), 2.).scar, 0.);
            assert!(cut.local_slope(body, at(32., 0.), 0.5) >= 0.15);
            assert!(cut.mesh_edit_margin(body, at(32., 0.), 1.) >= 0.15);
        }
    }

    #[test]
    fn trough_extension_invalidates_both_snapshots_and_closes_only_crossed_facilities() {
        let body = Body::Earth;
        let at = |x: f64, z: f64| Vec3::new(x, body.radius(), z).normalized();
        let mut cut = Terrain::default();
        cut.trough(body, at(-11., 0.), at(-7., 0.), 1., 0.1)
            .unwrap();
        let old = cut.clone();
        cut.trough(body, at(-7., 0.), at(11., 0.), 1., 0.1).unwrap();
        assert_eq!(cut.revision(), old.revision());
        assert!(!cut.same_snapshot(&old));
        assert!(old.has_launch_deck() && !cut.has_launch_deck() && cut.has_runway());
        assert_eq!(old.fixed_levels(body, Vec3::Y).floor, 0.);
        assert!((cut.fixed_levels(body, Vec3::Y).floor + 0.1).abs() < 1e-12);
        assert!(cut.changes_since(&old).affects(body, Vec3::Y, 0.));
        assert!(old.changes_since(&cut).affects(body, Vec3::Y, 0.));
        cut.trough(body, at(100., 39.), at(100., 91.), 1., 0.1)
            .unwrap();
        let loaded = Terrain::decode(&cut.encode()).unwrap();
        assert!(!loaded.has_launch_deck() && !loaded.has_runway());
        assert!(!loaded.changes_since(&cut).affects(body, Vec3::Y, 300.));
        let mut clear = Terrain::default();
        clear
            .trough(body, at(242., 39.), at(242., 91.), 1., 0.1)
            .unwrap();
        assert!(clear.has_launch_deck() && clear.has_runway());
    }

    #[test]
    fn trough_coalesces_interleaved_contacts_without_piling_up_at_joins() {
        let body = Body::Moon;
        let at = |x: f64, z: f64| Vec3::new(x, body.radius(), z).normalized();
        let mut cut = Terrain::default();
        for i in 0..1000 {
            let x = f64::from(i) * 0.1;
            for z in [0., 8.] {
                cut.trough(body, at(x, z), at(x + 0.1, z), 1., 0.1).unwrap();
            }
        }
        assert_eq!(cut.revision(), 10);
        let old = cut.clone();
        cut.trough(body, at(42., 0.), at(28., 0.), 1., 0.1).unwrap();
        assert!(cut.same_snapshot(&old));
        cut.trough(body, at(12., -4.), at(12., 12.), 1., 0.1)
            .unwrap();
        assert_eq!(cut.revision(), 11);
        assert_eq!(cut.slope(body), old.slope(body));
        let loaded = Terrain::decode(&cut.encode()).unwrap();
        assert_eq!(loaded.encode(), cut.encode());
        for i in 0..=1000 {
            let x = f64::from(i) * 0.1;
            for z in [0., 8.] {
                let p = at(x, z);
                let depth =
                    super::super::sample(body, p, 0.).height - loaded.sample(body, p, 0.).height;
                assert!((depth - 0.1).abs() < 1e-8, "{x}, {z}: {depth}");
            }
        }
        assert_eq!(loaded.sample(body, at(20., 4.), 0.).scar, 0.);
    }

    #[test]
    fn trough_validation_and_variable_length_journal_reject_invalid_inputs() {
        let body = Body::Earth;
        let at = |x: f64| Vec3::new(x, body.radius(), 0.).normalized();
        let mut edits = Terrain::default();
        edits.trough(body, at(0.), at(3.), 0.25, 0.).unwrap();
        assert_eq!(edits.revision(), 0);
        for (to, radius, depth) in [
            (at(65.), 1., 0.1),
            (at(1.), 0.24, 0.01),
            (at(1.), 4.01, 0.1),
            (at(1.), 1., 0.21),
            (at(1.), 1., -0.01),
            (at(1.), 1., f64::NAN),
        ] {
            assert_eq!(
                edits.trough(body, Vec3::Y, to, radius, depth),
                Err(EditError::Size)
            );
        }
        assert_eq!(
            edits.trough(body, Vec3::Y, Vec3::ZERO, 1., 0.1),
            Err(EditError::Position)
        );
        assert_eq!(
            edits.trough(Body::Sun, Vec3::Y, Vec3::Y, 1., 0.1),
            Err(EditError::NoGround)
        );
        edits.excavate(body, Vec3::X, 3., 0.25).unwrap();
        edits.trough(body, at(0.), at(0.), 0.25, 0.05).unwrap();
        edits.crater(body, Vec3::Z, 10.).unwrap();
        let bytes = edits.encode();
        assert_eq!(bytes.len(), 8 + 3 * RECORD + ENDPOINT);
        assert_eq!(&bytes[..4], b"TER\x07");
        assert_eq!(Terrain::decode(&bytes).unwrap().encode(), bytes);
        for n in 0..bytes.len() {
            assert!(Terrain::decode(&bytes[..n]).is_err());
        }
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(matches!(Terrain::decode(&extra), Err(EditError::Format)));
        let endpoint = 8 + 2 * RECORD;
        for (offset, bad) in [(3, 6), (endpoint - 1, 3), (endpoint - 1, 0)] {
            let mut altered = bytes.clone();
            altered[offset] = bad;
            assert!(Terrain::decode(&altered).is_err());
        }
        let mut altered = bytes;
        altered[endpoint..endpoint + 8].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(matches!(
            Terrain::decode(&altered),
            Err(EditError::Position)
        ));
    }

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
    fn inland_impact_exposes_the_floor_and_manual_pools_have_no_scar() {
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
        assert_eq!(center.height, -8.8);
        assert!(center.material > 0.);
        assert_eq!(center.scar, 1.);
        let rim = (Vec3::Y * body.radius() + Vec3::X * 40.).normalized();
        assert!(impact.edited(body, rim, 0., flat).height > 0.);
        let mut manual = Terrain::default();
        manual.excavate(body, Vec3::Y, 40., 8.).unwrap();
        let pool = manual.edited(body, Vec3::Y, 0., flat);
        assert_eq!((pool.height, pool.material, pool.scar), (0., -8., 0.));
        assert_eq!(manual.edited(body, rim, 0., flat).height, 0.);
    }
}
