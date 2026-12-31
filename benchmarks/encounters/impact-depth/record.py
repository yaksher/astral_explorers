"""Build private observers and compare their unmodified parked requests."""
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
from tempfile import TemporaryDirectory

if not __debug__:
    raise RuntimeError('Run with assertions enabled.')
HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
OUT = REPO / 'dist/21-impact-depth'
CRATER = REPO.parent / 'wt-90e808c5-73e/dist/20-crater-coast'
REVS = {'before': 'e786fb056daa8ca78d78e76975ad0bc963f1855e',
        'after': '525f8ccf0a14e21313cb15b7510b9045006962ab'}


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def env(root):
    e = {k: v for k, v in os.environ.items() if not k.startswith(
        ('ASTRAL_', 'IMPACT_', 'CARGO_BUILD_TARGET_DIR', 'CARGO_BUILD_BUILD_DIR'))}
    e.setdefault('CARGO_HOME', str(Path.home() / '.cargo'))
    e.setdefault('RUSTUP_HOME', str(Path.home() / '.rustup'))
    for k in ('HOME', 'TMPDIR', 'XDG_DATA_HOME', 'XDG_CONFIG_HOME', 'XDG_CACHE_HOME'):
        path = Path(root) / k
        path.mkdir()
        e[k] = str(path)
    e['ASTRAL_STOCK_PARTS'] = str(REPO / 'content/parts.toml')
    return e


def overlay(src):
    path = src / 'contact.rs'
    code = path.read_text()
    for pattern, replacement in [
        ('pub(super) struct Hull {',
         'pub(super) struct Hull {\n    #[serde(skip)] pub(super) projections: Vec<String>,'),
        ('reuse_clone!(Hull {', 'reuse_clone!(Hull {\n    projections,'),
        ('            transient_pose: false,',
         '            transient_pose: false,\n            projections: Vec::new(),'),
        ('pub(super) fn begin_motion(&mut self) {',
         'pub(super) fn begin_motion(&mut self) {\n        self.projections.clear();'),
        ('        let position = wall.map_or_else(',
         '        let (unprojected,unprojected_v) = (local.r,local.v);\n'
         '        let position = wall.map_or_else('),
        ('        attitude.momentum = attitude.momentum + basis.world(total.torque);\n        result',
         '        attitude.momentum = attitude.momentum + basis.world(total.torque);\n'
         + (HERE / 'floor.rs').read_text() + '\n        result')]:
        assert code.count(pattern) == 1
        code = code.replace(pattern, replacement)
    path.write_text(code)
    path = src / 'debris.rs'
    code = path.read_text()
    selection = '            let terrain = terrain.for_contact(self.high_energy(arc));'
    call = '            let settled = self.contact(&mut arc, dt, terrain, applied, measured, rim.as_ref());'
    assert code.count(selection) == code.count(call) == 1
    code = code.replace(selection,
        '            let (full, high) = (terrain, self.high_energy(arc));\n' + selection)
    code = code.replace(call,
        '            let log_len = self.hull.projections.len();\n'
        '            let old_coast = arc.coast;\n' + call + '\n' + (HERE / 'journal.rs').read_text())
    path.write_text(code)
    path = src / 'flight.rs'
    code = path.read_text()
    anchor = '            let impact = rock_event || self.collision_count != impacts;'
    assert code.count(anchor) == 1
    path.write_text(code.replace(anchor,
        '            intercraft::witness::sample(self,"exterior",elapsed,&[]);\n' + anchor))
    source = src / 'intercraft.rs'
    code = source.read_text()
    for pattern, replacement in [
        ('        std::mem::swap(world, trial);\n        carried',
         '        let dt = trial.time - world.time;\n        std::mem::swap(world, trial);\n'
         '        witness::sample(world,"accepted",dt,&[]);\n        carried'),
        ('        self.complete_island(world, new);',
         '        witness::sample(world,"carried",dt,&self.contacts[new..]);\n'
         '        self.complete_island(world, new);'),
        ('        self.supports(world, dt);',
         '        witness::sample(world,"direct",dt,&self.contacts);\n'
         '        self.supports(world, dt);'),
        ('        self.transmit(world, count);',
         '        witness::sample(world,"solve",dt,&self.contacts[..mutual]);\n'
         '        self.transmit(world, count);\n'
         '        witness::sample(world,"wear",dt,&[]);'),
        ('        self.settle(world, mutual);',
         '        self.settle(world, mutual);\n'
         '        witness::sample(world,"settled",dt,&[]);'),
        ('            world.commit_piece_cuts();\n            // If an event',
         '            witness::sample(world,"uncut",world.time-start,&[]);\n'
         '            world.commit_piece_cuts();\n'
         '            witness::sample(world,"cut",world.time-start,&[]);\n'
         '            // If an event')]:
        assert code.count(pattern) == 1
        code = code.replace(pattern, replacement)
    source.write_text(code + '\n#[path = "witness.rs"] pub(super) mod witness;\n')
    with (src / 'encounter.rs').open('a') as f:
        f.write('\n' + (HERE / 'shape.rs').read_text())
    example = src.parent / 'examples/saturn_crash.rs'
    driver = example.read_text()
    (src / 'witness.rs').write_text(
        (HERE / 'observe.rs').read_text() + '\nconst DT: f64 = CONTROL_DT;\n'
        '#[path = "witness_trace.rs"] mod crash_trace;\n'
        '#[path = "witness_markers.rs"] mod markers;\n' +
        driver[driver.index('fn digest('):driver.index('#[test]')] +
        driver[driver.index('fn parked('):driver.index('fn main(')])
    for file, name in [(HERE.parent / 'crash-records/markers.rs', 'markers'),
                       (example.parent / 'common/crash_trace.rs', 'trace')]:
        (src / f'witness_{name}.rs').write_text(
            file.read_text().replace('use astral_explorers::', 'use crate::'))


