// Insert in Debris::step_piece. These records follow their own trial hull
// through a swap. A rejected trial never enters the accepted log.
let audit_step = (0.87..1.06).contains(&arc.time)
    && (self.props.mass == 23450.73 || (440000.0..650000.0).contains(&self.props.mass));
let read_state = |this:&Self, at:Arc| {
    let basis = this.attitude.basis;
    let props = this.props;
    let spin = basis.world(this.attitude.omega(props.inertia));
    let solid = &this.hull.solids()[0];
    let shape = intercraft::placed(solid.piece,this.hull.pose(solid.slot),props.center,basis);
    format!("{},{}",intercraft::witness::state(props.mass, at.local.r, at.local.v,
        spin,basis,props.inertia.body,props.center),shape.witness())
};
if audit_step {
    let free = read_state(self,arc);
    self.hull.projections.push(format!("@free,{},{dt},{high},{free}",arc.time));
}
