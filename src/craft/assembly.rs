//! Resolve an edit against the current design. Only a complete, validated
//! design can replace it, whether the edit came from a click or a shortcut.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    New(Part),
    Existing(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    First,
    Node {
        index: usize,
        top: bool,
    },
    Surface {
        host: usize,
        degrees: u16,
        offset: i16,
        copies: u8,
    },
    Mirror {
        host: usize,
        degrees: u16,
        offset: i16,
    },
    Rail(usize),
    /// Fit radial decouplers between an existing ring and its host.
    UnderRing(usize),
}

/// An obstructed placement exposes only the proposed hardware for drawing.
/// It cannot become a launchable craft or an entry in the undo history.
#[derive(Debug)]
pub enum PlacementError {
    Invalid(&'static str),
    Overlap(Vec<Instance>),
}
impl From<&'static str> for PlacementError {
    fn from(message: &'static str) -> Self {
        Self::Invalid(message)
    }
}

#[derive(Clone, Copy)]
pub(super) enum Location {
    Center(usize),
    Rail(usize),
    Side(usize, usize),
}
use Location::*;
type Edit<T> = Result<T, &'static str>;

fn joint(above: Part, below: Part) -> bool {
    // An engine may be shrouded against a structural ring. Its nozzle
    // cannot itself serve as an inline attachment.
    above.axial()
        && below.axial()
        && !below.docking_port()
        && !matches!(below.spec().profile, Profile::Nose { socket: false })
        && (!below.pod() || above.chute() || above.docking_port())
        && (!(above.motor() || above.booster())
            || matches!(
                below.spec().profile,
                Profile::Separator | Profile::Adapter { .. }
            )
            || below == Part::Fairing)
}
fn compatible(stack: &[Piece], slot: usize, part: Part) -> bool {
    part.axial()
        && slot <= stack.len()
        && (slot == 0 || joint(stack[slot - 1].part, part))
        && (slot == stack.len() || joint(part, stack[slot].part))
}

impl Craft {
    pub(super) fn locate(&self, index: usize) -> Option<Location> {
        if index < self.stack.len() {
            return Some(Center(index));
        }
        let mut offset = index - self.stack.len();
        for (b, r) in self.rings.iter().enumerate() {
            if offset < r.len() {
                return Some(if r.rail.is_some() && offset == 0 {
                    Rail(b)
                } else {
                    Side(b, offset - usize::from(r.rail.is_some()))
                });
            }
            offset -= r.len();
        }
        None
    }
    pub(super) fn first(&self, b: usize) -> usize {
        self.stack.len() + self.rings[..b].iter().map(Ring::len).sum::<usize>()
    }

    pub(super) fn shift_hosts(&mut self, at: usize, by: usize) {
        for r in &mut self.rings {
            if r.host >= at {
                r.host += by;
            }
        }
    }

    // Each ring follows its parent in the serialized design, so a change
    // of symmetry at any depth propagates in a single forward pass.
    pub(super) fn inherit_copies(&mut self) {
        for b in 0..self.rings.len() {
            if let Some(Side(parent, _)) = self.locate(self.rings[b].host) {
                self.rings[b].copies = self.rings[parent].copies;
                self.rings[b].mirror = self.rings[parent].mirror;
            }
        }
    }

    // Run before erasing a logical interval. Remove all its descendant
    // mounts and compact surviving references across the resulting holes.
    pub(super) fn trim_radial(&mut self, removed: std::ops::Range<usize>) {
        let mut gone = vec![false; self.logical_len()];
        gone[removed].fill(true);
        let mut first = self.stack.len();
        self.rings.retain_mut(|r| {
            let start = first;
            first += r.len();
            if gone[r.host] {
                gone[start..first].fill(true);
                return false;
            }
            r.host -= gone[..r.host].iter().filter(|&&v| v).count();
            true
        });
    }

    pub fn part(&self, index: usize) -> Option<Part> {
        if self.is_floating(index) {
            return self.floating_part(index);
        }
        Some(match self.locate(index)? {
            Center(i) => self.stack[i].part,
            Rail(b) => self.rings[b].rail?,
            Side(b, i) => self.rings[b].stack[i].part,
        })
    }
    pub fn copies(&self, index: usize) -> u8 {
        if self.is_floating(index) {
            return self.floating_copies(index);
        }
        match self.locate(index) {
            Some(Rail(b) | Side(b, _)) => self.rings[b].copies,
            _ => 1,
        }
    }
    pub fn mirror_group(&self, index: usize) -> bool {
        if self.is_floating(index) {
            return self.floating_mirror(index);
        }
        matches!(self.locate(index),Some(Rail(b) | Side(b, _)) if self.rings[b].mirror)
    }
    pub fn degrees(&self, index: usize) -> u16 {
        if self.is_floating(index) {
            return self.floating_degrees(index);
        }
        match self.locate(index) {
            Some(Center(i)) => u16::from(self.stack[i].turn) * 15,
            Some(Side(b, i)) if i != self.rings[b].anchor => {
                u16::from(self.rings[b].stack[i].turn) * 15
            }
            Some(Rail(b) | Side(b, _)) => self.rings[b].degrees,
            _ => 0,
        }
    }
    pub fn open_rail(&self, index: usize) -> bool {
        matches!(self.locate(index),Some(Rail(b)) if self.rings[b].stack.is_empty())
    }
    pub fn direct_mount(&self, index: usize) -> bool {
        matches!(self.locate(index), Some(Side(b,i)) if self.rings[b].rail.is_none() && self.rings[b].anchor==i)
    }
    pub fn held_part(&self, src: Source) -> Option<Part> {
        match src {
            Source::New(part) => Some(part),
            Source::Existing(i) => self.part(i),
        }
    }
    pub fn is_mount(&self, index: usize) -> bool {
        if self.is_floating(index) {
            return self.floating_mount(index);
        }
        match self.locate(index) {
            Some(Rail(_)) => true,
            Some(Side(b, i)) => self.rings[b].anchor == i,
            _ => false,
        }
    }
    pub fn can_surface(&self, source: Source) -> bool {
        match source {
            Source::New(p) => p.surface(),
            Source::Existing(i) if self.is_floating(i) => self.part(i).is_some_and(Part::surface),
            Source::Existing(i) => self.is_mount(i),
        }
    }

    pub(super) fn validate(&self) -> Edit<()> {
        self.validate_attachments()?;
        self.clearance(&self.layout())
    }

