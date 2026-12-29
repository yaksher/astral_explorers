//! Detached hardware belongs to the design and its undo history, but not
//! the launch vehicle. Use a separate index range for whole-group picking.
use super::{assembly::Location::*, *};
use std::fmt::Write;

type Edit<T> = Result<T, &'static str>;
const INVALID: &str = "Invalid floating assembly";
const MISSING: &str = "Missing floating part";

// Keep parked IDs stable when parts are attached. Bit 23 separates the
// namespaces while keeping the selection ID exact in the renderer's f32.
const FLOATING_BASE: usize = 1 << 23;

/// A detached column uses the same attachment rules and codec as a rocket.
/// A detached branch keeps one copy of the path back to its central tank
/// as a local frame. That path and any rail left on the rocket are hidden.
/// The bay shows one representative until the symmetry group is reattached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Floating {
    position: [i32; 3], // root center before local offsets, cm above deck
    copies: u8,
    root: usize,
    local: Craft,
}

impl Floating {
    pub(super) fn has_setting(&self, test: fn(Config) -> bool) -> bool {
        self.local.has_setting(test)
    }

    fn mounted(&self) -> bool {
        self.root >= self.local.stack.len()
    }

    // The mounted stack may extend above its anchor. Only parts before
    // this stack (or its rail, when picked) belong to the hidden frame.
    fn first(&self) -> usize {
        match self.local.locate(self.root) {
            Some(Side(_, i)) => self.root - i,
            Some(Rail(_)) => self.root,
            _ => 0,
        }
    }

    fn count(&self) -> usize {
        (self.local.count() - self.first()) * usize::from(self.copies)
    }

    fn validate(&self) -> Edit<()> {
        if !SYMMETRY.contains(&self.copies)
            || self.position.iter().any(|p| p.unsigned_abs() > 100_000)
            || self.local.stack.is_empty()
            || !self.local.floating.is_empty()
            || self.local.welds.iter().any(|w| w[0] < self.first())
            || self.local.struts.iter().any(|s| s.slots[0] < self.first())
        {
            return Err(INVALID);
        }
        if !self.mounted() {
            if self.local.root != self.root {
                return Err(INVALID);
            }
        } else {
            let b = self.local.ring_number(self.root).ok_or(INVALID)? - 1;
            let rings = &self.local.rings;
            if self.local.stack.len() != 1
                || !self.local.is_mount(self.root)
                || rings.iter().any(|r| r.copies != 1)
                || rings[..=b]
                    .iter()
                    .enumerate()
                    .any(|(i, r)| self.local.ring_number(r.host).unwrap_or(0) != i)
                || rings[b + 1..].iter().any(|r| r.host < self.first())
            {
                return Err(INVALID);
            }
        }
        self.local.validate()
    }

    fn instances(&self, index: usize, axial: f32, out: &mut Vec<Instance>) {
        // A loose stock civilian piece has exactly one local layout member
        // and no parent traversal. Build that same neutral instance
        // directly, avoiding a temporary layout allocation per loose piece.
        // Keep the positional arithmetic below identical to the full path.
        if let [p] = self.local.stack.as_slice()
            && self.root == 0
            && self.local.rings.is_empty()
            && {
                let spec = p.part.spec();
                spec.model.is_empty()
                    && spec.ejection_energy == 0.
                    && spec.beam_energy == 0.
                    && spec.burst_energy == 0.
            }
        {
            let origin = Instance {
                index: 0,
                part: p.part,
                wing: p.config.wing,
                tank: p.config.tank,
                engine: p.config.engine,
                fairing: p.config.fairing,
                separator: p.config.separator,
                gimbal_limit: p.config.gimbal_limit,
                x: 0.,
                z: 0.,
                depth: 0.,
                angle: p.angle(),
                column: 0,
                capped: false,
                shroud_width: p.config.fairing.map_or(0., Fairing::ring_width),
                exposed: true,
                firing: false,
                pose: p.pose,
                mount: None,
                deployed: p.config.deployed,
                floating: false,
            };
            let [x, y, z] = self.position.map(|v| v as f32 * 0.01);
            let center = origin.depth + origin.height() * 0.5;
            let mut v = origin;
            v.index = index;
            v.floating = true;
            v.x += x - origin.x;
            v.z += z - origin.z;
            v.depth += axial - y - center;
            out.push(v);
            return;
        }
        let mut layout = self.local.layout();
        let origin = layout[self.root];
        let [x, y, z] = self.position.map(|v| v as f32 * 0.01);
        let center = origin.depth + origin.height() * 0.5;
        let skip = self.first();
        // Selection and the transform gizmo use the first representative.
        // Side-mounted tanks can have other nodes above their attachment.
        layout.swap(skip, self.root);
        for mut v in layout.into_iter().skip(skip) {
            // Once every member shares the parked ID we cannot look up its rail.
            if v.part.rail() {
                v.exposed = self.local.open_rail(v.index);
            }
            v.index = index;
            v.floating = true;
            v.x += x - origin.x;
            v.z += z - origin.z;
            v.depth += axial - y - center;
            out.push(v);
        }
    }
}

impl Craft {
    fn floating_slot(&self, index: usize) -> Edit<usize> {
        let slot = index.checked_sub(FLOATING_BASE).ok_or(MISSING)?;
        (slot < self.floating.len()).then_some(slot).ok_or(MISSING)
    }

    pub(super) fn floating_config(&self, index: usize) -> Option<Config> {
        let f = &self.floating[self.floating_slot(index).ok()?];
        f.local.config(f.root)
    }
    pub(super) fn set_floating_config(&mut self, index: usize, config: Config) -> Edit<()> {
        let slot = self.floating_slot(index)?;
        let f = &mut self.floating[slot];
        f.local.set_config(f.root, config)
    }

    pub fn is_floating(&self, index: usize) -> bool {
        self.floating_slot(index).is_ok()
    }

    /// Include parked assemblies when reporting links released by an edit.
    pub fn design_links(&self) -> (usize, usize) {
        self.floating
            .iter()
            .fold((self.welds.len(), self.struts.len()), |(w, s), f| {
                (w + f.local.welds.len(), s + f.local.struts.len())
            })
    }

