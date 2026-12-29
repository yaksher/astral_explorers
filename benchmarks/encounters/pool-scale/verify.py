"""Independent checks for released evidence and the reserved process series."""
from collections import Counter
from pathlib import Path
import sys
from study import counts, here, digest, rows, controls


def verify(root,dest):
    assert digest(root/'pin.json')==digest(here/'identity.json')=='8eba7a27bf377da684b23227c5d8dce11a804bcc6ccd59748f2b780606d484a4'
    assert digest(here/'order.csv')=='2ed9ce6cf424fb7c8dabc6374e4eebe46e2e355969071612352ff5e9cbe641db'
    refs = controls(root)
    for which in ('preflight','postflight'):
        host = (root/'series'/(which+'.log')).read_text()
        assert "AC Power" in host and "No thermal warning" in host
    events = (root/'series/run.log').read_text().splitlines()
    assert events[0]==events[-2]=='verified' and len(events)==219
    assert events[-1].startswith('complete ')
    start = 1798542420
    assert start<=float(events[1].split()[-1])<=float(events[-1].split()[-1])<start+100
    raw = {}
    over = Counter()
    for i,item in enumerate(rows(here/'order.csv')):
        launch,case,n = (item[key] for key in ('launch','case','workers'))
        assert events[i*2+1].split()[:-1]==['launch',*item.values()]
        assert events[i*2+2].split()[:-1]==['ok',launch]
        path = root/'series/runs'/launch
        table = rows(path/'rows.csv')
        for row,reference in zip(table,refs[case],strict=True):
            assert {k:v for k,v in row.items() if k!='step_ms'}=={k:v for k,v in reference.items() if k!='state'}
            if float(row['step_ms'])>16.67:
                over[case,n,row['tick']] += 1
        v = [float(r['step_ms']) for r in table]
        assert len(v)==counts[case] and min(v)>0
        raw[launch] = v
        report = dict(pair.split('=') for pair in (path/'err').read_text().split()[3:])
        assert abs(float(report['total_ms'])-sum(v))<=.00051+.00005*len(v)
        assert abs(float(report['peak_ms'])-max(v))<=.00056
        assert v[int(report['worst_tick'])]==max(v)
    assert len(raw)==108
    samples = rows(dest/'process.csv')
    assert len(samples)==216
    for r in samples:
        v = raw[r['launch']][30 if r['window']=='warm' else 0:]
        for p in [50,95,99]:
            assert float(r['p'+str(p)])==sorted(v)[(len(v)*p-1)//100]
        assert int(r['over33.33'])==sum(t>33.33 for t in v)
        assert int(r['over16.67'])==sum(t>16.67 for t in v)
    print('Verified',len(raw),'launches and',sum(map(len,raw.values())),'step rows')
    print('Over 16.67 ms by case, workers and tick',sorted(over.items()))


if __name__=='__main__':
    verify(*map(Path,sys.argv[1:]))