    pub(super) fn validate_attachments(&self) -> Edit<()> {
        if self.root >= self.stack.len().max(1) {
            return Err("Invalid stack root");
        }
        self.validate_floating()?;
        self.validate_sequence()?;
        let check_stack = |stack: &[Piece]| {
            stack.iter().all(|p| p.turn < 24 && p.part.axial())
                && stack
                    .windows(2)
                    .all(|pair| joint(pair[0].part, pair[1].part))
        };
        if !check_stack(&self.stack) {
            return Err("Incompatible stack nodes");
        }
        let mut first = self.stack.len();
        for r in &self.rings {
            if r.host >= first {
                return Err("Missing radial parent");
            }
            first += r.len();
            // The parent is known to be attached and earlier in the
            // logical order. Resolve it once; never re-scan floating
            // indices or repeat the lookup for group metadata.
            let (parent, group) = match self.locate(r.host).ok_or("Missing radial parent")? {
                Center(i) => (self.stack[i].part, None),
                Rail(b) => {
                    let host = &self.rings[b];
                    (
                        host.rail.ok_or("Missing radial parent")?,
                        Some((host.copies, host.mirror)),
                    )
                }
                Side(b, i) => {
                    let host = &self.rings[b];
                    (host.stack[i].part, Some((host.copies, host.mirror)))
                }
            };
            if !parent.radial_host() {
                return Err("Attach to a hull wall");
            }
            if r.degrees >= 360
                || !SYMMETRY.contains(&r.copies)
                || (r.mirror && r.copies > 2)
                || group.is_some_and(|(copies, mirror)| copies != r.copies || mirror != r.mirror)
                || f32::from(r.offset).abs()
                    > self
                        .config(r.host)
                        .ok_or("Missing parent")?
                        .hardware(parent)
                        .height
                        * 50.
                        - 5.
            {
                return Err("Invalid surface position");
            }
            if r.stack.is_empty() {
                if r.rail.is_none() || r.anchor != 0 {
                    return Err("Missing radial part");
                }
                continue;
            }
            let root = r.stack.get(r.anchor).ok_or("Missing radial root")?;
            if (root.part.booster() || root.part.jet() || root.part.radial_module())
                && r.stack.len() == 1
                && root.turn == 0
            {
                continue;
            }
            if !(root.part.tank() || root.part.booster())
                || !check_stack(&r.stack)
                || r.stack.iter().any(|p| p.part.separator())
            {
                return Err("Incompatible side stack");
            }
        }
        Ok(())
    }

    // Compare the footprints at the unedited sockets. The transverse and
    // radial dimensions of a panel or side motor can differ substantially.
    fn overlap(a: &Instance, b: &Instance) -> bool {
        const GAP: f32 = 0.001;
        let (dx, dz) = (b.x - a.x, b.z - a.z);
        let offsets = |v: &Instance| {
            let (s, c) = v.angle.sin_cos();
            [(c * dx - s * dz).abs(), (s * dx + c * dz).abs()]
        };
        let half = |v: &Instance| [v.width() * 0.5, v.wall_depth() * 0.5];
        match (a.part.wall_box(), b.part.wall_box()) {
            (false, false) => dx.hypot(dz) + GAP < half(a)[0] + half(b)[0],
            (true, true) => {
                // Test both pairs of face normals for a separating axis.
                let (s, c) = (a.angle - b.angle).sin_cos();
                let separated = |v, w| {
                    let [x, z] = offsets(v);
                    let [u, d] = half(w);
                    x + GAP >= half(v)[0] + c.abs() * u + s.abs() * d
                        || z + GAP >= half(v)[1] + s.abs() * u + c.abs() * d
                };
                !separated(a, b) && !separated(b, a)
            }
            _ => {
                let (wall, hull) = if a.part.wall_box() { (a, b) } else { (b, a) };
                let [x, z] = offsets(wall);
                let [u, d] = half(wall);
                (x - u).max(0.).hypot((z - d).max(0.)) + GAP < half(hull)[0]
            }
        }
    }

    pub(super) fn clearance(&self, layout: &[Instance]) -> Edit<()> {
        if self.rings.is_empty() {
            return Ok(());
        }
        // At a profiled socket the back plate is tangent by construction.
        // The host's maximum diameter would report penetration here. Exempt
        // only this physical pair, never siblings or a different host copy.
        let mut seated = vec![None; layout.len()];
        let mut first = self.stack.len();
        for ring in &self.rings {
            for copy in 0..ring.copies {
                let host = self.host_slot(ring, copy);
                if layout[host].part == Part::SparFuselage
                    && ring.rail.is_none()
                    && !ring.stack.is_empty()
                    && layout[first + ring.anchor].wing.is_some()
                {
                    seated[first + ring.anchor] = Some(host);
                }
                if !layout[host].part.spec().wall_profile.is_empty()
                    || layout[host].hardware().tapered()
                {
                    if ring.rail.is_some() {
                        seated[first] = Some(host);
                    }
                    if !ring.stack.is_empty() {
                        seated[first + usize::from(ring.rail.is_some()) + ring.anchor] = Some(host);
                    }
                }
                first += ring.len();
            }
        }
        // A rigid root can sit in a shallow rebate where a waisted barrel
        // flares beside the wing. Allow at most 8% of the semispan or 25 cm.
        // Never cut into a separate stack, a moving blade or a mechanism.
        let root_joint = |panel: usize, neighbour: usize| {
            let Some(host) = seated[panel] else {
                return false;
            };
            let mount = &layout[host];
            let other = &layout[neighbour];
            let v = &layout[panel];
            if mount.part != Part::SparFuselage
                || other.part != Part::SparFuselage
                || mount.column != other.column
                || !matches!(
                    v.wing.map(|w| w.control),
                    Some(WingControl::Fixed | WingControl::Aileron)
                )
            {
                return false;
            }
            let span = v.wall_depth();
            let root = (v.x - other.x).hypot(v.z - other.z) - 0.5 * span;
            0.5 * other.width() - root <= (0.08 * span).min(0.25)
        };
        // Sort by axial extent so long parallel stacks compare only parts
        // that share a height. Integral engine fins and folded gear are excluded.
        let mut spans: Vec<_> = layout
            .iter()
            .enumerate()
            .map(|(i, v)| {
                if let Some(wing) = v.wing {
                    let mid = v.depth + v.height() * 0.5;
                    let (fore, aft) = wing.limits();
                    (mid + fore, mid + aft, i)
                } else if v.part.jet() {
                    let mid = (v.depth + v.bottom()) * 0.5;
                    let half = v.part.spec().mount_depth * 0.5;
                    (mid - half, mid + half, i)
                } else {
                    (v.depth, v.bottom(), i)
                }
            })
            .collect();
        spans.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        for (k, &(top, bottom, i)) in spans.iter().enumerate() {
            for &(start, end, j) in &spans[k + 1..] {
                if start >= bottom - 0.001 {
                    break;
                }
                if top >= end - 0.001
                    || layout[i].column == layout[j].column
                    || seated[i] == Some(j)
                    || seated[j] == Some(i)
                {
                    continue;
                }
                if Self::overlap(&layout[i], &layout[j]) && !root_joint(i, j) && !root_joint(j, i) {
                    return Err("Parts overlap");
                }
            }
        }
        Ok(())
    }

    // Every node, including one on an outboard tank, is addressed by the
    // piece on one side of it. Interior seams are never ordinary sockets.
    fn node(
        &self,
        source: Source,
        index: usize,
        top: bool,
        ctrl: bool,
    ) -> Edit<(Option<usize>, usize)> {
        let part = self.held_part(source).ok_or("Missing part")?;
        let (branch, i, stack) = match self.locate(index) {
            Some(Center(i)) => (None, i, &self.stack),
            Some(Side(b, i)) if !part.separator() => (Some(b), i, &self.rings[b].stack),
            _ => return Err("No stack node"),
        };
        let slot = i + usize::from(!top);
        if slot != 0 && slot != stack.len() && !(ctrl && part.inline()) {
            return Err("Hold Ctrl to insert");
        }
        if let Source::Existing(from) = source {
            let old = match self.locate(from) {
                Some(Center(j)) if branch.is_none() => j,
                Some(Side(b, j)) if branch == Some(b) => j,
                _ => return Err("Move within this stack"),
            };
            if slot == old || slot == old + 1 {
                return Err("Already attached here");
            }
        }
        if !compatible(stack, slot, part) {
            return Err("Incompatible stack nodes");
        }
        Ok((branch, slot))
    }
    pub fn can_node(&self, source: Source, index: usize, top: bool, ctrl: bool) -> bool {
        if let Source::Existing(i) = source
            && self.is_floating(i)
        {
            return self
                .part(i)
                .is_some_and(|p| self.node(Source::New(p), index, top, ctrl).is_ok());
        }
        self.node(source, index, top, ctrl).is_ok()
    }

