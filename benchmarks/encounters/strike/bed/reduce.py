"""Reduce natural observations and keep the two diagnostic modes separate."""
from pathlib import Path
import argparse
import csv
import math
from balance import measure
from ledger import read, layers
from phases import INPUTS

def read_csv(path):
    with path.open() as f:
        yield from csv.DictReader(f)

def write(out, name, rows):
    with (out/(name+".csv")).open('x') as f:
        writer = csv.writer(f,lineterminator="\n")
        writer.writerows(rows)

def vector(r,prefix):
    return tuple(float(r[prefix+d]) for d in 'xyz')

def audit(path,reference):
    ticks=list(read_csv(path/'ticks.csv'))
    assert ticks and all(float(r['mass_kg'])==1050 and float(r['end_s'])>float(r['start_s']) and r['limited']=='false' for r in ticks)
    same=all((path/f"tick-{r['tick']}.bin").read_bytes()==(reference/f"tick-{r['tick']}.bin").read_bytes() for r in ticks)
    path_rows = read_csv(path/'path.csv')
    frames = read_csv(path/'frames.csv')
    worst={};count=split=0
    for r,s in zip(path_rows,frames,strict=True):
        for a,b in [('step','step'),('index','index'),('end_s','time_s'),('stage','stage'),('owner','owner')]:
            assert r[a]==s[b]
        if r['scope']=='free' or r['stage']=='target': continue
        count+=1
        split+=int(s['full']!=s['selected'])
        for k in ('gap_m','terrain_gap_m'):
            if float(r[k])<float(worst.get(k,{k:math.inf})[k]):
                worst[k]=r
    pair=max((float(r['depth_m']) for r in read_csv(path/'pairs.csv') if r['stage']!='target'),default=0.)
    tail=ticks[-1]
    header=[len(ticks),ticks[0]['end_s'],tail['end_s'],tail['mass_kg'],tail['revision'],tail['debris'],count,split,int(same)]
    for k in ('gap_m','terrain_gap_m'):
        r=worst[k]
        header.extend([r['step'],r['part'],float(r[k])])
    return header+[pair]

def report(root,out):
    out.mkdir(parents=True)
    curves=[['arm','case','ticks','tick1_s','end_s','mass_kg','edits','debris','samples','selected_differs','equal_checkpoints','patch_step','patch_part','min_patch_m','legacy_step','legacy_part','min_legacy_m','pair_peak_m']]
    dense=[['arm','case','step','stage','owner','part','solid','time_s','patch','legacy','support','min_selected','min_full','min_substrate','min_before','post_at_previous','previous_at_post','idx','natural','bowl_only','rim_total','modeled','error_m']]
    sums=[['arm','case','step','stage','owner','part','index','time_s','order','radius_m','depth_m','x','excavation_m','rise_m','gap_after_m']]
    balance=[['arm','case']+'in_step,out_step,time_s,owner,selected,full,mass_kg,trans_in_j,rot_in_j,trans_out_j,rot_out_j,rigid_loss_j,center_shift_m,jx,jy,jz,dlx,dly,dlz,reaction_x,reaction_y,reaction_z,reaction_lx,reaction_ly,reaction_lz'.split(',')]
    for arm in ('stock','wall','blanket','refit','prior'):
        nominal = {p.name[7:]:p for p in (root/arm).glob('ground-*') if p.is_dir()}
        for case in INPUTS:
            base='extras' if arm=='stock' else arm+'-extras'
            folder=root/base/case
            for p in folder.glob('ground-*'): nominal[case]=p
        for case,path in sorted(nominal.items()):
            reference=root/'extras'/case/path.name if case in INPUTS else root/'stock'/path.name
            curves.append([arm,case]+audit(path,reference))
            print(arm,case,flush=True)
            if case not in ('normal','oblique','ridge','steep','n-minus','n-plus','n-late','groove'): continue
            for row in measure(path):
                balance.append([arm,case]+row)
            if not (path/'rays.csv').exists() or case not in ('normal','oblique','groove'): continue
            for r in read_csv(path/'rays.csv'):
                step=int(r['step'])
                active = r['stage'] in ('edit','arrival','response') or (case=='normal' and (993<=step<=1015 or 907<=step<=917) and r['part'].startswith('2-')) or (case=='oblique' and 824<=step<=826)
                if not active: continue
                header=[arm,case,step,r['stage'],r['owner'],r['part'],r['index'],r['time_s']]
                details=[r[k] for k in ('patch','legacy','support_selected','selected_min','full_min','substrate_min','prior_min','post_at_prior','prior_at_post','idx','natural')]
                if case=='groove':
                    dense.append(header+details+['']*4)
                    continue
                cuts=read(path/'beds'/(r['full']+'.bin'))
                natural=float(r['natural']); running=natural; total_bowl=total_rim=0.
                for k,(x,bowl,rim) in enumerate(layers(vector(r,'f'),cuts,arm=='blanket')):
                    total_bowl+=bowl;total_rim+=rim;running+=bowl-rim
                    if (case=='normal' and r['part']=='2-Fore' or case=='oblique' and r['part']=='1-Whole' and r['index']=='0'):
                        sums.append(header+[k+1,*cuts[k][1:],x,bowl,rim,running])
                error=running-float(r['full_min'])
                assert abs(error)<1e-7,(arm,case,step,error)
                dense.append(header+details+[natural+total_bowl,total_rim,running,error])
    write(out,'cases',curves)
    write(out,'rays',dense)
    write(out,'layers',sums)
    write(out,'balance',balance)

if __name__=='__main__':
    p=argparse.ArgumentParser()
    p.add_argument("root",type=Path)
    p.add_argument("out",type=Path)
    args=p.parse_args()
    report(args.root,args.out)
