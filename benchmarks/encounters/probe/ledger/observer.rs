// Included only in the exported probe. Units are monotonic ns and exact f64 bits.
use super::*;
use std::{
    cell::{Cell,RefCell},
    sync::{OnceLock,atomic::{AtomicU64,Ordering::Relaxed}},
    time::Instant,
};

static EPOCH: OnceLock<Instant> = OnceLock::new();
static TICK: AtomicU64 = AtomicU64::new(u64::MAX);
static TRIAL: AtomicU64 = AtomicU64::new(0);
static BATCH: AtomicU64 = AtomicU64::new(0);
static CUT: AtomicU64 = AtomicU64::new(0);
thread_local! {
    static OUTPUT: RefCell<Vec<u64>> = RefCell::new(Vec::with_capacity(1<<18));
    static CLAIM: Cell<u64> = const {Cell::new(0)};
    static DETAIL: Cell<Option<Detail>> = const {Cell::new(None)};
}

fn clock() -> u64 { EPOCH.get_or_init(Instant::now).elapsed().as_nanos() as u64 }
fn record(code:u8, values:&[u64]) {
    OUTPUT.with_borrow_mut(|buffer| {
        buffer.extend([code as u64,values.len() as u64,TICK.load(Relaxed),
                       TRIAL.load(Relaxed),BATCH.load(Relaxed)]);
        buffer.extend_from_slice(values);
    });
}
fn take() -> Vec<u64> {OUTPUT.take()}
impl Flight {
    pub fn ledger_begin(&mut self,tick:usize) {
        TICK.store(tick as u64,Relaxed);
        self.ledger_ship=1;
        for (i,s) in self.companions.iter_mut().enumerate() {s.ledger_ship=i+2;}
        self.ledger_world(0);
    }
    pub fn ledger_world(&self,after:usize) {
        record(b'W', &[after as u64,self.time.to_bits(),self.companions.len() as u64,self.debris.len() as u64]);
        for (i,d) in self.debris.iter().enumerate() {
            record(b'P', &[after as u64,i as u64,d.ledger_tag,d.time.to_bits(),d.born_at.to_bits()]);
        }
    }
    pub fn ledger_flush() {
        use std::io::Write;
        let file = std::fs::File::create_new(std::env::var_os("PROBE_ROWS").unwrap()).unwrap();
        let mut w=std::io::BufWriter::new(file);
        let mut logs=vec![take()];
        if let Some(Some(pool)) = parallel::POOL.get() { logs.extend(pool.broadcast(|_| take())); }
        for buf in logs {
            let mut r=&buf[..];
            while !r.is_empty() {
                let n=r[1] as usize+5;
                write!(w,"{}",r[0] as u8 as char).unwrap();
                for v in &r[2..n] { write!(w,",{}",v).unwrap(); }
                writeln!(w).unwrap();
                r=&r[n..];
            }
        }
        w.flush().unwrap();
    }
}

// Sequence of constructions, not an accepted ID. Only an observed roster
// may establish where a result appears. The retained half gets a new tag.
pub fn cut(piece:&Debris,ship:usize,parent:u64,row:usize,mask:&Slots,shared:&Slots,keep:bool) -> u64 {
    let tag=CUT.fetch_add(1,Relaxed)+1;
    record(b'C', &[tag,ship as u64,parent,row as u64,keep as u64,piece.time.to_bits(),
                   piece.born_at.to_bits(),piece.instances.len() as u64]);
    for (i,src) in mask.iter().enumerate() {
        let part=&piece.instances[i];
        record(b'M', &[tag,i as u64,src as u64,part.index as u64,part.column as u64,shared.contains(src) as u64]);
    }
    tag
}

