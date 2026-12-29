"""Check the changed worker routine in both uninstrumented binaries and the untimed trial log."""
from collections import Counter
import csv
from pathlib import Path
import sys

sys.path.insert(0,str(Path(__file__).resolve().parent.parent))
from bench import identity

root = Path(sys.argv[1])
with (root/'jobs.csv').open('w') as f:
    w = csv.writer(f,lineterminator='\n')
    w.writerow('arm,name,binary_sha256,job_bytes,job_sha256'.split(','))
    digests = set()
    for arm in ['stock','claim']:
        for row in identity(root,arm,True):
            assert row[-1] not in digests
            digests.add(row[-1])
            w.writerow(row)

fields = 'fresh,matched,err,ok_retry,ok_all,pilot,delta_count,untouched,restored_extra,cloned_in_worker'.split(',')
with (root/'dual.csv').open('w') as f:
    w = csv.writer(f,lineterminator='\n')
    w.writerow(['case','tick',*fields])
    for speed,focus in [(500,[32,33]),(250,[45,101,102])]:
        real = root/f'series/trace-stock-4-{speed}.csv'
        shadow = root/f'dual/{speed}.csv'
        assert real.read_bytes()==shadow.read_bytes()
        totals = Counter()
        job = None
        for row in csv.reader((root/f'dual/{speed}.log').open()):
            if row[0].startswith("parked "): continue
            if row[0]=='T':
                t = int(row[1])
                assert not job
                continue
            if row[0]=='J':
                assert not job
                job = tuple(map(int,row[1:4]))
                continue
            for k in (t,'all'):
                if row[0]=='F':
                    assert not job
                    totals[k,'fresh'] += 1
                    continue
                assert row[0]=='R' and job
                n,left,stop = job
                assert n==int(row[3]) and 0<=left<=stop<=n
                totals[k,'matched'] += 1
                totals[k,'pilot'] += int(row[6])
                totals[k,'delta_count'] += int(row[3]!=row[4])
                totals[k,'untouched'] += left
                totals[k,'restored_extra'] += max(stop-left,0) if stop<n else 0
                totals[k,'cloned_in_worker'] += n-left
                why = 'err' if int(row[5]) else 'ok_retry' if stop<n else 'ok_all'
                totals[k,why] += 1
            job = None
        assert not job and totals['all','matched']>0
        for k in [*focus,'all']:
            w.writerow([speed,k,*(totals[k,v] for v in fields)])
