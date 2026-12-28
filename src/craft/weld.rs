//! Extra seams connect physical instances, independently of placement,
//! staging commands and fuel circuits. All geometry tests are cold-path.
use super::{Craft, Instance, Piece};
use crate::flight::Vec3;
#[path = "contact_weld.rs"]
mod contact;
use contact::Contacts;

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

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Panel {
    center: Vec3,
    axis: Vec3,
    // Radius at the centre and its derivative toward the nose.
    radius: f64,
    slope: f64,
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
    pub gaps: [f64; 2],
    min_radius: f64,
}

impl Panel {
    const MIN_SPAN: f64 = 0.20;
    const MAX_GAP: f64 = 0.021;

    fn allowed_gap(gap: &f64) -> bool {
        (-0.001..=Self::MAX_GAP).contains(gap)
    }

    pub(super) fn reframe(&mut self, pose: super::structure::PartPose) {
        self.center = pose.point(self.center);
        self.axis = pose.direction(self.axis);
    }

    pub(super) fn tank(v: Instance) -> Option<Self> {
        Self::straight(v).then(|| Self::new(v, 0, None))
    }

    fn straight(v: Instance) -> bool {
        // A sheared shell has no single slope around the circumference.
        // Use its transformed solid for local welds, never an imaginary
        // coaxial wall for full-length bearing or a long seam.
        v.part.tank() && v.skew() == [0.; 2]
    }

    /// Recreate the surviving segment from the original instance. A
    /// later topology change must never halve an already clipped panel.
    pub(super) fn torn_tank(v: Instance, fold: crate::flight::PartCrush) -> Self {
        debug_assert!(v.part.tank() && fold.section != crate::flight::ShellSection::Whole);
        let mut panel = Self::new(v, 0, None);
        let spec = v.hardware();
        let right = vec(v.direction([1., 0., 0.])).normalized();
        let [top, bottom] = fold.tank_radii(spec);
        let length = f64::from(spec.height) - f64::from(fold.axial) - fold.removed_length(spec);
        panel.center = panel.center
            + fold.side_offset(right, panel.axis)
            + panel.axis * fold.axial_offset(spec);
        panel.half = 0.5 * length;
        panel.radius = 0.5 * (top + bottom);
        panel.slope = (top - bottom) / length;
        panel
    }

    fn new(v: Instance, barrier: usize, direct_parent: Option<usize>) -> Self {
        let spec = v.hardware();
        Self {
            center: vec(v.center()),
            axis: vec(v.direction([0., 1., 0.])).normalized(),
            radius: if spec.tapered() {
                0.25 * (f64::from(spec.top_width) + f64::from(spec.bottom_width))
            } else {
                f64::from(spec.width) * 0.5
            },
            slope: 0.5 * (f64::from(spec.top_width) - f64::from(spec.bottom_width))
                / f64::from(spec.height),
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
            radius: 0.8_f64.min(span.min_radius).min(span.half),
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
        if self.slope != 0. || side.slope != 0. {
            return self.taper_span(side, axis, distance - axis * offset);
        }
        let start = (-self.half).max(offset - side.half);
        let end = self.half.min(offset + side.half);
        let overlap = end - start;
        // A seam needs enough common wall beyond the end bands. Nominal
        // surface mounts have a 10 mm gap. Never span arbitrary open space.
        if overlap < Self::MIN_SPAN {
            return None;
        }
        let transverse = distance - axis * offset;
        let spacing = transverse.len();
        let gap = spacing - (self.radius + side.radius);
        if !Self::allowed_gap(&gap) {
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
            gaps: [gap; 2],
            min_radius: self.radius.min(side.radius),
        })
    }

