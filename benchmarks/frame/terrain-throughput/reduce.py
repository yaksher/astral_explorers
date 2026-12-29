"""Reduce wall, process and backend clocks separately. Keep full series for review."""
import csv
import gzip
from pathlib import Path
import math
from collections import defaultdict
import hashlib

here=Path(__file__).resolve().parent
work=here.parents[2]/'target/study/pilot'
def stats(ns):
    vals=sorted(ns)
    return [len(ns),*[round(vals[math.ceil(q*len(vals))-1],6) for q in (.5,.95,.99,1)],
            sum(v>1000/60 for v in vals),sum(v>1000/30 for v in vals),round(sum(vals),6)]

groups=defaultdict(list)
out=[]
for path in sorted(work.glob('*.csv')):
    i,arm,job=path.stem.split('-')
    with path.open() as f:
        rows=list(csv.DictReader(f))
    if not rows:raise ValueError(path)
    if job=='cpu':
        for r in rows:
            frame=int(r['frame'])
            metric='startup' if frame<16 else 'warm'
            for name in ['wall_ns','main_ns','process_ns']:
                groups[(r['case'],metric,name,arm)].append(float(r[name])*1e-6)
    else:
        for name in ['callback_ms','callback_cpu_ms','submit_ms','submit_cpu_ms','gpu_ms','end_to_end_ms','queue_ms','acquire_ms','slot_wait_ms','completion_ms']:
            groups[(job,'metal',name,arm)].extend(float(r[name]) for r in rows)
        out.append([path.stem,hashlib.sha256(path.with_suffix('.png').read_bytes()).hexdigest()])
    for r in rows:
        assert r['patches'].isdigit(),r
with (here/'images.csv').open('w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['draw','sha256'])
    w.writerows(out)
with (here/'summary.csv').open('w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow('case phase clock arm n p50_ms p95_ms p99_ms worst_ms over16 over33 total_ms'.split())
    for k,values in sorted(groups.items()):
        w.writerow([*k,*stats(values)])
        if k[3]=='trial' and ((k[1]=='warm' and k[2]=='wall_ns') or (k[1]=='metal' and k[2] in ('callback_ms','gpu_ms','end_to_end_ms'))):
            a=stats(groups[(*k[:3],'base')])
            b=stats(values)
            print(*k[:3],*[f'{x:.3f}/{y:.3f}' for x,y in zip(a[1:4],b[1:4])])
for name in ('cpu','metal'):
    data=[]
    for p in sorted(work.glob('*.csv')):
        if (name=='cpu')!=p.name.endswith('cpu.csv'):continue
        lines=p.read_text().splitlines()
        if not data:data.append('run,'+lines[0])
        data.extend(p.stem+','+row for row in lines[1:])
    (here/(name+'.csv.gz')).write_bytes(gzip.compress(('\n'.join(data)+'\n').encode(),mtime=0))
