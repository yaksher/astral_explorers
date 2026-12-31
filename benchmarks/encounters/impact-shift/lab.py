"""Build and exercise private, untimed, version-pinned contact observers."""
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
OUT = ROOT / 'dist/21-impact-shift'
EARLY = OUT / 'inputs/impact-depth'
LATE = OUT / 'inputs/rest-pair'
sys.path.insert(0,str(EARLY))
import record
record.REPO = ROOT
sha = record.sha
REVS = dict(stock=record.REVS['before'], dry='c522446d8665960309c50688b2f48c7f207c5415')


def replace(path, a, b):
    s = path.read_text()
    assert s.count(a) == 1, (a,path)
    path.write_text(s.replace(a,b))


def add_observers(root, arm):
    src = root / 'src'
    # Install the accepted outgoing pose observer before adding late diagnostics.
    record.overlay(src)
    replace(src/'witness.rs','0..181','0..std::env::var("UNTIL").unwrap().parse::<usize>().unwrap()')
    if arm != 'stock':
        # Adapt the private archive guard to this experiment's fresh scratch only.
        assert not (root/'.git').exists() and OUT in root.parents
        script = (LATE / 'observe.py').read_text()
        script = script[script.index('def replace('):]
        script = '\n'.join(s for s in script.splitlines() if not s.startswith("append('ground'"))
        exec(script,dict(src=src,root=root,Path=Path,__file__=str(LATE/'observe.py')))
        replace(src/'debris.rs', 'let (full, high) = (terrain, self.high_energy(arc));','let full = terrain;')
        replace(src/'intercraft/observer.rs',
                'let active = case == "500" && mode == "common" && tick >= 600;',
                'let active = first > 0 && tick >= 600;')
    selection = '.rim_start(&arc, self.props, self.attitude.basis, self.gear, terrain);'
    replace(src/'debris.rs',selection,selection[:-1]+'''
                    .or_else(|| if crate::experiment() {
                        self.hull.apron_start(arc,self.props.center,self.attitude.basis,self.gear,full,high)
                    } else {None});''')
    with (src/'lib.rs').open('a') as f:
        f.write('''
fn experiment() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("RIM_CHECK").is_some())
}
''')
    for dest, name in [('contact/rim','apron'),('terrain/edits','ceiling')]:
        with (src/(dest+'.rs')).open('a') as f:
            f.write('\n'+(HERE/(name+'.rs')).read_text())
    old = '        let wall = if let Some(start) = start'
    replace(src/'contact.rs',old,'''        let apron = if body == Body::Earth && gap < -SKIN && buildings.is_empty()
            && gear == Gear::Missing && applied == Vec3::ZERO && let Some(rim) = start {
            rim.apron(self, local, attitude, props, rim::Step { time, dt, field, terrain })
        } else { rim::Apron::Ordinary };
        let wall = if let rim::Apron::Clear = apron {
            self.points.clear();
            return Contact::default();
        } else if let rim::Apron::Crossing(hit) = apron {
            Some(hit)
        } else if let Some(start) = start''')

    from instrument import measure
    measure(src, replace)
    if arm == 'stock':
        call = '            let settled = self.contact(&mut arc, dt, terrain, applied, measured, rim.as_ref());'
        replace(src/'debris.rs',call,'''
            if self.props.mass == 65936.37 && arc.time == 0.5383054258999023 {
                let mut probe = arc;
                let coast = Some(Coast {epoch:arc.time,initial:arc.local,mu:arc.body.mu()});
                probe.coast = coast;
                let mut twin = self.clone();
                twin.contact(&mut probe,dt,terrain,applied,measured,rim.as_ref());
                assert_eq!(probe.coast,coast);
                assert_eq!((probe.local.r,probe.local.v),(arc.local.r,arc.local.v));
                eprintln!("populated coast survived separating arm at {}",arc.time);
            }
'''+call)


