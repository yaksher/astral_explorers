"""Check coverage with a join-only export that has no hooks in any fragment job."""
import csv
import json
from pathlib import Path
import sys

from capture import CASES, check_build, run
from export import digest, need
from reader import LABELS, group, inputs, read
from reduce import FOCUS, store


def census(root,revision,reference,out):
    info=inputs(reference,revision)
    exe,count=check_build(root,'count',revision)
    control,stock=check_build(root,'control',revision)
    delta={k for k in set(count['files'])|set(stock['files']) if count['files'].get(k)!=stock['files'].get(k)}
    need(delta=={'src/debris_parallel.rs','examples/probe_ledger.rs'},'unexpected count edits')
    need(digest(control)==info['binary']['control'] and digest(exe) not in info['binary'].values(),
         'count executable identity')
    with (reference/'controls.csv').open() as stream:
        refs=group(csv.DictReader(stream),lambda r:r['case'])
    out.mkdir()
    rows=[]
    meta=dict(revision=revision,source=count['source'],binary=digest(exe),runs={},
              private={k:count['files'][k] for k in sorted(delta)})
    for case in CASES:
        needed={k:[] for k in 'BIE'}
        for r in read(reference/f'trace1-{case}.raw'):
            if type(r).__name__ in needed:
                needed[type(r).__name__].append(r)
        batches=sorted([b for b in needed['B'] if b.first>1 and b.pool],key=lambda b:b.batch)
        stops={r.batch:r.slot for r in needed['I']}
        results={r.batch:r.kind for r in needed['E']}
        for label in LABELS:
            trace=label!='work'
            actual=run(exe,case,trace,out,label,True)
            for a,r in zip(actual,refs[case],strict=True):
                fields={'tick','state'} if trace else set(r)-{'state','case'}
                need(set(a)==fields and all(a[k]==r[k] for k in fields),'count trace/work mismatch')
            path=out/f'{label}-{case}.raw'
            meta['runs'][path.name]=digest(path)
            joined=[tuple(map(int,s.split(','))) for s in path.read_text().splitlines()]
            for b,(target,n,left,stop) in zip(batches,joined,strict=True):
                need((target,n,stop)==(b.target,b.n,stops.get(b.batch,-1)),'changed stop or join')
                need(0<=left<=max(stop,0),'invalid deque')
            for tick in ['all',*map(str,FOCUS[case])]:
                for scene in ('any','reject'):
                    take=[(n,left,stop) for b,(_,n,left,stop) in zip(batches,joined)
                          if (tick=='all' or b.tick==int(tick)) and (scene=='any' or results[b.batch]==2)]
                    rows.append(dict(case=case,capture=label,tick=tick,probe=scene,joined=len(take),
                                     jobs=sum(n-left for n,left,_ in take),
                                     restored=sum(max(stop,0)-left for _,left,stop in take),
                                     unclaimed=sum(left for _,left,_ in take)))
    store(out/'census.csv',rows)
    (out/'counts.json').write_text(json.dumps(meta,indent=2,sort_keys=True)+'\n')


if __name__=='__main__':
    census(Path(sys.argv[1]),sys.argv[2],Path(sys.argv[3]),Path(sys.argv[4]))