    /// Convert a parked branch's internal brace slots to the order used by
    /// the visible mesh. The representative root is always drawn first.
    pub fn floating_struts<'a>(
        &'a self,
        visible: &'a [Instance],
    ) -> impl Iterator<Item = Strut> + Clone + 'a {
        self.floating.iter().enumerate().flat_map(move |(id, f)| {
            f.local.struts.iter().filter_map(move |s| {
                let base = visible.iter().position(|v| v.index == FLOATING_BASE + id)?;
                let map = |slot| {
                    let first = f.first();
                    let index = if slot == first {
                        f.root
                    } else if slot == f.root {
                        first
                    } else {
                        slot
                    };
                    base + (index - first)
                };
                let mut brace = *s;
                brace.slots = brace.slots.map(map);
                brace
                    .slots
                    .iter()
                    .all(|&i| {
                        visible
                            .get(i)
                            .is_some_and(|v| v.index == FLOATING_BASE + id)
                    })
                    .then_some(brace)
            })
        })
    }

    /// Number of separately parked groups, rather than physical copies.
    pub fn floating_group_count(&self) -> usize {
        self.floating.len()
    }

    pub fn floating_count(&self) -> usize {
        self.floating.iter().map(Floating::count).sum()
    }

    /// Parked actions have no icons, but their explicit assignments still
    /// follow the same stage rows as their attached counterparts.
    pub(super) fn remap_floating_stages(&mut self, remap: impl Fn(u8) -> Option<u8>) {
        for f in &mut self.floating {
            f.local.stage_count = self.stage_count;
            for i in 0..f.local.logical_len() {
                if let Some(row) = f.local.action_stage(i) {
                    f.local.set_action_stage(i, remap(row));
                }
            }
        }
    }

    pub fn floating_part(&self, index: usize) -> Option<Part> {
        let f = &self.floating[self.floating_slot(index).ok()?];
        f.local.part(f.root)
    }

    pub(super) fn floating_mirror(&self, index: usize) -> bool {
        self.floating_slot(index).is_ok_and(|i| {
            let f = &self.floating[i];
            f.local.mirror_group(f.root)
        })
    }

    pub fn floating_copies(&self, index: usize) -> u8 {
        self.floating_slot(index)
            .map_or(0, |i| self.floating[i].copies)
    }

    pub(super) fn floating_mount(&self, index: usize) -> bool {
        self.floating_slot(index)
            .is_ok_and(|i| self.floating[i].mounted())
    }

    pub fn floating_pose(&self, index: usize) -> Option<Pose> {
        let f = &self.floating[self.floating_slot(index).ok()?];
        f.local.pose(f.root)
    }

    pub fn set_floating_pose(&mut self, index: usize, pose: Pose) -> Edit<()> {
        let i = self.floating_slot(index)?;
        let f = &mut self.floating[i];
        f.local.set_pose(f.root, pose)
    }

    pub(super) fn floating_degrees(&self, index: usize) -> u16 {
        self.floating_slot(index).map_or(0, |i| {
            let f = &self.floating[i];
            f.local.degrees(f.root)
        })
    }

    pub(super) fn turn_floating(&mut self, index: usize, turns: u8) -> Edit<()> {
        let i = self.floating_slot(index)?;
        let f = &mut self.floating[i];
        f.local.turn(f.root, turns)
    }

    pub(super) fn nudge_floating(&self, index: usize, up: bool) -> Edit<(Self, usize)> {
        let mut next = self.clone();
        let i = self.floating_slot(index)?;
        next.floating[i].position[1] += if up { 10 } else { -10 };
        next.validate_floating()?;
        Ok((next, index))
    }

    // The part facing a receiving socket can be several pieces away
    // from the one that the player picked up.
    pub(super) fn floating_connector(&self, index: usize, top: bool) -> Option<Part> {
        let f = &self.floating[self.floating_slot(index).ok()?];
        let column = match f.local.locate(f.root)? {
            Center(_) => &f.local.stack,
            Side(b, _) => &f.local.rings[b].stack,
            Rail(_) => return None,
        };
        Some(if top { column.last()? } else { column.first()? }.part)
    }

    /// Two ends of the lifted column, relative to the grip pivot and in
    /// the same orientation as the free preview. Other branches cannot
    /// change which ends will actually join.
    pub fn floating_ends(&self, index: usize, tilt: [i16; 3]) -> Edit<[[f32; 3]; 2]> {
        let f = &self.floating[self.floating_slot(index)?];
        let mut rotated;
        let group = if tilt == [0; 3] {
            f
        } else {
            rotated = f.clone();
            rotated.local.tilt(f.root, tilt)?;
            &rotated
        };
        let mut parts = Vec::new();
        group.instances(index, 0., &mut parts);
        let root = parts[0];
        let pivot = self.attachment_point(root);
        let mut first = root;
        let mut last = root;
        for v in parts.into_iter().filter(|v| v.column == root.column) {
            if v.depth < first.depth {
                first = v;
            }
            if v.bottom() > last.bottom() {
                last = v;
            }
        }
        Ok([first.point([0.; 3]), last.point([0., -last.height(), 0.])]
            .map(|p| std::array::from_fn(|i| p[i] - pivot[i])))
    }

    pub fn floating_instances(&self, axial: f32) -> Vec<Instance> {
        let mut out = Vec::with_capacity(self.floating_count());
        for (i, f) in self.floating.iter().enumerate() {
            f.instances(FLOATING_BASE + i, axial, &mut out);
        }
        out
    }

    pub fn discard_floating(&self, index: usize) -> Edit<Self> {
        let mut next = self.clone();
        next.floating.remove(self.floating_slot(index)?);
        Ok(next)
    }

    /// Copy every descendant of an already copied set of pieces. Hosts come
    /// before their children, so each new ring extends the same index map.
    pub(super) fn copy_branches(&mut self, original: &Craft, map: &mut [Option<usize>]) {
        let mut old = original.stack.len();
        let mut new = self.logical_len();
        for r in &original.rings {
            if let Some(host) = map[r.host] {
                // A detached side stack uses a single representative as its
                // local axis. Restoring it picks up the destination symmetry.
                let copies = if host < self.stack.len() && r.host < original.stack.len() {
                    r.copies
                } else {
                    self.copies(host)
                };
                self.rings.push(Ring {
                    host,
                    copies,
                    mirror: if host < self.stack.len() {
                        r.mirror
                    } else {
                        self.mirror_group(host)
                    },
                    ..r.clone()
                });
                for slot in &mut map[old..old + r.len()] {
                    *slot = Some(new);
                    new += 1;
                }
            }
            old += r.len();
        }
    }

    // Walk to the root iteratively. The path can be as deep as the design.
    // Keep the original local frame even on non-axial hosts such as boosters.
    fn copy_mount(&mut self, original: &Craft, mut branch: usize) -> usize {
        let mut path = Vec::new();
        loop {
            path.push(branch);
            match original.locate(original.rings[branch].host) {
                Some(Center(i)) => {
                    self.stack.push(original.stack[i]);
                    break;
                }
                Some(Side(parent, _)) => branch = parent,
                _ => unreachable!("validated mount"),
            }
        }
        let mut first = 0;
        let mut parent_first = 0;
        for b in path.into_iter().rev() {
            let r = &original.rings[b];
            let host = if first == 0 {
                0
            } else {
                first + (r.host - parent_first)
            };
            first = self.logical_len();
            parent_first = original.first(b);
            self.rings.push(Ring {
                host,
                copies: 1,
                ..r.clone()
            });
        }
        first
    }

    // Links are addressed by physical copy, whereas the subtree map uses
    // logical indices. Transfer only links with both ends on this branch.
    fn copy_links(&mut self, source: &Self, map: &[Option<usize>]) -> Edit<()> {
        if source.struts.is_empty() && source.welds.is_empty() {
            return Ok(());
        }
        let from = source.layout();
        let to = self.layout();
        let mut slots = vec![Vec::new(); self.logical_len()];
        for (i, v) in to.iter().enumerate() {
            slots[v.index].push(i);
        }
        let mut seen = vec![0; map.len()];
        let physical: Vec<_> = from
            .iter()
            .map(|v| {
                let copy = seen[v.index];
                seen[v.index] += 1;
                map[v.index].and_then(|new| slots[new].get(copy)).copied()
            })
            .collect();
        let pair = |[a, b]: [usize; 2]| Some([physical[a]?, physical[b]?]);
        for s in &source.struts {
            if let Some(slots) = pair(s.slots) {
                let mut brace = *s;
                brace.slots = slots;
                self.struts.push(self.check_strut(brace, &to)?);
            }
        }
        self.struts.sort_unstable();
        self.welds.extend(
            source
                .welds
                .iter()
                .copied()
                .filter_map(pair)
                .map(|mut slots| {
                    slots.sort_unstable();
                    slots
                }),
        );
        self.welds.sort_unstable();
        self.refit_links();
        Ok(())
    }

    fn copy_attachment(&self, index: usize, single: bool) -> Edit<Floating> {
        let mut local = Self {
            stage_count: self.stage_count,
            ..Self::empty()
        };
        let location = self.locate(index).ok_or(MISSING)?;
        let span = self.cut_span(index, location, single);
        let root = match location {
            Center(_) => {
                local.root = index - span.start;
                local.stack.extend_from_slice(&self.stack[span]);
                local.root
            }
            Side(b, i) if i != self.rings[b].anchor => {
                let base = index - i;
                local.root = index - span.start;
                local
                    .stack
                    .extend_from_slice(&self.rings[b].stack[span.start - base..span.end - base]);
                local.root
            }
            Rail(b) | Side(b, _) => local.copy_mount(self, b) + (index - self.first(b)),
        };
        let mut detached = Floating {
            position: [0; 3],
            copies: self.copies(index),
            local,
            root,
        };
        let mut map = vec![None; self.logical_len()];
        for i in detached.first()..detached.local.logical_len() {
            map[index + i - root] = Some(i);
        }
        detached.local.copy_branches(self, &mut map);
        detached.local.copy_links(self, &map)?;
        Ok(detached)
    }

    /// Start a loose part in the same local frame as detached hardware.
    /// A radial-only part needs a hidden wall to define its outward axis.
    pub fn loose_part(&self, part: Part) -> Edit<(Self, usize)> {
        let mut local = Self::empty();
        local.stage_count = self.stage_count;
        let root = if part.axial() {
            local.stack.push(Piece::new(part));
            0
        } else {
            local.stack.push(Piece::new(Tank));
            local.attach(part, 0, 0, 0, 1)?
        };
        self.with_floating(Floating {
            position: [0; 3],
            copies: 1,
            root,
            local,
        })
    }

    /// Copy a parked group or every descendant of the selected attachment.
    /// The source stays in place.
    pub fn duplicated(&self, index: usize, position: [i32; 3]) -> Edit<(Self, usize)> {
        let group = match self.floating_slot(index) {
            Ok(slot) => self.floating[slot].clone(),
            Err(_) => self.copy_attachment(index, false)?,
        };
        self.with_floating(Floating { position, ..group })
    }

    fn with_floating(&self, group: Floating) -> Edit<(Self, usize)> {
        let mut next = self.clone();
        let id = FLOATING_BASE + next.floating.len();
        next.floating.push(group);
        next.validate()?;
        Ok((next, id))
    }

    /// Lift the same subtree that a duplicate would copy. Axial children
    /// run away from the root or the anchor on either side of a mount.
    pub fn lift_assembly(&self, index: usize) -> Edit<(Self, usize)> {
        self.parked(index, [0; 3], 0)
    }

    /// A new drop or reposition uses centimetres from the center of the
    /// turntable. Repositioning keeps the same group and pick index.
    pub fn parked(&self, index: usize, position: [i32; 3], turns: u8) -> Edit<(Self, usize)> {
        self.park_selection(index, position, turns, false)
    }

    /// Control requests a single stack member with its mounts. Check the
    /// surviving joint before making a detached copy of the chosen group.
    pub fn park_selection(
        &self,
        index: usize,
        position: [i32; 3],
        turns: u8,
        single: bool,
    ) -> Edit<(Self, usize)> {
        let (mut next, i) = if let Ok(slot) = self.floating_slot(index) {
            (self.clone(), slot)
        } else {
            let mut next = self.remove_selection(index, single)?;
            let f = self.copy_attachment(index, single)?;
            let i = next.floating.len();
            next.floating.push(f);
            (next, i)
        };
        let id = FLOATING_BASE + i;
        next.turn_floating(id, turns)?;
        next.position_floating(id, position)?;
        // The attached craft is unchanged or was validated by remove_selection.
        next.floating[i].validate()?;
        Ok((next, id))
    }

    pub fn position_floating(&mut self, index: usize, position: [i32; 3]) -> Edit<()> {
        let i = self.floating_slot(index)?;
        if position.iter().any(|v| v.unsigned_abs() > 100_000) {
            return Err(INVALID);
        }
        self.floating[i].position = position;
        Ok(())
    }

    /// Apply the normal socket and Ctrl rules to the root first, then graft
    /// its children in one edit. The receiving rail supplies its own symmetry.
    pub fn reattach(
        &self,
        index: usize,
        target: Placement,
        ctrl: bool,
        turns: u8,
    ) -> Edit<(Self, usize)> {
        self.floating_slot(index)?;
        self.placed_rotated(Source::Existing(index), target, ctrl, turns)
    }

    pub(super) fn reattach_draft(
        &self,
        index: usize,
        target: Placement,
        ctrl: bool,
        turns: u8,
    ) -> Edit<(Self, usize, Slots)> {
        let mut base = self.clone();
        let f = base.floating.remove(self.floating_slot(index)?);
        let first = f.first();
        let part = f.local.part(f.root).ok_or(INVALID)?;
        let connector = match target {
            Placement::Node { top, .. } => {
                self.floating_connector(index, top).ok_or("No stack node")?
            }
            _ => part,
        };
        let (mut next, id, _) =
            base.placement_draft(Source::New(connector), target, ctrl, turns)?;
        next.begin_geometry_edit();
        let mut local = f.local;
        // A stage may have been removed while the hardware was detached.
        for i in 0..local.logical_len() {
            if local.action_stage(i).is_some_and(|s| s >= next.stage_count) {
                local.set_action_stage(i, None);
            }
        }

        let destination = next.locate(id).ok_or(MISSING)?;
        let branch = local.ring_number(f.root).map(|n| &local.rings[n - 1]);
        let (stack, root) = match branch {
            Some(r) => (&r.stack, r.anchor),
            None => (&local.stack, f.root),
        };
        let selected = if let Rail(b) = destination {
            let source = branch.ok_or(INVALID)?;
            let ring = &mut next.rings[b];
            ring.rail_pose = source.rail_pose;
            ring.rail_stage = source.rail_stage;
            ring.rail_config = source.rail_config;
            if matches!(target, Placement::UnderRing(_)) {
                if !stack.is_empty() {
                    return Err("Use an empty rail");
                }
            } else {
                ring.stack.clone_from(stack);
                ring.anchor = root;
            }
            id
        } else {
            // Replace the provisional root with the complete branch. Its local
            // index selects the clicked piece even when children extend above it.
            let extra = stack.len() - 1;
            next.shift_hosts(id + 1, extra);
            let mut stack = stack.clone();
            if let Placement::Node { top, .. } = target {
                // The old translation belongs to the previous socket. Seat only
                // the mating end, keeping its rotation and all internal poses.
                let end = if top { stack.len() - 1 } else { 0 };
                stack[end].pose.offset = [0; 3];
            }
            if matches!(target, Placement::First | Placement::Node { .. }) {
                let piece = &mut stack[root];
                piece.turn = (piece.turn + turns % 24) % 24;
            }
            match destination {
                Center(i) => {
                    next.stack.splice(i..=i, stack);
                    if matches!(target, Placement::First) {
                        next.root = i + root;
                    } else if next.root > i {
                        next.root += extra;
                    }
                }
                Side(b, i) => {
                    let r = &mut next.rings[b];
                    r.stack.splice(i..=i, stack);
                    if r.anchor == i {
                        r.anchor += root;
                    } else if r.anchor > i {
                        r.anchor += extra;
                    }
                }
                Rail(_) => unreachable!(),
            }
            id + root
        };
        let mut map = vec![None; local.logical_len()];
        for j in 0..stack.len() + usize::from(part.rail()) {
            map[first + j] = Some(id + j);
        }
        next.copy_branches(&local, &mut map);
        next.validate_attachments()?;
        next.finish_geometry_edit();
        next.copy_links(&local, &map)?;
        let held = map.into_iter().flatten().collect();
        Ok((next, selected, held))
    }

    pub(super) fn validate_floating(&self) -> Edit<()> {
        for f in &self.floating {
            f.validate()?;
        }
        Ok(())
    }

    pub(super) fn encode_floating(&self) -> String {
        let mut text = String::new();
        for f in &self.floating {
            if !text.is_empty() {
                text.push('\n');
            }
            let [x, y, z] = f.position;
            write!(
                text,
                "{x},{y},{z},{},{},{}",
                f.copies,
                f.root,
                f.local.encode_attached()
            )
            .unwrap();
        }
        text
    }

    pub(super) fn decode_floating(&mut self, text: &str) -> Edit<()> {
        for line in text.lines() {
            let mut fields = line.splitn(6, ',');
            let mut field = || fields.next().ok_or(INVALID);
            let f = Floating {
                position: [
                    field()?.parse().map_err(|_| INVALID)?,
                    field()?.parse().map_err(|_| INVALID)?,
                    field()?.parse().map_err(|_| INVALID)?,
                ],
                copies: field()?.parse().map_err(|_| INVALID)?,
                root: field()?.parse().map_err(|_| INVALID)?,
                local: Craft::decode_attached(field()?)?,
            };
            f.validate()?;
            self.floating.push(f);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Placement::{Node, Surface};
    use Source::Existing;

    fn nested() -> Craft {
        let mut c = Craft::empty();
        c.insert(Core, 0).unwrap();
        let tank = c.attach(Tank, 0, 0, 0, 2).unwrap();
        let rail = c.attach(Radial, tank, 15, 0, 2).unwrap();
        let booster = c.mount(Booster, rail).unwrap();
        let outer = c.attach(Radial, booster, 0, 100, 2).unwrap();
        let tip = c.mount(Booster, outer).unwrap();
        let mut config = c.config(tip).unwrap();
        config.fuel = 45;
        c.set_config(tip, config).unwrap();
        c.insert_stage(1).unwrap().assign_stage(outer, 1).unwrap()
    }

    #[test]
    fn lifted_nodes_use_the_whole_column_and_turn_with_the_preview() {
        let c = Craft::decode("KSP7 0 BaBaBa").unwrap();
        let (c, id) = c.lift_assembly(1).unwrap();
        for tilt in [[0; 3], [0, 0, 90]] {
            let ends = c.floating_ends(id, tilt).unwrap();
            let d = std::array::from_fn::<_, 3, _>(|i| ends[1][i] - ends[0][i]);
            let h = 2. * Part::Tank.spec().height;
            assert!((d[0].hypot(d[1]) - h).abs() < 1e-5, "{d:?}");
            assert!(d[usize::from(tilt[2] != 0)].abs() < 1e-5);
        }
        let c = Craft::decode("KSP7 0 BaBaDa").unwrap();
        let (c, id) = c.lift_assembly(1).unwrap();
        let held = Source::Existing(id);
        assert!(!c.can_node(held, 0, true, false)); // nozzle cannot support a tank
        assert!(c.can_node(held, 0, false, false));
    }

    #[test]
    fn copied_column_seats_only_the_selected_end_and_keeps_the_middle_selected() {
        let mut source = Craft::decode("KSP16 0 1 BaBaBa").unwrap();
        for i in 0..3 {
            let pose = Pose {
                offset: [5 + i as i16, 0, 3],
                rotation: [0, 15, 0],
            };
            source.set_pose(i, pose).unwrap();
        }
        let (copy, id) = source.duplicated(source.root(), [0; 3]).unwrap();
        for top in [true, false] {
            let mut host = Craft::decode("KSP7 0 Ba").unwrap();
            host.set_pose(
                0,
                Pose {
                    offset: [21, 0, 15],
                    rotation: [11, 0, 7],
                },
            )
            .unwrap();
            host.floating = copy.floating.clone();
            let target = Node { index: 0, top };
            let (next, selected, held) = host
                .preview_group(Existing(id), target, false, 0, [0; 3])
                .unwrap();
            let start = usize::from(!top);
            assert_eq!(selected, start + 1);
            let end = if top { 2 } else { 0 };
            for i in 0..3 {
                let mut expected = source.pose(i).unwrap();
                if i == end {
                    expected.offset = [0; 3];
                }
                assert_eq!(next.pose(start + i), Some(expected));
                assert!(held.contains(start + i));
            }
            let parts = next.layout();
            let bottom = parts[end].point([0., -parts[end].height(), 0.]);
            let above = parts[end + 1].point([0.; 3]);
            assert!(
                bottom
                    .into_iter()
                    .zip(above)
                    .all(|(a, b)| (a - b).abs() < 1e-5)
            );
            assert_eq!(host.reattach(id, target, false, 0), Ok((next, selected)));
        }
    }

    #[test]
    fn pickup_preserves_internal_braces_on_park_restore_and_attachment() {
        use crate::flight::Vec3;
        let mut c = Craft::empty();
        for i in 0..3 {
            c.insert(Tank, i).unwrap();
        }
        let points = [0.85, 2.55, 4.25].map(|y| Vec3::new(0.625, -y, 0.));
        c = c.with_strut([1, 2], [points[1], points[2]]).unwrap();
        let linked = c.with_strut([0, 1], [points[0], points[1]]).unwrap();
        let (draft, id) = linked.lift_assembly(1).unwrap();
        let parked = Craft::decode(&draft.encode()).unwrap();
        assert!(parked.struts().is_empty());
        assert_eq!(
            parked
                .floating_struts(&parked.floating_instances(0.))
                .count(),
            1
        );
        let (restored, _) = parked
            .reattach(
                id,
                Node {
                    index: 0,
                    top: false,
                },
                false,
                0,
            )
            .unwrap();
        assert_eq!(restored, c);
    }

    #[test]
    fn lift_branches_away_from_both_roots_and_extract_a_single_piece() {
        let mut c = Craft::empty();
        for slot in [0, 0, 0, 3, 4] {
            c.insert(Tank, slot).unwrap();
        }
        let side = c.attach(Tank, 2, 90, 0, 2).unwrap();
        let lower = |index| Node { index, top: false };
        let (c, j) = c.placed(Source::New(Tank), lower(side), false).unwrap();
        let (c, _) = c.placed(Source::New(Tank), lower(j), false).unwrap();
        for (i, count, target) in [
            (
                1,
                2,
                Node {
                    index: 0,
                    top: true,
                },
            ),
            (3, 2, lower(2)),
            (j, 4, lower(side)),
        ] {
            let (lift, id) = c.lift_assembly(i).unwrap();
            assert_eq!(lift.floating_count(), count);
            assert_eq!(lift.count() + count, c.count());
            assert_eq!(lift.discard_floating(id), c.remove_selection(i, false));
            let loaded = Craft::decode(&lift.encode()).unwrap();
            assert_eq!(loaded.reattach(id, target, false, 0).unwrap().0, c);
        }
        let (single, _) = c.park_selection(1, [0; 3], 0, true).unwrap();
        assert_eq!(single.floating_count(), 1);
        let (whole, id) = c.lift_assembly(c.root()).unwrap();
        assert!(whole.is_empty());
        assert_eq!(whole.reattach(id, Placement::First, false, 0).unwrap().0, c);
    }

    #[test]
    fn mirrored_side_cut_above_and_below_the_anchor_keeps_the_other_end() {
        let c = Craft::decode("KSP8 0 Fa 0,90,0,m2,0,2,AaBaBaBaDa").unwrap();
        for (index, host, top) in [(2, 1, true), (4, 3, false)] {
            let (parked, id) = c.parked(index, [0; 3], 0).unwrap();
            assert_eq!(parked.floating_count(), 4);
            assert_eq!(
                parked.discard_floating(id),
                c.remove_selection(index, false)
            );
            let target = Node { index: host, top };
            assert_eq!(parked.reattach(id, target, false, 0).unwrap().0, c);
            let single = c.remove_selection(index, true).unwrap();
            assert_eq!(single.count(), c.count() - 2);
            assert!(single.mirror_group(1));
        }
    }

    #[test]
    fn park_and_restore_at_every_level_including_a_booster_wall() {
        let c = nested();
        let wall = |host, degrees, offset| Surface {
            host,
            degrees,
            offset,
            copies: 2,
        };
        for (i, target) in [
            Placement::First,
            wall(0, 0, 0),
            wall(1, 15, 0),
            Placement::Rail(2),
            wall(3, 0, 100),
            Placement::Rail(4),
        ]
        .into_iter()
        .enumerate()
        {
            let (p, id) = c.parked(i, [0; 3], 0).unwrap();
            assert_eq!(p.count() + p.floating_count(), c.count());
            assert_eq!(
                p.floating_instances(0.).len(),
                if i == 0 { c.count() } else { 6 - i }
            );
            let p = Craft::decode(&p.encode()).unwrap();
            assert_eq!(p.reattach(id, target, false, 0).unwrap(), (c.clone(), i));
        }
    }

    #[test]
    fn parked_axial_root_keeps_both_sides_and_can_start_a_stack() {
        let craft = Craft::decode("KSP16 0 1 AaBaDa").unwrap();
        let (copied, id) = craft.duplicated(craft.root(), [0; 3]).unwrap();
        assert_eq!(copied.floating_count(), 3);
        assert_eq!(copied.floating_instances(0.)[0].part, Tank);
        let loaded = Craft::decode(&copied.encode()).unwrap();
        assert_eq!(loaded, copied);

        let mut detached = Craft::empty();
        detached.floating = loaded.floating;
        assert_eq!(
            detached.reattach(id, Placement::First, false, 0),
            Ok((craft, 1))
        );
    }

    #[test]
    fn detaching_an_upper_column_keeps_the_original_axial_root() {
        let mut craft = Craft::empty();
        for part in [Tank, Engine, Split, Core, Main] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        craft.root = 4;
        assert!(craft.removed(2).is_err());
        assert!(craft.park_selection(2, [0; 3], 0, true).is_err());
        let (parked, id) = craft.parked(2, [0; 3], 0).unwrap();
        assert_eq!(parked.root(), 1);
        assert_eq!(parked.part(parked.root()), Some(Main));
        assert_eq!(parked.floating[0].local.root(), 2);
        let loaded = Craft::decode(&parked.encode()).unwrap();
        let socket = Node {
            index: 0,
            top: true,
        };
        assert_eq!(loaded.reattach(id, socket, false, 0), Ok((craft, 2)));
    }

    #[test]
    fn parked_wings_keep_their_edited_chord_and_center() {
        let craft = Craft::decode("KSP10 0 Fa 0,90,0,2,0,0,wa[i:377:173:0:-31:true]").unwrap();
        let (parked, id) = craft.parked(1, [0, 345, 0], 0).unwrap();
        let design = parked.encode();
        assert!(design.starts_with("KSP10 "));
        let loaded = Craft::decode(&design).unwrap();
        assert_eq!(loaded, parked);
        let wing = loaded.floating_instances(0.)[0];
        assert!((wing.center()[1] - 3.45).abs() < 1e-5);
        let wall = Surface {
            host: 0,
            degrees: 90,
            offset: 0,
            copies: 2,
        };
        assert_eq!(loaded.reattach(id, wall, false, 0).unwrap(), (craft, 1));
    }

    #[test]
    fn a_full_chain_parked_one_piece_at_a_time_round_trips() {
        let mut c = Craft::empty();
        c.insert(Core, 0).unwrap();
        let mut host = 0;
        const DEPTH: usize = 70;
        for _ in 1..DEPTH {
            host = c.attach(Booster, host, 0, 0, 1).unwrap();
        }
        // Each detached tip carries a hidden copy of its original host path.
        for i in (1..DEPTH).rev() {
            c = c.parked(i, [0; 3], 0).unwrap().0;
        }
        assert_eq!(c.floating_count(), DEPTH - 1);
        let save = c.encode();
        assert!(save.len() <= Craft::MAX_SAVE_BYTES);
        assert_eq!(Craft::decode(&save), Ok(c));
    }

    #[test]
    fn duplicate_inherits_new_symmetry_at_each_level() {
        let c = nested();
        let (p, id) = c.duplicated(1, [0; 3]).unwrap();
        assert_eq!(p.floating_count(), 10);
        assert_eq!(p.discard_floating(id).unwrap(), c);
        let wall = Surface {
            host: 0,
            degrees: 90,
            offset: 0,
            copies: 1,
        };
        let (copy, tank) = p.reattach(id, wall, false, 0).unwrap();
        assert_eq!(copy.count(), c.count() + 5);
        assert_eq!(copy.rings[4].host, tank);
        assert_eq!(copy.rings[5].host, tank + 2);
        assert_eq!(copy.config(tank + 4), c.config(5));
        assert_eq!(copy.action_stage(tank + 3), c.action_stage(4));
        assert_eq!(Craft::decode(&copy.encode()), Ok(copy));
    }

    #[test]
    fn duplicate_follows_side_nodes_away_from_the_mount_in_both_directions() {
        let c = Craft::decode("KSP7 0 Fa 0,0,0,2,0,2,AaBaBaBaDa")
            .unwrap()
            .insert_stage(0)
            .unwrap();
        let mut built = c.clone();
        let tank = built.attach(Tank, 0, 90, 0, 1).unwrap();
        for (source, target, top, head, tip) in [
            (2, tank, true, tank + 1, Capsule),
            (4, tank + 2, false, tank + 3, Engine),
        ] {
            let (copy, id) = built.duplicated(source, [0; 3]).unwrap();
            assert_eq!(copy.floating_count(), 4);
            let parts = copy.floating_instances(0.);
            assert_eq!(parts.len(), 2);
            assert_eq!(parts[0].part, Tank);
            assert_eq!(parts[1].part, tip);
            assert_eq!(copy.discard_floating(id).unwrap(), built);
            let loaded = Craft::decode(&copy.encode()).unwrap();
            let (next, selected) = loaded
                .reattach(id, Node { index: target, top }, false, 0)
                .unwrap();
            assert_eq!(selected, head);
            assert_eq!(next.part(selected), Some(Tank));
            built = next;
        }
        assert_eq!(built.rings[1].stack, c.rings[0].stack);
        assert_eq!(built.rings[1].anchor, 2);
        assert_eq!(built.count(), c.count() + 5);
    }

    #[test]
    fn duplicate_carries_the_lower_stack_and_rebases_its_mounts() {
        let mut c = Craft::default().insert_stage(0).unwrap();
        c.rotate(6, false).unwrap();
        c.set_pose(
            7,
            Pose {
                offset: [10, 2, -3],
                ..Pose::default()
            },
        )
        .unwrap();
        // The separator alone could be removed. Copying it still includes
        // the adapter, core, engine, both rails, boosters and all six fins.
        assert!(c.removed(4).is_ok());
        let (p, id) = c.duplicated(4, [300, 980, -75]).unwrap();
        assert_eq!(p.part(id), Some(Split));
        assert_eq!(p.floating_count(), 14);
        assert_eq!(p.floating_instances(0.).len(), 14);
        assert_eq!(p.check().mass, c.check().mass);
        assert_eq!(p.stage_rows(), c.stage_rows());
        assert_eq!(p.discard_floating(id).unwrap(), c);
        let p = Craft::decode(&p.encode()).unwrap();
        let dock = Node {
            index: 7,
            top: false,
        };
        let (built, first) = p.placed(Existing(id), dock, false).unwrap();
        assert_eq!(first, 8);
        assert_eq!(&built.stack[first..], &c.stack[4..]);
        // Each set of booster fins follows its own rebased side mount.
        let mut expected = c.rings.clone();
        expected[2].host = built.first(0) + 1;
        assert_eq!(built.rings[..3], expected);
        expected[0].host = first + 2;
        expected[1].host = first + 2;
        expected[2].host = built.first(3) + 1;
        assert_eq!(built.rings[3..], expected);
        assert_eq!(built.count(), c.count() + 14);
        assert_eq!(built.floating_count(), 0);
    }

    #[test]
    fn parked_and_blocked_rails_show_only_empty_sockets() {
        let mut craft = Craft::empty();
        craft.insert(Core, 0).unwrap();
        let rail = craft.attach(Radial, 0, 0, 0, 1).unwrap();
        for open in [true, false] {
            if !open {
                craft.mount(Booster, rail).unwrap();
            }
            let (copy, id) = craft.duplicated(rail, [0; 3]).unwrap();
            let parked = copy.floating_instances(0.);
            assert_eq!(parked[0].part, Radial);
            assert_eq!(parked[0].exposed, open);
            let wall = Surface {
                host: 0,
                degrees: 0,
                offset: 0,
                copies: 1,
            };
            let Err(PlacementError::Overlap(ghost)) =
                copy.preview_placement(Existing(id), wall, false, 0, [0; 3])
            else {
                panic!("duplicated rail must overlap the original");
            };
            assert_eq!(ghost[0].part, Radial);
            assert_eq!(ghost[0].exposed, open);
        }
    }

    #[test]
    fn copied_rails_and_their_parked_duplicates_are_independent() {
        let mut c = Craft::empty();
        c.insert(Core, 0).unwrap();
        let rail = c.attach(Radial, 0, 0, 0, 2).unwrap();
        let payload = c.mount(Booster, rail).unwrap();
        let c = c.insert_stage(0).unwrap();
        let (side, boosters) = c.duplicated(payload, [0, 500, 400]).unwrap();
        assert_eq!(side.part(boosters), Some(Booster));
        assert_eq!(side.floating_count(), 2);
        let (p, a) = c.duplicated(rail, [500, 500, 0]).unwrap();
        let (mut p, b) = p.duplicated(a, [-500, 500, 0]).unwrap();
        assert_ne!(a, b);
        assert_eq!(p.floating_count(), 8);
        assert_eq!(p.copies(b), 2);
        p.rotate(a, false).unwrap();
        assert_eq!(p.degrees(a), 15);
        assert_eq!(p.degrees(b), 0);
        assert_eq!(p.degrees(rail), 0);
        let p = Craft::decode(&p.encode()).unwrap();
        let groups = p.floating_instances(0.);
        assert!((groups[0].center()[0] - 5.).abs() < 1e-5);
        assert!((groups[2].center()[0] + 5.).abs() < 1e-5);
        let wall = Surface {
            host: 0,
            degrees: 90,
            offset: 0,
            copies: 2,
        };
        let (built, second) = p.placed(Existing(b), wall, false).unwrap();
        assert_eq!(built.part(second), Some(Radial));
        assert_eq!(built.part(second + 1), Some(Booster));
        assert_eq!(built.action_stage(second), c.action_stage(rail));
        assert_eq!(built.action_stage(second + 1), c.action_stage(payload));
        assert_eq!(built.floating_count(), 4);
        assert_eq!(built.degrees(a), 15);
    }

    #[test]
    fn duplicate_and_park_large_stacks_without_aliasing_live_parts() {
        let c = Craft::decode(&format!("KSP7 0 {}", "Ba".repeat(260))).unwrap();
        assert!(c.duplicated(usize::MAX, [0; 3]).is_err());
        assert!(c.duplicated(0, [i32::MIN; 3]).is_err());
        let (p, id) = c.duplicated(0, [500, 500, 500]).unwrap();
        assert_eq!(p.count() + p.floating_count(), 520);
        let (p, second) = p.duplicated(id, [0; 3]).unwrap();
        assert_eq!(p.floating_count(), 520);
        assert_eq!(Craft::decode(&p.encode()), Ok(p.clone()));
        let target = Node {
            index: 259,
            top: false,
        };
        let (attached, root) = p.reattach(second, target, false, 0).unwrap();
        assert_eq!(root, 260);
        assert_eq!(attached.count(), 520);
        assert!(attached.is_floating(id));
        assert_eq!(attached.floating_count(), 260);
    }

    #[test]
    fn center_mount_moves_with_children_and_does_not_fly_while_parked() {
        let c = Craft::default();
        let (parked, i) = c.park_selection(6, [720, 430, -90], 0, true).unwrap();
        assert_eq!(parked.part(i), Some(Core));
        assert_eq!(parked.count() + parked.floating_count(), c.count());
        assert_eq!(parked.floating_count(), 11);
        let report = parked.check();
        let attached = [Capsule, Tank, Gear, Engine, Split, Adapter, Main];
        let wet = attached
            .iter()
            .map(|p| p.spec().dry + p.spec().fuel)
            .sum::<f64>();
        assert_eq!(report.mass, wet);
        assert!(report.instances().iter().all(|v| !v.floating));
        let group = parked.floating_instances(0.);
        assert_eq!(group.len(), 11);
        assert!(group.iter().all(|v| v.index == i && v.floating));
        assert!((group[0].center()[1] - 4.30).abs() < 1e-5);
        let (parked, j) = parked.parked(i, [375, 983, 150], 0).unwrap();
        assert_eq!(i, j);
        assert_eq!(Craft::decode(&parked.encode()), Ok(parked.clone()));
        let seam = Node {
            index: 6,
            top: true,
        };
        assert!(parked.placed(Existing(i), seam, false).is_err());
        assert_eq!(parked.placed(Existing(i), seam, true).unwrap().0, c);
    }

    #[test]
    fn rail_payload_and_its_parent_each_keep_their_children() {
        let mut c = Craft::empty();
        c.insert(Core, 0).unwrap();
        let rail = c.attach(Radial, 0, 90, 0, 2).unwrap();
        let tank = c.mount(Tank, rail).unwrap();
        let (c, _) = c
            .placed(
                Source::New(Engine),
                Node {
                    index: tank,
                    top: false,
                },
                false,
            )
            .unwrap();
        let (mut c, _) = c
            .placed(
                Source::New(Capsule),
                Node {
                    index: tank,
                    top: true,
                },
                false,
            )
            .unwrap();
        let tank = tank + 1;
        let pose = Pose {
            offset: [11, -4, 5],
            rotation: [0, 0, -17],
        };
        c.set_pose(tank, pose).unwrap();
        let c = c.insert_stage(0).unwrap();
        let (p, i) = c.parked(tank, [450, 820, 260], 0).unwrap();
        assert!(p.open_rail(rail));
        assert_eq!(p.part(i), Some(Tank));
        assert_eq!(p.copies(i), 2);
        assert_eq!(p.pose(i), Some(pose));
        assert_eq!(p.floating_count(), 6);
        let group = p.floating_instances(2.);
        assert_eq!(group[0].part, Tank);
        assert_eq!(group.len(), 3);
        let (back, j) = p.placed(Existing(i), Placement::Rail(rail), false).unwrap();
        assert_eq!(back, c);
        assert_eq!(j, tank);
        let (p, i) = c.parked(rail, [190, 535, -465], 0).unwrap();
        assert_eq!(p.count(), 1);
        assert_eq!(p.floating_count(), 8);
        let wall = Surface {
            host: 0,
            degrees: 90,
            offset: 0,
            copies: 2,
        };
        let loaded = Craft::decode(&p.encode()).unwrap();
        assert_eq!(loaded, p);
        assert_eq!(loaded.placed(Existing(i), wall, false).unwrap().0, c);
        assert_eq!(p.removed(i).unwrap(), c.removed(rail).unwrap());
    }

    #[test]
    fn opening_an_incompatible_joint_keeps_the_lower_stage_intact() {
        let mut c = Craft::empty();
        for p in [Tank, Engine, Split, Core, Main] {
            c.insert(p, c.stack_len()).unwrap();
        }
        assert!(c.removed(2).is_err());
        assert!(c.park_selection(2, [0; 3], 0, true).is_err());
        let (p, i) = c.parked(2, [350, 590, 80], 0).unwrap();
        assert_eq!(p.count(), 2);
        assert_eq!(p.floating_count(), 3);
        let dock = Node {
            index: 1,
            top: false,
        };
        assert_eq!(p.placed(Existing(i), dock, false).unwrap().0, c);
    }

    #[test]
    fn splice_refuses_a_new_booster_overlap_even_when_the_sockets_fit() {
        // Removing the middle tank brings two 5 m boosters from 6 m to 4.3 m apart.
        let c = Craft::decode("KSP7 0 FaBaFa 0,0,0,1,0,0,Ga 2,0,0,1,0,0,Ga").unwrap();
        assert_eq!(c.remove_selection(1, true), Err("Parts overlap"));
        assert_eq!(c.park_selection(1, [0; 3], 0, true), Err("Parts overlap"));
        let (draft, _) = c.lift_assembly(1).unwrap();
        assert_eq!((draft.count(), draft.floating_count()), (2, 3));
    }

    #[test]
    fn single_member_splice_carries_staged_radial_hardware_and_its_struts() {
        let mut c = Craft::decode("KSP16 0 0 BaBaBaDa").unwrap();
        let rail = c.attach(Radial, 1, 90, 0, 2).unwrap();
        let booster = c.mount(Booster, rail).unwrap();
        let outer = c.attach(Radial, booster, 0, 100, 2).unwrap();
        let tip = c.mount(Booster, outer).unwrap();
        let mut config = c.config(tip).unwrap();
        config.fuel = 45;
        c.set_config(tip, config).unwrap();
        let layout = c.layout();
        for (i, part) in layout.iter().enumerate().filter(|(_, v)| v.index == tip) {
            let points = [layout[1], *part].map(|v| v.anchor_point([0; 3]));
            c = c.with_strut([1, i], points).unwrap();
        }
        let c = c.insert_stage(0).unwrap().assign_stage(outer, 0).unwrap();
        let (parked, id) = c.park_selection(1, [0; 3], 0, true).unwrap();
        assert_eq!(parked.discard_floating(id), c.removed(1));
        assert_eq!(parked.floating_count(), 9);
        assert_eq!(parked.stack_len(), 3);
        assert_eq!(parked.design_links(), (0, 2));
        let loaded = Craft::decode(&parked.encode()).unwrap();
        let joint = Node {
            index: 0,
            top: false,
        };
        let (restored, selected) = loaded.reattach(id, joint, true, 0).unwrap();
        assert_eq!(selected, 1);
        assert_eq!(restored, c);
        assert_eq!(restored.stage_rows(), c.stage_rows());
    }

    #[test]
    fn parked_engine_follows_row_edits_through_save_and_reattachment() {
        let c = Craft::default().insert_stage(3).unwrap();
        let (p, id) = c.parked(7, [430, 760, 20], 0).unwrap();
        let restore = |parked: Craft| {
            let loaded = Craft::decode(&parked.encode()).unwrap();
            let socket = Node {
                index: 6,
                top: false,
            };
            loaded.placed(Existing(id), socket, false).unwrap().0
        };
        // Main must stay with the boosters when the separation row moves.
        for (parked, attached) in [
            (p.insert_stage(0), c.insert_stage(0)),
            (p.remove_stage(1), c.remove_stage(1)),
            (p.swap_stages(1, 2), c.swap_stages(1, 2)),
            (p.assign_stage(3, 2), c.assign_stage(3, 2)),
        ] {
            assert_eq!(restore(parked.unwrap()), attached.unwrap());
        }
        assert_eq!(restore(p.auto_staging()), c.auto_staging());
        let reset = p.swap_stages(1, 2).unwrap().auto_staging();
        assert_eq!(
            restore(reset.insert_stage(3).unwrap()).stage_rows(),
            c.stage_rows()
        );
    }

    #[test]
    fn detached_records_require_a_valid_root_even_with_large_symmetry_groups() {
        for line in [
            "1,2,3,1,0,KSP7 0 -",
            "1,2,3,1,9,KSP7 0 Fa",
            "1,2,3,5,0,KSP7 0 Ba",
            "1,2,3,1,18446744073709551615,KSP7 0 Fa",
        ] {
            assert!(Craft::decode(&format!("KSP7 0 -\n{line}")).is_err());
        }
        let design = format!("KSP7 0 Aa{}", "\n1,2,3,8,0,KSP7 0 Ba".repeat(8));
        let craft = Craft::decode(&design).unwrap();
        assert_eq!(craft.count() + craft.floating_count(), 65);
        assert_eq!(craft.encode(), design);
    }
}

#[cfg(test)]
mod single_piece_layout_tests {
    use super::*;

    #[test]
    fn direct_loose_stock_piece_matches_full_local_layout_bits() {
        for &part in parts().iter().filter(|p| {
            let s = p.spec();
            s.model.is_empty()
                && s.ejection_energy == 0.
                && s.beam_energy == 0.
                && s.burst_energy == 0.
        }) {
            let mut local = Craft::empty();
            local.stack.push(Piece::new(part));
            for (turn, pose, position, axial) in [
                (0, Pose::default(), [0, 0, 0], 0.),
                (
                    5,
                    Pose {
                        offset: [25, -50, 75],
                        rotation: [12, -23, 45],
                    },
                    [725, -410, 109],
                    31.125,
                ),
                (
                    23,
                    Pose {
                        offset: [-19, 0, 12],
                        rotation: [-180, 0, 179],
                    },
                    [-1000, 20, 0],
                    -0.,
                ),
            ] {
                local.stack[0].turn = turn;
                local.stack[0].pose = pose;
                let f = Floating {
                    position,
                    copies: 1,
                    root: 0,
                    local: local.clone(),
                };
                // The former full local-layout path, including its exact
                // floating-point operations and physical/logical ID.
                let layout = f.local.layout();
                assert_eq!(layout.len(), 1);
                let origin = layout[0];
                let [x, y, z] = position.map(|v| v as f32 * 0.01);
                let center = origin.depth + origin.height() * 0.5;
                let mut expected = origin;
                expected.index = FLOATING_BASE + 7;
                expected.floating = true;
                expected.x += x - origin.x;
                expected.z += z - origin.z;
                expected.depth += axial - y - center;
                let mut actual = Vec::new();
                f.instances(FLOATING_BASE + 7, axial, &mut actual);
                assert_eq!(actual.len(), 1);
                assert!(
                    actual[0].same_assembly_geometry(expected),
                    "{}: {actual:?} vs {expected:?}",
                    part.spec().label
                );
            }
        }
    }
}
