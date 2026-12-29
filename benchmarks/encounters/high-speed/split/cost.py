"""Reduce timing pairs with native step boundaries, keeping cold runs separate."""
from paired import ROCKETS, read
from collections import defaultdict
from pathlib import Path
from statistics import median
import csv
import sys


def summarize(root, dest):
    runs = defaultdict(dict)
    with (dest/'clock.csv').open('w') as f:
        w = csv.writer(f,lineterminator='\n')
        w.writerow('block case arm tick wall_ns'.split())
        for rec in read(root/'order.csv'):
            case, arm, block = rec['case'], rec['arm'], rec['block']
            folder = root/block/arm
            if case in ROCKETS:
                times = [round(1e6*float(r['step_ms'])) for r in read(folder/(case+'.csv'))]
            else:
                times = [int(r['wall_ns']) for r in read(folder/case/'steps.csv')]
            for i,t in enumerate(times):
                w.writerow([block,case,arm,i,t])
            if int(block):
                runs[case,arm][block]=[x/1e6 for x in times]
    with (dest/'cost.csv').open('w') as f:
        w = csv.writer(f,lineterminator='\n')
        w.writerow('case arm blocks ticks median_total_ms median_peak_ms pooled_p95_ms pooled_p99_ms max_ms over16 over33 median_pair_delta_ms faster'.split())
        for (case,arm),blocks in sorted(runs.items()):
            pool = sorted(x for r in blocks.values() for x in r)
            deltas = [sum(r)-sum(runs[case,'stock'][i]) for i,r in blocks.items()]
            assert len(blocks)==(12 if case in ROCKETS else 20)
            assert len({len(r) for r in blocks.values()})==1
            w.writerow([case,arm,len(blocks),len(blocks['1']),round(median(map(sum,blocks.values())),6),
                        median(map(max,blocks.values())),pool[-1-len(pool)//20],pool[-1-len(pool)//100],pool[-1],
                        sum(x>1000/60 for x in pool),sum(x>1000/30 for x in pool),round(median(deltas),6),sum(x<0 for x in deltas)])


if __name__=='__main__':
    summarize(*map(Path,sys.argv[1:]))
