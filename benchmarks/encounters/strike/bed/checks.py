"""Validate controls and export the accepted logs separately from trial probes."""
from pathlib import Path
import csv
import sys
from phases import INPUTS
from reduce import read_csv, write

def same(a,b):
    files=sorted(p.name for p in a.glob("tick-*.bin"))+["ticks.csv"]
    assert len(files)>1
    assert all((a/p).read_bytes()==(b/p).read_bytes() for p in files),(a,b)
    return len(files)-1

def validate(root,out):
    matches=[['baseline','candidate','case','checkpoints']]
    proofs=[['case','step','slot','owner','start_s','time_s','prior_m','extrapolated_m','actual_m','patch_m','closing','prior_x','prior_y','prior_z','x','y','z','dx','dy','dz','arm_x','arm_y','arm_z','nx','ny','nz','vx','vy','vz','fold_shift_m']]
    def record(a,b,case):
        matches.append([str(a.relative_to(root)),str(b.relative_to(root)),case,same(a,b)])
    for p in sorted((root/'prior').glob('ground-*')):
        name=p.name
        record(root/'plain'/name,root/'stock'/name,name)
        record(root/'prior-plain'/name,p,name)
        if name!='ground-normal':
            record(root/'stock'/name,p,name)
    for name in ('ground-normal','ground-oblique'):
        record(root/'stock'/name,root/'disabled'/name,name)
        record(root/'prior'/name,root/'restored-fleet'/name,name)
    for case in list(INPUTS)+['normal','oblique']:
        folder=root/'prior-extras'/case if case in INPUTS else root/'prior'
        p=folder/('ground-clear' if case=='near' else 'ground-oblique' if case=='oblique' else 'ground-normal')
        logs=(p/'test.log').read_text().splitlines()
        lines={line for line in logs if line.startswith('RIM,')}
        accepted={r['end_s']:r for r in read_csv(p/'events.csv') if r['stage']=='arrival'}
        for line in sorted(lines):
            _,t0,t,slot,*rest=line.split(',')
            if t not in accepted:
                continue
            e=accepted[t]
            fold=[]
            for item in logs:
                if item.startswith('FOLD,'+t+','):
                    _,_,seated,gap,x,y,z=item.split(',')
                    assert seated=='false'
                    fold.append(sum(float(i)**2 for i in (x,y,z))**.5)
            assert float(rest[0])>.00018 and -.05 <= float(rest[2])<0
            assert float(rest[3])>.00018 and float(rest[4])>100
            assert abs(float(t0)-float(e['start_s']))<1e-12
            proofs.append([case,e['step'],slot,e['owner'],t0,t,*rest,max(fold,default=0)])
        if case in ('near','shallow','o-minus','o-plus','o-late'):
            record(root/'extras'/case/p.name,p,case)
    assert any(r[0]=='normal' and r[1]=='996' for r in proofs)
    write(out,'controls',matches)
    write(out,'proofs',proofs)

if __name__=='__main__':
    validate(Path(sys.argv[1]),Path(sys.argv[2]))
