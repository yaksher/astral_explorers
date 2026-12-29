"""Work by disposition. Include nested floor groups, exclude ordinary forward motion."""
from collections import Counter
import csv
from pathlib import Path
import sys

fields = 'trials groups claims assemblies segments busiest_segments longest_piece unvisited extra'.split()


def read(path, focus):
    ticks = {t: {label:Counter() for label in ('all','reject','retry','retry_reject')} for t in focus}
    tick = None
    for r in csv.reader(path.open()):
        if r[0]=='T':
            tick = int(r[1])
            blocked = None
        elif tick in ticks:
            if r[0]=='A':
                trial = []
                start = r[1]
                free = r[2]=='true'
            elif r[0]=='G':
                if not trial:
                    retry = (blocked is not None and start==blocked[0] and float(r[2])<blocked[1]
                             and r[4]=='0' and free and blocked[2])
                target = float(r[2])
                size = int(r[3])
                jobs,steps = Counter(),Counter()
                work = Counter(groups=1,unvisited=size)
                trial.append(work)
            elif r[0]=='P':
                work['assemblies'] += int(r[7])
            elif r[0]=='S':
                steps[r[1]] += 1
            elif r[0]=='V':
                jobs[r[4]] += steps[r[1]]
                work['busiest_segments'] = max(jobs.values())
                work['longest_piece'] = max(work['longest_piece'],steps[r[1]])
                work['claims'] += 1
                work['unvisited'] -= 1
                work['segments'] += steps[r[1]]
            elif r[0]=='W':
                work['extra'] = int(r[1])-work['unvisited']
                assert 0<=work['extra']<=work['claims']
            elif r[0]=='F':
                rejected = r[1]=='1'
                blocked = (start,target,free) if rejected and trial else None
                if not trial:
                    continue
                for label,keep in [('all',True),('reject',rejected),('retry',retry),
                                   ('retry_reject',retry and rejected)]:
                    if keep:
                        ticks[tick][label].update(trials=1)
                        for group in trial:
                            ticks[tick][label].update(group)
    return ticks


out = csv.writer(sys.stdout,lineterminator='\n')
out.writerow(['workers','case','tick','subset',*fields])
for n in (1,4):
    for speed,focus in [(500,[32,33]),(250,[45,101,102]),(120,[760])]:
        for tick,counts in read(Path(sys.argv[1])/f'shadow-{n}-{speed}.log',focus).items():
            for subset,stats in counts.items():
                out.writerow([n,speed,tick,subset,*(stats[k] for k in fields)])
