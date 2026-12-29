"""Untimed copy only. Check each real hit and perturb real trial endpoints by one ULP."""
from pathlib import Path
import sys

root = Path(sys.argv[1])
p = root / 'src/debris.rs'
s = p.read_text()
assert not (root / ".git").exists() and not (root / "target").exists()


def replace(key, new):
    global s
    assert s.count(key) == 1, key
    s = s.replace(key, new)


replace('struct Prefix {', '#[derive(Clone)]\nstruct Prefix {')
replace('            self.clone_from(&prefix.piece);', '''            RESUME.set(true);
            self.clone_from(&prefix.piece);''')
replace('                let paired = floor_limit.is_some();', '''                WRITTEN.set(true);
                let paired = floor_limit.is_some();''')
replace('            let settled = self.contact(&mut arc, dt, terrain, applied, measured);', '''
            let settled = self.contact(&mut arc, dt, terrain, applied, measured);
            LOG.with_borrow_mut(|v| v.push((start.to_bits(),until.to_bits(),arc.time.to_bits(),
                self.hull.onset().to_bits(),boundary,settled)));''')
i = s.index('    fn step_piece(')
j = s.index('    fn check_rest(',i)
segments = s[i:j].split('break;')
assert len(segments) == 4
s = s[:i] + ''.join(x + (f'STOP.set({k+1}); break;' if k<3 else '')
                       for k,x in enumerate(segments)) + s[j:]
replace('                // The existing scheduler assigns each slot exactly once.', '''
                LOG.with_borrow_mut(Vec::clear);
                RESUME.set(false);
                WRITTEN.set(false);
                STOP.set(0);''')
replace('''                    slot.as_deref_mut().map(|s| (prefixes.sequence, s)),
                );''', '''                    slot.as_deref_mut().map(|s| (prefixes.sequence, s)),
                );
                let used = RESUME.get();
                let stored = WRITTEN.get();
                let actual = LOG.take();
                let stop = STOP.get();
                eprintln!("V,{i},{},{},{},{},{},{},{}",u8::from(used),u8::from(stored),
                    actual.len(),stop,piece.time,self.time,piece.instances.len());
                if used || stored {
                    let value = slot.as_deref().unwrap().as_ref().unwrap();
                    let begin = &start.debris[i];
                    if used {
                        let (fresh, events, why, reused) = audit_trial(begin,&self.terrain,self.time,paired,None);
                        assert!(!reused);
                        assert!(events.len()>=3);
                        assert_eq!(events[2].2,value.arc.time.to_bits());
                        assert_eq!(actual,events[3..]);
                        assert_eq!(why,stop);
                        audit_same(piece,&fresh);
                    } else if CHECKS.fetch_add(1,std::sync::atomic::Ordering::Relaxed)<32 {
                        let end = value.arc.time;
                        let middle = (f64::from_bits(actual[1].2)+end)*0.5;
                        for (which,target) in [middle,end.next_down(),end,end.next_up(),self.time].into_iter().enumerate() {
                            let (fresh,events,why,_) = audit_trial(begin,&self.terrain,target,paired,None);
                            let (again,path,reason,reused) = audit_trial(begin,&self.terrain,target,paired,Some(value));
                            assert_eq!(reused,target>end);
                            assert_eq!(path,events[if reused {3} else {0}..]);
                            assert_eq!(why,reason);
                            audit_same(&fresh,&again);
                            eprintln!("C,{i},{which},{target},{end},{reused},{why},{}",events.len());
                        }
                        // Dirty lifetime and alternate participant eligibility.
                        let mut stale = value.clone();
                        stale.sequence = usize::MAX;
                        stale.piece.pos = Vec3::ZERO;
                        for (participant,record) in [(paired, &stale),(!paired,value)] {
                            let (fresh,events,why,_) = audit_trial(begin,&self.terrain,self.time,participant,None);
                            let (again,path,reason,reused) = audit_trial(begin,&self.terrain,self.time,participant,Some(record));
                            assert!(!reused);
                            assert_eq!(events,path);
                            assert_eq!(why,reason);
                            audit_same(&fresh,&again);
                        }
                    }
                }''')
s += '''
static CHECKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
type Events = Vec<(u64,u64,u64,u64,Option<Boundary>,bool)>;
thread_local! {
    static LOG: std::cell::RefCell<Events> = std::cell::RefCell::new(Vec::new());
    static STOP: std::cell::Cell<usize> = std::cell::Cell::new(0);
    static WRITTEN: std::cell::Cell<bool> = std::cell::Cell::new(false);
    static RESUME: std::cell::Cell<bool> = std::cell::Cell::new(false);
}

fn audit_same(a:&Debris,b:&Debris) {
    assert!(bincode::serialize(a).unwrap()==bincode::serialize(b).unwrap());
    assert!(format!("{a:?}")==format!("{b:?}"));
}

fn audit_trial(from:&Debris,terrain:&Terrain,target:f64,paired:bool,previous:Option<&Box<Prefix>>) ->
    (Debris,Events,usize,bool) {
    LOG.with_borrow_mut(Vec::clear);
    STOP.set(0);
    RESUME.set(false);
    let mut body = from.clone();
    let mut slot = previous.cloned();
    let sequence = slot.as_ref().map_or(0,|v| if v.sequence==usize::MAX {0} else {v.sequence});
    let saved = if previous.is_some(){Some((sequence,&mut slot))} else {None};
    body.step_piece(target,terrain,None,paired.then_some(target),saved);
    (body,LOG.take(),STOP.get(),RESUME.get())
}
'''
p.write_text(s)
p = root / 'examples/saturn_crash.rs'
p.write_text(p.read_text().replace('for tick in 0..ticks {','for tick in 0..ticks { eprintln!("T,{tick}");'))
