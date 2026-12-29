"""Count only strictly shorter adjacent floor retries with no accepted transition."""
from collections import Counter, defaultdict
import csv
from pathlib import Path
import sys

KEYS = 'trials rejects groups claims extra starts reused identical changed assemblies same_until same_end same_gap gap_changed diff_b segments equal_prefix finish_diff busiest busiest_fresh write_bytes read_bytes'.split()


def count(path):
    stats = defaultdict(Counter)
    previous = None
    tick = -1
    for row in csv.reader(path.open()):
        key = row[0]
        if key == 'T':
            tick = int(row[1])
            previous = None
        elif key == 'A':
            out = stats[tick]
            out['trials'] += 1
            group = None
            start, free = row[1], row[2] == 'true'
        elif key == 'G':
            out['groups'] += 1
            if group is not None:
                previous = None
            group = defaultdict(dict)
            stop = -1
            target = float(row[2])
            if previous and (start != previous[0] or target >= previous[1] or
                             row[4] != '0' or not free or not previous[2]):
                previous = None
        elif key in ('P','V','S','B'):
            body = group[int(row[1])]
            body.setdefault(key, row[2:])
            if key in ('B','S'):
                body.setdefault('path',[]).append(row[2:])
        elif key == 'W':
            stop = int(row[1])
        elif key == 'F':
            rejected = row[1] == '1'
            out['rejects'] += rejected
            if group is not None:
                loads = Counter()
                fresh = Counter()
                for slot, data in group.items():
                    out['claims'] += 1
                    out['extra'] += slot < stop
                    if 'P' not in data:
                        continue
                    out['starts'] += 1
                    out['segments'] += sum(len(x)==3 for x in data.get('path',[]))
                    worker = data['V'][2]
                    loads[worker] += 1
                    old = previous[3].get(slot) if previous else None
                    if not old or 'P' not in old:
                        out['write_bytes'] += int(data['P'][2])
                        fresh[worker] += 1
                        continue
                    out['reused'] += 1
                    if data['P'][0] != '3':
                        out['changed'] += 1
                        continue
                    out['identical'] += 1
                    out['read_bytes'] += int(data['P'][2])
                    out['assemblies'] += int(data['P'][5])
                    out['same_until'] += data['P'][3] == old['P'][3]
                    out['same_end'] += data.get('S') == old.get('S') and 'S' in data
                    out['finish_diff'] += data['V'][0] != old['V'][0]
                    if 'B' in data and 'B' in old:
                        for a, b in zip(data['path'],old['path']):
                            if a != b:
                                break
                            out['equal_prefix'] += len(a) == 3
                        out['gap_changed'] += data['B'][2] != old['B'][2]
                        out['same_gap'] += data['B'][2] == old['B'][2]
                        out['diff_b'] += data['B'][3] != old['B'][3]
                out['busiest'] += max(loads.values(),default=0)
                out['busiest_fresh'] += max(fresh.values(),default=0)
            previous = (start,target,free,group) if rejected and group is not None else None
    return stats


if __name__ == '__main__':
    w = csv.writer(sys.stdout,lineterminator='\n')
    w.writerow(['workers','case','tick', *KEYS])
    for n in (1,4):
        for speed, keys in [(500,[32,33]),(250,[45,101,102]),(120,[760])]:
            path = Path(sys.argv[1])/f'shadow-{n}-{speed}.log'
            data = count(path)
            data['all'] = sum(data.values(),Counter())
            for t in [*keys,'all']:
                w.writerow([n,speed,t, *(data[t][k] for k in KEYS)])
