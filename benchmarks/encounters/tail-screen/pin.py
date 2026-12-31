"""Validate fresh local compiler paths and copy the executable while locked."""
import json
import os
from pathlib import Path
import shutil
import sys

d = Path(os.environ['D'])
mode = sys.argv[1]
rows = [json.loads(s) for s in (d / (mode + '.json')).read_text().splitlines()]
for row in rows:
    if row['reason'] == 'compiler-message':
        print(row['message']['rendered'])
files = ['src/lib.rs']
if mode == 'build':
    files = ['build.rs', 'src/lib.rs', 'examples/saturn_crash.rs']
for f in files:
    rows_here = [a for a in rows if a['reason'] == 'compiler-artifact'
                 and Path(a['target']['src_path']).samefile(f)]
    assert len(rows_here) == 1 and not rows_here[0]['fresh'], f
exe = Path(rows_here[0]['executable'])
assert exe.is_relative_to(Path(os.environ['CARGO_TARGET_DIR']) / 'play')
deps = exe.with_suffix('.d').read_text().replace('\\ ', ' ')
for name in ('src/debris.rs', 'src/debris_parallel.rs', 'src/intercraft.rs', 'src/tail.rs'):
    assert str(Path(name).resolve()) in deps or (mode == 'test' and name in deps), name
name = 'driver' if mode == 'build' else 'library-tests'
shutil.copy2(exe, d / name)
(d / (name + '.d')).write_text(deps)
