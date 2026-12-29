"""Use the natural flight clock and change only the free-flight lead distance."""
import csv
import os
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / 'pair'))
from run import run

# Around first-step 174.3 mm retry threshold and 154.3 mm physical
# rupture. Include both sides of the control-tick boundary as well.
LEADS = {
    "pair-head": [124., 126.4, 126.57, 126.58, 126.6, 127., 127.07, 127.08, 127.2, 128., 132.,
                  133.32, 133.35, 134., 145., 150., 160., 234.],
    "pair-opposed": [110., 134., 146., 150., 190., 245., 254., 255., 257., 259., 262., 266.64,
                     266.69, 269., 285.],
}


def rows(path):
    with path.open() as f:
        yield from csv.DictReader(f)


def summarize(lead, folder, case):
    path = folder / case
    steps = list(rows(path / 'steps.csv'))
    assert len(steps) == 10
    assert all(float(s['end_s']) > float(s['start_s']) and s['limited']=='false' for s in steps)
    start = next(float(e['time_s']) for e in rows(path/'events.csv') if e['stage']=='push')
    speed = 8000 if case=='pair-head' else 16000
    assert abs(start*speed-lead) < 1e-5
    recovery = [None,None]
    post = 0.
    for p in rows(path / 'path.csv'):
        t = float(p['end_s'])
        depth = float(p['depth_m'])
        post = max(post, depth)
        for i in range(2):
            if t >= start + (i+1)/60:
                x = recovery[i]
                if x is None or t == x[0]:
                    recovery[i] = (t, max(x[1] if x else 0.,depth))
    cuts, bound = {}, 0.
    for s in rows(path / 'material.csv'):
        owner = int(s['owner'])
        if owner in cuts or owner > 1 or s['id']!='1' or s['collar']!='true':
            continue
        bound = max(bound, *(float(s[k]) for k in ('d0_m','ctrl_m','d1_m')))
        if float(s['damage1'])==1.:
            assert s['open0']=='false' and s['open1']=='true'
            cuts[owner] = [s['time_s'],s['d1_m']]
    assert len(cuts)==2, (lead,case,cuts)
    assert all(recovery), (lead,case,recovery)
    return [start, *cuts[0], *cuts[1], bound, post, *recovery[0], *recovery[1],
            steps[-1]['bodies'], steps[-1]['total'], steps[-1]['digest']]


def sweep(folder, arms):
    folder.mkdir(parents=True,exist_ok=True)
    for name, binary in arms.items():
        with (folder / (name+'.csv')).open('x') as f:
            w = csv.writer(f,lineterminator='\n')
            w.writerow("arm case gap_m first_s pilot_s pilot_m target_s target_m socket_bound_m post_m t1_s depth1_m t2_s depth2_m bodies starts digest".split())
            for case, leads in LEADS.items():
                for lead in leads:
                    os.environ['FAST_GAP'] = str(lead)
                    dst = folder/name/str(lead)
                    if binary:
                        run(binary,dst,[case],10)
                    w.writerow([name,case,lead,*summarize(lead,dst,case)])
                    f.flush()


if __name__ == '__main__':
    sweep(Path(sys.argv[1]),dict(zip(['stock','split','fine'], map(Path,sys.argv[2:]))))
