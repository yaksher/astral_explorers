"""Run bounded pilots independently. A stopped request is always the last one."""
from run import OUT, run
import sys
import subprocess as sp

name, phase, *workers = sys.argv[1:]
folder = (OUT / name).resolve()
assert folder.parent == OUT and __debug__
jobs = {
    'controls': [('controls', 'trial', '0')] + [
        (f'{ship}_{v}', mode, '4')
        for ship in ('Ga', 'BaDa') for v in ('0', '-0.05') for mode in ('shadow', 'trial')],
    'fast': [(case, mode, '5') for case in ('pair-head:150','pair-head:126.57','pair-opposed:150')
             for mode in ('shadow','trial')],
    'shadow': [('500', 'shadow', '181'), ('250', 'shadow', '181'), ('fly', 'shadow', '1200')],
    'focus': [('500', str(tick), str(tick + 5)) for tick in (53, 56, 58)],
    'trial': [('500', 'trial', '181'), ('250', 'trial', '181'), ('fly', 'trial', '1200')],
    'save': [('500', str(tick), str(tick + 5), str(tick)) for tick in (53, 56, 58)],
}
for worker in workers:
    assert worker in ('1','4')
    for case, mode, ticks, *save in jobs[phase]:
        print(name, phase, worker, case, mode, ticks, *save, flush=True)
        if case != 'controls':
            run(folder, case, mode, worker, ticks, *save)
            continue
        # Preserve the actual Rust failures and only continue the independent
        # diagnostics if both of the known stops reproduce exactly.
        try:
            run(folder,case,mode,worker,ticks)
        except sp.CalledProcessError as e:
            log = (folder/f'controls-trial-{worker}/run.log').read_text()
            assert e.returncode == 101 and '6 passed; 2 failed;' in log
            for check_name in ('collar_travel_and_recovery_across_tick_boundaries',
                         'stock_first_contact_and_warp_frontier'):
                assert f'    flight::intercraft::fast_pair::t02_fast_pair_{check_name}\n' in log
            assert log.count('assertion failed:') == log.count('encounters.limited') == 2
            print('REJECTED. Two fast-pair controls stopped at the solver limit.', flush=True)
        else:
            raise AssertionError('Expected both guarded fast-pair regressions')
