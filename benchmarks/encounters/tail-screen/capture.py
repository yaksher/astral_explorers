"""Compare the shadow against the independent dry-basin and release controls."""
import csv
import gzip
from hashlib import sha256
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path.cwd()
D = ROOT / 'dist/23-tail-screen'
COAST = Path('../wt-90e808c5-73e/dist/20-crater-coast/after')
PRIOR = Path('../wt-cfd75277-b8e/dist/flight-a867a39d/verification/parity')
CASES = {'500': 181, '250': 181, 'fly': 1200}
ENV = {k: v for k, v in os.environ.items() if not k.startswith(('ASTRAL_', 'FAST_', 'GROUND_', 'CRATER_'))}
ENV.update(HOME=str(D / 'home'), TMPDIR=str(D / 'tmp'), XDG_DATA_HOME=str(D / 'data'),
           ASTRAL_STOCK_PARTS=str(ROOT / 'content/parts.toml'))


def pack(dest):
    path = dest / 'log'
    raw = path.read_bytes()
    with (dest / 'log.gz').open('xb') as f:
        f.write(gzip.compress(raw, compresslevel=6, mtime=0))
    assert gzip.decompress((dest / 'log.gz').read_bytes()) == raw
    path.unlink()


def saturn(case, label):
    workers = label[1]
    dest = D / label / case
    dest.mkdir(parents=True)
    args = ['fly', '120'] if case == 'fly' else ['parked', case]
    with (dest / 'work.csv').open('xb') as out, (dest / 'log').open('xb') as log:
        subprocess.run([D / 'driver', *args, str(CASES[case])], stdout=out, stderr=log, check=True,
                       env=dict(ENV, ASTRAL_PHYSICS_THREADS=workers, OUT=str(dest)), timeout=300)
    verify(case, label)
    pack(dest)


def verify(case, label):
    workers = label[1]
    dest = D / label / case
    ref = COAST / f'saturn-{workers}'
    for kind in ['work', 'markers']:
        got = (dest / (kind + '.csv')).read_bytes()
        assert got == (ref / f'{case}-{kind}.csv').read_bytes(), (case, kind)
    with (dest / 'markers.csv').open() as f:
        markers = list(csv.DictReader(f))
    assert len(markers) == CASES[case]
    trace = 'tick,state\n' + ''.join(f"{x['tick']},{x['state']}\n" for x in markers)
    assert trace.encode() == (ref / f'{case}-trace.csv').read_bytes()
    for tick, name in [(0, 'first'), (len(markers)-1, 'last')]:
        check = COAST / f'detail-{case}' / (name + '.ter')
        assert (dest / f'{tick}.ter').read_bytes() == check.read_bytes()
    print(label, case, len(markers), sha256((dest / 'markers.csv').read_bytes()).hexdigest(), flush=True)


def controls():
    # Pin the prior natural export procedure. It compares all the individual
    # bytes of 147 ground snapshots as well as the 22 step files.
    support = D / 'control-tools'
    support.mkdir()
    for f in ['run.py', 'reduce.py', 'controls.py', 'controls.csv']:
        raw = subprocess.check_output(['git', 'show', '7defbd85:benchmarks/encounters/horizon/' + f])
        (support / f).write_bytes(raw)
    subprocess.run([sys.executable, '-B', support / 'controls.py', D.parent, D.name, PRIOR],
                   check=True, env=ENV, timeout=600)
    assert (D / 'controls.csv').read_bytes() == (support / 'controls.csv').read_bytes()
    print('All small-craft and ground controls matched', flush=True)

if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError('Assertions are required')
    if sys.argv[1:] == ['controls']:
        controls()
    else:
        for label in sys.argv[1:]:
            assert label in ('w1', 'w4', 'w4b', 'w4c')
            for key in CASES:
                saturn(key, label)
