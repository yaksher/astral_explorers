"""Bracketing natural endpoints only. Never substitute a shortened probe."""
from phases import INPUTS
from reduce import read_csv, write
from pathlib import Path
from math import inf
import sys

def measure(p):
    free = next(r for r in read_csv(p/'events.csv') if r['stage']=='free-hi')
    t=float(free['hi_s'])
    deadlines=[t+1/60,t+2/60]
    windows={}
    for r in read_csv(p/'path.csv'):
        if r['scope']!='world' or r['stage']=='target': continue
        e=float(r['end_s'])
        for i,d in enumerate(deadlines,1):
            for side,sign in [('before',1),('after',-1)]:
                if sign*(e-d)>0: continue
                row=windows.get((i,side))
                if row is None or sign*(row[0]-e)<0:
                    row=[e,r['step'],r['step'],inf,inf,set()]
                    windows[i,side]=row
                if row[0]==e:
                    row[2]=r['step']
                    row[3]=min(row[3],float(r['gap_m']))
                    row[4]=min(row[4],float(r['terrain_gap_m']))
                    row[5].add(r['owner'])
    assert len(windows)==4,p
    for (i,side), (e,start,end,patch,bed,owners) in sorted(windows.items()):
        yield [free['lo_s'],t,free['closing_mps'],i,deadlines[i-1],side,e,e-deadlines[i-1],
               start,end,len(owners),patch,bed]

if __name__=='__main__':
    root,out=map(Path,sys.argv[1:])
    rows=[['arm','case','first_lo_s','first_hi_s','closing_mps','since_ticks','deadline_s','side','time_s','offset_s','start_step','end_step','owners','min_patch_m','min_legacy_m']]
    for arm in ('stock','prior'):
        cases={c:root/arm/('ground-'+c) for c in ('normal','oblique','ridge')}
        base='extras' if arm=='stock' else 'prior-extras'
        cases.update({c:root/base/c/'ground-normal' for c in INPUTS if c!='near'})
        for case,p in cases.items():
            rows.extend([arm,case]+row for row in measure(p))
    write(out,'recovery',rows)
