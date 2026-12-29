"""Exercise the ordinary release output path and discard timing fields unread."""
import csv,os,sys,subprocess
from pathlib import Path
from pilot import ARMS,CASES,WORKERS,SMALL,refs,require,save
build,out=map(Path,sys.argv[1:])
reference=refs(out)
checks=[]
for arm in ARMS:
    for n in WORKERS:
        for case in [*CASES,'small']:
            small=case=='small'
            program='fast_work' if small else 'saturn_crash'
            args=['time','1',*SMALL] if small else CASES[case]
            payload = subprocess.check_output([build/'bin'/arm/program,*args],
                     env=dict(os.environ, ASTRAL_PHYSICS_THREADS=str(n)),
                     stderr=subprocess.PIPE,text=True,timeout=30)
            rows=[{k:v for k,v in r.items() if k not in ('step_ms','step_ns','state','run')}
                  for r in csv.DictReader(payload.splitlines())]
            require(rows==reference[arm,case],(arm,n,case))
            checks.append(dict(arm=arm,workers=n,case=case,ticks=len(rows),nonclock_equal=1))
save(out,'nonclock.csv',checks)
