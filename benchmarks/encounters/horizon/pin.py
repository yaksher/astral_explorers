"""Pin the local headless library-test executable while still under the build lock."""
import json
import os
from pathlib import Path
from shutil import copy2

if not __debug__:
    raise RuntimeError('Run pin validation with Python assertions enabled.')

out = Path(os.environ['OUT'])
tests = [a for a in map(json.loads, (out / 'tests.json').read_text().splitlines())
         if a['reason'] == 'compiler-artifact' and a.get('executable')
         and a['profile']['test'] and Path(a['target']['src_path']).samefile('src/lib.rs')]
assert len(tests) == 1 and not tests[0]['fresh']
exe = Path(tests[0]['executable'])
assert exe.is_relative_to(Path(os.environ['CARGO_TARGET_DIR']))
copy2(exe, out / 'library-tests')