pub fn trial(start:f64,target:f64,check:bool) {
    TRIAL.fetch_add(1,Relaxed);
    record(b'T', &[start.to_bits(),target.to_bits(),check as u64]);
}
pub fn result(end:f64,probe:Result<(),f64>) {
    record(b'R', &[end.to_bits(),probe.is_err() as u64,probe.err().unwrap_or(0.).to_bits()]);
}
pub fn outcome(why:u64,at:f64) { record(b'D', &[why,at.to_bits()]); }
pub fn refine(id:usize,target:f64,p:&Debris) {
    record(b'X', &[id as u64,p.ledger_tag,target.to_bits(),p.time.to_bits(),p.ground_onset().to_bits()]);
}

fn flags(p:&Debris) -> u64 {
    u64::from(p.frame.is_some()) | (u64::from(p.natural())<<1)
        | (u64::from(p.parked())<<2) | (u64::from(p.feed.can_rupture())<<3)
        | (u64::from(p.feed.thrust>0.)<<4) | (u64::from(p.thermal.active())<<5)
        | (u64::from(p.crush.forming())<<6) | (u64::from(p.gear.requested())<<7)
        | (u64::from(p.body.is_solid())<<8) | (u64::from(p.failed())<<9)
        | (u64::from(!p.earthworks.is_empty())<<10)
}
pub fn begin(world:&Flight,trial:&Flight,participants:&Slots) {
    BATCH.fetch_add(1,Relaxed);
    let first=1+world.companions.len();
    for (i,p) in world.debris.iter().enumerate() {
        record(b'S', &[i as u64,p.ledger_tag,p.born_at.to_bits(),p.time.to_bits(),
              p.instances.len() as u64,flags(p),participants.contains(first+i) as u64,
              world.supports.involves(first+i) as u64,p.ground_onset().to_bits()]);
    }
    record(b'B', &[world.time.to_bits(),trial.time.to_bits(),first as u64,
        trial.companions.len() as u64+1,world.debris.len() as u64,
        parallel::active() as u64,world.terrain.revision() as u64,clock()]);
}
pub fn done(out:Result<Option<f64>,f64>) {
    let (code,t)=match out {Ok(None)=>(0,0.),Ok(Some(t))=>(1,t),Err(dt)=>(2,dt)};
    record(b'E', &[code,t.to_bits(),clock()]);
}
pub fn stop(i:usize) { record(b'I', &[i as u64]); }
pub fn claim() {CLAIM.set(clock());}
pub fn signal(i:usize,first:bool) {record(b'H', &[i as u64,clock(),first as u64]);}
pub fn join() {record(b'Q', &[clock()]);}

#[derive(Clone,Copy,Default)]
struct Detail {segments:u64, material:u64, shortened:u64, ground:u64, reason:u64, replan:u64}
pub fn segment(active:bool,ground:bool) {
    if let Some(mut d)=DETAIL.get() {
        d.segments+=1;
        d.material+=active as u64;
        d.ground+=ground as u64;
        DETAIL.set(Some(d));
    }
}
pub fn shortened() {if let Some(mut d)=DETAIL.get(){d.shortened+=1;DETAIL.set(Some(d));}}
pub fn replan() {if let Some(mut d)=DETAIL.get(){d.replan+=1;DETAIL.set(Some(d));}}
pub fn exit(reason:u64) {if let Some(mut d)=DETAIL.get(){d.reason=reason;DETAIL.set(Some(d));}}

pub fn job(i:usize,p:&mut Debris,target:f64,pass:u64,limit:Option<f64>,run:impl FnOnce(&mut Debris)) {
    let worker=rayon_core::current_thread_index().map_or(0,|w| w+1);
    let start=p.time;
    let tag=p.ledger_tag;
    DETAIL.set(Some(Detail::default()));
    let claim=CLAIM.take();
    let t0=clock();
    run(p);
    let t1=clock();
    let d=DETAIL.take().unwrap();
    record(b'J', &[i as u64,tag,pass,worker as u64,claim,t0,t1,start.to_bits(),target.to_bits(),
        p.time.to_bits(),p.ground_onset().to_bits(),flags(p),d.segments,d.material,d.shortened,
        d.ground,d.reason,d.replan,limit.unwrap_or(0.).to_bits()]);
}
