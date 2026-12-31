"""Private non-timed diagnostic. Build only through the project lock."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
OUT = ROOT/'dist/20-span-guard'
REV = '83a422ca54280978019ae024fc1fb9e376371283'


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def env(tmp):
    e = {k: v for k, v in os.environ.items()
         if not k.startswith(('ASTRAL_', 'GUARD_', 'CARGO_BUILD_TARGET_DIR', 'CARGO_BUILD_BUILD_DIR'))}
    e.setdefault('CARGO_HOME', str(Path.home()/'.cargo'))
    e.setdefault('RUSTUP_HOME', str(Path.home()/'.rustup'))
    for k in ('HOME', 'TMPDIR', 'XDG_DATA_HOME', 'XDG_CONFIG_HOME', 'XDG_CACHE_HOME'):
        p = Path(tmp)/k
        p.mkdir()
        e[k] = str(p)
    e['ASTRAL_STOCK_PARTS'] = str(ROOT/'content/parts.toml')
    return e


def build(out):
    target = Path(sp.check_output(['git','rev-parse','--path-format=absolute','--git-common-dir'],
                                  cwd=ROOT,text=True).strip()).parent/'target'
    assert Path(os.environ['CARGO_TARGET_DIR']) == target
    assert shutil.disk_usage(ROOT).free > 2**31
    sp.run(['git','diff','--exit-code',REV,'--','content','benchmarks/air','benchmarks/mission',
            'benchmarks/orbit','benchmarks/rover','benchmarks/frame/contract.metal',
            'benchmarks/encounters/crash-records/markers.rs'],cwd=ROOT,check=True)
    out.mkdir()
    with TemporaryDirectory(dir=out) as tmp:
        root = Path(tmp)/'source'
        root.mkdir()
        with sp.Popen(['git','archive',REV,'src','native','tests','examples','Cargo.lock',
                       'Cargo.toml','build.rs'],cwd=ROOT,stdout=sp.PIPE) as proc:
            sp.run(['tar','-x'],cwd=root,stdin=proc.stdout,check=True)
            assert proc.wait()==0
        for folder in ['benchmarks','content']:
            (root/folder).symlink_to(ROOT/folder)
        sp.run(['/usr/bin/patch','-F','0','-p1','-i',str(HERE/'guard.patch')],cwd=root,check=True)
        for name, token in [('swing','fn checked('), ('intercraft','study::retry('), ('flight','study::begin();')]:
            assert token in (root/f'src/{name}.rs').read_text()
        src = root/'src'
        for name in ['proof','checks','study']:
            shutil.copyfile(HERE/f'{name}.rs',src/f'{name}.rs')
        with (src/'swing.rs').open('a') as f:
            f.write('include!("checks.rs");\n')
        for name, path in [('markers',HERE.parent/'crash-records/markers.rs'),
                           ('crash_trace',root/'examples/common/crash_trace.rs')]:
            (src/f'{name}.rs').write_text(path.read_text().replace('use astral_explorers::','use crate::'))
        driver=(root/'examples/saturn_crash.rs').read_text()
        fast=(src/'intercraft/fast_pair.rs').read_text()
        witness=sp.check_output(['git','show','73b15770:benchmarks/encounters/impact-depth/shape.rs'],cwd=ROOT,text=True)
        with (src/'encounter.rs').open('a') as f:
            f.write('\n'+witness[:witness.index('impl Piece {',witness.index('impl Piece {')+1)])
        inter=src/'intercraft.rs'
        text=inter.read_text()
        token='                    let mut hit = match candidate {'
        assert text.count(token)==1
        inter.write_text(text.replace(token,'''                    study::path(start.time,dt,ids,candidate,links.is_some(),supported,one.projected||two.projected);
'''+token))
        with (src/'study.rs').open('a') as f:
            f.write('\nconst DT:f64 = CONTROL_DT;\n#[path="crash_trace.rs"] mod crash_trace;\n#[path="markers.rs"] mod markers;\n')
            f.write(fast[fast.index('fn scene('):fast.index('fn request(')])
            f.write(driver[driver.index('fn digest('):driver.index('#[test]')])
            f.write(driver[driver.index('fn parked('):driver.index('fn main(')])
        with (out/'sources.txt').open('w') as f:
            print(REV,root,file=f)
            for name in ['proof','study','checks','flight','swing','intercraft','encounter','markers','crash_trace']:
                print(sha(src/f'{name}.rs'),name,file=f)
        e = env(tmp)
        e.update(RUSTC_WRAPPER='',GUARD_PIN=str(out),GUARD_SCRIPT=str(Path(__file__).resolve()))
        command = '''touch build.rs native/portrait.h src/{lib,swing,intercraft,flight,encounter,checks,proof,study,markers,crash_trace}.rs
cargo test --lib --no-default-features --frozen --no-run --message-format=json > "$GUARD_PIN/build.jsonl" ||
 { grep compiler-message "$GUARD_PIN/build.jsonl"; exit 1; }
python3 -B "$GUARD_SCRIPT" pin'''
        sp.run(['/usr/bin/lockf','-k',str(target/'astral-flight-round.lock'),'/bin/bash','-eu','-c',command],
               cwd=root,env=e,check=True)


def pin():
    out=Path(os.environ['GUARD_PIN'])
    records=list(map(json.loads,(out/'build.jsonl').read_text().splitlines()))
    for name in ('build.rs','src/lib.rs'):
        [row]=[r for r in records if r['reason']=='compiler-artifact' and Path(r['target']['src_path'])==Path.cwd()/name]
        assert not row['fresh']
    [art]=[r for r in records if r.get('executable') and r['target']['name']=='astral_explorers']
    assert not art['fresh'] and Path(art['manifest_path']).parent==Path.cwd()
    exe=Path(art['executable'])
    assert exe.is_relative_to(Path(os.environ['CARGO_TARGET_DIR']))
    shutil.copy2(exe,out/'tests')
    assert sha(exe)==sha(out/'tests')
    (out/'tests.sha256').write_text(sha(out/'tests')+'  tests\n')


def run(out,case,mode,workers,ticks='181',save=''):
    assert (out/'tests.sha256').read_text().split()[0]==sha(out/'tests')
    folder=out/f'{case}-{mode}-{workers}{("-save"+save) if save else ""}'
    folder.mkdir()
    with TemporaryDirectory(dir=folder) as tmp,(folder/'run.log').open('w') as log:
        e=env(tmp)
        e['ASTRAL_PHYSICS_THREADS']=workers
        if case=='controls':
            args=['::guard_checks::','::fast_pair::t02_','::swing::tests::t02_moving_target_clears',
                  '::swing::tests::t02_both_moving_links','::swing::tests::t05_turning_caps']
        else:
            epochs={'shadow':'inf','trial':'0','53':'0.8995344002190967',
                    '56':'0.9416287427675042','58':'0.9819117016021458'}
            e.update(GUARD_OUT=str(folder),GUARD_TICKS=ticks,GUARD_FROM=epochs[mode],GUARD_CASE=case)
            if save:
                e['GUARD_SAVE']=save
            args=['--ignored','::study::replay']
        sp.run([out/'tests',*args,'--test-threads=1','--nocapture'],env=e,cwd=ROOT,
               stdout=log,stderr=sp.STDOUT,check=True)


if __name__=='__main__':
    if sys.argv[1:]==['pin']:
        pin()
    else:
        action,name,*args=sys.argv[1:]
        OUT.mkdir(parents=True,exist_ok=True)
        (OUT/'.gitignore').write_text('*\n')
        folder=(OUT/name).resolve()
        assert folder.parent==OUT and __debug__
        {'build':build,'run':run}[action](folder,*args)
