"""Prepare one private clock-free test crate, serialize Cargo and pin its executable."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
WORK = REPO / 'dist' / '21-crash-duration'
if not __debug__:
    raise RuntimeError('This experiment requires Python assertions.')


def environment(out):
    env = {k: v for k, v in os.environ.items() if not k.startswith(
        ('ASTRAL_', 'FAST_', 'GROUND_', 'DURATION', 'CARGO_BUILD_TARGET_DIR', 'CARGO_BUILD_BUILD_DIR'))}
    env.setdefault('CARGO_HOME', str(Path.home() / '.cargo'))
    env.setdefault('RUSTUP_HOME', str(Path.home() / '.rustup'))
    for key in ['HOME', 'TMPDIR', 'XDG_DATA_HOME', 'XDG_CONFIG_HOME', 'XDG_CACHE_HOME']:
        folder = out / 'scratch' / key
        folder.mkdir(parents=True, exist_ok=True)
        env[key] = str(folder)
    env.update(RUSTC_WRAPPER='', ASTRAL_STOCK_PARTS=str(REPO / 'content/parts.toml'))
    return env


def run(out, marker):
    common = subprocess.check_output(['git', 'rev-parse', '--path-format=absolute',
                                      '--git-common-dir'], cwd=REPO, text=True).strip()
    env = environment(out)
    target = Path(common).parent / 'target'
    assert Path(env['CARGO_TARGET_DIR']) == target
    with TemporaryDirectory(dir=WORK) as directory:
        root = Path(directory)
        (out / 'source.txt').write_text(str(root))
        for path in ('Cargo.toml', 'Cargo.lock', 'build.rs'):
            shutil.copyfile(REPO / path, root / path)
        shutil.copytree(REPO / 'src', root / 'src')
        for name in ('native', 'content', 'examples', 'benchmarks', 'tests'):
            (root / name).symlink_to(REPO / name, target_is_directory=True)
        subprocess.run(['git', 'apply', str(HERE / 'candidate.patch')], cwd=root,
                       env=dict(env, GIT_CEILING_DIRECTORIES=str(WORK)), check=True)
        src = root / 'src'
        shutil.copyfile(HERE / 'duration.rs', src / 'duration.rs')
        with (src / 'intercraft.rs').open('a') as f:
            f.write('\n#[path = "duration_observe.rs"]\nmod duration_observe;\n')
        # Use exactly the ordinary parked setup and serialized state digest.
        driver = (REPO / 'examples/saturn_crash.rs').read_text()
        extract = driver[driver.index('fn digest('):driver.index('#[test]')]
        extract += driver[driver.index('fn parked('):driver.index('fn main(')]
        (src / 'duration_observe.rs').write_text(
            (HERE / 'observe.rs').read_text() + '\nconst DT: f64 = CONTROL_DT;\n'
            '#[path = "duration_trace.rs"] mod crash_trace;\n'
            '#[path = "duration_markers.rs"] mod markers;\n' + extract)
        for source, name in [(marker, 'markers'), (REPO / 'examples/common/crash_trace.rs', 'trace')]:
            (src / f'duration_{name}.rs').write_text(
                source.read_text().replace('use astral_explorers::', 'use crate::'))
        for p in [marker, *sorted(src.glob('duration*.rs')), *sorted(HERE.glob('*.patch'))]:
            print(hashlib.sha256(p.read_bytes()).hexdigest(), p.name, flush=True)
        env['DURATION_PIN'] = str(out)
        commands = """touch build.rs src/lib.rs src/duration*.rs src/ground.rs src/flight.rs src/structure.rs src/intercraft.rs src/transient.rs
cargo test --lib --no-default-features --frozen --no-run --message-format=json > "$DURATION_PIN/build.jsonl" ||
  { grep 'compiler-message' "$DURATION_PIN/build.jsonl" ; exit 1; }
python3 -B "$DURATION_PIN_SCRIPT" pin
"""
        subprocess.run(['/usr/bin/lockf', '-k', str(target / 'astral-flight-round.lock'),
                        'sh', '-eu', '-c', commands], cwd=root, check=True,
                       env=dict(env, DURATION_PIN_SCRIPT=str(Path(__file__).resolve())))


def pin():
    out = Path(os.environ['DURATION_PIN'])
    items = list(map(json.loads, (out / 'build.jsonl').read_text().splitlines()))
    [artifact] = [r for r in items if r.get('executable') and r['target']['name'] == 'astral_explorers']
    assert not artifact['fresh'] and Path(artifact['manifest_path']).parent == Path.cwd()
    binary = Path(artifact['executable'])
    assert binary.is_relative_to(Path(os.environ['CARGO_TARGET_DIR']))
    shutil.copy2(binary, out / 'tests')
    print(hashlib.sha256((out / 'tests').read_bytes()).hexdigest(), 'tests')


if __name__ == '__main__':
    if sys.argv[1:] == ['pin']:
        pin()
    else:
        out = (WORK / sys.argv[1]).resolve()
        assert out.parent == WORK
        out.mkdir(parents=True)
        if not (WORK / '.gitignore').exists():
            (WORK / '.gitignore').write_text('*\n')
        (out / '.gitignore').write_text('*\n')
        try:
            run(out, Path(sys.argv[2]).resolve(strict=True))
        finally:
            shutil.rmtree(out / 'scratch', ignore_errors=True)
