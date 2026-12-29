"""Bootstrap complete paired processes, keeping within-process order and stalls."""
import csv
import gzip
import math
import random
from collections import defaultdict
from pathlib import Path

here = Path(__file__).resolve().parent
folder=here.parents[2]/'target/study/qualify'
cases='cut flight fast camera map hold edits'.split()
clocks=['wall_ns','main_ns','process_ns']

def quantile(values,p):
    return values[math.ceil(p*len(values))-1]

def stats(values):
    seq=sorted(values)
    return [round(quantile(seq,q)*1e-6,6) for q in (.5,.95,.99,1)]

def bounds(a,b):
    # Bootstrap the paired median of per-process quantiles. Pooling all frames
    # instead would silently give extra weight to unequal trace lengths.
    ratios=[trial/base for base,trial in zip(a,b) if base>0]
    if len(ratios)!=30:return ['']*3
    rng=random.Random(5129)
    samples=sorted(quantile(sorted(rng.choices(ratios,k=30)),.5) for _ in range(5000))
    return [round(100*(ratio-1),3) for ratio in [quantile(sorted(ratios),.5),quantile(samples,.025),quantile(samples,.975)]]

def main():
    blocks=defaultdict(list)
    metadata={}
    lines=[]
    rows=[]
    for path in sorted(folder.glob('*.csv')):
        pair,order,arm=path.stem.split('-')
        text=path.read_text().splitlines()
        if not lines:lines.append('pair,order,arm,'+text[0])
        lines.extend(f'{pair},{order},{arm},'+line for line in text[1:])
        block=defaultdict(list)
        for r in csv.DictReader(text):
            frame=int(r['frame'])
            key=r['case'],frame
            counts=(r['patches'],r['trees'],r['sprites'])
            assert metadata.setdefault(key,counts)==counts,(path,key)
            if frame<16:continue
            for clock in clocks:block[r['case'],clock].append(int(r[clock]))
        for case in cases:
            for clock in clocks:
                values=block[case,clock]
                assert len(values)==336
                rows.append([pair,order,arm,case,clock,*stats(values),sum(values)*1e-6])
                blocks[case,clock,arm].append(values)
    (here/'qualification.csv.gz').write_bytes(gzip.compress(('\n'.join(lines)+'\n').encode(),mtime=0))
    with (here/'blocks.csv').open('w') as f:
        writer=csv.writer(f,lineterminator='\n')
        writer.writerow('pair order arm case clock p50_ms p95_ms p99_ms worst_ms sum_ms'.split())
        writer.writerows(rows)
    with (here/'qualification.csv').open('w') as f:
        writer=csv.writer(f,lineterminator='\n')
        writer.writerow('case clock arm n p50_ms p95_ms p99_ms worst_ms sum_ms gt16 gt33 p95_pct low95 high95 p99_pct low99 high99'.split())
        for case in cases:
            for clock in clocks:
                a,b=[blocks[case,clock,arm] for arm in ('base','trial')]
                assert len(a)==len(b)==30
                left,right=[[stats(v) for v in group] for group in (a,b)]
                def compare(index):
                    return bounds([v[index] for v in left],[v[index] for v in right])
                for arm,group in [('base',a),('trial',b)]:
                    all_frames=sum(group,[])
                    confidence=compare(1)+compare(2) if arm=='trial' and clock=='wall_ns' else ['']*6
                    row=[case,clock,arm,len(all_frames),*stats(all_frames),round(sum(all_frames)*1e-6,3),
                         sum(t>1e9/60 for t in all_frames),sum(t>1e9/30 for t in all_frames),*confidence]
                    writer.writerow(row)
                    if clock=='wall_ns':print(*row)
if __name__=='__main__':
    main()
