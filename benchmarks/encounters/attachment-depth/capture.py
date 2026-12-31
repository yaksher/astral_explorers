"""Compile the private model-457 attachment observer and replay both controls."""
from pathlib import Path
import sys

HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/'impact-depth'))
import record

BASE=record.overlay
OUT=record.REPO/'dist/14-attachment-depth'


def change(text,anchor,new):
    assert text.count(anchor)==1,(anchor,text.count(anchor))
    return text.replace(anchor,new)


def overlay(source):
    BASE(source)
    path=source/'witness.rs'
    code=path.read_text()
    code=change(code,'    clock: Log,','    audit: Log,\n    clock: Log,')
    code=change(code,'        clock: log(', '        audit: log("audit.csv",""),\n        clock: log(')
    code=change(code,'t.clock, t.shapes','t.audit, t.clock, t.shapes')
    a='            for log in &view.hull.projections {'
    code=change(code,a,a+'''
                if let Some(entry)=log.strip_prefix('@') {
                    if phase=="accepted" {
                        writeln!(s.audit,"{seq},{id},{entry}").unwrap();
                    }
                    continue;
                }
                if tick>0 || phase!="accepted" {continue}''')
    code=change(code,'            let fold = folds.get(slot)',
                '''            if !matches!(member.index,15|16){continue}
            let fold = folds.get(slot)''')
    path.write_text(code)
    path=source/'structure.rs'
    path.write_text(path.read_text()+'\npub(crate) use transient::sleeve;\n')
    path=source/'transient.rs'
    code=path.read_text()
    a='        let mut bounds = [0_f64; 2];'
    code=change(code,a,(HERE/'clone.rs').read_text()+a)
    a='        let prepared_h = step_size;'
    code=change(code,a,'''        step_size /= sleeve::GRID.get().max(1) as f64;
'''+a)
    def log(phase):
        return f'''            sleeve::log(stack,watched,"{phase}",elapsed,h,dt,coupled.is_some(),
              refine,initial,remaining,fraction,work,x,v,a,state.history,state.damage,
              masses,tail,loads,&self.pose);
'''
    a='            stress.pulse_work += work;'
    code=change(code,a,log('start')+a)
    a='            stress.damping_loss += step.commit(h, x, v, a);'
    code=change(code,a,a+'\n'+log('commit'))
    a='            elapsed += h;'
    code=change(code,a,log('material')+a)
    a='                project(stack, masses, &relief, v, Deflection::default());\n                break;'
    code=change(code,a,a.replace('                break;',log('fit')+'                break;'))
    path.write_text(code+'\n'+(HERE/'sleeve.rs').read_text())
    path=source/'contact.rs'
    code=change(path.read_text(),'if gap < -0.001 || (local.r - unprojected).len() > 0.001 {',
                'if time<0.027 {')
    path.write_text(code+'\n'+(HERE/'hull.rs').read_text())
    path=source/'flight.rs'
    code=path.read_text()
    a='                let mut interval = self.ground.hulls[row].response_interval('
    code=change(code,a,'''                crate::craft::structure::sleeve::begin(self.ground.hulls[row].pair_slots(old.time));
'''+a)
    a='                self.stress = response;'
    code=change(code,a,a+'''
                self.ground.hulls[row].pair_result(old.time,&self.structure.rig);''')
    a='            self.contact_step(elapsed, applied, high_energy, rim.as_ref());'
    def ship(stage):
        return f'''            self.ground.hulls[self.stages.len()-1].pair_pose("{stage}",old.time,
                self.time,self.pos,self.vel,props.mass);
'''
    code=change(code,a,ship('free')+a+'\n'+ship('bed'))
    path.write_text(code)
    path=source/'debris.rs'
    code=path.read_text()
    a='                let accepted = frame.advance('
    code=change(code,a,'''                crate::craft::structure::sleeve::begin(self.hull.pair_slots(old.time));
'''+a)
    a='                seized = std::mem::take(&mut frame.stress.seized);'
    code=change(code,a,'''                self.hull.pair_result(old.time,&frame.structure.rig);
'''+a)
    def debris(stage):
        return f'''            self.hull.pair_pose("{stage}",old.time,arc.time,
                    arc.world().r,arc.world().v,self.props.mass);
'''
    a='            let log_len = self.hull.projections.len();'
    code=change(code,a,debris('free')+a)
    a='            // Only an unpublished sweep can stop here.'
    code=change(code,a,debris('bed')+a)
    path.write_text(code)
    out=source.parents[2]
    (out/'structure.sha256').write_text(''.join(
        f'{record.sha(source/name)}  {name}\n' for name in ['transient.rs','structure.rs']))


def main():
    action,name=sys.argv[1:]
    folder=(OUT/name).resolve()
    assert folder.parent==OUT
    OUT.mkdir(parents=True,exist_ok=True)
    (OUT/'.gitignore').write_text('*\n')
    if action=='build':
        record.overlay=overlay
        record.build('after',folder)
    elif action=='run':
        record.run('after',folder,'0,1,2')
        for speed in [250,500]:
            a,b=[folder/f'{speed}-{n}'/'audit.csv' for n in [1,4]]
            assert record.sha(a)==record.sha(b)
    else:
        raise ValueError(action)


if __name__=='__main__':
    main()
