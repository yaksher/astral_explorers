"""Check the full original series or its portable archive and reduce exactly 60 pairs."""
import csv
import hashlib
import math
from pathlib import Path
import random
from statistics import median
import sys

if not __debug__:
    raise RuntimeError("Use Python with assertions")
here = Path(__file__).resolve().parent
root = Path(sys.argv[1])
dest = Path(sys.argv[2])
fixed = (0,45,47,101,102,169)
spans = ('submit_ms','submit_cpu_ms','step_ns','step_cpu_ns','callback_ms',
         'callback_cpu_ms','gpu_ms','end_to_end_ms')
arms = ('base','trial')


def read(file):
    return list(csv.DictReader(file.read_text().splitlines()))


def write(name, records):
    with (dest/name).open('x') as out:
        writer = csv.DictWriter(out, fieldnames=list(records[0]), lineterminator='\n')
        writer.writeheader()
        writer.writerows(records)


def stats(values):
    ranked = sorted(values)
    return dict(p95=ranked[math.ceil(.95*len(values))-1],
                p99=ranked[math.ceil(.99*len(values))-1],
                worst=max(values),total=math.fsum(values),
                over16=sum(t>16.67 for t in values),
                over33=sum(t>33.33 for t in values),
                **{f'at{i}':values[i] for i in fixed})


def process(item):
    path = root/'series/runs'/item['launch']
    hashes = {name:digest for digest,name in
              (line.split() for line in (path/'hashes.txt').read_text().splitlines())}
    assert set(hashes)=={'frame.kfr','frame.png','frames.csv','frames.csv.err','steps.csv'}
    for name,digest in hashes.items():
        if name in ('frame.kfr','frame.png'):
            assert digest == images[name]
        if name not in images or (path/name).exists():
            assert hashlib.sha256((path/name).read_bytes()).hexdigest() == digest
    log = (path/'frames.csv.err').read_text()
    assert 'thermal state 0, low power 0' in log
    assert 'Apple M3 Max offscreen output 3456x2234, scene 3456x2234, depth 3456x2234, 4x MSAA' in log
    steps = read(path/'steps.csv')
    host = read(path/'frames.csv')
    assert len(steps)==211 and len(host)==181
    for i,s in enumerate(steps,-30):
        expected = reference[max(0,i+1)]
        assert int(s['frame'])==i
        assert all(v==expected[k] for k,v in s.items()
                   if k not in ('step_ns','step_cpu_ns','frame'))
    for i,row in enumerate(host):
        assert row['in_flight']=='1' and int(row['frame'])==i
        assert row['patches']==baseline[i]['patches']
        assert all(float(row[k])==0 for k in ('visible','target_ms','presented_ms','interval_ms'))
        assert all(math.isfinite(float(v)) for v in row.values())
    return {span:[float(r[span])/(1e6 if span.endswith('_ns') else 1)
                  for r in (steps[30:] if span.endswith('_ns') else host)] for span in spans}


def paired(left, right, draws, count):
    differences = [a-b for a,b in zip(left,right,strict=True)]
    gains = differences if count else [100*(1-b/a) for a,b in zip(left,right)]
    result = dict(base=median(left),trial=median(right),gain=median(gains),
                  saved_us='' if count else median(differences)*1000,
                  wins=sum(x>0 for x in gains),ties=gains.count(0))
    if draws:
        estimates = sorted(median(gains[i] for i in sample) for sample in draws)
        result.update(lo=estimates[249],hi=estimates[9749])
    return result


ledger = (root/'series/run.log').read_text().splitlines()
order = read(here/'order.csv')
assert ledger[-1].startswith('complete ')
assert [r.split()[1:3] for r in ledger if r.startswith('launch ')] == [
    [r['launch'],r['arm']] for r in order]
assert [r.split()[1] for r in ledger if r.startswith('ok ')] == [r['launch'] for r in order]
assert len(order)==120
reference = read(root/'controls/250.csv')
baseline = read(root/'controls/frames.csv')
images = dict(zip(['frame.kfr','frame.png'],(root/'eligible.log').read_text().splitlines()[2].split()[1:],strict=True))
assert ledger[:4]==ledger[-5:-1]==(root/'eligible.log').read_text().splitlines()
records, paired_data, process_rows, attribution = {}, {}, [], []
for item in order:
    data = process(item)
    key = (item['pair'],item['arm'])
    records[key] = data
    for span, values in data.items():
        assert min(values)>0
        metrics = stats(values)
        paired_data[key,span] = metrics
        process_rows.append({**item,'span':span,'peak':values.index(max(values)),**metrics})
        if span.startswith('submit'):
            for label in ('p99','worst'):
                index = values.index(metrics[label])
                attribution.append({**item,'span':span,'rank':label,'frame':index,
                                    'submit_us':values[index]*1000,
                                    'full_ms':data['end_to_end_ms'][index]})

rng = random.Random(9959)
summary, blocks, pooled = [], [], []
for group in ('overall', *arms, *map(str,range(1,7))):
    pairs = [row['pair'] for row in order[::2] if group in ('overall',row['first'],row['block'])]
    n = len(pairs)
    assert n == (10 if group.isdigit() else 60 if group=='overall' else 30)
    draws = [] if group.isdigit() else [rng.choices(range(n),k=n) for _ in range(10000)]
    for span in spans:
        for metric in paired_data[('1','base'),span]:
            left,right = [[paired_data[(pair,arm),span][metric] for pair in pairs] for arm in arms]
            estimates = paired(left,right,draws,metric.startswith('over'))
            table = summary if draws else blocks
            table.append(dict(group=group,span=span,metric=metric,pairs=n,**estimates))
        for arm in arms:
            vals = [v for pair in pairs for v in records[pair,arm][span]]
            peak = vals.index(max(vals))
            measurements = {k:v for k,v in stats(vals).items() if not k.startswith('at')}
            pooled.append(dict(group=group,span=span,arm=arm,calls=len(vals),
                               peak_pair=pairs[peak//181],frame=peak%181,**measurements))

dest.mkdir()
for name, table in [('process',process_rows),('summary',summary),('blocks',blocks),
                    ('pooled',pooled),('attribution',attribution)]:
    write(name+'.csv', table)
