"""Rigid inertial diagnostics of single-owner discontinuities on the accepted clock."""
from pathlib import Path
import math
import csv
import sys

def vector(row,prefix):
    return tuple(float(row[prefix+k]) for k in 'xyz')

def sub(a,b):
    return tuple(x-y for x,y in zip(a,b))

def plus(a,b):
    return tuple(x+y for x,y in zip(a,b))

def scale(a,factor):
    return tuple(x*factor for x in a)

def cross(a,b):
    return tuple(a[i-2]*b[i-1]-b[i-2]*a[i-1] for i in range(3))

def dot(a,b):
    return sum(x*y for x,y in zip(a,b))

def body(r,m):
    v=vector(r,'v')
    w=vector(r,'w')
    l=vector(r,'l')
    return (scale(v,m),l,vector(r,''),0.5*m*dot(v,v),0.5*dot(w,l))

def measure(p):
    pending={}
    with (p/'frames.csv').open() as src:
        for r in csv.DictReader(src):
            if r['index']!='0' or r['stage'] not in ('arrival','response'): continue
            t=r['time_s']
            key=(r['owner'], t)
            mass=float(r['mass'])
            p1,l1,c1,k1,s1=body(r,mass)
            if r['stage']=='arrival':
                assert key not in pending
                pending[key]=r
            else:
                before=pending.pop(key)
                assert float(before['mass'])==mass
                p0,l0,c0,k0,s0=body(before,mass)
                impulse=sub(p1,p0)
                torque=sub(l1,l0)
                shift=sub(c1,c0)
                yield [before['step'],r['step'],t,r['owner'],r['selected'],r['full'],mass,
                       k0,s0,k1,s1,k0+s0-k1-s1,math.hypot(*shift),*impulse,*torque,
                       *scale(impulse,-1),*scale(plus(cross(c1,impulse),torque),-1)]
    assert not pending

if __name__=='__main__':
    writer=csv.writer(sys.stdout,lineterminator='\n')
    writer.writerow('case,in_step,out_step,time_s,owner,selected,full,mass_kg,trans_in_j,rot_in_j,trans_out_j,rot_out_j,rigid_loss_j,center_shift_m,jx,jy,jz,dlx,dly,dlz,reaction_x,reaction_y,reaction_z,reaction_lx,reaction_ly,reaction_lz'.split(','))
    for arg in sys.argv[1:]:
        for r in measure(Path(arg)):
            writer.writerow([Path(arg).name]+r)
