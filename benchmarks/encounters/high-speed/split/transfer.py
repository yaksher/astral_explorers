"""Identify the changed secondary hit by original source, independent of owner indices."""
from collections import defaultdict
import csv
from pathlib import Path
import sys

sys.path.insert(0,str(Path(__file__).resolve().parent.parent/'pair'))
from report import records,groups

PILOT = ('0-1-0','0-5-9','0-5-10')


def measure(arm, root, case, write):
    data = root / case
    rows = list(groups(records(data / 'path.csv')))
    charges = defaultdict(list)
    for e in records(data/'events.csv'):
        if e['stage']!='push' or (e['a'],e['b'])!=('0','2'):
            continue
        sample = int(e['sample'])
        b = next(r for r in rows[sample] if r['owner']=='2' and r['index']==e['ib'])
        charges[sample,b['source_id']].append(float(e['loss_j']))
    first = min(sample for sample,_ in charges)
    for src in PILOT:
        def station(sample):
            return min((r for r in rows[sample] if r['source_id']==src),
                       key=lambda r: float(r['gap_m']))
        arrival = station(first-1)
        assert arrival['stage']=='arrival' and station(first)['stage']=='response'
        loss = charges[first,src]
        write([arm,case,src,first,arrival['end_s'],arrival['owner'],arrival['index'],
               arrival['other'],arrival['other_index'],arrival['gap_m'],len(loss),sum(loss),
               arrival['edited'],station(first)['edited'],station(-1)['owner']])


if __name__ == '__main__':
    output = csv.writer(sys.stdout,lineterminator='\n')
    output.writerow('arm case source sample time_s owner solid nearest opposite_solid gap_m rows loss_j wear0 wear1 final_owner'.split())
    for arm,root in zip(['stock','split','fine'], sys.argv[1:]):
        for case in ['pair-head','pair-opposed','pair-bulk','pair-warp','pair-preset']:
            measure(arm,Path(root),case,output.writerow)