def build(arm, out, refined=False):
    rev = REVS[arm]
    common = sp.check_output(['git','rev-parse','--path-format=absolute','--git-common-dir'], text=True).strip()
    target = Path(common).parent / 'target'
    assert Path(os.environ['CARGO_TARGET_DIR']) == target
    assert not {'CARGO_BUILD_TARGET_DIR','CARGO_BUILD_BUILD_DIR'}.intersection(os.environ)
    out.mkdir()
    with TemporaryDirectory(dir=out) as tmp:
        e = record.env(tmp)
        root = Path(tmp)/'source'
        root.mkdir()
        (out/'source.txt').write_text(str(root))
        with sp.Popen(['git','archive',rev,'Cargo.toml','Cargo.lock','build.rs','native','src','tests','examples'],
                      stdout=sp.PIPE) as p:
            sp.run(['tar','-x'],stdin=p.stdout,cwd=root,check=True)
            assert p.wait()==0
        for folder in ['content','benchmarks']:
            (root/folder).symlink_to(ROOT/folder)
        sp.run(['git','diff','--exit-code',rev,'--','content','benchmarks/air'],check=True)
        add_observers(root,arm)
        if refined:
            from second import refine
            refine(root / "src", replace)
        with (out/'overlay.txt').open('w') as log:
            print(rev,arm,file=log)
            for path in sorted((root/'src').rglob('*.rs')):
                print(sha(path),path.relative_to(root),file=log)
        e.update(RESULT=str(out),PY=str(Path(__file__).resolve()),RUSTC_WRAPPER='')
        command = '''touch build.rs native/portrait.h src/{lib,flight,contact,debris,ground,intercraft,encounter}.rs src/contact/rim.rs src/terrain/edits.rs
cargo test --frozen --profile play --lib --no-run --message-format=json > "$RESULT/compiler.json" || { python3 -B "$PY" errors; exit 1; }
python3 -B "$PY" pin'''
        sp.run(['/usr/bin/lockf','-k',str(target/'astral-flight-round.lock'),'/bin/bash','-eu','-c',command],
               cwd=root,env=e,check=True)


def pin(action):
    out = Path(os.environ['RESULT'])
    rows = list(map(json.loads,(out/'compiler.json').read_text().splitlines()))
    if action=='errors':
        for row in rows:
            if 'message' in row:
                print(row['message']['rendered'])
        return
    for path in ['build.rs','src/lib.rs']:
        row, = [r for r in rows if r['reason']=='compiler-artifact' and Path(r['target']['src_path']) == Path.cwd()/path]
        assert not row['fresh']
    exe = Path(row['executable'])
    assert exe.is_relative_to(Path(os.environ['CARGO_TARGET_DIR'])/'play')
    shutil.copy2(exe, out/'observer')
    assert sha(exe)==sha(out/'observer')
    (out/'pin.sha256').write_text(sha(exe)+'  observer\n')


def run(out, mode, n, speed, until, ticks, trial):
    assert sha(out/'observer') == (out/'pin.sha256').read_text().split()[0]
    dest = out/f'{trial}-{mode}-{speed}-{n}'
    dest.mkdir()
    with TemporaryDirectory(dir=dest) as tmp, (dest/'run.log').open('w') as log:
        e = record.env(tmp)
        e['ASTRAL_PHYSICS_THREADS'] = n
        e.pop('RIM_CHECK',None)
        if trial=='trial':
            e['RIM_CHECK']='1'
        if mode in ('witness','birth'):
            e.update(IMPACT_ROOT=(out/'source.txt').read_text(),IMPACT_SPEED=speed,IMPACT_OUT=str(dest),
                     IMPACT_TICKS=ticks,UNTIL=until)
            args=['--ignored','::witness::impact_depth']
        elif mode=='tests':
            args=['--test-threads=1','::fast_ground::','::fast_pair::','::crater_coast::','::sleep::',
                  't07_rocking_ring','t07_terrain_rolling_hull','t07_saturn_v_rests','persistent_stack_wakes',
                  't05_dry_debris','t05_floor_strike','t05_separating_tanks','t05_a_squeezed','t05_gentle_large',
                  't05_a_failed_skin','::snapshot::','::paused_step::tests::saturn','separating_rim','separating_contact']
        else:
            e.update(REST_CASE=speed,REST_TICKS=until,REST_MODE=mode,REST_OUT=str(dest))
            args=['--ignored','--exact','flight::intercraft::observer::follow']
        sp.run([out/'observer',*args,'--nocapture'],env=e,cwd=ROOT,stdout=log,stderr=sp.STDOUT,check=True)


if __name__ == '__main__':
    action = sys.argv[1]
    if action in ('pin','errors'):
        pin(action)
    elif action=='build':
        if sys.argv[4:] not in ([],["cells"]):
            raise SystemExit("unknown private experiment")
        build(sys.argv[2],OUT/sys.argv[3], sys.argv[4:]==["cells"])
    else:
        run(OUT/sys.argv[2],*sys.argv[3:])
