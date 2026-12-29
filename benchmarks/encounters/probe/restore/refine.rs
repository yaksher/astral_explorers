// Append in flight::intercraft. Consumers compare real vs reference at each
// read synchronously or retain isolated field-complete snapshots, never pointers.
pub(crate) trait RestoreReads {
    fn visit(&mut self, pair: usize, side: usize, id: usize);
    fn read(&mut self, slot: usize, translated: usize, from: &Debris, probe: &Debris, onset: f64);
    fn before_step(&mut self, pass: usize, time: f64, cloned: &Debris);
    fn after_step(&mut self, pass: usize, stepped: &Debris, onset: f64, retry: bool);
}
pub(crate) fn reference_refine(
    pairs: &[[usize; 2]], world: &Flight, trial: &mut Flight,
    duration: f64, reads: &mut impl RestoreReads,
) -> f64 {
    let mut t = world.time + duration;
    if !(t > world.time && t < trial.time && trial.time - t <= FLEX_INTERVAL) {
        return duration;
    }
    let first = world.companions.len() + 1;
    for (row, pair) in pairs.iter().enumerate() {
        for (side, &id) in pair.iter().enumerate() {
            reads.visit(row, side, id);
            if id < first { continue; }
            let slot = id - first;
            let mapped = 1 + trial.companions.len() + slot;
            let from = &world.debris[slot];
            let probe = &mut trial.debris[slot];
            let onset = probe.ground_onset();
            reads.read(slot, mapped, from, probe, onset);
            if onset != t { continue; }
            for pass in 0..12 {
                probe.clone_from(from);
                reads.before_step(pass, t, probe);
                probe.step_to(t, &world.terrain);
                let next = probe.ground_onset();
                let retry = !(next <= world.time || next >= t || t - next > FLEX_INTERVAL);
                reads.after_step(pass, probe, next, retry);
                if !retry { break; }
                t = next;
            }
            return t - world.time;
        }
    }
    t - world.time
}
