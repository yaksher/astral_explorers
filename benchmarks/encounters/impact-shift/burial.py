"""Validate two independent false-pole / true-burial cases on original TER7."""
import gzip
import json
from math import cos, hypot, sin, tau
from pathlib import Path
import struct
import sys

from bracket import OUT, gap
from hull import add, cross, mul, sub, unit, vec
from results import energy, movement, table


def bowls(payload):
    data=bytes.fromhex(payload)
    assert data[:4]==b'TER\x07'
    cursor=8
    for _ in range(struct.unpack_from('<I',data,4)[0]):
        body,x,y,z,r,h,kind=struct.unpack_from('<B5dB',data,cursor)
        assert body==0 and kind in (1,2)
        cursor+=42
        if kind==1:
            yield ((x,y,z),r,h)
        else:
            cursor+=24
    assert cursor==len(data)


def check(path):
    v=json.load(gzip.open(path))['500']
    for tick, seq, t in [(53,'4133','0.9008047199034023'),(58,'4404','0.9866809913322901')]:
        def match(r):
            return r.get('id')=='27' and r['seq']==seq and r['time']==t
        row,=[r for r in v['floor'] if match(r)]
        a,b=[r for r in v['audit'] if r['kind']=='step' and match(r)]
        assert a['stage']=='free' and b['stage']=='ground' and row['high_energy']=='true'
        assert a['center']==row['before'] and b['center']==row['applied'] and a['shape']==b['shape']
        time=float(t)
        v0,v1=vec(a['center']),vec(b['center'])
        raw=v['journals'][row['journal']]
        cuts=list(bowls(raw))
        assert len(cuts)==int(row['revision'])
        def compare(p):
            return gap(p,time,cuts),gap(p,time,cuts,raw)
        pole=compare(add(v0,vec(row['arm'])))
        q=vec(a['shape'][6:])
        axis,half,radius=q[3:6],q[6],q[7]
        assert radius==q[8]
        # Use a separate, fixed azimuth convention and sample actual arms.
        u=unit(cross(axis,(0.,1.,0.)))
        w=cross(axis,u)
        def minimum(c):
            arms=(add(q[:3],add(mul(axis,half*(i/4-1)),
                mul(add(mul(u,cos(j*tau/64)),mul(w,sin(j*tau/64))),radius)))
                for i in range(9) for j in range(64))
            return min(compare(add(c,arm)) for arm in arms)
        low=minimum(v0)
        after=minimum(v1)
        # Both surfaces intersect a point, so no clearance certificate
        # may pass, even if the tangent pole itself is far above the ground.
        assert max(*low,*after)<-2.
        assert (min(pole)>.54 if tick==53 else max(pole)<-3.)
        m=float(a['mass'])
        k0,u0=energy(a,m)
        k1,u1=energy(b,m)
        assert abs(k0-float(a['k']))<1e-5 and abs(k1-float(b['k']))<1e-5
        frame,_=movement(a,b['center'],m)
        dk=k1-k0+float(b['rot'])-float(a['rot'])
        yield dict(tick=tick,time=t,pole_sub=pole[0],pole_full=pole[1],
            wall_sub=low[0],wall_same_full=low[1],after_sub=after[0],after_same_full=after[1],
            shift=hypot(*sub(v1,v0)),delta_k=dk,position_k=frame,impulse_k=dk-frame,delta_u=u1-u0)


if __name__=='__main__':
    table(OUT/'report/buried.csv',check(Path(sys.argv[1])))