def build(arm, out):
    rev = REVS[arm]
    common = sp.check_output(['git', 'rev-parse', '--path-format=absolute',
                              '--git-common-dir'], cwd=REPO, text=True).strip()
    target = Path(common).parent / 'target'
    assert Path(os.environ['CARGO_TARGET_DIR']) == target
    out.mkdir(parents=True)
    with TemporaryDirectory(dir=out) as tmp:
        e = env(tmp)
        root = Path(tmp) / 'source'
        root.mkdir()
        (out / 'source.txt').write_text(str(root))
        # Archive the game sources even if the worker checked out a later model.
        with sp.Popen(['git', 'archive', rev, 'src', 'native', 'build.rs',
                       'Cargo.toml', 'Cargo.lock', 'examples', 'tests'],
                      cwd=REPO, stdout=sp.PIPE) as proc:
            sp.run(['tar', '-x'], stdin=proc.stdout, cwd=root, check=True)
            assert proc.wait() == 0
        sp.run(['git', 'diff', '--exit-code', rev, '--', 'content',
                'benchmarks/air', 'benchmarks/orbit', 'benchmarks/mission',
                'benchmarks/frame/contract.metal', 'benchmarks/rover'], cwd=REPO, check=True)
        for name in ['content', 'benchmarks']:
            (root / name).symlink_to(REPO / name)
        overlay(root / 'src')
        with (out / 'overlay.txt').open('w') as log:
            print(rev, arm, file=log)
            for p in sorted((root / 'src').glob('witness*.rs')) + [
                    root / 'src/intercraft.rs', root / 'src/encounter.rs',
                    root / 'src/contact.rs', root / 'src/debris.rs', root / 'src/flight.rs']:
                print(sha(p), p.name, file=log)
        e.update(RUSTC_WRAPPER='', IMPACT_PIN=str(out), IMPACT_SCRIPT=str(Path(__file__).resolve()))
        commands = """touch build.rs native/portrait.h src/lib.rs src/intercraft.rs src/encounter.rs src/witness*.rs
cargo test --lib --no-default-features --frozen --no-run --message-format=json > "$IMPACT_PIN/build.jsonl" ||
  { grep 'compiler-message' "$IMPACT_PIN/build.jsonl"; exit 1; }
python3 -B "$IMPACT_SCRIPT" pin
"""
        sp.run(['/usr/bin/lockf', '-k', str(target / 'astral-flight-round.lock'),
                'sh', '-eu', '-c', commands], cwd=root, env=e, check=True)


