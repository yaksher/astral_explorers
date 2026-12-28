//! Row zero fires last. Keep assignments on the physical attachment so a
//! stack insertion, removal or symmetry edit cannot retarget a stage icon.
use super::assembly::Location::*;
use super::*;

impl Craft {
    pub fn logical_len(&self) -> usize {
        self.stack.len() + self.rings.iter().map(Ring::len).sum::<usize>()
    }
    pub(super) fn action_stage(&self, index: usize) -> Option<u8> {
        match self.locate(index)? {
            Center(i) => self.stack[i].stage,
            Side(b, i) => self.rings[b].stack[i].stage,
            Rail(b) => self.rings[b].rail_stage,
        }
    }
    pub(super) fn set_action_stage(&mut self, index: usize, stage: Option<u8>) {
        match self.locate(index).expect("attached staging action") {
            Center(i) => self.stack[i].stage = stage,
            Side(b, i) => self.rings[b].stack[i].stage = stage,
            Rail(b) => self.rings[b].rail_stage = stage,
        }
    }
    pub(super) fn validate_sequence(&self) -> Result<(), &'static str> {
        if self.stage_count as usize > MAX_STAGES {
            return Err("Too many stages");
        }
        // The logical rows are already stored in order: central pieces,
        // then each ring's optional rail and side pieces. Preserve the
        // stage-before-pose check for each row without repeated searches.
        let check = |part: Part, stage: Option<u8>, pose: Pose| {
            if let Some(row) = stage
                && (row >= self.stage_count || !part.stageable())
            {
                return Err("Invalid stage assignment");
            }
            if !pose.valid() {
                return Err("Invalid part transform");
            }
            Ok(())
        };
        for piece in &self.stack {
            check(piece.part, piece.stage, piece.pose)?;
        }
        for ring in &self.rings {
            if let Some(part) = ring.rail {
                check(part, ring.rail_stage, ring.rail_pose)?;
            }
            for piece in &ring.stack {
                check(piece.part, piece.stage, piece.pose)?;
            }
        }
        Ok(())
    }
    pub fn custom_staging(&self) -> bool {
        self.stage_count != 0
    }
    pub fn auto_staging(&self) -> Self {
        let mut next = self.clone();
        next.stage_count = 0;
        next.remap_floating_stages(|_| None);
        for index in 0..next.logical_len() {
            next.set_action_stage(index, None)
        }
        next
    }
    fn with_rows(
        &self,
        rows: &[Vec<usize>],
        remap: impl Fn(usize) -> usize,
    ) -> Result<Self, &'static str> {
        if rows.is_empty() || rows.len() > MAX_STAGES {
            return Err("Stage limit reached");
        }
        let mut next = self.clone();
        next.stage_count = rows.len() as u8;
        // Manual-only fairings have no icon in rows. Keep their saved row
        // in sync so toggling staged release back on restores the assignment.
        for piece in &mut next.stack {
            if piece.config.fairing.is_some_and(|f| !f.staged) {
                piece.stage = piece.stage.map(|row| remap(usize::from(row)) as u8);
            }
        }
        next.remap_floating_stages(|row| {
            (row < self.stage_count).then(|| remap(usize::from(row)) as u8)
        });
        for (row, actions) in rows.iter().enumerate() {
            for &index in actions {
                next.set_action_stage(index, Some(row as u8))
            }
        }
        next.validate_sequence()?;
        Ok(next)
    }
    pub fn insert_stage(&self, row: usize) -> Result<Self, &'static str> {
        let mut rows = self.stage_rows();
        if row > rows.len() {
            return Err("Unknown stage");
        }
        rows.insert(row, Vec::new());
        self.with_rows(&rows, |i| i + usize::from(i >= row))
    }
    /// Fold the row into the next activation. The final row folds upward.
    pub fn remove_stage(&self, row: usize) -> Result<Self, &'static str> {
        let mut rows = self.stage_rows();
        if rows.len() <= 1 {
            return Err("Keep at least one stage");
        }
        if row >= rows.len() {
            return Err("Unknown stage");
        }
        let actions = rows.remove(row);
        rows[row.saturating_sub(1)].extend(actions);
        self.with_rows(&rows, |i| if i < row { i } else { i.saturating_sub(1) })
    }
    pub fn assign_stage(&self, index: usize, row: usize) -> Result<Self, &'static str> {
        let mut rows = self.stage_rows();
        if row >= rows.len() {
            return Err("Unknown stage");
        }
        let Some(from) = rows.iter().position(|r| r.contains(&index)) else {
            return Err("Select a stageable part");
        };
        if from == row {
            return Ok(self.clone());
        }
        rows[from].retain(|i| *i != index);
        rows[row].push(index);
        self.with_rows(&rows, |i| i)
    }
    pub fn swap_stages(&self, first: usize, second: usize) -> Result<Self, &'static str> {
        let mut rows = self.stage_rows();
        if first.max(second) >= rows.len() {
            return Err("Unknown stage");
        }
        rows.swap(first, second);
        self.with_rows(&rows, |i| {
            if i == first {
                second
            } else if i == second {
                first
            } else {
                i
            }
        })
    }
}

