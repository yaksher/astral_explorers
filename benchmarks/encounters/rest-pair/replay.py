"""Restart six frozen KSS snapshots, each for at most twelve control targets."""
import argparse
from collections import Counter
import hashlib
import lzma
import math
import os
from pathlib import Path
import subprocess

from check import read, sha, table
from ledger import kinetic, potential, stream

SEEDS = [600, 2675, 3004, 3658, 4816, 7190]
FILES = ['calls.csv', 'events.csv', 'states.csv', 'bed.csv', 'rows.csv', 'shapes.txt',
         'selection.csv', 'floor.csv', 'limits.csv', 'grid.csv']


def cycles(out):
    """Each two-body energy balance is independent of the rest of the breakup."""
    for first in SEEDS:
        d = out / f'{first}-4'
        initial, previous, increments = {}, {}, Counter()
        for row in stream(d / 'states.csv'):
            body = row['id']
            initial.setdefault(body,row)
            old = previous.get(body,row)
            previous[body] = row
            increments[row['phase']] += ((kinetic(row)-kinetic(old))
                                         + (potential(row)-potential(old)))
        net = math.fsum(increments.values())
        change = math.fsum(fn(previous[b])-fn(initial[b]) for b in initial
                           for fn in (kinetic,potential))
        assert abs(net-change)<1e-7
        assert increments['start']==increments['solve']==increments['publish']==0.
        yield dict(first=first,stop=min(7200,first+12),starts=len(read(d/'events.csv')),
                   free=increments['free'],bed=increments['bed'],kick=increments['kick'],
                   split=increments['split'],net=net)


def clip(source, out):
    """Pack only synthetic stock snapshots. Hash the corresponding uninterrupted rows."""
    windows = {start: {} for start in SEEDS}
    for name in FILES:
        with (source / name).open('rb') as f:
            header = next(f)
            for window in windows.values():
                window[name] = bytearray(header)
            for line in f:
                tick = int(line.split(b',', 1)[0])
                for start, window in windows.items():
                    if start <= tick < start + 12:
                        window[name].extend(line)
    records = []
    with lzma.open(out / 'snapshots.xz', 'xb', preset=2) as snapshots:
        for start, window in windows.items():
            seed = source / f'{start}.kss'
            snapshots.write(seed.read_bytes())
            checks = {name: hashlib.sha256(window[name]).hexdigest() for name in FILES}
            records.append(dict(first=start, stop=min(start+12,7200),
                                bytes=seed.stat().st_size, sha256=sha(seed),
                                starts=window['events.csv'].count(b'\n')-1, **checks))
    table(out / 'expected.csv', records)


def replay(root, reference, out):
    pin = root / 'observer'
    assert sha(pin) == (root / 'pin.sha256').read_text().split()[0]
    env = dict(os.environ, REST_MODE='common', REST_CASE='500',
               ASTRAL_STOCK_PARTS=str(Path('content/parts.toml').resolve()))
    for name in ['ASTRAL_KSP_PARTS', 'ASTRAL_EXPLORERS_PROFILE', 'FAST_TIME']:
        env.pop(name, None)
    for key, sub in [('HOME','home'), ('TMPDIR','tmp'), ('XDG_CONFIG_HOME','config'),
                     ('XDG_DATA_HOME','data'), ('XDG_CACHE_HOME','cache')]:
        p = root / 'private' / sub
        p.mkdir(parents=True, exist_ok=True)
        env[key] = str(p)
    expected = read(reference / 'expected.csv')
    assert [int(r['first']) for r in expected] == SEEDS
    with lzma.open(reference / 'snapshots.xz', 'rb') as snapshots:
        for ref in expected:
            first, stop = int(ref['first']), int(ref['stop'])
            assert stop == min(first + 12, 7200)
            seed = out / f'{first}.kss'
            seed.write_bytes(snapshots.read(int(ref['bytes'])))
            assert sha(seed) == ref['sha256']
            for n in (1, 4):
                dest = out / f'{first}-{n}'
                dest.mkdir()
                with (out / 'tests.log').open('ab') as log:
                    subprocess.run([pin,'--ignored','--exact','flight::intercraft::observer::follow'],
                                   env=dict(env, REST_OUT=str(dest), REST_TICKS=str(stop),
                                            REST_SEED=str(seed), REST_BEGIN=str(first),
                                            ASTRAL_PHYSICS_THREADS=str(n)),
                                   stdout=log, stderr=subprocess.STDOUT, check=True)
                for name in FILES:
                    assert sha(dest / name) == ref[name], (first, n, name)
                yield dict(first=first, last=stop-1, workers=n, starts=ref['starts'],
                           calls=stop-first, matched_files=len(FILES), sha256=ref['sha256'])
        assert not snapshots.read(1)


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('root', type=Path)
    p.add_argument('out', type=Path)
    p.add_argument('--pack', action='store_true',
                   help='build a new reference from workers-4/common-500 into a fresh directory')
    a = p.parse_args()
    a.out.mkdir()
    if a.pack:
        clip(a.root / 'workers-4/common-500', a.out)
    ref = a.out if a.pack else Path(__file__).parent
    table(a.out / 'checks.csv', replay(a.root, ref, a.out))
    table(a.out / 'cycles.csv', cycles(a.out))
