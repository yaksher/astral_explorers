// Debris::step_piece retains a borrow of the *unfiltered* terrain for the
// accepted substep. Save that exact journal only at the diagnostic epochs.
if self.hull.projections.len() > log_len {
    use std::fmt::Write;
    let row = &mut self.hull.projections[log_len];
    write!(row, ",{high},{},{},", old_coast.is_some(), old_coast == arc.coast).unwrap();
    if self.props.mass == 65936.37 && [
        0.5224926532628957,
        0.5383054258999023,
        0.5383452327324257,
        0.5388637805658643,
        0.5389035920976529,
        0.5416872291585504,
        0.541690617701888,
        0.5875994339752165,
        0.5920148124051637,
    ].contains(&arc.time) {
        for byte in full.encode() {
            write!(row, "{byte:02x}").unwrap();
        }
    }
}
