"""Collect clock-free work, tick digests, published markers and the chord ledger."""
from pathlib import Path
from subprocess import run
import os
import sys

if not __debug__:
    raise RuntimeError('Run the offline checks with Python assertions enabled.')

CASES = {'500': ('parked', '500', '181'), '250': ('parked', '250', '181'),
         'fly': ('fly', '120', '1200'), '160': ('parked', '160', '101')}


def collect(arm, workers):
    root = Path('dist/23-crash-horizon', arm).resolve()
    out = root / workers
    out.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.startswith('ASTRAL_')}
    env.update(HOME=str(root / 'home'), XDG_DATA_HOME=str(root / 'data'),
               TMPDIR=str(root / 'tmp'), ASTRAL_PHYSICS_THREADS=workers,
               ASTRAL_STOCK_PARTS=str(Path('content/parts.toml').resolve()))
    for case, args in CASES.items():
        env['CRASH_MARKERS'] = str(out / (case + '-markers.csv'))
        with (out / (case + '-work.csv')).open('xb') as data, (out / (case + '.log')).open('xb') as log:
            run([root / 'saturn_crash', *args], stdout=data, stderr=log, env=env, check=True)
        with (out / (case + '-trace.csv')).open('x') as traces:
            print('tick,state', file=traces)
            tick = 0
            for line in (out / (case + '.log')).read_text().splitlines():
                if line.startswith('U '):
                    print(f'{tick},{line.split()[2]}', file=traces)
                    tick += 1
            assert tick == int(args[2])


if __name__ == '__main__':
    collect(*sys.argv[1:])