    /// Build a private candidate from the same rules for preview and commit.
    pub fn placed(&self, source: Source, target: Placement, ctrl: bool) -> Edit<(Self, usize)> {
        self.placed_rotated(source, target, ctrl, 0)
    }
    pub fn placed_rotated(
        &self,
        source: Source,
        target: Placement,
        ctrl: bool,
        turns: u8,
    ) -> Edit<(Self, usize)> {
        self.preview_placement(source, target, ctrl, turns, [0; 3])
            .map_err(|error| match error {
                PlacementError::Invalid(message) => message,
                PlacementError::Overlap(_) => "Parts overlap",
            })
    }

    pub fn preview_placement(
        &self,
        source: Source,
        target: Placement,
        ctrl: bool,
        turns: u8,
        tilt: [i16; 3],
    ) -> Result<(Self, usize), PlacementError> {
        let (mut next, selected, held) = self.placement_draft(source, target, ctrl, turns)?;
        next.tilt(selected, tilt)?;
        let mut layout = next.layout();
        if let Placement::Node { index, top } = target
            && next.fit_node_ends(&layout, &held, self, index + usize::from(!top), source)
        {
            next.refit_links();
            layout = next.layout();
        }
        if next.clearance(&layout).is_err() {
            layout.retain(|v| held.contains(v.index));
            return Err(PlacementError::Overlap(layout));
        }
        Ok((next, selected))
    }

    /// Fit only new joints. An untapered tank also matches its free end to
    /// the receiving socket so placement keeps it cylindrical.
    fn fit_node_ends(
        &mut self,
        layout: &[Instance],
        held: &Slots,
        original: &Self,
        slot: usize,
        source: Source,
    ) -> bool {
        let mut changed = false;
        for (i, &here) in layout.iter().enumerate() {
            if !held.contains(here.index) {
                continue;
            }
            let new_ring = source == Source::New(Part::StackSeparator);
            if !(new_ring
                || here.part.tank()
                || here.part.adapter()
                || here.part == Part::NeedleNose)
            {
                continue;
            }
            let same_column = |v: &Instance| v.column == here.column;
            let above = layout[..i].last().copied().filter(same_column);
            let below = layout.get(i + 1).copied().filter(same_column);
            let fit = |mut other: Instance, top: bool| {
                if held.contains(other.index) || !here.flush_face(top) || !other.flush_face(!top) {
                    return None;
                }
                // Inserting the stock diameter can temporarily uncover a
                // motor. Keep its installed sleeve, but use the new pose.
                if !top
                    && other.part.motor()
                    && original
                        .stack
                        .get(slot + 1)
                        .is_some_and(|p| p.part.separator())
                {
                    other.shroud_width = original.layout()[slot].shroud_width;
                }
                here.socket_diameter_um(other, top)
            };
            // Resolve both ends before editing the shape. A nearby but
            // nonconcentric part leaves the opposite end free.
            let top = above.and_then(|v| fit(v, true));
            let bottom = below.and_then(|v| fit(v, false));
            let Some(diameter) = top.or(bottom) else {
                continue;
            };
            let config = match self.locate(here.index) {
                Some(Center(i)) => &mut self.stack[i].config,
                Some(Side(r, i)) => &mut self.rings[r].stack[i].config,
                _ => unreachable!("axial part"),
            };
            // A new ring has one bore. Prefer the upper socket on insertion,
            // and preserve the player's chosen size on moves and copies.
            if new_ring {
                let ring = config.separator.as_mut().unwrap();
                changed |= ring.diameter_um != diameter;
                ring.diameter_um = diameter;
                continue;
            }
            let Some(stock) = TankShape::for_part(here.part) else {
                continue;
            };
            let previous = config.tank.unwrap_or(stock);
            // Keep both manual tapers and internal joints in copied stacks.
            let cylinder = here.part.tank()
                && previous.top_um == previous.bottom_um
                && ![above, below]
                    .into_iter()
                    .flatten()
                    .any(|v| held.contains(v.index));
            let free = cylinder.then_some(diameter);
            let shape = TankShape {
                top_um: top.or(free).unwrap_or(previous.top_um),
                bottom_um: bottom.or(free).unwrap_or(previous.bottom_um),
                ..previous
            };
            if shape != previous {
                config.tank = (shape != stock).then_some(shape);
                changed = true;
            }
        }
        changed
    }