impl Craft {
    pub fn ring_number(&self, index: usize) -> Option<usize> {
        match self.locate(index)? {
            Rail(b) | Side(b, _) => Some(b + 1),
            Center(_) => None,
        }
    }

    /// Preserve each physical mount and all its actions. Opposing members
    /// remain linked until the player explicitly separates a pair.
    pub fn split_ring(&self, index: usize) -> Result<(Self, usize), &'static str> {
        // Outboard mounts share symmetry with the innermost ring. Split
        // that entire family even when a child was selected.
        let mut b = self.ring_number(index).ok_or("Select a radial group")? - 1;
        while let Some(Side(parent, _)) = self.locate(self.rings[b].host) {
            b = parent;
        }
        let original = &self.rings[b];
        if original.copies < 2 {
            return Err("Already independent");
        }
        let mut source = self.clone();
        source.begin_geometry_edit();
        let mut next = source.clone();
        let size = if original.copies >= 4 { 2 } else { 1 };
        let groups = original.copies / size;
        next.rings[b].copies = size;
        next.rings[b].mirror = false;
        next.inherit_copies();
        for (ring, old) in next.rings.iter_mut().zip(&source.rings) {
            if ring.copies != old.copies {
                ring.keep_link_group(0, groups);
            }
        }
        let root = self.first(b);
        for copy in 1..groups {
            let mut map = vec![None; source.logical_len()];
            let first = next.logical_len();
            for i in 0..original.len() {
                map[root + i] = Some(first + i);
            }
            let start = next.rings.len();
            let mut group = source.rings[b].clone();
            group.copies = size;
            group.mirror = false;
            if !original.mirror {
                group.degrees =
                    (group.degrees + u16::from(copy) * 360 / u16::from(original.copies)) % 360;
            }
            next.rings.push(group);
            next.copy_branches(&source, &mut map);
            for ring in &mut next.rings[start..] {
                if original.mirror {
                    // Bake copy 1 into independent, still right-handed joints.
                    ring.degrees = (360 - ring.degrees) % 360;
                    if let Some(socket) = &mut ring.socket {
                        socket.reflect();
                    }
                    ring.rail_pose = ring.rail_pose.for_copy(true);
                    for p in &mut ring.stack {
                        p.turn = (24 - p.turn) % 24;
                        p.pose = p.pose.for_copy(true);
                    }
                }
                ring.keep_link_group(copy, groups);
            }
        }
        next.validate()?;
        next.finish_geometry_edit();
        Ok((next, index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attached_metadata_validation_preserves_first_error_order() {
        // Oracle: the exact previous index-based traversal, including
        // per-row stage-before-pose precedence.
        fn before(craft: &Craft) -> Result<(), &'static str> {
            if craft.stage_count as usize > MAX_STAGES {
                return Err("Too many stages");
            }
            for i in 0..craft.logical_len() {
                if let Some(row) = craft.action_stage(i)
                    && (row >= craft.stage_count || !craft.part(i).is_some_and(Part::stageable))
                {
                    return Err("Invalid stage assignment");
                }
                if !craft.pose(i).is_some_and(Pose::valid) {
                    return Err("Invalid part transform");
                }
            }
            Ok(())
        }
        let valid =
            Craft::decode("KSP7 1 BaBa 0,90,0,1,1,0,Ba 1,270,0,1,1,0,-;2,0,0,0,0,0,0,0").unwrap();
        let bad_pose = |craft: &mut Craft, index| {
            let dst = match craft.locate(index).unwrap() {
                Center(i) => &mut craft.stack[i].pose,
                Rail(b) => &mut craft.rings[b].rail_pose,
                Side(b, i) => &mut craft.rings[b].stack[i].pose,
            };
            dst.offset[0] = 1001;
        };
        assert_eq!(valid.validate_sequence(), before(&valid));
        for i in 0..valid.logical_len() {
            let mut bad = valid.clone();
            bad_pose(&mut bad, i);
            assert_eq!(bad.validate_sequence(), Err("Invalid part transform"));
            assert_eq!(bad.validate_sequence(), before(&bad));
            for j in 0..valid.logical_len() {
                let mut both = bad.clone();
                both.set_action_stage(j, Some(u8::MAX));
                assert_eq!(both.validate_sequence(), before(&both));
            }
        }
        let mut bad = valid;
        bad.stage_count = u8::MAX;
        bad_pose(&mut bad, 0);
        assert_eq!(bad.validate_sequence(), Err("Too many stages"));
        assert_eq!(bad.validate_sequence(), before(&bad));
    }

    #[test]
    fn splitting_a_nested_motor_keeps_its_hosts_and_actions_together() {
        let mut craft = Craft::empty();
        craft.insert(Core, 0).unwrap();
        let tank = craft.attach(Tank, 0, 0, 0, 4).unwrap();
        let rail = craft.attach(Radial, tank, 15, 0, 4).unwrap();
        let motor = craft.mount(Booster, rail).unwrap();
        let craft = craft
            .insert_stage(1)
            .unwrap()
            .assign_stage(rail, 1)
            .unwrap();
        let (split, selection) = craft.split_ring(motor).unwrap();
        assert_eq!(selection, motor);
        assert_eq!(split.count(), craft.count());
        assert_eq!(split.stage_rows(), [vec![], vec![2, 5], vec![3, 6]]);
        assert_eq!(split.rings[3].host, 4);
        assert_eq!(split.degrees(4), 90);
        assert_eq!(split.degrees(5), 15);
        let positions = split.layout();
        for part in craft.layout() {
            assert!(positions.iter().any(|v| {
                v.part == part.part
                    && v.center()
                        .iter()
                        .zip(part.center())
                        .all(|(a, b)| (a - b).abs() < 1e-5)
            }));
        }
        let split = split.assign_stage(5, 0).unwrap();
        assert_eq!(split.stage_rows()[1], [2]);
        assert_eq!(Craft::decode(&split.encode()).unwrap(), split);
        let (singles, _) = split.split_ring(5).unwrap();
        assert_eq!(singles.copies(3), 2);
        assert_eq!(singles.copies(6), 1);
        assert_eq!(singles.count(), craft.count());
    }

    #[test]
    fn separate_opposing_booster_pairs_and_keep_assignments_through_edits() {
        let mut c = Craft::empty();
        c.insert(Core, 0).unwrap();
        let rail = c.attach(Radial, 0, 0, 0, 4).unwrap();
        let (c, booster) = c
            .placed(Source::New(Booster), Placement::Rail(rail), false)
            .unwrap();
        let (c, _) = c.split_ring(booster).unwrap();
        assert_eq!(c.count(), 9);
        assert_eq!(c.copies(rail), 2);
        assert_eq!(c.degrees(rail + 2), 90);
        assert_eq!(c.ring_number(booster + 2), Some(2));
        let c = c.insert_stage(1).unwrap().assign_stage(rail, 1).unwrap();
        assert_eq!(c.stage_rows(), vec![vec![3], vec![1], vec![2, 4]]);
        assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
        let (c, _) = c
            .placed(
                Source::New(Capsule),
                Placement::Node {
                    index: 0,
                    top: true,
                },
                false,
            )
            .unwrap();
        assert_eq!(c.stage_rows(), vec![vec![4], vec![2], vec![3, 5]]);
        let c = c.swap_stages(0, 1).unwrap();
        assert_eq!(c.stage_rows()[0], vec![2]);
        assert_eq!(
            c.remove_stage(1).unwrap().stage_rows(),
            c.auto_staging().stage_rows()
        );
        assert!(c.assign_stage(1, 1).is_err());
        assert!(c.insert_stage(4).is_err());
        assert!(c.swap_stages(4, 0).is_err());
        assert!(Craft::decode("KSP7 1 Fa;0,0,0,0,0,0,0,0").is_err());
        assert!(Craft::decode("KSP7 1 Da;0,1,0,0,0,0,0,0").is_err());
    }
}
