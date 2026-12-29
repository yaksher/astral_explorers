"""Instrument a private export, never a checkout."""
import json
from pathlib import Path
import subprocess
import sys

HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/'ledger'))
from export import need,digest
from inject import patch

BASE='3b68dffb29e2d50e5e9abf94077a278dd1422068'
SOURCE=['src','examples','Cargo.toml','Cargo.lock','build.rs','native','content/*.toml',
        'content/terrain/*.dem','content/terrain/*.sea','content/terrain/*.tile',
        'benchmarks/orbit','benchmarks/air','benchmarks/rover','benchmarks/spaceplane']


def inject(root):
    root.mkdir()
    with subprocess.Popen(['git','archive',BASE,*SOURCE],stdout=subprocess.PIPE) as p:
        subprocess.run(['tar','-xf','-','-C',root],stdin=p.stdout,check=True)
        need(p.wait()==0,'archive failed')
    patch(root)

    def edit(file,*changes,append=None):
        path=root/'src'/(file+'.rs')
        s=path.read_text()
        for key,new in changes:
            need(s.count(key)==1, f'unknown {file} hook {key}')
            s=s.replace(key,new)
        if append:
            s+='\n'+(HERE/append).read_text()
        path.write_text(s)

    edit('flight',('mod debris;', 'pub(crate) mod debris;'),
         ('        let until = sweep.limit(start, until, !active, approach);',
          '''        let until = sweep.limit(start, until, !active, approach);
        debris::ledger::path(until);'''))
    edit('observer',('    time::Instant,',''),
        ('static EPOCH: OnceLock<Instant> = OnceLock::new();','static ORDER: AtomicU64 = AtomicU64::new(1);'),
        ('EPOCH.get_or_init(Instant::now).elapsed().as_nanos() as u64','ORDER.fetch_add(1,Relaxed)'),
        ('    run(p);','    SLOT.set(i as u64+1);\n    run(p);\n    SLOT.set(0);'),append='detail.rs')
    edit('displacement',append='cell.rs')
    edit('splash',('        let mut rate = 0.;','''        let mut rate = 0.;
        let mut peak: f64=0.;
        let (mut rect,mut round)=(0,0);'''),
        ('                let load = liquid.load(element, flow, gravity);','''                let (v,is_round)=element.cap_support(flow,local(up));
                peak=peak.max(v);
                if is_round {round+=1;} else {rect+=1;}
                let load = liquid.load(element, flow, gravity);'''),
        ('        Some(Immersion {','''        super::debris::ledger::sample(volume,crossing,peak,rate,rect,round);
        Some(Immersion {'''))
    edit('ground',('            contact.min(0.01 / rate)','''            super::debris::ledger::sweep(contact,0.01/rate,20./speed);
            contact.min(0.01 / rate)'''))
    edit('airframe',('        if drive * h.powi(3) > loss {','''        crate::flight::debris::ledger::panel([loss/response,TURN/w2.sqrt(),(TURN/a2.sqrt()).sqrt(),(loss/drive).cbrt()]);
        if drive * h.powi(3) > loss {'''))
    edit('debris',('pub(super) mod ledger;', 'pub(crate) mod ledger;'),
        ('            let terrain = terrain.for_contact(self.high_energy(arc));','''            ledger::reset_caps();
            let terrain = terrain.for_contact(self.high_energy(arc));'''),
        ('            // Resolve rapid burn-up','''            let primary=cap;
            let kind=if transient || self.crush.forming() || self.gear.requested() || force>0. || old.in_air() {1}
                else if target-start>2. && !self.thermal.active() && self.frame.as_ref().is_none_or(|f|f.stress.utilization<1.) {2} else {0};
            let abl=if ablation>0. {0.05*self.mass()*meteors::ABLATION_J_PER_KG/ablation} else {f64::INFINITY};
            let passive=self.instances.len()==1 && self.frame.is_none() && !transient && force==0.
                && !self.crush.forming() && !self.gear.requested() && ablation==0.;
            // Resolve rapid burn-up'''),
        ('            let mut dt = arc.time - start;','''            let first=ledger::boundary(boundary);
            let first_path=ledger::last_path();
            let first_end=arc.time;
            let mut material=f64::INFINITY;
            let mut dt = arc.time - start;'''),
        ('                changed = true;\n                seized =', '''                material=start+accepted;
                changed = true;
                seized ='''),
        ('            ledger::segment(changed,','''            ledger::caps(self,passive,changed,kind,first,ledger::boundary(boundary),
                [start,target,primary,abl,cap,self.feed.duration,max_air_step,until,trial.end,first_path,
                 first_end,material,ledger::last_path(),arc.time]);
            ledger::segment(changed,'''),
        ('            let trial = predict(until);','            let trial = predict(until);\n            let prediction=trial.end;'),
        ('max_air_step,until,trial.end,first_path','max_air_step,until,prediction,first_path'))
    manifest={str(p.relative_to(root)):digest(p) for p in sorted(root.rglob('*')) if p.is_file()}
    (root/'files.json').write_text(json.dumps(manifest,sort_keys=True,indent=2)+'\n')


if __name__=='__main__':
    inject(Path(sys.argv[1]))
