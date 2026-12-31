"""Independent one-turn geometry and impulse, using the previously recorded gap."""
import importlib.util
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('extreme', HERE.parent/'rim-extreme/check.py')
r = importlib.util.module_from_spec(spec)
spec.loader.exec_module(r)
c = r.c
H, R = c.H, c.R
GAP = 100e-6
OFF = 250e-6
CUT, END = 100e-6, 250e-6


def separation(t):
    return GAP + 2*H*math.sin(t/2)**2 - R*math.sin(t)


def radial(t):
    return R*math.cos(t)-H*math.sin(t)


def first():
    # The separation derivative is -radial(t), strictly negative
    # over the complete bracket. No earlier point can cross the plane.
    assert radial(END)>.624 and separation(CUT)>0>separation(END)
    lo,hi = CUT,END
    for _ in range(60):
        t = (lo+hi)/2
        if separation(t)>0:
            lo = t
        else:
            hi = t
    assert separation(lo)>0>=separation(hi) and hi-lo<1e-18
    return hi


def expected(offset, inertia):
    """Planar saturated friction. Return receiver clearance, normal impulse and loss."""
    t = first()
    y = radial(t)
    margin = R-abs(y-offset)
    if margin<=0:
        return margin,None,None
    # Orient X toward the receiver and choose positive spin. Point
    # velocity on the donor is (y,H+gap), with y>0 the radial magnitude.
    a = (H+GAP,-y,0.)
    b = (-H,offset-y,0.)
    u = (1.,.45,0.)
    inv = (2/c.MASS + sum(c.cross(x,u)[2]*(-x[1])/inertia for x in (a,b)))
    normal = y/inv
    before = (-y,-H-GAP,0.)
    change = c.mul(u,2/c.MASS)
    for x in (a,b):
        change = c.add(change,c.cross(c.mul(c.cross(x,u),1/inertia),x))
    j = c.mul(u,normal)
    after = c.add(before,c.mul(change,normal))
    assert abs(after[0])<1e-14 and after[1]<0
    return margin,normal,-.5*c.dot(j,c.add(before,after))


def baseline():
    table = r.read()
    gap = {k:v for k,v in table.items() if k[0]=='gap' and k[7]=='stock'}
    assert len(gap)==8
    for key,v in gap.items():
        t = float(key[5])
        pose, = [p for p in v['poses'] if p['phase']=='commit']
        assert abs(pose['dx']-2*H-GAP)<1e-14
        assert abs(pose['dy'])<1e-12 and pose['dz']==0
        assert abs(c.geometry(pose)[0]-max(0.,-separation(t)))<1e-14
        assert v['work'][0]['first_push']==(-1 if t==CUT else END)
        assert v['points'][0]['toi']==0 and v['points'][0]['opening']==0
        assert v['poses'][0]['iax']==v['poses'][0]['ibx']==761.6015928983693
    print('crossing_s', first(), 'gap_at_cut_m',separation(CUT),'overlap_at_end_m',-separation(END))
    for offset in (0., OFF, -OFF):
        result = expected(offset,761.6015928983693)
        assert (result[0]>0)==(offset>=0)
        print('toward_m',offset,'margin_m normal_Ns loss_J',*result)


if __name__=='__main__':
    baseline()