def pin():
    out = Path(os.environ['IMPACT_PIN'])
    items = list(map(json.loads, (out / 'build.jsonl').read_text().splitlines()))
    [art] = [r for r in items if r.get('executable') and r['target']['name'] == 'astral_explorers']
    assert not art['fresh'] and Path(art['manifest_path']).parent == Path.cwd()
    binary = Path(art['executable'])
    assert binary.is_relative_to(Path(os.environ['CARGO_TARGET_DIR']))
    shutil.copy2(binary, out / 'tests')
    (out / 'tests.sha256').write_text(sha(out / 'tests') + '  tests\n')


def run(arm, out, ticks):
    assert (out / 'tests.sha256').read_text().split()[0] == sha(out / 'tests')
    pins = {path: h for h, path in (s.split('  ', 1) for s in
            (CRATER / 'SHA256SUMS').read_text().splitlines())}
    for speed in ('500', '250'):
        for workers in ('1', '4'):
            folder = out / f'{speed}-{workers}'
            folder.mkdir()
            marker = CRATER / arm / f'saturn-{workers}/{speed}-markers.csv'
            assert sha(marker) == pins[str(marker.relative_to(CRATER))]
            with TemporaryDirectory(dir=folder) as tmp, (folder / 'run.log').open('w') as log:
                e = env(tmp)
                e.update(IMPACT_OUT=str(folder), IMPACT_ROOT=(out / 'source.txt').read_text(),
                         IMPACT_SPEED=speed, IMPACT_TICKS=ticks, ASTRAL_PHYSICS_THREADS=workers)
                sp.run([out / 'tests', '--ignored', '::witness::impact_depth', '--nocapture'],
                       env=e, check=True, cwd=REPO, stdout=log, stderr=sp.STDOUT)
            assert marker.read_bytes() == (folder / 'markers.csv').read_bytes()
            for name in ('shapes', 'near', 'rows', 'clock', 'joints', 'markers', 'starts',
                         'floor', 'tanks'):
                file = folder / f'{name}.csv'
                if workers == '4':
                    with gzip.open(out / f'{speed}-1/{name}.csv.gz', 'rb') as old:
                        with file.open('rb') as new:
                            for block in iter(lambda: old.read(1 << 20), b''):
                                assert block == new.read(len(block)), file
                            assert not new.read(1)
                if name == 'shapes' or workers == '1':
                    with file.open('rb') as f, gzip.open(file.with_suffix('.csv.gz'), 'wb', 3) as g:
                        shutil.copyfileobj(f, g)
                    file.unlink()
            print('verified', arm, folder.name, flush=True)


if __name__ == '__main__':
    if sys.argv[1:] == ['pin']:
        pin()
    else:
        action, arm, name, *extra = sys.argv[1:]
        root = (OUT / name).resolve()
        assert root.parent == OUT and arm in REVS
        OUT.mkdir(parents=True, exist_ok=True)
        (OUT / '.gitignore').write_text('*\n')
        if action == 'build':
            build(arm, root)
        elif action == 'run':
            run(arm, root, extra[0] if extra else
                '0,1,2,22,23,30,31,32,33,34,35,36,37,52,53,54,55,56,57,58,59,60,61,62')
        else:
            raise ValueError(action)