    // Facing generators have to be parallel. A pair of cones which
    // touches at just one rim cannot carry a straight seam or two bands
    // of bearing pressure. Allow only rounding of the fitted f32 poses.
    fn taper_span(self, side: Self, axis: Vec3, transverse: Vec3) -> Option<Span> {
        let tolerance = 8. * f64::from(f32::EPSILON);
        if self.slope * side.slope >= 0.
            || (self.slope + side.slope).abs() > tolerance
            || (self.axis - side.axis).len() > tolerance
            || transverse == Vec3::ZERO
        {
            return None;
        }
        let radial = transverse.normalized();
        let slope = 0.5 * (self.slope - side.slope);
        let scale = (1. + slope * slope).sqrt();
        let tangent = (axis + radial * slope) * scale.recip();
        let normal = (radial - axis * slope) * scale.recip();
        // Project the two finite wall segments into their common
        // tangent frame. A radial gap also shifts the ends along it.
        let edge = |p: Self, r: Vec3| {
            let outward = (r - p.axis * r.dot(p.axis)).normalized();
            let along = p.axis + outward * p.slope;
            let projection = along.dot(tangent);
            (
                p.center + outward * p.radius,
                along * projection.recip(),
                p.half * projection,
            )
        };
        let (a, da, ha) = edge(self, radial);
        let (b, db, hb) = edge(side, radial * -1.);
        let offset = tangent.dot(b - a);
        let start = (-ha).max(offset - hb);
        let end = ha.min(offset + hb);
        if end - start < Self::MIN_SPAN {
            return None;
        }
        // The separation is affine along the span. Testing both ends
        // bounds every intervening gap, including pose rounding.
        let gaps = [start, end].map(|s| normal.dot(b - a + db * (s - offset) - da * s));
        if !gaps.iter().all(Self::allowed_gap) {
            return None;
        }
        let mid = 0.5 * (start + end);
        let narrow = |p: Self, d: Vec3, shift: f64| {
            let dr = d.dot(p.axis) * p.slope;
            p.radius + ((start - shift) * dr).min((end - shift) * dr)
        };
        Some(Span {
            midpoint: (a + da * mid + b + db * (mid - offset)) * 0.5,
            axis: tangent,
            half: 0.5 * (end - start),
            normal,
            gaps,
            min_radius: narrow(self, da, 0.).min(narrow(side, db, offset)),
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
            } else if Panel::straight(v) {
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
                    if Panel::straight(v) {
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
        // Bound each wall by its full axial reach plus its larger end
        // radius. Include the allowed gap before projecting onto design
        // Y, even when the common seam slopes across a tilted column.
        let mut bounds = Vec::with_capacity(self.0.len());
        for (slot, panel) in self.0.iter().enumerate() {
            if let Some(p) = panel {
                let reach = p.half + p.radius + p.slope.abs() * p.half + Panel::MAX_GAP;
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
        let parts = self.layout();
        let mut options = Panels::new(self, &parts).seams();
        let sections = self.sections(parts.len());
        for site in &mut options {
            let [a, b] = site.slots;
            site.blocked |= sections[a] != sections[b];
        }
        if !self.welds.is_empty() {
            let contacts = Contacts::new(self, &parts);
            let mut extra = Vec::new();
            for &pair in &self.welds {
                if options.binary_search_by_key(&pair, |w| w.slots).is_err()
                    && let Some(site) = contacts.site(pair)
                {
                    extra.push(site);
                }
            }
            options.extend(extra);
            options.sort_unstable_by_key(|s| s.slots);
        }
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
        let parts = self.layout();
        let contacts = Contacts::new(self, &parts);
        for &pair in &pairs {
            let site = contacts.site(pair).ok_or("Panels no longer line up")?;
            if site.blocked {
                return Err("Weld would prevent separation");
            }
        }
        let mut next = self.clone();
        next.welds = pairs;
        Ok(next)
    }

    pub(super) fn compiled_welds<'a>(
        &'a self,
        parts: &'a [Instance],
    ) -> impl Iterator<Item = WeldSite> + 'a {
        let contacts = Contacts::new(self, parts);
        self.welds.iter().map(move |&pair| {
            let seam = contacts.site(pair).expect("unvalidated weld");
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
        if !self.welds.is_empty() || !self.struts.is_empty() || !self.stands.manual.is_empty() {
            self.visit_pieces(|p, slots| p.previous_slots = slots);
        }
    }

    pub(super) fn finish_geometry_edit(&mut self) {
        if self.welds.is_empty() && self.struts.is_empty() && self.stands.manual.is_empty() {
            return;
        }
        // Map old physical slots through the last linked endpoint. Endpoints
        // are ordered inside each weld and strut, including after edits.
        let last = self
            .welds
            .iter()
            .map(|pair| pair[1])
            .chain(self.struts.iter().map(|strut| strut.slots[1]))
            .chain(self.stands.manual.iter().map(|foot| foot.slot))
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
        for foot in &mut self.stands.manual {
            foot.slot = map[foot.slot];
        }
        self.refit_links();
        self.welds.sort_unstable();
        self.struts.sort_unstable();
    }

    pub(super) fn refit_links(&mut self) {
        if self.welds.is_empty() && self.struts.is_empty() && self.stands.manual.is_empty() {
            return;
        }
        let parts = self.layout();
        if !self.welds.is_empty() {
            let contacts = Contacts::new(self, &parts);
            self.welds
                .retain(|&pair| contacts.site(pair).is_some_and(|w| !w.blocked));
        }
        self.struts.retain(|s| s.validate(&parts).is_ok());
        self.stands.refit(&parts);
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

    fn tapered() -> Craft {
        Craft::decode(include_str!("../../examples/tapered-weld.craft")).unwrap()
    }

    #[test]
    fn skewed_walls_use_local_contacts_instead_of_straight_seams() {
        let mut c = Craft::empty();
        let p = Part::SparFuselage;
        c.insert(p, 0).unwrap();
        c.insert(p, 1).unwrap();
        let mut cfg = c.config(1).unwrap();
        let mut t = cfg.tank_shape(p).unwrap();
        t.skew_cm = [120, -60];
        cfg.tank = Some(t);
        c.set_config(1, cfg).unwrap();
        let layout = c.layout();
        assert!(Panel::tank(layout[0]).is_some());
        assert!(Panel::tank(layout[1]).is_none());
        assert_eq!(c.contact_sites()[0].slots, [0, 1]);
    }

    #[test]
    fn complementary_tapers_have_a_side_seam() {
        let craft = tapered();
        let sites = craft.weld_sites();
        assert_eq!(sites.len(), 2);
        // The facing radii total 1.15 m over 1.70 m of tank height.
        // Each wall gains 0.10 m radially for every 1.70 m axially.
        for (site, sign) in sites.iter().zip([1., -1.]) {
            let expected = (Vec3::X * (sign * 17.) + Vec3::Y).normalized();
            assert!((site.normal - expected).len() < 1e-6);
            assert!((site.socket - Vec3::new(sign * 0.58, -2.55, 0.)).len() < 1e-6);
            assert!((site.radius - 0.525).abs() < 0.0001);
            assert!(!site.blocked && !site.installed);
        }
        let mut welded = craft.with_welds(vec![[1, 4], [1, 6]]).unwrap();
        let before = craft.check();
        let after = welded.check();
        assert_eq!((before.mass, before.dv), (after.mass, after.dv));
        assert_eq!(Craft::decode(&welded.encode()).unwrap(), welded);
        // Changing both copies must remove only the now-invalid seams.
        welded
            .set_pose(
                4,
                Pose {
                    offset: [0, 0, -6],
                    ..Pose::default()
                },
            )
            .unwrap();
        assert!(welded.welds().is_empty());
        assert!(welded.weld_sites().is_empty());

        let mut blocked = craft;
        blocked.insert(Part::Split, 1).unwrap();
        // The separator moves the core down 20 cm. At a slope of
        // 1 in 17 that adds nearly 12 mm to the radial gap.
        assert!(blocked.weld_sites().is_empty());
        blocked
            .set_pose(
                5,
                Pose {
                    offset: [0, 0, -11],
                    ..Pose::default()
                },
            )
            .unwrap();
        let sites = blocked.weld_sites();
        assert_eq!(sites.len(), 2, "{sites:?}");
        assert!(sites.iter().all(|s| s.blocked));
        assert_eq!(
            blocked.with_welds(vec![sites[0].slots]).unwrap_err(),
            "Weld would prevent separation"
        );
    }

    #[test]
    fn tapered_seams_need_matching_faces_and_finite_overlap() {
        let craft = tapered();
        let mut panels = Panels::new(&craft, &craft.layout());
        let a = panels.0[1].unwrap();
        let b = panels.0[4].unwrap();
        let span = a.overlap(b).unwrap();
        let gap = 0.01 * 17. / 290_f64.sqrt();
        assert!(span.gaps.iter().all(|g| (g - gap).abs() < 1e-7));
        assert!(span.axis.dot(span.normal).abs() < 1e-12);
        assert!((2. * span.half - (0.1 * 290_f64.sqrt() - gap / 17.)).abs() < 1e-6);
        // Fitted slopes may differ by a few f32 rounding units. Put
        // the middle just inside each limit, leaving one end outside.
        let rounded = Panel {
            slope: b.slope + 6. * f64::from(f32::EPSILON),
            ..b
        };
        let fitted = a.overlap(rounded).unwrap();
        let mean_gap = 0.5 * (fitted.gaps[0] + fitted.gaps[1]);
        for limit in [-0.001 + 3e-7, Panel::MAX_GAP - 3e-7] {
            let marginal = Panel {
                center: b.center + fitted.normal * (limit - mean_gap),
                ..rounded
            };
            assert!(Panel::allowed_gap(&limit));
            assert!(a.overlap(marginal).is_none());
            assert!(marginal.overlap(a).is_none());
        }
        // A tilted parent can turn the seam far from the design Y axis.
        for p in panels.0.iter_mut().flatten() {
            p.center = p.center.rotated(Vec3::Z, 1.1);
            p.axis = p.axis.rotated(Vec3::Z, 1.1);
        }
        assert_eq!(panels.seams().len(), 2);
        for slope in [0., -b.slope, b.slope * 0.99] {
            assert!(a.overlap(Panel { slope, ..b }).is_none());
        }
        let shifted = |shift| Panel {
            center: b.center + shift,
            ..b
        };
        assert!(a.overlap(shifted(Vec3::X * -0.012)).is_none());
        assert!(a.overlap(shifted(Vec3::X * 0.012)).is_none());
        assert!(a.overlap(shifted(span.axis * 1.4)).is_some());
        assert!(a.overlap(shifted(span.axis * 1.6)).is_none());
        let tilted = Panel {
            axis: b.axis.rotated(Vec3::Z, 0.001),
            ..b
        };
        assert!(a.overlap(tilted).is_none());
    }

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
        // The 10 mm stand-off of a direct fitting can now be welded too.
        assert_eq!(
            Craft::decode(&format!("{design}|0,3")).unwrap().welds(),
            [[0, 3]]
        );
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
        // A tilted edge still touches even when it loses its straight
        // wall seam. Pull both copies clear to actually break contact.
        assert_eq!(moved.welds(), welded.welds());
        moved
            .set_pose(
                5,
                Pose {
                    offset: [0, 0, 65],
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
