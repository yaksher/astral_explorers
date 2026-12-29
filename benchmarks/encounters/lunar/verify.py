"""Untimed checks. Keep the signed release's retained references read-only."""
import csv
import hashlib
import os
from pathlib import Path
import subprocess
import sys

old, baseline, lib, desktop, saturn, work, dest = map(Path, sys.argv[1:])
dest.mkdir()
env = dict(os.environ, HOME=str(dest / 'home'), ASTRAL_KSP_PARTS='')
Path(env['HOME']).mkdir()
env.pop('FAST_TIME', None)
env.pop('GROUND_CASE', None)


def run(cmd, out, **extra):
    with out.open('xb') as stream, out.with_suffix('.err').open('xb') as stderr:
        subprocess.run(cmd, stdout=stream, stderr=stderr, timeout=60, check=True,
                       env=dict(env, **extra))


def read(path):
    with path.open() as stream:
        return list(csv.DictReader(stream))


def same(path, control):
    assert path.stat().st_size and path.read_bytes() == control.read_bytes(), (path, control)
    return hashlib.sha256(path.read_bytes()).hexdigest()


def record(case, n, ticks, path, reference):
    print(case, n, ticks, same(path, reference), sep=',', flush=True)


def test(exe, name, out, flags=(), **extra):
    run([exe, name, '--nocapture', '--test-threads=1', *flags], out, **extra)
    assert 'test result: ok. 1 passed' in out.read_text(), out


assert not sys.flags.optimize
print('case,workers,ticks,sha256')
for n in (1, 2, 4, 5):
    env['ASTRAL_PHYSICS_THREADS'] = str(n)
    root = dest / str(n)
    root.mkdir()
    for case, args in [('500', ['parked', '500', '181']), ('250', ['parked', '250', '181']),
                       ('fly', ['fly', '120', '1200'])]:
        trace, rows = root / (case + '-trace.csv'), root / (case + '-work.csv')
        run([saturn, '--trace', *args], trace)
        run([work, *args], rows)
        history = old / 'check' / f'final-{case}-{n}.csv'
        expected = read(history)
        assert len(expected) == int(args[-1])
        joint = root / (case + '.csv')
        with joint.open('x') as stream:
            writer = csv.DictWriter(stream, fieldnames=list(expected[0]), lineterminator='\n')
            writer.writeheader()
            for state, counters, ref in zip(read(trace), read(rows), expected, strict=True):
                assert state['tick'] == counters['tick']
                assert float(counters.pop('step_ms')) == 0.
                assert {**counters, **state} == ref
                writer.writerow({**counters, **state})
        record(case, n, len(expected), joint, history)
    pairs = sorted((old / 'pairs').glob('*/steps.csv'))
    assert len(pairs) == 14
    for source in pairs:
        case = source.parent.name
        out = root / case
        out.mkdir()
        test(lib, 'flight::intercraft::fast_pair::export_fast_pair', out / 'run.log',
             ['--ignored', '--exact'], FAST_PAIR=case, FAST_OUT=str(out))
        record(case, n, len(read(source)), out / 'steps.csv', source)
    test(lib, 'flight::ground::fast_ground::fast_ground', root / 'ground.log',
         ['--exact'], GROUND_OUT=str(root))
    ground = sorted((old / 'bed/prior-plain').glob('*/ticks.csv'))
    assert len(ground) == 8
    for source in ground:
        case = source.parent.name
        out = root / case
        assert (out / 'ticks.csv').read_bytes() == source.read_bytes()
        flight = hashlib.sha256()
        for row in read(source):
            filename = 'tick-' + row['tick'] + '.bin'
            same(out / filename, source.parent / filename)
            if case in ('ground-normal', 'ground-oblique'):
                same(out / filename, baseline / case / filename)
            flight.update((out / filename).read_bytes())
        print(case, n, len(read(source)), flight.hexdigest(), sep=',', flush=True)
    test(desktop, 'lunar_impact_steps_follow_the_frozen_ground_cases', root / 'practice.log',
         LUNAR_REFERENCE=str(baseline), LUNAR_OUTPUT=str(root))
    for case in ('ground-normal', 'ground-oblique'):
        record(case + '-kmr', n, 4, root / (case + '.kmr'), dest / '1' / (case + '.kmr'))
