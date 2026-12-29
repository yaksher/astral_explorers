// Diagnostic export only. One stepped world at a time, four pool workers.
use std::{cell::{Cell, RefCell}, sync::Mutex, time::Instant};

type Row = [u64; 22];
type Groups = [Row; 3]; // single, assembled, parked
type Work = [Groups; 3]; // serial, latest finisher, remaining workers
#[derive(Clone, Copy)]
struct Data {
    work: Work,
    track: [u64; 12],
}
const EMPTY: Data = Data { work:[[[0;22];3];3], track:[0;12] };
struct Tick {
    active: bool,
    pending: Data,
    groups: [Data; 6], // surrounding, accepted, floor, sweep, prefix, internal restart
}
static TICK: Mutex<Tick> = Mutex::new(Tick { active:false,pending:EMPTY,groups:[EMPTY;6] });

fn plus<const N:usize>(a:&mut [u64;N],b:&[u64;N]) {
    for (x,y) in a.iter_mut().zip(b) {*x+=*y;}
}
fn merge(a:&mut Groups,b:&Groups) {
    for (x,y) in a.iter_mut().zip(b) {plus(x,y);}
}
impl Tick {
    fn now(&mut self)->&mut Data {
        if self.active {&mut self.pending} else {&mut self.groups[0]}
    }
}
pub fn begin() {
    let mut t=TICK.lock().unwrap();
    assert!(!t.active);
    t.active=true;
    t.pending.track[0]+=1;
}
pub fn finish(i:usize) {
    let mut t=TICK.lock().unwrap();
    if !t.active {return;}
    let d=std::mem::replace(&mut t.pending,EMPTY);
    let g=&mut t.groups[i];
    plus(&mut g.track,&d.track);
    for (a,b) in g.work.iter_mut().zip(&d.work) {merge(a,b);}
    t.active=i==5;
}
pub fn flush(tick:usize,start:Instant,record:bool) {
    let ns=start.elapsed().as_nanos();
    let mut t=TICK.lock().unwrap();
    assert!(!t.active);
    if record {
        eprintln!("tick,{tick},{ns}");
        for (i,d) in t.groups.iter().enumerate() {
            eprintln!("scope,{tick},{i},{:?}",d.track);
            for (k,g) in d.work.iter().enumerate() {
                for (j,row) in g.iter().enumerate() {
                    if row[0]!=0 {eprintln!("pieces,{tick},{i},{k},{j},{:?}",row);}
                }
            }
        }
    }
    t.groups=[EMPTY;6];
}
pub struct Timer(usize,Instant);
pub fn timer(i:usize)->Timer {Timer(i,Instant::now())}
impl Drop for Timer {
    fn drop(&mut self) {
        let dt=self.1.elapsed().as_nanos() as u64;
        TICK.lock().unwrap().now().track[self.0]+=dt;
    }
}

thread_local! {
    static IN_POOL: Cell<bool> = const { Cell::new(false) };
    static LOCAL: RefCell<Groups> = const { RefCell::new([[0;22];3]) };
    static INNER: Cell<[u64;4]> = const { Cell::new([0;4]) };
}
pub struct Inner(usize,Instant);
pub fn inner(i:usize)->Inner { Inner(i,Instant::now()) }
impl Drop for Inner {
    fn drop(&mut self) {
        let ns=self.1.elapsed().as_nanos() as u64;
        let mut v=INNER.get();
        v[self.0]+=ns;
        v[self.0+1]+=1;
        INNER.set(v);
    }
}
pub struct Piece {
    row:Row,
    class:usize,
    stage:usize,
    since:Instant,
}
impl Piece {
    pub fn new(class:usize,loaded:bool,parts:usize)->Self {
        INNER.set([0;4]);
        let mut row=[0;22];
        row[0]=1;
        row[1]=loaded as u64;
        row[2]=parts as u64;
        Self {row,class,stage:6,since:Instant::now()}
    }
    pub fn add(&mut self,i:usize) {self.row[i]+=1;}
    #[inline(always)]
    pub fn mark(&mut self,stage:usize) {
        let now=Instant::now();
        self.row[self.stage]+=now.duration_since(self.since).as_nanos() as u64;
        self.since=now;
        self.stage=stage;
    }
}
impl Drop for Piece {
    fn drop(&mut self) {
        self.mark(6);
        self.row[18..].copy_from_slice(&INNER.get());
        if IN_POOL.get() {
            LOCAL.with_borrow_mut(|g|plus(&mut g[self.class],&self.row));
        } else {
            plus(&mut TICK.lock().unwrap().now().work[0][self.class],&self.row);
        }
    }
}

#[derive(Default,Clone,Copy)]
pub struct Lane { end:u64, elapsed:u64, work:Groups }
pub fn enter(start:Instant)->u64 {
    assert!(!IN_POOL.replace(true));
    start.elapsed().as_nanos() as u64
}
pub fn leave(lanes:&Mutex<[Lane;4]>,start:Instant,before:u64) {
    let end=start.elapsed().as_nanos() as u64;
    IN_POOL.set(false);
    let i=rayon_core::current_thread_index().unwrap();
    let mut w=lanes.lock().unwrap();
    w[i].end=end;
    w[i].elapsed+=end-before;
    LOCAL.with_borrow_mut(|g| {
        merge(&mut w[i].work,g);
        *g=[[0;22];3];
    });
}
pub fn batch(lanes:[Lane;4],start:Instant) {
    let elapsed=start.elapsed().as_nanos() as u64;
    let mut t=TICK.lock().unwrap();
    let d=t.now();
    let last=(0..4).max_by_key(|&i|lanes[i].end).unwrap();
    d.track[6]+=1;
    d.track[7]+=elapsed;
    d.track[8]+=lanes[last].end;
    d.track[9]+=lanes[last].elapsed;
    for (i,l) in lanes.iter().enumerate(){
        d.track[10]+=l.elapsed;
        merge(&mut d.work[if i==last {1} else {2}],&l.work);
    }
}
