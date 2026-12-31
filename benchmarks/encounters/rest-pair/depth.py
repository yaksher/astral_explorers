"""Independent overlap bounds for a pair of circular frusta in their local frame."""
import math
import re

def dot(a,b): return a[0]*b[0]+a[1]*b[1]+a[2]*b[2]
def add(a,b): return a[0]+b[0],a[1]+b[1],a[2]+b[2]
def sub(a,b): return a[0]-b[0],a[1]-b[1],a[2]-b[2]
def mul(q,a): return q*a[0],q*a[1],q*a[2]
def cross(a,b): return (a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0])
def unit(a): return mul(1/math.sqrt(dot(a,a)),a)

def frustum(s):
    assert 'form: Taper' in s,s
    values = list(map(float,re.findall(r': ([-+.e0-9]+)',s)))
    assert len(values)==9
    return tuple(values[:3]),unit(values[3:6]),*values[6:]

def support(s,n):
    origin,axis,half,r1,r2=s
    u = dot(n,axis)
    v = cross(axis,cross(n,axis))
    q = math.sqrt(dot(v,v))
    end = 2*half*u > q*(r1-r2)
    p = add(origin,mul(half if end else -half,axis))
    return add(p,mul((r2 if end else r1)/q,v)) if q>1e-15 else p

def bracket(a,b,delta,hint,epsilon=1e-11):
    """Expand an inner polytope. The nearest face and a fresh support bound depth."""
    def point(n):
        return sub(sub(support(a,n),support(b,mul(-1,n))),delta)
    n=unit(hint)
    u=unit(cross(n,(1.,0.,0.) if abs(n[0])<.8 else (0.,1.,0.)))
    v=cross(n,u)
    pts=[point(d) for d in (n,mul(-1,n),u,v)]
    pivot=mul(.25,add(add(pts[0],pts[1]),add(pts[2],pts[3])))
    def face(i,j,k):
        x=pts[i]
        d=unit(cross(sub(pts[j],x),sub(pts[k],x)))
        if dot(d,sub(x,pivot))<0:
            j,k=k,j
            d=mul(-1,d)
        return dot(d,x),d,(i,j,k)
    hull=[face(0,1,2),face(1,2,3),face(2,3,0),face(3,0,1)]
    upper=dot(n,pts[0])
    for _ in range(128):
        lower,d,_=min(hull)
        p=point(d)
        upper=min(upper,dot(d,p))
        if upper < 0:
            return -math.inf,upper
        if upper-lower <= epsilon:
            assert upper>=lower-1e-12
            return lower,upper
        # Remove visible faces. Directed shared edges cancel, leaving the boundary
        # of the visible patch to connect to the new support vertex.
        horizon=set()
        keep=[]
        for height,normal,triangle in hull:
            if dot(normal,p) <= height + 1e-14:
                keep.append((height,normal,triangle))
            else:
                for i,j in zip(triangle,triangle[1:]+triangle[:1]):
                    if (j,i) in horizon: horizon.remove((j,i))
                    else: horizon.add((i,j))
        assert len(horizon)>=3
        k=len(pts)
        pts.append(p)
        hull=keep+[face(i,j,k) for i,j in sorted(horizon)]
    raise AssertionError((lower,upper))

def measure(path):
    with path.open() as f:
        header=next(f).strip().split(',')
        for line in f:
            data=dict(zip(header,line.rstrip().split(',',len(header)-1),strict=False))
            if data['phase']!='publish' or int(data['tick'])<607:
                continue
            raw=-float(data['gap'])
            out = dict(tick=data['tick'],call=data['call'],depth=raw)
            if raw > 0.:
                assert data['i']==data['j']=='0'
                a,b=map(frustum,data['shapes'].split('|'))
                axis=lambda prefix: tuple(float(data[prefix+i]) for i in 'xyz')
                lo,hi=bracket(a,b,axis('d'),axis('n'))
                if int(data['tick']) in (2858,3660,4185,4820,6871):
                    # A different starting simplex with no solver direction hint.
                    x,y=bracket(a,b,axis('d'),axis('d'),epsilon=1e-12)
                    assert max(lo,x)<=min(hi,y)+1e-12
                    assert (hi<0)==(y<0)
                yield dict(**out,lower=lo,upper=hi)
            else:
                yield dict(**out,lower='',upper='')

if __name__=='__main__':
    from check import table
    from pathlib import Path
    import sys
    table(Path(sys.argv[2]),measure(Path(sys.argv[1])))