    // Check the attachment graph before computing any geometry. Defer
    // clearance until a lifted branch has all of its descendants in place.
    // The mask uses logical IDs so it includes every physical symmetry copy.
    pub(super) fn placement_draft(
        &self,
        source: Source,
        target: Placement,
        ctrl: bool,
        turns: u8,
    ) -> Edit<(Self, usize, Slots)> {
        if let Source::Existing(i) = source
            && self.is_floating(i)
        {
            return self.reattach_draft(i, target, ctrl, turns);
        }
        let mut next = self.clone();
        next.begin_geometry_edit();
        let part = self.held_part(source).ok_or("Missing part")?;
        let selected = match target {
            Placement::First if self.is_empty() && part.axial() => {
                next.stack.push(Piece::new(part));
                0
            }
            Placement::First => return Err("Start with a stack part"),
            Placement::Node { index, top } => {
                let (branch, slot) = self.node(source, index, top, ctrl)?;
                let mut to = slot;
                let stack = match branch {
                    None => &mut next.stack,
                    Some(b) => &mut next.rings[b].stack,
                };
                let from = match source {
                    Source::New(_) => None,
                    Source::Existing(i) => Some(match self.locate(i).unwrap() {
                        Center(i) | Side(_, i) => i,
                        Rail(_) => unreachable!(),
                    }),
                };
                let piece = if let Some(i) = from {
                    to -= usize::from(i < slot);
                    stack.remove(i)
                } else {
                    Piece::new(part)
                };
                stack.insert(to, piece);
                let remap = |i: usize| {
                    if from == Some(i) {
                        return to;
                    }
                    let i = i - usize::from(from.is_some_and(|old| old < i));
                    i + usize::from(i >= to)
                };
                let base = if let Some(b) = branch {
                    let r = &mut next.rings[b];
                    r.anchor = remap(r.anchor);
                    self.first(b) + usize::from(r.rail.is_some())
                } else {
                    next.root = remap(next.root);
                    0
                };
                for r in &mut next.rings {
                    if r.host >= base {
                        r.host = base + remap(r.host - base);
                    }
                }
                base + to
            }
            Placement::Surface {
                host,
                degrees,
                offset,
                ..
            }
            | Placement::Mirror {
                host,
                degrees,
                offset,
            } => {
                let (copies, mirror) = match target {
                    Placement::Surface { copies, .. } => (copies, false),
                    // A centerline socket is its own reflection.
                    _ if degrees == 0 || degrees == 180 => (1, false),
                    _ => (2, true),
                };
                if !self.can_surface(source) {
                    return Err("Use a stack node");
                }
                if host >= self.logical_len() {
                    return Err("Missing radial parent");
                }
                match source {
                    Source::New(_) => {
                        let first = self.first(self.rings.len());
                        let rail = part.rail().then_some(part);
                        next.rings.push(Ring {
                            host,
                            degrees,
                            offset,
                            copies,
                            mirror,
                            rail,
                            rail_pose: Pose::default(),
                            rail_stage: None,
                            rail_config: Config::default(),
                            anchor: 0,
                            stack: if rail.is_some() {
                                vec![]
                            } else {
                                vec![Piece::new(part)]
                            },
                        });
                        first
                    }
                    Source::Existing(i) => {
                        let Some(Rail(b) | Side(b, _)) = self.locate(i) else {
                            unreachable!()
                        };
                        let r = &mut next.rings[b];
                        (r.host, r.degrees, r.offset, r.copies, r.mirror) =
                            (host, degrees, offset, copies, mirror);
                        i
                    }
                }
            }
            Placement::Rail(index) => {
                if !self.open_rail(index) || !self.can_surface(source) || part.rail() {
                    return Err("Need a free radial rail");
                }
                let Some(Rail(mut b)) = self.locate(index) else {
                    unreachable!()
                };
                match source {
                    Source::New(_) => {
                        next.shift_hosts(index + 1, 1);
                        next.rings[b].stack.push(Piece::new(part));
                    }
                    Source::Existing(i) => {
                        let Some(Side(old, _)) = self.locate(i) else {
                            unreachable!()
                        };
                        let start = self.first(old) + usize::from(self.rings[old].rail.is_some());
                        let len = self.rings[old].stack.len();
                        let dest = index + 1 - if old < b { len } else { 0 };
                        for ring in &mut next.rings {
                            if (start..start + len).contains(&ring.host) {
                                ring.host = dest + (ring.host - start);
                            } else {
                                if ring.host >= start + len {
                                    ring.host -= len;
                                }
                                if ring.host >= dest {
                                    ring.host += len;
                                }
                            }
                        }
                        next.rings[b].stack = std::mem::take(&mut next.rings[old].stack);
                        next.rings[b].anchor = std::mem::take(&mut next.rings[old].anchor);
                        if next.rings[old].rail.is_none() {
                            next.rings.remove(old);
                            b -= usize::from(old < b);
                        }
                    }
                }
                next.first(b) + 1 + next.rings[b].anchor
            }
            Placement::UnderRing(i) => {
                if !ctrl || !matches!(source, Source::New(p) if p.rail()) || !self.direct_mount(i) {
                    return Err("Ctrl fits a rail under a side part");
                }
                let Some(Side(b, _)) = self.locate(i) else {
                    unreachable!()
                };
                next.shift_hosts(self.first(b), 1);
                next.rings[b].rail = Some(part);
                next.first(b)
            }
        };
        next.inherit_copies();
        // Rails dictate the azimuth and symmetry of their payload.
        if turns != 0 && !matches!(target, Placement::Rail(_) | Placement::UnderRing(_)) {
            next.turn(selected, turns)?;
        }
        next.validate_attachments()?;
        next.finish_geometry_edit();
        Ok((next, selected, Slots::one(selected)))
    }

