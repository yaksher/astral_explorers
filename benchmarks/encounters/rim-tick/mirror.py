"""Distinguish the local Y impulse from the later Y coast in the same Earth orbit."""
from decimal import Decimal as D, localcontext
import check

MU = D('398600435507000')  # Body::Earth.mu(), m^3/s^2
RADIUS = D('6551008.4')    # formation, m
MASS = D(2250)


def flow(q):
    x, y, vx, vy = q
    r2 = x*x+y*y
    scale = -MU/(r2*r2.sqrt())
    return vx, vy, x*scale, y*scale


def coast(q, duration, steps):
    """Independent Cartesian RK4. No calls to the game's Kepler propagator."""
    h = duration/steps
    def shifted(delta, t):
        return tuple(x+t*dx for x, dx in zip(q, delta))
    for _ in range(steps):
        a = flow(q)
        b = flow(shifted(a, h/2))
        c = flow(shifted(b, h/2))
        d = flow(shifted(c, h))
        q = shifted(tuple((i+2*j+2*k+l)/6 for i,j,k,l in zip(a,b,c,d)), h)
    return q


def reconstruct(v, steps):
    start = v['poses'][0]
    before, after = [next(p for p in v['poses'] if p['phase']==label)
                     for label in ('before','transmitted')]
    row = v['points'][-1]
    event, = v['events']
    assert event['time']==before['time']==after['time']==row['at']
    assert all(p['dz']==p['vaz']==p['vbz']==0 for p in v['poses'])
    t0 = D(start['time'])
    hit = D(row['at'])
    anchor = coast((D(0), RADIUS, (MU/RADIUS).sqrt(), D(0)), t0, steps)
    assert abs(anchor[3]-D(start['vay']))<D('1e-15')
    a = anchor[:2]+(D(start['vax']),D(start['vay']))
    b = (a[0]+D(start['dx']),a[1]+D(start['dy']),D(start['vbx']),D(start['vby']))
    a,b = (coast(q,hit-t0,steps) for q in (a,b))
    assert abs(a[0]+D(row['ax'])-D(event['px']))<D('1e-10')
    assert abs(a[1]+D(row['ay'])-D(event['py']))<D('2e-9')
    def kick(q,sign):
        return q[:2]+(q[2]+sign*D(row['jx'])/MASS,q[3]+sign*D(row['jy'])/MASS)
    a,b = kick(a,-1),kick(b,1)
    def rel(p):
        return D(p['vby'])-D(p['vay'])
    jump = rel(after)-rel(before)
    assert abs(jump-2*D(row['jy'])/MASS)<D('2e-16')
    observed=[rel(after)]
    forecast=[b[3]-a[3]]
    epoch=hit
    for p in v['poses']:
        if p['phase']=='publish':
            t=D(p['time'])
            a,b=(coast(q,t-epoch,steps) for q in (a,b))
            epoch=t
            observed.append(rel(p))
            forecast.append(b[3]-a[3])
    return jump,observed,forecast


def verify(table):
    with localcontext() as ctx:
        ctx.prec=42
        for key,v in table.items():
            if key[-1]!='trial' or key[0] not in check.TARGETS or key[2]!='1':
                continue
            reverse=table[key[:2]+('-1',)+key[3:]]
            j,k=(x['points'][-1] for x in (v,reverse))
            assert (j['jx'],j['jy'],j['jz'])==(k['jx'],-k['jy'],-k['jz'])
            for member in ('va','vb'):
                def jump(w):
                    before,after=[next(p for p in w['poses'] if p['phase']==label)
                                  for label in ('before','transmitted')]
                    return tuple(D(after[member+i])-D(before[member+i]) for i in 'xyz')
                p,q=jump(v),jump(reverse)
                assert p[0]==q[0] and p[2]==q[2]==0 and abs(p[1]+q[1])<D('2e-17')
            x,y=(reconstruct(w,8) for w in (v,reverse))
            for w,fine in ((v,x),(reverse,y)):
                coarse=reconstruct(w,4)
                assert max(abs(a-b) for a,b in zip(fine[2],coarse[2]))<D('1e-20')
            assert abs(x[0]+y[0])<D('2e-16')
            raw=[a+b for a,b in zip(x[1],y[1])]
            rk=[a+b for a,b in zip(x[2],y[2])]
            assert max(abs(a-b) for a,b in zip(raw,rk))<D('1e-15')
            # Retain the exact older threshold. The later observation fails it.
            assert abs(raw[0])<abs(raw[1])<D('1e-11')<abs(raw[2])
            print(*key[:2], 'jump sum',float(x[0]+y[0]),'after, tick 1, tick 2',
                  'observed',list(map(float,raw)), 'coast',list(map(float,rk)))


if __name__=='__main__':
    verify(check.read(check.ROOT))
