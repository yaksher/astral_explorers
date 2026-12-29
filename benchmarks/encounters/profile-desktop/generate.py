"""Neutral checked KMRs and clock-free timeline references from each confirmed game library."""
import csv
import hashlib
import os
from pathlib import Path
import struct
import subprocess
import sys

here = Path(__file__).resolve().parent
cf = here.parent / 'profile-confirm'
c, root = map(lambda p: Path(p).resolve(), sys.argv[1:])
root.mkdir()
src = (here/'neutral.rs').read_text()
src = src[:src.index('mod crash_trace')] + f'#[path = "{c}/source/examples/common/crash_trace.rs"]\nmod crash_trace;\n' + src[src.index('// Same complete'):]
(root/'neutral.rs').write_text(src)
with (here.parent/'high-speed/work/ticks.csv').open() as f:
    expected = list(csv.DictReader(f))
subprocess.run([sys.executable, '-B', cf/'verify_build.py', c], check=True,
               stdout=(root/'identity.csv').open('xb'))
assert (root/'identity.csv').read_bytes() == (cf/'identity.csv').read_bytes()
for arm in ['base', 'trial']:
    p = root/arm
    p.mkdir()
    (p/'home').mkdir()
    args = (c/arm/'mission_replay.args').read_text().splitlines()
    args[2], args[4] = 'neutral', str(root/'neutral.rs')
    args[args.index('--out-dir')+1] = str(p)
    assert not any(a.startswith('-Cprofile') for a in args)
    (p/'neutral.args').write_text('\n'.join(args)+'\n')
    subprocess.run(args, check=True, timeout=135, stderr=(p/'compile.log').open('xb'))
    env = dict(HOME=str(p/'home'), ASTRAL_PHYSICS_THREADS="4", ASTRAL_KSP_PARTS="",
               ASTRAL_STOCK_PARTS=str(c/'source/content/parts.toml'))
    subprocess.run([p/'neutral', p, c/'source/benchmarks/mission'], check=True, timeout=120,
                   env=env, stdout=(p/'checks.txt').open('xb'), stderr=(p/'err').open('xb'))
    for case, origin in (('500', 13), ('250', 14)):
        raw = (p/f'{case}.kmr').read_bytes()
        assert raw[:4] == b'KMR\x12' and struct.unpack_from('<II', raw, 16) == (60, 453)
        assert struct.unpack_from('<I', raw, 28) == (181,)
        at = 36 + struct.unpack_from('<I', raw, 32)[0]
        assert raw[at:at+14] == bytes([0]*4+[origin,5]+[0]*7+[3])
        assert len(raw) == at+18
        with (p/f'{case}.csv').open() as f:
            rows = list(csv.DictReader(f))
        assert len(rows) == 182
        for i, (r, ref) in enumerate(zip(rows[1:], (r for r in expected if r['case'] == case), strict=True)):
            assert int(r['tick']) == i+1 and int(ref['tick']) == i
            assert f"{float(r['seconds']):.9f}" == ref['time_s']
            assert all(r[k] == ref[k] for k in ['status', 'state', 'debris', 'edits'])
            assert r['contacts'] == ref['hits']
        print(arm, case, len(raw), hashlib.sha256(raw).hexdigest(), flush=True)
    for file in [*p.glob('*.kmr'), *p.glob('*.csv'), p/'checks.txt']:
        assert file.read_bytes() == (root/'base'/file.name).read_bytes()
