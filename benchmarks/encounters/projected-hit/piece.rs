// Snapshot the two views of terrain from the actual incoming substep.
// Attach the data to that trial's hull, never a process-wide body ID.
use intercraft::study::projected as trace;
let observe = trace::watch(self.props.mass) && self.hull.solids().len()==1;
let read = |d: &Self, a: Arc, phase: &str| {
    let b = d.attitude.basis;
    let spin = b.world(d.attitude.omega(d.props.inertia));
    let s = &d.hull.solids()[0];
    let piece = intercraft::placed(s.piece,d.hull.pose(s.slot),d.props.center,b);
    let path = crate::encounter::Path {
        center: a.world().r, velocity: a.world().v, spin, piece,
    };
    let pose = trace::pose(path,b,d.props);
    let radial = trace::radial(full,terrain,a.time,a.local.r,piece);
    format!("step,{phase},{start},{},{dt},{energetic},{},{},{},{},{},{pose},{radial}",
        a.time,trace::journal(full),trace::journal(terrain),d.hull.onset(),
        d.hull.push_epoch(),d.earthworks.len())
};
if observe {
    let free = read(self,arc,"free");
    self.hull.history.push(free);
}
// CONTACT
if observe {
    let ground = read(self,arc,"ground");
    self.hull.history.push(ground);
}
