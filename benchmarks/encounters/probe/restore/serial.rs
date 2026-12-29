// Append in flight::debris. Scratch-only. No observer or queue input.
// Return before finish, so the full roster can be checked on both sides of it.
impl Flight {
    pub(crate) fn isolate_roster(
        &mut self, pool: &mut super::contact::RestoreShapes,
        factors: &mut crate::craft::structure::RestoreFactors,
    ) {
        for piece in &mut self.debris {
            piece.hull.isolate_shape(pool);
            if let Some(frame) = &mut piece.frame { factors.isolate(&mut frame.structure); }
        }
    }
    pub(crate) fn reference_floor(
        &mut self, world: &Flight, mask: &Slots
    ) -> (Option<usize>, Result<Option<f64>, f64>) {
        assert!(!world.companions.is_empty() && !self.has_docks());
        assert_eq!(world.debris.len(), self.debris.len());
        let end = self.time;
        assert!(end > world.time && end.is_finite());
        for slot in (0..self.debris.len()).rev() {
            let paired = mask.contains(world.companions.len() + 1 + slot);
            let d = &mut self.debris[slot];
            let limit = if paired { Some(end) } else { None };
            d.step_piece(end, &self.terrain, None, limit);
            assert!(d.time.is_finite() && d.time <= end);
            if d.time != end {
                let decision = if paired && d.ground_onset() > world.time {
                    Err(d.time - world.time)
                } else {
                    Ok(Some(d.time))
                };
                return (Some(slot), decision);
            }
        }
        (None, Ok(None))
    }
}

// Run on joined immutable snapshots. Include both sides of the clone boundary
// in one identity domain. The caller checks the independent envelope gate too.
pub(crate) fn check_floor_pair(
    a: (&Flight, &Flight, &Slots, &(Option<usize>, Result<Option<f64>, f64>)),
    b: (&Flight, &Flight, &Slots, &(Option<usize>, Result<Option<f64>, f64>)),
) -> (usize, usize) {
    let mut c = crate::restore::Check::default();
    c.child("participants", 0, a.2, b.2);
    c.child("outcome", 0, a.3, b.3);
    for (i, (left, right)) in [(a.0, b.0), (a.1, b.1)].into_iter().enumerate() {
        c.child("time", i, &left.time, &right.time);
        c.child("companion count", i, &left.companions.len(), &right.companions.len());
        c.child("roster", i, &left.debris, &right.debris);
    }
    c.finish()
}