    /// Assemble an authored preset at an explicit stack index. Keep its
    /// catalogue geometry, including deliberate diameter steps. Interactive
    /// node placement uses `placed` or `preview_placement` for socket fitting.
    pub fn insert(&mut self, part: Part, index: usize) -> Edit<()> {
        let n = self.stack.len();
        if index > n {
            return Err("Invalid attachment point");
        }
        let target = if n == 0 {
            Placement::First
        } else if index == n {
            Placement::Node {
                index: n - 1,
                top: false,
            }
        } else {
            Placement::Node { index, top: true }
        };
        let (next, _, _) = self.placement_draft(Source::New(part), target, true, 0)?;
        next.clearance(&next.layout())?;
        *self = next;
        Ok(())
    }
    pub fn attach(
        &mut self,
        part: Part,
        host: usize,
        degrees: u16,
        offset: i16,
        copies: u8,
    ) -> Edit<usize> {
        let (next, i) = self.placed(
            Source::New(part),
            Placement::Surface {
                host,
                degrees,
                offset,
                copies,
            },
            false,
        )?;
        *self = next;
        Ok(i)
    }
    pub fn mount(&mut self, part: Part, rail: usize) -> Edit<usize> {
        let (next, i) = self.placed(Source::New(part), Placement::Rail(rail), false)?;
        *self = next;
        Ok(i)
    }
    pub fn removed(&self, index: usize) -> Edit<Self> {
        if self.is_floating(index) {
            return self.discard_floating(index);
        }
        let mut next = self.clone();
        next.begin_geometry_edit();
        let location = self.locate(index).ok_or("Missing part")?;
        let removed = match location {
            Rail(b) => index..index + self.rings[b].len(),
            Side(b, i) if i == self.rings[b].anchor => {
                index - i..index - i + self.rings[b].stack.len()
            }
            _ => index..index + 1,
        };
        next.trim_radial(removed);
        match location {
            Center(i) => {
                next.stack.remove(i);
                next.root -= usize::from(i < next.root);
                next.root = next.root.min(next.stack.len().saturating_sub(1));
            }
            Rail(b) => {
                next.rings.remove(b);
            }
            Side(b, i) => {
                let r = &mut next.rings[b];
                if i != r.anchor {
                    r.stack.remove(i);
                    r.anchor -= usize::from(r.anchor > i);
                } else if r.rail.is_some() {
                    r.anchor = 0;
                    r.stack.clear();
                } else {
                    next.rings.remove(b);
                }
            }
        }
        next.validate()?;
        next.finish_geometry_edit();
        Ok(next)
    }
    pub fn rotate(&mut self, index: usize, left: bool) -> Edit<()> {
        let mut next = self.clone();
        next.turn(index, if left { 23 } else { 1 })?;
        next.validate()?;
        next.refit_links();
        *self = next;
        Ok(())
    }
    pub(super) fn turn(&mut self, index: usize, turns: u8) -> Edit<()> {
        if self.is_floating(index) {
            return self.turn_floating(index, turns);
        }
        let twist = |p: &mut Piece| p.turn = (p.turn + turns % 24) % 24;
        match self.locate(index).ok_or("Missing part")? {
            Center(i) => twist(&mut self.stack[i]),
            Side(b, i) if self.rings[b].anchor != i => twist(&mut self.rings[b].stack[i]),
            Rail(b) | Side(b, _) => {
                let r = &mut self.rings[b];
                r.degrees = (r.degrees + u16::from(turns) * 15) % 360;
            }
        }
        Ok(())
    }
    pub fn nudge(&self, index: usize, up: bool, ctrl: bool) -> Edit<(Self, usize)> {
        if self.is_floating(index) {
            return self.nudge_floating(index, up);
        }
        if let Some(Rail(b) | Side(b, _)) = self.locate(index)
            && self.is_mount(index)
        {
            let mut next = self.clone();
            next.rings[b].offset += if up { -10 } else { 10 };
            next.validate()?;
            next.refit_links();
            return Ok((next, index));
        }
        let adjacent = if up {
            index.checked_sub(1).ok_or("Already at top")?
        } else {
            index + 1
        };
        self.placed(
            Source::Existing(index),
            Placement::Node {
                index: adjacent,
                top: up,
            },
            ctrl,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axial_root_follows_its_part_through_stack_edits() {
        let mut craft = Craft::decode("KSP16 0 1 BaBbBc").unwrap();
        craft.insert(Tank, 0).unwrap();
        assert_eq!(craft.root(), 2);
        assert_eq!(craft.degrees(craft.root()), 15);

        let (moved, selected) = craft.nudge(craft.root(), true, true).unwrap();
        assert_eq!(selected, 1);
        assert_eq!(moved.root(), selected);
        assert_eq!(moved.degrees(moved.root()), 15);

        let removed = moved.removed(0).unwrap();
        assert_eq!(removed.root(), 0);
        assert_eq!(removed.degrees(removed.root()), 15);
        let removed = removed.removed(0).unwrap();
        assert_eq!(removed.root(), 0);
        assert_eq!(removed.degrees(removed.root()), 0);
    }

    #[test]
    fn saved_parent_metadata_errors_match_original_order() {
        for (design, expected) in [
            ("KSP7 0 Ba 1,90,0,1,0,0,Ba", "Missing radial parent"),
            (
                "KSP7 0 Ba 0,90,0,2,0,0,Ba 1,0,0,1,0,0,Ba",
                "Invalid surface position",
            ),
            (
                "KSP8 0 Ba 0,90,0,m2,0,0,Ba 1,0,0,2,0,0,Ba",
                "Invalid surface position",
            ),
            (
                "KSP7 0 Ba 0,90,0,1,1,0,Ba 1,0,0,1,0,0,Ba",
                "Attach to a hull wall",
            ),
        ] {
            assert_eq!(Craft::decode(design), Err(expected), "{design}");
        }
        let nested = "KSP7 0 Ba 0,90,0,1,0,0,Ba 1,0,0,1,0,0,Ba";
        let craft = Craft::decode(nested).unwrap();
        assert_eq!(craft.encode(), nested);
    }

    use Placement::*;
    use Source::*;

    #[test]
    fn solid_cases_fit_above_a_shroud_and_accept_a_side_stack_cap() {
        let craft = Craft::decode("KSP7 0 AaBaEaBa").unwrap();
        let joint = Node {
            index: 1,
            top: false,
        };
        assert!(craft.placed(New(Part::PSOM), joint, false).is_err());
        let (mut fitted, _) = craft.placed(New(Part::PSOM), joint, true).unwrap();
        assert_eq!(fitted.part(2), Some(Part::PSOM));
        assert!(fitted.insert(Tank, 3).is_err());
        let mut branch = Craft::decode("KSP7 0 AaFa").unwrap();
        let side = branch.attach(Part::PSOM, 1, 0, 0, 2).unwrap();
        let (capped, _) = branch
            .placed(
                New(Tank),
                Node {
                    index: side,
                    top: true,
                },
                false,
            )
            .unwrap();
        let report = capped.check();
        assert_eq!(
            report
                .instances()
                .iter()
                .filter(|v| v.part == Part::PSOM && v.exposed)
                .count(),
            2
        );
        assert_eq!(Craft::decode(&capped.encode()), Ok(capped));
    }

    #[test]
    fn inline_sizing_keeps_new_tanks_cylindrical_at_free_nodes() {
        for part in [Part::SIC, Part::SIITaper] {
            let stock = TankShape::for_part(part).unwrap();
            let capsule = Craft::decode("KSP7 0 ~02F0a").unwrap();
            let nozzle = Craft::decode("KSP7 0 ~01AFa").unwrap();
            for (craft, top, expected) in [
                (
                    capsule,
                    false,
                    TankShape {
                        top_um: 1_905_000,
                        bottom_um: if part.tank() {
                            1_905_000
                        } else {
                            stock.bottom_um
                        },
                        ..stock
                    },
                ),
                (
                    nozzle,
                    true,
                    TankShape {
                        bottom_um: 3_700_000,
                        top_um: if part.tank() { 3_700_000 } else { stock.top_um },
                        ..stock
                    },
                ),
            ] {
                let (placed, i) = craft
                    .placed(New(part), Node { index: 0, top }, false)
                    .unwrap();
                assert_eq!(placed.config(i).unwrap().tank, Some(expected));
                assert_eq!(placed.removed(i).unwrap(), craft);
            }
            // Ctrl on either side addresses the same occupied joint.
            let original = Craft::decode("KSP7 0 ~02F0a~01AFa").unwrap();
            let fitted = TankShape {
                top_um: 1_905_000,
                bottom_um: 3_700_000,
                ..stock
            };
            for top in [true, false] {
                let node = Node {
                    index: usize::from(top),
                    top,
                };
                assert!(original.placed(New(part), node, false).is_err());
                let (draft, i) = original
                    .preview_placement(New(part), node, true, 0, [0; 3])
                    .unwrap();
                assert_eq!(i, 1);
                assert_eq!(draft.config(i).unwrap().tank, Some(fitted));
                assert_eq!(draft.removed(i).unwrap(), original);
                assert_eq!(Craft::decode(&draft.encode()).unwrap(), draft);
                assert_eq!(draft, original.placed(New(part), node, true).unwrap().0);
            }
        }
    }

    #[test]
    fn wing_root_fits_a_shallow_spar_waist_without_freeing_moving_panels() {
        let design = "KSP19 0 0 ~0301a[1.9:1.5:1.5:F:100:0]~0301a[1.5:1.5:1:F:100:0]~0301a[1.5:1.9:1.5:F:100:0] 1,90,0,m2,0,0,wa[~02D3:450:400:225:20:aileron]";
        let mut c = Craft::decode(design).unwrap();
        assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
        let mut cfg = c.config(3).unwrap();
        let mut change = cfg.wing.unwrap();
        change.control = WingControl::Fixed;
        cfg.wing = Some(change);
        c.set_config(3, cfg).unwrap();
        let fixed = c.clone();
        change.control = WingControl::Movable;
        cfg.wing = Some(change);
        assert_eq!(c.set_config(3, cfg), Err("Parts overlap"));
        assert_eq!(c, fixed);
        for blocked in [
            design.replace("1.5:", "1.2:"),
            design.replace("450:400", "150:400"),
            design.replacen("~0301", "~02D1", 1),
        ] {
            assert_eq!(Craft::decode(&blocked), Err("Parts overlap"), "{blocked}");
        }
    }

    #[test]
    fn inline_sizing_skips_faces_that_cannot_join_flush() {
        let lower = Node {
            index: 0,
            top: false,
        };
        let upper = Node {
            index: 0,
            top: true,
        };
        for host in [
            Part::EagleCommand,
            Part::DoveFrontCabin,
            Part::DoveLfFuselage,
            Part::EagleLandingGear,
            Part::from_code(750).unwrap(), // box-shaped probe
            Part::from_code(763).unwrap(), // dish
        ] {
            let mut original = Craft::empty();
            original.insert(host, 0).unwrap();
            for part in [Part::SIC, Part::SIITaper] {
                let (placed, i) = original.placed(New(part), lower, false).unwrap();
                assert_eq!(placed.config(i), Some(Config::for_part(part)), "{host:?}");
            }
        }

        let mut intake = Craft::empty();
        intake.insert(Part::JT8D, 0).unwrap();
        let (jet, i) = intake.placed(New(Part::SIC), upper, false).unwrap();
        assert_eq!(jet.config(i).unwrap().tank, None);

        // A noncircular tank retains its authored fuselage even when the
        // receiving part is a round tank. Circular cabin ends still fit.
        let mut round = Craft::empty();
        round.insert(Part::from_code(608).unwrap(), 0).unwrap();
        let (dove, i) = round
            .placed(New(Part::DoveLfFuselage), lower, false)
            .unwrap();
        assert_eq!(dove.config(i).unwrap().tank, None);
        let (tank, i) = round.placed(New(Part::SIC), lower, false).unwrap();
        let shape = tank.config(i).unwrap().tank.unwrap();
        assert_eq!([shape.top_um, shape.bottom_um], [2_950_000; 2]);
    }

    #[test]
    fn inline_sizing_uses_the_installed_engine_sleeve() {
        let craft = Craft::lunar();
        // Inserting the stock preset temporarily uncovers the smaller
        // DPS. The receiving socket was the 4.27 m sleeve on the pad.
        for part in [Part::SIC, Part::SIITaper] {
            let (placed, i) = craft
                .placed(
                    New(part),
                    Node {
                        index: 3,
                        top: true,
                    },
                    true,
                )
                .unwrap();
            let shape = placed.config(i).unwrap().tank.unwrap();
            // The gear above has no circular rim. The adapter retains
            // its preset top, while a tank stays cylindrical at the sleeve.
            let top = if part.tank() { 4_270_000 } else { 6_614_160 };
            assert_eq!([shape.top_um, shape.bottom_um], [top, 4_270_000]);
            assert!(placed.layout()[i + 1].sleeved());
        }
    }

    #[test]
    fn inline_sizing_preserves_loose_settings_and_only_targets_facing_sockets() {
        // Move a customized tank from storage between two different tapers.
        let base = Craft::decode("KSP15 0 ~0193a[3:1.905:3:M]~0199a[0.432308:2:5:M]").unwrap();
        let (mut base, i) = base.loose_part(Part::SIVB).unwrap();
        let mut config = Config::for_part(Part::SIVB);
        let mut shape = TankShape {
            top_um: 900_000,
            bottom_um: 800_000,
            height_um: 3_456_000,
            contents: Contents::Fuel,
            ..TankShape::for_part(Part::SIVB).unwrap()
        };
        config.tank = Some(shape);
        config.fuel = 37;
        config.priority = 5;
        base.set_config(i, config).unwrap();
        let node = Node {
            index: 1,
            top: true,
        };
        let (fitted, id) = base.placed(Existing(i), node, true).unwrap();
        assert_eq!(base.config(i), Some(config));
        shape.top_um = 1_905_000;
        shape.bottom_um = 432_308;
        assert_eq!(
            fitted.config(id),
            Some(Config {
                tank: Some(shape),
                ..config
            })
        );
        assert_eq!(fitted.config(0), base.config(0));
        assert_eq!(fitted.config(2), base.config(1));
        let mut model = fitted.clone();
        shape.bottom_um = 750_000;
        model
            .set_config(
                id,
                Config {
                    tank: Some(shape),
                    ..config
                },
            )
            .unwrap();
        assert_eq!(Craft::decode(&model.encode()).unwrap(), model);

        // A translated lower neighbor no longer closes that end.
        base.set_pose(
            1,
            Pose {
                offset: [1, 0, 0],
                ..Pose::default()
            },
        )
        .unwrap();
        let (gapped, id) = base.placed(Existing(i), node, true).unwrap();
        shape.bottom_um = 800_000;
        assert_eq!(gapped.config(id).unwrap().tank, Some(shape));

        // When a previously resized cylinder moves to a free node, its
        // shape stays cylindrical while its other settings follow it.
        let mut cylinder = config;
        cylinder.tank.as_mut().unwrap().top_um = 800_000;
        base.set_config(i, cylinder).unwrap();
        // Only the concentric upper socket fits, despite the second
        // part being beside the other end in the stack.
        let (gapped, id) = base.placed(Existing(i), node, true).unwrap();
        let fitted = gapped.config(id).unwrap().tank.unwrap();
        assert_eq!([fitted.top_um, fitted.bottom_um], [1_905_000; 2]);

        let upper_socket = Node {
            index: 0,
            top: true,
        };
        let (fitted, id) = base.placed(Existing(i), upper_socket, false).unwrap();
        shape.top_um = 3_000_000;
        shape.bottom_um = 3_000_000;
        assert_eq!(
            fitted.config(id),
            Some(Config {
                tank: Some(shape),
                ..config
            })
        );
    }

    #[test]
    fn inline_sizing_checks_clearance_with_the_fitted_symmetric_copies() {
        let tank = Part::from_code(684).unwrap();
        let mut craft = Craft::empty();
        craft.insert(Part::SIC, 0).unwrap();
        let side = craft.attach(tank, 0, 90, 0, 2).unwrap();
        let socket = Node {
            index: side,
            top: false,
        };
        // Both copies clear the core when the free end matches the socket.
        let (extended, i) = craft.placed(New(Part::SIC), socket, false).unwrap();
        assert_eq!(extended.copies(i), 2);
        let shape = extended.config(i).unwrap().tank.unwrap();
        assert_eq!([shape.top_um, shape.bottom_um], [1_250_000; 2]);
        assert_eq!(extended.removed(i).unwrap(), craft);

        // A deliberate taper still extends into the core. Both copies of
        // the overlap preview should show the fitted upper end.
        let (mut loose, i) = craft.loose_part(Part::SIC).unwrap();
        let mut config = loose.config(i).unwrap();
        let stock = TankShape::for_part(Part::SIC).unwrap();
        config.tank = Some(TankShape {
            top_um: 2_000_000,
            ..stock
        });
        loose.set_config(i, config).unwrap();
        let error = loose
            .preview_placement(Existing(i), socket, false, 0, [0; 3])
            .unwrap_err();
        let PlacementError::Overlap(ghost) = error else {
            panic!("expected overlap")
        };
        assert_eq!(ghost.len(), 2);
        for v in ghost {
            assert_eq!(v.hardware().top_width, tank.spec().width);
            assert_eq!(v.hardware().bottom_width, Part::SIC.spec().width);
        }
        // Insertion between two 1.25 m neighbors clears the same core.
        let (pair, _) = craft.placed(New(tank), socket, false).unwrap();
        let (fitted, inserted) = pair.placed(New(Part::SIC), socket, true).unwrap();
        assert_eq!(fitted.copies(inserted), 2);
        let shape = fitted.config(inserted).unwrap().tank.unwrap();
        assert_eq!([shape.top_um, shape.bottom_um], [1_250_000; 2]);
        assert_eq!(fitted.config(0).unwrap().tank, None);
        assert_eq!(fitted.removed(inserted).unwrap(), pair);
    }

    #[test]
    fn inline_sizing_only_changes_the_outer_connections_of_a_copy() {
        let craft = Craft::decode("KSP15 0 ~02F0a~0193a[1.6:1.6:2:M]~0199a[1.7:1.7:2:M]").unwrap();
        let (loose, copy) = craft.duplicated(1, [0; 3]).unwrap();
        let (fitted, i) = loose
            .placed(
                Existing(copy),
                Node {
                    index: 1,
                    top: true,
                },
                true,
            )
            .unwrap();
        assert_eq!(i, 1);
        // The intentional 1.6 / 1.7 m step inside the duplicate is untouched.
        let ends = |index| {
            let shape = fitted.config(index).unwrap().tank.unwrap();
            (shape.top_um, shape.bottom_um)
        };
        assert_eq!(ends(1), (1_905_000, 1_600_000));
        assert_eq!(ends(2), (1_700_000, 1_600_000));
        assert_eq!(fitted.config(3), craft.config(1));
        assert_eq!(fitted.config(4), craft.config(2));
    }

    #[test]
    fn both_sides_of_an_occupied_joint_require_ctrl_and_an_inline_piece() {
        let mut craft = Craft::empty();
        craft.insert(Tank, 0).unwrap();
        craft.insert(Core, 1).unwrap();
        for target in [
            Node {
                index: 0,
                top: false,
            },
            Node {
                index: 1,
                top: true,
            },
        ] {
            for &p in parts() {
                assert!(craft.placed(New(p), target, false).is_err());
                let edit = craft.placed(New(p), target, true);
                // A solid case also needs an open end or shroud for its nozzle.
                assert_eq!(edit.is_ok(), p.inline() && !p.booster(), "{p:?}");
            }
        }
        let seam = Node {
            index: 1,
            top: true,
        };
        let (fixed, _) = craft.placed(New(Adapter), seam, true).unwrap();
        let (split, _) = craft.placed(New(Split), seam, true).unwrap();
        assert_eq!(fixed.check().groups.len(), 1);
        assert_eq!(split.check().groups.len(), 2);
        assert_eq!(fixed.removed(1).unwrap(), craft);
        assert_eq!(split.removed(1).unwrap(), craft);
        assert!(
            fixed
                .placed(
                    Existing(0),
                    Node {
                        index: 2,
                        top: true
                    },
                    false
                )
                .is_err()
        );
        assert!(fixed.nudge(0, false, false).is_err());
        assert!(fixed.nudge(0, false, true).is_ok());
        // Removing the stack separator leaves the radial release intact.
        assert_eq!(Craft::default().removed(4).unwrap().check().groups.len(), 2);
    }

    #[test]
    fn cyclic_groups_are_even_and_clearance_is_atomic() {
        for copies in SYMMETRY {
            let mut c = Craft::empty();
            c.insert(Core, 0).unwrap();
            let handle = c.attach(Booster, 0, 23, -35, copies).unwrap();
            let report = c.check();
            let boosters = &report.instances()[1..];
            assert_eq!(boosters.len(), copies as usize);
            if copies.is_multiple_of(2) {
                let (first, opposite) = boosters.split_at(boosters.len() / 2);
                for (a, b) in first.iter().zip(opposite) {
                    assert_eq!((a.x, a.z), (-b.x, -b.z));
                }
            }
            let radius = 0.5 * (Core.spec().width + Booster.spec().width) + 0.01;
            let depth = 0.5 * (Core.spec().height - Booster.spec().height) - 0.35;
            for (i, v) in boosters.iter().enumerate() {
                let a = 23f32.to_radians() + std::f32::consts::TAU * i as f32 / f32::from(copies);
                assert_eq!(v.index, handle);
                assert!((v.x - radius * a.sin()).abs() < 1e-5);
                assert!((v.z - radius * a.cos()).abs() < 1e-5);
                assert!((v.depth - depth).abs() < 1e-5);
            }
            let before = c.clone();
            assert!(c.attach(Booster, 0, 23, -35, 1).is_err());
            assert_eq!(c, before);
            c.rotate(handle, false).unwrap();
            assert_eq!(c.degrees(handle), 38);
            c.rotate(0, false).unwrap();
            assert!((c.check().instances()[1].angle - 53f32.to_radians()).abs() < 1e-5);
            assert_eq!(c.removed(0).unwrap(), Craft::empty());
        }
        let mut c = Craft::empty();
        c.insert(Core, 0).unwrap();
        let rail = c.attach(Radial, 0, 0, 0, 8).unwrap();
        assert!(c.mount(Core, rail).is_err());
        assert!(c.open_rail(rail));
        assert!(c.attach(Radial, 0, 15, 0, 1).is_err());
    }

    #[test]
    fn overlap_keeps_only_the_held_subtree_and_all_its_copies_for_rendering() {
        // The held logical IDs lie above both the old mask and byte boundaries.
        let host = 259;
        let mut c = Craft::decode(&format!("KSP7 0 {}Fa", "Ba".repeat(host))).unwrap();
        let side = c.attach(Tank, host, 90, 0, 2).unwrap();
        c.attach(Booster, side, 0, 0, 2).unwrap();
        let (draft, id) = c.duplicated(side, [0; 3]).unwrap();
        let target = Surface {
            host,
            degrees: 90,
            offset: 0,
            copies: 2,
        };
        let err = draft
            .preview_placement(Existing(id), target, false, 0, [15, 0, 0])
            .unwrap_err();
        let PlacementError::Overlap(ghost) = err else {
            panic!("expected a blocked copy")
        };
        assert_eq!(ghost.len(), 4);
        assert!(ghost.iter().all(|v| v.index > side + 1));
        assert_eq!(ghost[0].pose.rotation[0], 15);
        assert_eq!(ghost[3].part, Booster);
        assert_eq!(draft.reattach(id, target, false, 0), Err("Parts overlap"));
        assert_eq!(draft.discard_floating(id).unwrap(), c);
    }

    #[test]
    fn side_chutes_seat_and_rotate_against_the_local_wall_in_preview_and_flight() {
        let mut c = Craft::empty();
        c.insert(Capsule, 0).unwrap();
        c.rotate(0, false).unwrap();
        c.set_pose(
            0,
            Pose {
                offset: [26, -18, 55],
                rotation: [7, 13, -18],
            },
        )
        .unwrap();
        let close = |a: [f32; 3], b: [f32; 3]| {
            assert!(
                a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5),
                "{a:?} vs {b:?}"
            );
        };
        for (offset, radius, slope) in [
            (-29, 0.318_848, 0.363_737),
            (0, 0.431_211, 0.362_931),
            (36, 0.556_826, 0.361_265),
        ] {
            let target = Surface {
                host: 0,
                degrees: 32,
                offset,
                copies: 2,
            };
            let (preview, _) = c
                .preview_placement(New(Part::SideChute), target, false, 0, [0; 3])
                .unwrap();
            let saved = Craft::decode(&preview.encode()).unwrap();
            let flight = saved.check();
            for parts in [&preview.layout()[..], flight.instances()] {
                for (v, angle) in parts[1..].iter().zip([32_f32, 212.]) {
                    let (s, z) = angle.to_radians().sin_cos();
                    let y = -0.5 * Capsule.spec().height - f32::from(offset) * 0.01;
                    let wall = parts[0].point([s * radius, y, z * radius]);
                    let q = 1_f32.hypot(slope).recip();
                    let normal = parts[0].direction([s * q, slope * q, z * q]);
                    close(v.point([0., -0.36, -0.175]), wall);
                    close(v.direction([0., 0., 1.]), normal);
                }
            }
            assert!(matches!(
                preview.preview_placement(New(Part::SideChute), target, false, 0, [0; 3]),
                Err(PlacementError::Overlap(_))
            ));
        }
        assert_eq!(
            c.attach(Part::SideChute, 0, 0, -70, 8),
            Err("Parts overlap")
        );
    }

    #[test]
    fn nested_walls_use_each_hosts_local_frame_and_symmetry() {
        let mut c = Craft::empty();
        c.insert(Core, 0).unwrap();
        c.rotate(0, false).unwrap();
        let tank = c.attach(Tank, 0, 35, 0, 2).unwrap();
        c.set_pose(
            tank,
            Pose {
                offset: [7, 20, -9],
                rotation: [15, 25, -12],
            },
        )
        .unwrap();
        let rail = c.attach(Radial, tank, 30, 10, 8).unwrap();
        let booster = c.mount(Booster, rail).unwrap();
        let outer = c.attach(Tank, booster, 0, 0, 1).unwrap();
        assert_eq!(c.copies(outer), 2);
        assert_eq!(c.count(), 9);
        assert_eq!(Craft::decode(&c.encode()), Ok(c.clone()));
        let parts = c.layout();
        for i in 0..2 {
            let parent = parts[1 + i];
            let (s, z) = 30_f32.to_radians().sin_cos();
            let skin = Tank.spec().width * 0.5;
            let wall = parent.point([s * skin, -Tank.spec().height * 0.5 - 0.1, z * skin]);
            let inner =
                parts[3 + 2 * i].point([0., -Radial.spec().height * 0.5, -RAIL_DEPTH * 0.5]);
            assert!(wall.iter().zip(inner).all(|(a, b)| (a - b).abs() < 1e-5));
            let r = 0.01 + (Booster.spec().width + Tank.spec().width) * 0.5;
            let center = parts[4 + 2 * i].point([0., -Booster.spec().height * 0.5, r]);
            assert!(
                center
                    .iter()
                    .zip(parts[7 + i].center())
                    .all(|(a, b)| (a - b).abs() < 1e-5)
            );
        }
        assert!(c.weld_sites().is_empty());
    }

    #[test]
    fn editing_a_side_column_preserves_sibling_branches() {
        let mut c = Craft::empty();
        c.insert(Core, 0).unwrap();
        let a = c.attach(Tank, 0, 90, 0, 2).unwrap();
        let b = c.attach(Tank, 0, 0, 0, 2).unwrap();
        let outer = c.attach(Booster, a, 0, 0, 1).unwrap();
        c.attach(Booster, b, 0, 0, 1).unwrap();
        c.attach(Radial, outer, 0, 0, 1).unwrap();
        assert_eq!(c.attach(Booster, a, 180, 0, 1), Err("Parts overlap"));
        let (c, _) = c
            .placed(
                New(Capsule),
                Node {
                    index: a,
                    top: true,
                },
                false,
            )
            .unwrap();
        let (mut c, rail) = c.placed(New(Radial), UnderRing(a + 1), true).unwrap();
        c.insert(Tank, 0).unwrap();
        assert_eq!(c.rings[2].host, a + 3);
        assert_eq!(c.rings[3].host, b + 3);
        assert_eq!(c.rings[4].host, outer + 3);
        let survivor = c.removed(rail + 1).unwrap();
        let mut expected = Craft::empty();
        expected.insert(Core, 0).unwrap();
        expected.insert(Tank, 0).unwrap();
        let b = expected.attach(Tank, 1, 0, 0, 2).unwrap();
        expected.attach(Booster, b, 0, 0, 2).unwrap();
        assert_eq!(survivor, expected);
    }

    #[test]
    fn shifting_the_parent_keeps_its_children_and_stage() {
        let mut c = Craft::direct_boosters();
        let initial = c.check();
        c.insert(Tank, 2).unwrap();
        let advanced = c.check();
        let root = |c: &Report| *c.instances().iter().find(|i| i.part == Booster).unwrap();
        let a = root(&initial);
        let b = root(&advanced);
        assert!((b.depth - a.depth - Tank.spec().height).abs() < 1e-5);
        assert_eq!(
            advanced.groups[1].stage.thrust,
            Main.spec().thrust + 2. * Booster.spec().thrust
        );
        assert_eq!(advanced.groups[0].stage.thrust, Engine.spec().thrust);
        assert_eq!(c.removed(2).unwrap(), Craft::direct_boosters());
        assert!(c.placed(New(Radial), UnderRing(b.index), false).is_err());
        let rack = c.attach(Radial, 7, 0, 0, 2).unwrap();
        let (moved, booster) = c
            .placed(Existing(b.index), Placement::Rail(rack), false)
            .unwrap();
        assert_eq!(moved.part(booster), Some(Booster));
        assert_eq!(moved.part(booster - 1), Some(Radial));
        assert_eq!(moved.check().groups.len(), 3);
        let (nudged, _) = moved.nudge(booster, true, false).unwrap();
        for (v, old) in nudged
            .check()
            .instances()
            .iter()
            .zip(moved.check().instances())
        {
            let rise = if v.column > 0 { 0.1 } else { 0. };
            assert!((old.depth - v.depth - rise).abs() < 1e-5);
        }
    }
}
#[cfg(test)]
mod hardware_catalogue_tests {
    use super::*;
    use crate::flight::Flight;

