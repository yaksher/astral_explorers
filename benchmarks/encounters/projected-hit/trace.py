"""Private observer on the unchanged cf83fe46 overlay and its exact game archive."""
import inspect
from pathlib import Path
import subprocess as sp
import sys

HERE = Path(__file__).resolve().parent
# Keep this study's local modules ahead of the sibling verifier.
sys.path.insert(1, str(HERE.parent / 'span-guard'))
import run as guard

OUT = guard.ROOT / 'dist/20-projected-hit'
REV = 'cf83fe4662683d5fcbae61cfb6bffc5e1fd4a42d'


def insert(path, old, new):
    code = path.read_text()
    assert code.count(old) == 1, (path, old, code.count(old))
    path.write_text(code.replace(old, new))


def hook(src):
    path = src / 'study.rs'
    path.write_text(path.read_text() + '\n#[path="projected.rs"] pub(in crate::flight) mod projected;\n')
    (src / 'projected.rs').write_bytes((HERE / 'projected.rs').read_bytes())
    shape = sp.check_output(['git','show','73b15770:benchmarks/encounters/impact-depth/shape.rs'],
                            cwd=guard.ROOT, text=True)
    with (src / 'encounter.rs').open('a') as f:
        f.write(shape[shape.rindex('impl Piece {'):])
    path = src / 'contact.rs'
    for key, extra in [
        ('pub(super) struct Hull {', '\n    #[serde(skip)] pub(super) history: Vec<String>,'),
        ('reuse_clone!(Hull {', '\n    history,'),
        ('            transient_pose: false,', '\n            history: Vec::new(),'),
        ('pub(super) fn begin_motion(&mut self) {', '\n        self.history.clear();'),
        ('        let previous = self.stamp.take();', '''
        let (old_r, old_v, old_push, old_onset) = (local.r, local.v, self.last_push, self.onset);'''),
        ('        attitude.momentum = attitude.momentum + basis.world(total.torque);',
         (HERE / 'floor.rs').read_text())]:
        insert(path, key, key + extra)
    key = '    pub(super) fn onset(&self) -> f64 {'
    insert(path, key, '    pub(super) fn push_epoch(&self)->f64 { self.last_push }\n'+key)
    path = src / 'debris.rs'
    key = '            let terrain = terrain.for_contact(self.high_energy(arc));'
    insert(path, key, '            let (full, energetic) = (terrain, self.high_energy(arc));\n'+key)
    key = '            let settled = self.contact(&mut arc, dt, terrain, applied, measured, rim.as_ref());'
    insert(path, key, (HERE/'piece.rs').read_text().replace('// CONTACT', key))
    key = '            let excavated = self.resolve_earthworks();'
    insert(src / 'flight.rs', key, '''            intercraft::study::projected::edits(self,"before");
            let excavated = self.resolve_earthworks();
            intercraft::study::projected::edits(self,"after");''')
    path = src / 'intercraft.rs'
    key = '                let mut trial = self.motion_snapshot(world, &step, warp, previous);'
    insert(path, key, '                study::projected::arm(world);\n' + key)
    key = '                    if hit.time < earliest - 1e-10 {'
    insert(path, key, '''                    if ids==[27,29] && study::projected::live() {
                        study::projected::predict(start,end,dt,hit,links.as_ref(),[x.path,y.path]);
                    }
''' + key)
    key = '                            } else if start + t > start {'
    insert(path, key, key+'''
                                if study::projected::live() {
                                    study::projected::rows("proposed",&self.contacts);
                                    study::projected::probes(self,world,t,warp);
                                }''')
    key = '            Self::accept_motion(world, &mut trial, sweep, 0);'
    insert(path, key, '            study::projected::state(&trial,"short");\n'+key)
    key = '                                        if c.reached(pair, projected) {'
    insert(path,key,'''                                        let reached = c.reached(pair, projected);
                                        study::projected::reached(world,c,pushed,projected,reached);
                                        if reached {''')
    for anchor, line in [
        ('        self.supports(world, dt);', 'study::projected::rows("retained", &self.contacts);'),
        ('        let mutual = self.contacts.len();', 'study::projected::rows("mutual", &self.contacts);'),
        ('        study::impulses(world, &self.contacts[..mutual]);',
         'study::projected::rows("solved",&self.contacts);'),
        ('        separation::preserve_spin(world, &self.contacts, mutual, &mut self.motion);',
         'study::projected::rows("correction",&self.contacts);'),
        ('        study::sample(world, "motion");','study::projected::state(world,"accepted");'),
        ('            study::sample(world,"wear");','study::projected::state(world,"wear");'),
        ('        study::sample(world, "separate");','study::projected::state(world,"separate");'),
        ('            study::sample(world, "cut");','study::projected::state(world,"cut");')]:
        insert(path,anchor,'        '+line+'\n'+anchor)
    with (src.parent.parent.parent/'observer.txt').open('w') as f:
        for name in ('projected','study','contact','debris','encounter','intercraft','swing','proof'):
            print(guard.sha(src/f'{name}.rs'),name,file=f)


def build(out):
    # Reuse the old private builder, pin and lock. Add one hook in the
    # temporary source archive before it writes its provenance record.
    sp.run(['git','diff','--exit-code',REV,'--','benchmarks/encounters/span-guard'],
           cwd=guard.ROOT,check=True)
    code = inspect.getsource(guard.build)
    site = "        with (out/'sources.txt').open('w') as f:"
    assert code.count(site)==1
    scope = dict(vars(guard), hook=hook)
    exec(compile(code.replace(site,'        hook(src)\n'+site), '<private builder>', 'exec'),scope)
    scope['build'](out)


if __name__ == '__main__':
    action,name=sys.argv[1:]
    root=(OUT/name).resolve()
    assert root.parent==OUT and __debug__
    OUT.mkdir(parents=True,exist_ok=True)
    (OUT/'.gitignore').write_text('*\n')
    if action=='build':
        build(root)
    else:
        assert action=='run'
        for worker in ('1','4'):
            for mode, tick in [('shadow',53),('58',58)]:
                for restore in ('',str(tick)):
                    guard.run(root,'500',mode,worker,str(tick+1),restore)
