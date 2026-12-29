"""Descriptive peak attribution after the screen. Do not change the fixed metrics."""
from collections import Counter
from pathlib import Path
from statistics import median
import csv
import sys

root = Path(sys.argv[1])
here = Path(__file__).resolve().parent
order = list(csv.DictReader((here/'order.csv').read_text().splitlines()))
assert len(order)==108
for case,tick in [('500',0),('250',45),('fly',633)]:
    for n in '234':
        peaks,second,warm_second = Counter(),Counter(),Counter()
        values = []
        for item in order:
            if (case,n)!=(item['case'],item['workers']):
                continue
            path = root/'series/runs'/item['launch']/'rows.csv'
            times = [float(row['step_ms']) for row in csv.DictReader(path.read_text().splitlines())]
            ranked = sorted(range(len(times)),key=times.__getitem__,reverse=True)
            warm = [i for i in ranked if i>=30]
            peaks[ranked[0]] += 1
            second[ranked[len(times)//100]] += 1
            warm_second[warm[len(warm)//100]] += 1
            if times[tick]==max(times):
                print('alternate peak',item['launch'],tick,times[tick])
            for i,t in enumerate(times):
                if t>16.67 and i!=32:
                    print('other miss',item['launch'],i,t)
            values.append(times[tick])
        assert len(values)==12
        print(case,n,'peak',dict(peaks),'p99',dict(second),'warm p99',dict(warm_second),
              'median at',tick,round(median(values),5))
