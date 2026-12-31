"""Run the trial against the ordinary ground, moving-pair and recovery controls."""
import csv
from hashlib import sha256
import os
from pathlib import Path
import subprocess
import sys

from reduce import save

FIXTURES = ['t02_fast_pair_', 't05_floor_strike_', 't05_dry_debris_', 'fleet_probe_rechecks_',
            'interrupted_fragment_batches_', 'clear_tracks_keep_their_epoch_',
            'warp_reuses_only_a_matching_clear_', 't02_short_sweeps_keep_']


def check(base, arm, reference):
    trial = base.resolve() / arm
    exe = trial / 'library-tests'
    env = {k: v for k, v in os.environ.items()
           if not k.startswith(('ASTRAL_', 'FAST_', 'GROUND_'))}
    env.update(HOME=str(trial / 'home'), TMPDIR=str(trial / 'tmp'), XDG_DATA_HOME=str(trial / 'data'),
               ASTRAL_STOCK_PARTS=str(Path('content/parts.toml').resolve()))
    summary = []
    for workers, name in [('4', 'four'), ('1', 'one')]:
        prior = reference / name if reference else None
        out = trial / ('controls-' + workers)
        out.mkdir()
        env['ASTRAL_PHYSICS_THREADS'] = workers

        def tests(log, args, **options):
            with (out / log).open('xb') as f:
                subprocess.run([exe, '--test-threads=1', '--nocapture', *args], env=dict(env, **options),
                               stdout=f, stderr=subprocess.STDOUT, check=True, timeout=120)
            text = (out / log).read_text()
            assert 'test result: ok.' in text and ' 0 passed;' not in text
            assert not any(line.startswith(('K ', 'L ')) for line in text.splitlines()), log
            return text

        focused = tests('focused.log', FIXTURES)
        for prefix in FIXTURES:
            assert '::' + prefix in focused, prefix
        tests('ground.log', ['--exact', 'flight::ground::fast_ground::fast_ground'], GROUND_OUT=str(out))
        pairs = [f'{family}-{shot}' for family in ['pair', 'tank']
                 for shot in ['head', 'glance', 'opposed', 'clear', 'slow']]
        pairs += ['pair-preset', 'pair-bulk', 'pair-mirror', 'pair-warp']
        assert len(pairs) == 14
        for case in pairs:
            (out / case).mkdir()
            tests(case + '.log', ['--ignored', '--exact', 'flight::intercraft::fast_pair::export_fast_pair'],
                  FAST_PAIR=case, FAST_OUT=str(out / case))
        files = sorted(out.glob('*/ticks.csv')) + sorted(out.glob('*/steps.csv'))
        assert len(files) == 22
        for path in files:
            case = path.parent.name
            digest = sha256()
            with path.open() as f:
                rows = list(csv.DictReader(f))
            assert rows and all(r['limited'] == 'false' and not r.get('wall_ns')
                                and float(r['end_s']) > float(r['start_s']) for r in rows)
            paths = [path]
            if path.name == 'ticks.csv':
                paths += [path.parent / ('tick-' + r['tick'] + '.bin') for r in rows]
            for p in paths:
                raw = p.read_bytes()
                if prior:
                    assert raw == (prior / case / p.name).read_bytes(), (workers, case, p.name)
                if workers == '1':
                    assert raw == (trial / 'controls-4' / case / p.name).read_bytes()
                digest.update(raw)
            summary.append(dict(case=case, workers=workers, ticks=len(rows), files=len(paths),
                                sha256=digest.hexdigest()))
    save(trial, 'controls.csv', summary)


if __name__ == '__main__':
    check(Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3]) if sys.argv[3:] else None)
