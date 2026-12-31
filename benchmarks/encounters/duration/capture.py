"""Run isolated untimed replays and mechanical controls from a pinned test executable."""
import csv
import shutil
import subprocess
import sys
from build import REPO, WORK, environment

ARMS = ('stock', 'mild', 'slow')
CASES = ('500', '250', 'fly')
PAIRS = [r['case'] for r in csv.DictReader((REPO / 'benchmarks/encounters/slow/integration/parity.csv').open())
         if r['workers'] == '1' and r['case'].startswith(('tank-', 'pair-'))]
assert len(PAIRS) == 14


def capture(pin, out, checks):
    assert pin.parent == out.parent == WORK
    out.mkdir()
    (out / '.gitignore').write_text('*\n')
    env = environment(out)
    env['DURATION_SOURCE'] = (pin / 'source.txt').read_text()

    def run(folder, *args, rejected=False, **kw):
        folder.mkdir(parents=True, exist_ok=True)
        with (folder / 'run.log').open('xb') as log:
            job = subprocess.run([pin / 'tests', *args, '--nocapture', '--test-threads=1'],
                                 cwd=REPO, env=dict(env, **kw), check=not rejected, stdout=log,
                                 stderr=subprocess.STDOUT, timeout=240)
        result = (folder / 'run.log').read_bytes()
        if rejected:
            # Only the earlier pilot may fail, and only this exact regression.
            assert job.returncode == 101 and b'0 passed; 1 failed;' in result
            assert b'failed: pair-head 126.57\n  left: 2\n right: 3' in result
            return
        assert b'test result: ok.' in result and b'ok. 0 passed;' not in result

    try:
        for arm in ARMS:
            env.update(DURATION=arm, ASTRAL_PHYSICS_THREADS='4')
            root = out / arm
            for check in checks:
                print(arm, check, flush=True)
                if check == 'tests':
                    run(root / 'tests', 'duration_residual', 't04_', 't05_', 't02_fast_pair',
                        'contact_pulses_cannot_spend', 't07_grazing_a_nearby_edit')
                elif check == 't03':
                    run(root / check, 't03_')
                elif check in ('natural', 'aligned', 'serial', 'restore', 'aligned-four'):
                    flags = dict(ASTRAL_PHYSICS_THREADS='1' if check in ('serial', 'aligned') else '4')
                    if check.startswith('aligned'):
                        flags['DURATION_ALIGN'] = '1'
                    if check == 'restore':
                        flags['DURATION_RESTORE'] = '1'
                    for case in CASES:
                        dest = root / check / case
                        run(dest, 'flight::intercraft::duration_observe::duration_capture',
                            '--ignored', '--exact', DURATION_CASE=case, DURATION_OUT=str(dest), **flags)
                elif check in ('one', 'four', 'pilot'):
                    threads = '1' if check == 'one' else '4'
                    dest = root / check
                    args = dict(ASTRAL_PHYSICS_THREADS=threads)
                    if check == 'pilot':
                        args['DURATION_PILOT'] = '1'
                        run(dest, 't02_fast_pair_collar_travel_and_recovery_across_tick_boundaries',
                            rejected=arm != 'stock', **args)
                    else:
                        run(dest, 'flight::ground::fast_ground::fast_ground', '--exact',
                            GROUND_OUT=str(dest), **args)
                    for case in PAIRS:
                        run(dest / case, 'flight::intercraft::fast_pair::export_fast_pair',
                            '--exact', '--ignored', FAST_PAIR=case, FAST_OUT=str(dest / case),
                            DURATION_OUT=str(dest / case), **args)
                else:
                    raise ValueError(check)
    finally:
        shutil.rmtree(out / 'scratch')


if __name__ == '__main__':
    capture((WORK / sys.argv[1]).resolve(), (WORK / sys.argv[2]).resolve(),
            sys.argv[3:] or ['tests', 'natural', 'serial', 'aligned', 'aligned-four', 'restore',
                             'one', 'four', 'pilot'])
