// A segment starts before torque and ends after the last (possibly retried)
// path search. Non-probe steps have no job, even when the prior batch ID lingers.
thread_local! {
    static SLOT: Cell<u64> = const {Cell::new(0)};
    static WATER: Cell<Option<(f64,f64,f64,f64,u64,u64)>> = const {Cell::new(None)};
    static SWEEP: Cell<[f64;3]> = const {Cell::new([f64::INFINITY;3])};
    static PANEL: Cell<[f64;4]> = const {Cell::new([f64::INFINITY;4])};
}
pub fn sample(volume:f64, speed:f64, tight:f64, rate:f64, rect:u64, round:u64) {
    WATER.set(Some((volume,speed,tight,rate,rect,round)));
}
pub fn sweep(contact:f64,turn:f64,travel:f64) { SWEEP.set([contact,turn,travel]); }
pub fn panel(v:[f64;4]) { PANEL.set(v); }
pub fn reset_caps() {
    WATER.set(None);
    SWEEP.set([f64::INFINITY;3]);
    PANEL.set([f64::INFINITY;4]);
}
pub fn boundary(b:Option<Boundary>) -> u64 {
    match b {None=>0,Some(Boundary::Ground)=>1,Some(Boundary::Pressure)=>2,Some(Boundary::Radial(_))=>3}
}
pub fn caps(p:&Debris, passive:bool, changed:bool, kind:u64, first:u64, last:u64, numbers:[f64;14]) {
    if !matches!(TICK.load(Relaxed),0|32|33|45|47|101|102|169) { return; }
    let (volume,speed,tight,rate,rect,round)=WATER.get().unwrap_or((-1.,0.,0.,0.,0,0));
    assert_eq!(p.attitude.water.is_some(),volume>=0.);
    let mut row=[0;37];
    row[..12].copy_from_slice(&[SLOT.get(),p.ledger_tag,p.instances.len() as u64,
        p.instances[0].part.spec().code as u64,passive as u64,changed as u64,kind,first,last,rect,round,
        DETAIL.get().map_or(0,|d|d.segments+1)]);
    for (out,x) in row[12..].iter_mut().zip(numbers.into_iter().chain(SWEEP.get()).chain(PANEL.get())
        .chain([volume,speed,tight,rate])) { *out=x.to_bits(); }
    record(b'Y',&row);
}
thread_local! {static PATH: Cell<f64> = const {Cell::new(0.)};}
pub fn path(t:f64) {PATH.set(t);}
pub fn last_path()->f64 {PATH.get()}