    #[test]
    fn hardware_presets_keep_their_attachments_and_save_codes() {
        let mut craft = Craft::empty();
        for (slot, (code, name)) in [
            (700, "DragonDockingPort"),
            (750, "MarCOCore"),
            (680, "ElectronCoreTank"),
            (758, "SurveyorLandingGear"),
        ]
        .into_iter()
        .enumerate()
        {
            let part = Part::from_code(code).unwrap();
            assert_eq!(part.spec().name.as_ref(), name);
            craft.insert(part, slot).unwrap();
        }
        let wing = Part::from_code(723).unwrap();
        assert_eq!(wing.spec().name.as_ref(), "SkyhawkWing");
        let pair = craft.attach(wing, 2, 90, 0, 2).unwrap();

        let saved = Craft::decode(&craft.encode()).unwrap();
        assert_eq!(saved, craft);
        let report = saved.check();
        let parts = report.instances();
        assert_eq!(parts.len(), 6);
        for adjacent in parts[..4].windows(2) {
            assert!((adjacent[0].bottom() - adjacent[1].depth).abs() < 0.00001);
        }
        let wings = &parts[4..];
        assert!(
            wings
                .iter()
                .all(|p| p.index == pair && p.wing.is_some_and(|panel| panel.preset == wing))
        );
        assert!((wings[0].x - wings[1].x).abs() > parts[2].part.spec().width);
        assert!((wings[0].x + wings[1].x).abs() < 0.00001);
        assert!(report.loaded_amounts(2).unwrap()[0] > 0.);
        assert!(parts[0].part.docking_port());
        assert!(parts[1].part.command());
        assert!(parts[3].part.gear());
    }

    #[test]
    fn historic_ringsail_packs_arm_on_the_recovery_stage() {
        for (pack_code, pod_code) in [(755, 752), (756, 753)] {
            let mut craft = Craft::empty();
            let pack = Part::from_code(pack_code).unwrap();
            let pod = Part::from_code(pod_code).unwrap();
            craft.insert(pod, 0).unwrap();
            craft.insert(pack, 0).unwrap();
            let restored = Craft::decode(&craft.encode()).unwrap();
            assert_eq!(restored.part(0), Some(pack));
            assert_eq!(restored.part(1), Some(pod));
            assert!(pod.command());
            let mut flight = Flight::try_new(&restored).unwrap();
            flight.launch();
            assert!(!flight.parachute(0).unwrap().armed);
            assert!(flight.stage());
            assert!(flight.parachute(0).unwrap().armed);
        }
    }
}
