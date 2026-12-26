//! Extra seams connect physical instances, independently of placement,
//! staging commands and fuel circuits. All geometry tests are cold-path.
use super::{Craft, Instance, Piece};
use crate::flight::Vec3;

type Pair = [usize; 2];

// Physical copies of one piece occur at a fixed stride in the layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct CopySlots {
    first: usize,
    stride: usize,
    count: u8,
}

impl CopySlots {
    fn iter(self) -> impl Iterator<Item = usize> {
        (0..usize::from(self.count)).map(move |i| self.first + i * self.stride)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeldSite {
    /// Physical slots in the full pad layout, never logical part indices.
    pub slots: Pair,
    pub socket: Vec3,
    pub normal: Vec3,
    pub radius: f64,
    pub installed: bool,
    /// A nearby panel belongs to the opposite side of a separator.
    pub blocked: bool,
}

fn vec([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Panel {
    center: Vec3,
    axis: Vec3,
    radius: f64,
    half: f64,
    column: usize,
    // A barrier is the closest separator toward the root, even if
    // several release commands are set to fire on the same keypress.
    barrier: usize,
    direct_parent: Option<usize>,
}

/// Geometry shared by weld previews and compression-only contact.
pub(super) struct Span {
    pub midpoint: Vec3,
    pub axis: Vec3,
    pub half: f64,
    pub normal: Vec3,
    pub gap: f64,
}

impl Panel {
    const MAX_GAP: f64 = 0.021;

    pub(super) fn reframe(&mut self, pose: super::structure::PartPose) {
        self.center = pose.point(self.center);
        self.axis = pose.direction(self.axis);
    }

    pub(super) fn tank(v: Instance) -> Option<Self> {
        (v.part.tank() && !v.hardware().tapered()).then(|| Self::new(v, 0, None))
    }

    fn new(v: Instance, barrier: usize, direct_parent: Option<usize>) -> Self {
        let spec = v.hardware();
        Self {
            center: vec(v.center()),
            axis: vec(v.direction([0., 1., 0.])).normalized(),
            radius: f64::from(spec.width) * 0.5,
            half: f64::from(spec.height) * 0.5,
            column: v.column,
            barrier,
            direct_parent,
        }
    }

    fn seam(self, side: Self, slots: Pair) -> Option<WeldSite> {
        if side.direct_parent == Some(slots[0]) {
            return None;
        }
        let span = self.overlap(side)?;
        Some(WeldSite {
            slots,
            socket: span.midpoint,
            normal: span.normal,
            radius: 0.8_f64.min(self.radius.min(side.radius)).min(span.half),
            blocked: self.barrier != side.barrier,
            installed: false,
        })
    }

    pub(super) fn overlap(self, side: Self) -> Option<Span> {
        if self.column == side.column || self.axis.dot(side.axis) < 0.99996 {
            return None;
        }
        let axis = (self.axis + side.axis).normalized();
        let distance = side.center - self.center;
        let offset = axis.dot(distance);
        let start = (-self.half).max(offset - side.half);
        let end = self.half.min(offset + side.half);
        let overlap = end - start;
        // A seam needs enough common wall beyond the end bands. Nominal
        // surface mounts have a 10 mm gap. Never span arbitrary open space.
        if overlap < 0.20 {
            return None;
        }
        let transverse = distance - axis * offset;
        let spacing = transverse.len();
        let gap = spacing - (self.radius + side.radius);
        if !(-0.001..=Self::MAX_GAP).contains(&gap) {
            return None;
        }
        let normal = transverse * spacing.recip();
        let socket =
            self.center + axis * (0.5 * (start + end)) + normal * (self.radius + 0.5 * gap);
        Some(Span {
            midpoint: socket,
            axis,
            half: overlap * 0.5,
            normal,
            gap,
        })
    }
}

struct Panels(Vec<Option<Panel>>);

impl Panels {
    fn new(craft: &Craft, parts: &[Instance]) -> Self {
        let mut panels = Self(vec![None; parts.len()]);
        // A booster can host another tank, but has no weld panel itself.
        let mut barriers = vec![0; parts.len()];
        let mut barrier = 0;
        for (slot, v) in parts.iter().copied().take(craft.stack.len()).enumerate() {
            if v.part.separator() {
                barrier = slot + 1;
            } else if v.part.tank() && !v.hardware().tapered() {
                panels.0[slot] = Some(Panel::new(v, barrier, None));
            }
            barriers[slot] = barrier;
        }
        let mut slot = craft.stack.len();
        for ring in &craft.rings {
            for copy in 0..ring.copies {
                let parent = craft.host_slot(ring, copy);
                let barrier = if ring.rail.is_some() {
                    slot += 1;
                    slot
                } else {
                    barriers[parent]
                };
                for i in 0..ring.stack.len() {
                    let v = parts[slot];
                    barriers[slot] = barrier;
                    if v.part.tank() && !v.hardware().tapered() {
                        let host = (i == ring.anchor && ring.rail.is_none()).then_some(parent);
                        panels.0[slot] = Some(Panel::new(v, barrier, host));
                    }
                    slot += 1;
                }
            }
        }
        debug_assert_eq!(slot, parts.len());
        panels
    }

    fn seam(&self, [a, b]: Pair) -> Option<WeldSite> {
        if a >= b || b >= self.0.len() {
            return None;
        }
        self.0[a]?.seam(self.0[b]?, [a, b])
    }

    fn seams(&self) -> Vec<WeldSite> {
        // An accepted centre separation is the sum of an axial offset
        // bounded by both half-lengths and a transverse offset bounded
        // by both radii plus MAX_GAP. This projects conservatively onto
        // design Y even when the columns have been tilted.
        let mut bounds = Vec::with_capacity(self.0.len());
        for (slot, panel) in self.0.iter().enumerate() {
            if let Some(p) = panel {
                let reach = p.half + p.radius + Panel::MAX_GAP;
                bounds.push((p.center.y - reach, p.center.y + reach, slot));
            }
        }
        bounds.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut options = Vec::new();
        for (i, &(_, end, a)) in bounds.iter().enumerate() {
            for &(start, _, b) in &bounds[i + 1..] {
                if start > end {
                    break;
                }
                // The lower slot owns the surface normal. The direct
                // parent check also depends on the original pad order.
                if let Some(site) = self.seam([a.min(b), a.max(b)]) {
                    options.push(site);
                }
            }
        }
        options.sort_unstable_by_key(|s| s.slots);
        options
    }
}

impl Craft {
    /// A full preview is created on demand, never per animation frame.
    pub fn weld_sites(&self) -> Vec<WeldSite> {
        if self.rings.is_empty() {
            return Vec::new();
        }
        let mut options = Panels::new(self, &self.layout()).seams();
        for site in &mut options {
            site.installed = self.welds.binary_search(&site.slots).is_ok();
        }
        options
    }

    pub fn welds(&self) -> &[Pair] {
        &self.welds
    }

    /// Replace the complete accepted set atomically, including removals.
    /// The editor additionally checks its revision when accepting a preview.
    pub fn with_welds(&self, mut pairs: Vec<Pair>) -> Result<Self, &'static str> {
        pairs.sort_unstable();
        if pairs.windows(2).any(|w| w[0] == w[1]) {
            return Err("Duplicate weld");
        }
        let panels = Panels::new(self, &self.layout());
        for &pair in &pairs {
            let site = panels.seam(pair).ok_or("Panels no longer line up")?;
            if site.blocked {
                return Err("Weld would prevent separation");
            }
        }
        let mut next = self.clone();
        next.welds = pairs;
        Ok(next)
    }

    pub(super) fn compiled_welds(&self, parts: &[Instance]) -> impl Iterator<Item = WeldSite> + '_ {
        let panels = Panels::new(self, parts);
        self.welds.iter().map(move |&pair| {
            let seam = panels.seam(pair).expect("unvalidated weld");
            assert!(!seam.blocked);
            seam
        })
    }

    // The edit clone carries its pre-edit physical addresses until the
    // operation is accepted. New parts have no old slots. A removed part
    // can never pass a weld or strut on to a part reusing its index.
    fn visit_pieces(&mut self, mut visit: impl FnMut(&mut Piece, CopySlots)) {
        for (first, p) in self.stack.iter_mut().enumerate() {
            visit(
                p,
                CopySlots {
                    first,
                    stride: 1,
                    count: 1,
                },
            );
        }
        let mut first = self.stack.len();
        for r in &mut self.rings {
            let stride = r.len();
            for (i, p) in r.stack.iter_mut().enumerate() {
                visit(
                    p,
                    CopySlots {
                        first: first + usize::from(r.rail.is_some()) + i,
                        stride,
                        count: r.copies,
                    },
                );
            }
            first += usize::from(r.copies) * stride;
        }
    }

    pub(super) fn begin_geometry_edit(&mut self) {
        if !self.welds.is_empty() || !self.struts.is_empty() {
            self.visit_pieces(|p, slots| p.previous_slots = slots);
        }
    }

    pub(super) fn finish_geometry_edit(&mut self) {
        if self.welds.is_empty() && self.struts.is_empty() {
            return;
        }
        // Map old physical slots through the last linked endpoint. Endpoints
        // are ordered inside each weld and strut, including after edits.
        let last = self
            .welds
            .iter()
            .map(|pair| pair[1])
            .chain(self.struts.iter().map(|strut| strut.slots[1]))
            .max()
            .unwrap();
        let mut map = vec![usize::MAX; last + 1];
        self.visit_pieces(|p, new| {
            let old = std::mem::take(&mut p.previous_slots);
            for (from, to) in old.iter().zip(new.iter()) {
                if from <= last {
                    map[from] = to;
                }
            }
        });
        for pair in &mut self.welds {
            *pair = pair.map(|old| map[old]);
            pair.sort_unstable();
        }
        for strut in &mut self.struts {
            strut.slots = strut.slots.map(|old| map[old]);
            strut.order();
        }
        self.refit_links();
        self.welds.sort_unstable();
        self.struts.sort_unstable();
    }

    pub(super) fn refit_links(&mut self) {
        if self.welds.is_empty() && self.struts.is_empty() {
            return;
        }
        let parts = self.layout();
        if !self.welds.is_empty() {
            let panels = Panels::new(self, &parts);
            self.welds
                .retain(|&pair| panels.seam(pair).is_some_and(|w| !w.blocked));
        }
        self.struts.retain(|s| s.validate(&parts).is_ok());
    }
}

impl super::Ring {
    /// Splitting a linked ring extracts every nth copy, so opposing
    /// members keep their angle and their own physical attachment IDs.
    pub(super) fn keep_link_group(&mut self, group: u8, groups: u8) {
        for p in &mut self.stack {
            let slots = &mut p.previous_slots;
            slots.first += usize::from(group) * slots.stride;
            slots.stride *= usize::from(groups);
            slots.count /= groups;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Part, Pose};

    #[test]
    fn weld_sweep_matches_every_ordered_pair_even_for_tilted_columns() {
        let tanks = "Ba".repeat(32);
        let craft = Craft::decode(&format!("KSP7 0 BaEa{tanks}Da 0,90,0,2,0,0,Ba{tanks}")).unwrap();
        for angle in [0., 0.73, std::f64::consts::FRAC_PI_2, 2.9] {
            let mut panels = Panels::new(&craft, &craft.layout());
            for p in panels.0.iter_mut().flatten() {
                p.center = p.center.rotated(Vec3::Z, angle);
                p.axis = p.axis.rotated(Vec3::Z, angle);
            }
            let mut expected = Vec::new();
            for a in 0..panels.0.len() {
                for b in a + 1..panels.0.len() {
                    if let Some(site) = panels.seam([a, b]) {
                        expected.push(site);
                    }
                }
            }
            assert!(expected.len() >= 64 && expected.iter().all(|site| site.blocked));
            assert_eq!(panels.seams(), expected, "rotation {angle}");
        }
    }

    #[test]
    fn splitting_symmetry_preserves_only_the_installed_physical_pairs() {
        let c = Craft::decode("KSP7 0 BaBaDa 0,0,0,4,0,0,BaBa|1,6 1,8").unwrap();
        let points = |c: &Craft| {
            c.weld_sites()
                .into_iter()
                .filter(|s| s.installed)
                .map(|s| s.socket)
                .collect::<Vec<_>>()
        };
        let original = points(&c);
        let split = c.split_ring(3).unwrap().0;
        let after = points(&split);
        assert_eq!(after.len(), 2);
        assert!(
            original
                .iter()
                .all(|a| after.iter().any(|b| (*a - *b).len() < 1e-5))
        );
        assert_eq!(split.welds(), [[1, 6], [1, 8]]);
        let singles = split.split_ring(3).unwrap().0;
        assert_eq!(singles.welds(), [[1, 6], [1, 10]]);
        assert_eq!(Craft::decode(&singles.encode()).unwrap(), singles);
    }

    #[test]
    fn welds_above_byte_and_word_boundaries_follow_insertions_and_removals() {
        let design = format!("KSP7 0 {}Da 256,90,0,2,0,0,BaBa", "Ba".repeat(258));
        let mut craft = Craft::decode(&design).unwrap();
        let sites = craft.weld_sites();
        let pairs: Vec<_> = sites.iter().map(|s| s.slots).collect();
        assert_eq!(pairs, [[257, 260], [257, 262]]);
        craft = craft.with_welds(pairs).unwrap();
        craft.insert(Part::Capsule, 0).unwrap();
        assert_eq!(craft.welds(), [[258, 261], [258, 263]]);
        let loaded = Craft::decode(&craft.encode()).unwrap();
        assert_eq!(loaded, craft);
        assert!(loaded.removed(258).unwrap().welds().is_empty());
    }

    #[test]
    fn adjacent_tank_pairs_follow_their_parts_and_never_bridge_a_release() {
        let design = "KSP7 0 BaBaDa 0,90,0,2,0,0,BaBa";
        let c = Craft::decode(design).unwrap();
        let sites = c.weld_sites();
        assert_eq!(
            sites.iter().map(|s| s.slots).collect::<Vec<_>>(),
            [[1, 4], [1, 6]]
        );
        assert!(sites.iter().all(|s| !s.blocked && !s.installed));
        let mut welded = c.with_welds(vec![[1, 6], [1, 4]]).unwrap();
        assert_eq!(welded.check().mass, c.check().mass);
        assert_eq!(Craft::decode(&welded.encode()).unwrap(), welded);
        assert!(Craft::decode(&format!("{design}|0,3")).is_err());
        assert!(Craft::decode(&format!("{design}|1,4 1,4")).is_err());
        assert!(Craft::decode(&format!("{design}|4,255")).is_err());

        welded.insert(Part::Capsule, 0).unwrap();
        assert_eq!(welded.welds(), [[2, 5], [2, 7]]);
        let mut moved = welded.clone();
        moved
            .set_pose(
                5,
                Pose {
                    rotation: [0, 0, 2],
                    ..Pose::default()
                },
            )
            .unwrap();
        assert!(moved.welds().is_empty());
        let mut reused = welded.removed(2).unwrap();
        reused.insert(Part::Tank, 2).unwrap();
        assert!(reused.welds().is_empty());
        assert_eq!(reused.weld_sites().len(), 2);

        let blocked = Craft::decode("KSP7 0 BaEaBaDa 0,90,0,1,0,0,BaBa").unwrap();
        let sites = blocked.weld_sites();
        assert_eq!(sites.len(), 1);
        assert!(sites[0].blocked);
        assert!(blocked.with_welds(vec![sites[0].slots]).is_err());
    }
}
