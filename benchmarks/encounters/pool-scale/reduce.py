"""One block keeps all three worker counts together. All durations are ms."""
from study import *
from statistics import median
import sys

fixed = {'500':[32,33],'250':[0,45,47,101,102,169],'fly':[760]}


def stats(values,case,start):
    v = values[start:]
    ranked = sorted(v)
    return {**{f'p{p}':ranked[math.ceil(len(v)*p/100)-1] for p in (50,95,99)},
            'total':math.fsum(v),'peak':max(v),
            **{f'over{t}':sum(x>t for x in v) for t in (16.67,33.33)},
            **{f'at{i}':values[i] for i in fixed[case] if i>=start}}


def save(dest,name,data):
    keys = list(dict.fromkeys(key for row in data for key in row))
    with (dest/(name+'.csv')).open('x') as f:
        writer = csv.DictWriter(f,keys,lineterminator='\n')
        writer.writeheader()
        writer.writerows(data)


def compare(a,b,metric,draws):
    change = [(x-y if metric.startswith('over') else 100*(1-y/x)) for x,y in zip(a,b,strict=True)]
    boot = sorted(median(change[i] for i in sample) for sample in draws)
    return dict(pairs=len(a),base=median(a),candidate=median(b),gain=median(change),
                low=boot[249],high=boot[9749],wins=sum(x>0 for x in change),ties=change.count(0))


def main(root,dest):
    refs = controls(root)
    order_rows = rows(here/'order.csv')
    log = (root/'series/run.log').read_text().splitlines()
    assert log[0]==log[-2]=='verified' and log[-1].startswith('complete ')
    assert len(log)==2*len(order_rows)+3
    data,process,results,aggregate = {},[],[],[]
    for j,row in enumerate(order_rows):
        assert log[1+j*2].split()[:-1]==['launch',*row.values()]
        assert log[2+j*2].split()[:-1]==['ok',row['launch']]
        case,n = row['case'],row['workers']
        path = root/'series/runs'/row['launch']/'rows.csv'
        verify(path,refs[case],case,False)
        times = [float(r['step_ms']) for r in rows(path)]
        for window,start in [('full',0),('warm',30)]:
            metrics = stats(times,case,start)
            data[case,row['block'],n,window] = metrics
            process.append(dict(**row,window=window,peak_tick=times.index(metrics['peak'],start),**metrics))
    rng = Random(9959)
    for case in cases:
        for window in ('full','warm'):
            subset = [r for r in process if r['case']==case and r['window']==window]
            for n in '468':
                arm = [r for r in subset if r['workers']==n]
                top = max(arm,key=lambda r:r['peak'])
                aggregate.append(dict(case=case,window=window,workers=n,peak=top['peak'],
                                      block=top['block'],tick=top['peak_tick'],
                                      **{k:math.fsum(r[k] for r in arm) for k in ['total','over16.67','over33.33']}))
            for n in '68':
                for group in ['all','four-first','other-first']:
                    blocks = [r['block'] for r in subset if r['workers']==n and
                              (group=='all' or (r['order'].index('4')<r['order'].index(n))==(group=='four-first'))]
                    length = len(blocks)
                    assert length==(12 if group=='all' else 6)
                    draws = [rng.choices(range(length),k=length) for _ in range(10000)]
                    for key in data[case,blocks[0],n,window]:
                        a,b = [[data[case,i,k,window][key] for i in blocks] for k in ('4',n)]
                        results.append(dict(case=case,window=window,workers=n,group=group,metric=key,
                                            **compare(a,b,key,draws)))
    dest.mkdir()
    save(dest,'process',process)
    save(dest,'summary',results)
    save(dest,'aggregate',aggregate)


if __name__=='__main__':
    main(Path(sys.argv[1]),Path(sys.argv[2]))
