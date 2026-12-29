"""Reduce complete balanced blocks. Validate every nonclock field before pairing."""
from bench import CASES, EXTRA, SUITES
from collections import Counter, defaultdict
import csv
from datetime import datetime
import math
from pathlib import Path
import random
from statistics import median
import sys

from report import metrics


def load(path):
    return list(csv.DictReader(path.open()))


def save(path, rows):
    with path.open('w') as f:
        writer = csv.DictWriter(f, list(dict.fromkeys(k for row in rows for k in row)),lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


def compare(folder, out):
    out.mkdir(exist_ok=True)
    refs = {}
    arms = list(dict.fromkeys(r['arm'] for r in load(folder/'identity.csv')))
    assert len(arms)==2
    names = (folder/'order.log').read_text().splitlines()
    timestamps = [datetime.fromisoformat(s.split()[0]) for s in names]
    assert timestamps==sorted(timestamps)
    names = [s.split()[1] for s in names]
    n = len(names)//(2*len(SUITES))-1
    assert n>=12 and n%2==0
    workers_seen = sorted(int(f.stem.split('-')[2]) for f in folder.glob(f'trace-{arms[0]}-*-500.csv'))
    assert {1,4}.issubset(workers_seen)
    for case in SUITES:
        for arm in arms:
            for workers in workers_seen:
                for mode in ('trace','work') if case!='small' else ('trace',):
                    rows = load(folder/f'{mode}-{arm}-{workers}-{case}.csv')
                    assert refs.setdefault((mode,case),rows)==rows
    historic = load(Path(__file__).resolve().parents[2]/'high-speed/work/ticks.csv')
    for case in CASES:
        unclocked = [r for r in historic if r["case"]==case]
        assert refs['trace',case] == [dict(tick=t['tick'],state=t['state']) for t in unclocked]
        assert refs['work',case] == [{k:v for k,v in t.items() if k not in ('case','state')} for t in unclocked]
    blocks = []
    totals = defaultdict(lambda: defaultdict(dict))
    for b in range(n+1):
        chunk = names[8*b:8*b+8]
        assert set(chunk)=={f'{b:02}-{arm}-{case}' for case in SUITES for arm in arms}
        assert all(x.split('-')[2]==y.split('-')[2] for x,y in zip(chunk[::2],chunk[1::2]))
        for name in chunk:
            _,arm,case = name.split('-')
            rows = load(folder/'time'/(name+'.csv'))
            times = defaultdict(list)
            if case=='small':
                for r in rows:
                    times[r['case']].append(int(r.pop('step_ns'))/1e6)
                    assert r.pop('state')=='0'*16
                wanted = [{k:v for k,v in r.items() if k not in ('step_ns','state')}
                          for r in refs['trace',case]]
                assert rows==wanted and list(times)==EXTRA,name
            else:
                times[case] = [float(r.pop('step_ms')) for r in rows]
                assert rows==refs['work',case],name
            for track,ts in times.items():
                assert all(math.isfinite(t) and t>=0 for t in ts)
                row = metrics(track, ts) if track in CASES else dict(
                    total=sum(ts),p95=max(ts),p99=max(ts),peak=max(ts),worst_tick=ts.index(max(ts)),
                    over16_67=sum(t>16.67 for t in ts),over33_33=sum(t>33.33 for t in ts),
                    over_budget=sum(t>1000/60 for t in ts))
                blocks.append(dict(case=track,arm=arm,block=b,**row))
                if b:
                    totals[track][b][arm]=row
    assert len(names)==8*(n+1)
    save(out/'blocks.csv',blocks)
    report = []
    effects = []
    rng = random.Random(745014)
    ranks = sorted(sorted(rng.choices(range(n),k=n))[n//2-1:n//2+1] for _ in range(10000))
    for case in [*CASES,*EXTRA]:
        pairs = list(totals[case].values())
        assert len(pairs)==n and Counter(next(iter(p)) for p in pairs)=={a:n//2 for a in arms}
        for arm in arms:
            values = [p[arm] for p in pairs]
            stats = {k: (sum if k.startswith('over') else median)(v[k] for v in values)
                     for k in values[0] if k!='worst_tick'}
            worst=max(values,key=lambda v:v['peak'])
            ticks = (int(CASES[case][-1]) if case in CASES else
                     sum(t['case']==case for t in refs['trace','small']))
            runs = {f'runs_{k}':sum(v[k]>0 for v in values) for k in stats if k.startswith('over')}
            report.append(dict(case=case,arm=arm,pairs=n,calls=ticks*n,**stats,**runs,
                               worst=worst['peak'],tick=worst['worst_tick']))
        for k in stats:
            if k.startswith('over'):
                continue
            diff = sorted((p[arms[1]][k]/p[arms[0]][k]-1)*100 for p in pairs)
            interval = sorted((diff[a]+diff[b])/2 for a,b in ranks)
            effects.append(dict(case=case,metric=k,delta_pct=round(median(diff),3),
                                lo=round(interval[249],3),hi=round(interval[9749],3),
                                faster=sum(v<0 for v in diff)))
    save(out/'summary.csv',report)
    save(out/'effect.csv',effects)


if __name__=='__main__':
    compare(*map(Path,sys.argv[1:]))
