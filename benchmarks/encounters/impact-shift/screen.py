"""Rank accepted near pairs and inspect same-tick terrain interventions."""
from collections import Counter, defaultdict
import csv
import gzip
from math import hypot
from pathlib import Path
import sys

from bracket import OUT, vec, sub


def records(d, name, raw=False):
    path = d/(name+'.csv')
    with (path.open() if path.exists() else gzip.open(str(path)+'.gz','rt')) as f:
        yield from (csv.reader(f) if raw else csv.DictReader(f))


def screen(d):
    clock = {int(x['seq']):x for x in records(d,'clock')}
    assert all(r['common']=='true' for r in clock.values())
    pairs = defaultdict(dict)
    for row in records(d,'near'):
        seq = int(row['seq'])
        state = clock[seq]
        t = int(state['tick'])
        ix = (row['a'],row['i'],row['b'],row['j'])
        for key in [state['phase'],'internal' if state['phase']!='publish' else 'publish']:
            prev = pairs[t].get(key,(-1e10,))
            value = -float(row['gap']),seq,ix
            pairs[t][key] = max(prev,value)
    print(d)
    for t, phases in sorted(pairs.items()):
        if not (t<=2 or 30<=t<=38 or 52<=t<=60 or max(v[0] for v in phases.values())>.3):
            continue
        print(t,' '.join(f'{ph} {v[0]:.4f} {v[1]} {"/".join(v[2])}'
             for ph,v in phases.items() if ph in ['internal','cut','publish']))
    events = list(records(d,'audit',True))
    print(Counter((x[1],x[2] if x[2]=='clear' else x[6]) for x in events))
    for r in events:
        if r[2]=='audit' and r[6]=='material': print('crossing',r)
    worst = sorted(((hypot(*sub(vec(x['applied']),vec(x['before']))),x['id'],x['time'],x['seq'])
                    for x in records(d,'floor')),reverse=True)
    print('terrain',worst[:6])
    print('11', [x for x in worst if x[1]=='11'][:4])


if __name__ == '__main__':
    for name in sys.argv[1:]:
        screen(OUT/name)
