"""Reduce the preregistered complete paired sample offline with the standard library."""
from collections import Counter
from statistics import median
import random
from series import plan, check
from verify import *

fixed = {'500':[32,33], '250':[0,45,101,102], 'lune':[]}
metrics = ['step_ns', 'step_cpu_ns','callback_ms','callback_cpu_ms','submit_ms','submit_cpu_ms',
           'gpu_ms','end_to_end_ms']
orders = ['overall','base','trial']
thresholds = [16.67,33.33]

def save(file,records):
    with (dest/file).open('x') as f:
        out = csv.DictWriter(f,list(records[0]),lineterminator='\n')
        out.writeheader()
        out.writerows(records)

def stats(values,indices):
    n = len(values)
    ordered = sorted(values)
    return dict(p95=ordered[math.ceil(.95*n)-1], p99=ordered[math.ceil(.99*n)-1],
                worst=ordered[-1],total=math.fsum(values),
                **{f'at{i}':values[i] for i in indices},
                **{f'over{t}':sum(x>t for x in values) for t in thresholds})

def series(path, case):
    log = (path/'hashes.txt').read_text().splitlines()
    assert {line.split()[1] for line in log} == {
        'frame.kfr','frame.png','frames.csv','frames.csv.err','steps.csv'}
    for line in log:
        h, fn = line.split()
        if archive and fn in ('frame.kfr','frame.png'):
            assert f'{case}/timeline' in (root/'frozen.log').read_text()
            assert h in next(line for line in (root/'frozen.log').read_text().splitlines()
                             if line.startswith(f'checks/base/{case}/timeline '))
        else:
            assert digest(path/fn)==h
    if archive:
        steps,frames = rows(path/'steps.csv'),rows(path/'frames.csv')
        assert len(steps)==211 and len(frames)==181
        assert all(int(s['frame'])==i and int(s['tick'])==max(0,i+1) for i,s in enumerate(steps,-30))
        reference = rows(helper/f'{case}.csv')
        for s in steps:
            row = reference[int(s['tick'])]
            assert all(s[k]==row[k] for k in s if k not in ('frame','step_ns','step_cpu_ns'))
        expected = rows(root/'checks/base'/case/'timeline/frames.csv')
        assert [int(s['frame']) for s in frames]==list(range(181))
        assert all(s['patches']==ref['patches'] and s['in_flight']=='1'
                   for s,ref in zip(frames,expected,strict=True))
        steps = steps[30:]
    else:
        steps,frames = timeline(path,case)
    return {k: [float(r[k])/(1e6 if k.endswith('_ns') else 1) for r in
                (steps if k.endswith('_ns') else frames)] for k in metrics}

def interval(delta, draws):
    v = sorted(median(delta[i] for i in sample) for sample in draws)
    return v[249],v[9749]

def line(case, field, metric, group, left, right, draws):
    counts = metric.startswith('over')
    delta = [(a-b if counts else 100*(1-b/a)) for a,b in zip(left,right,strict=True)]
    lo, hi = interval(delta, draws)
    return dict(case=case,span=field,metric=metric,first=group,pairs=len(left),
                base=median(left),trial=median(right),gain=median(delta),lo=lo,hi=hi,
                wins=sum(d>0 for d in delta),ties=delta.count(0))

def main():
    if not archive:
        check()
    order = here/'order.csv'
    assert order.read_text().splitlines() == list(plan())
    log = (root/'series/run.log').read_text().splitlines()
    assert log[-1].startswith('complete ')
    assert [s.split()[1] for s in log if s.startswith('ok ')] == [r['launch'] for r in rows(order)]
    data, raw, summary, pools, maxima = {}, [], [], [], []
    for r in rows(order):
        run = series(root/'series/runs'/r['launch'],r['case'])
        key = (r['case'],int(r['block']),r['arm'])
        assert key not in data
        data[key] = run, r['first']
        for field,v in run.items():
            table = stats(v, fixed[r['case']])
            raw.append({**r,'span':field,'peak_frame':v.index(max(v)),
                        **{k:table.get(k,'') for k in keys}})
    rng = random.Random(9959)
    for case, indices in fixed.items():
        for group in orders:
            paired = [b for b in range(1,13)
                      if group=='overall' or data[case,b,'base'][1]==group]
            n = len(paired)
            assert n == (12 if group=='overall' else 6)
            draws = [rng.choices(range(n),k=n) for _ in range(10000)]
            for field in metrics:
                by_arm = []
                for arm in arms:
                    values = [data[case,b,arm][0][field] for b in paired]
                    by_arm.append([stats(v,indices) for v in values])
                    all_calls = [x for v in values for x in v]
                    peaks = Counter(v.index(max(v)) for v in values)
                    maxima.append(dict(case=case,span=field,first=group,arm=arm,
                                       **dict(peak_frames=' '.join(f'{i}x{count}' for i,count in sorted(peaks.items())))))
                    at = all_calls.index(max(all_calls))
                    pools.append(dict(case=case,span=field,first=group,arm=arm,calls=len(all_calls),
                                      peak_block=paired[at//181],peak_frame=at%181,**stats(all_calls,[])))
                for metric in by_arm[0][0]:
                    left,right = [[s[metric] for s in arm] for arm in by_arm]
                    summary.append(line(case,field,metric,group,left,right,draws))
    dest.mkdir()
    for name,table in [('process',raw),('summary',summary),('pooled',pools),('maxima',maxima)]:
        save(name+'.csv',table)

if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError('Run with assertions enabled')
    archive = sys.argv[4:]==["archive"]
    keys = stats([1]*181,[0,32,33,45,101,102])
    dest = root/sys.argv[3]
    main()
