"""Rigid post-placement coast. All spatial decisions use outward bounds."""
from dataclasses import dataclass

from directed import I, ONE, TAU, add, cross, dot, mul, need, norm, rat, stored, sub, trig, unit
from field import Field

END = 12000000
NS = 10**9
PAD = rat(20,10**12)
AXIS = (rat(0),rat(0),rat(1))


@dataclass
class Shape:
    key: int
    base: tuple
    radius: I


def vec(row,prefix=''):
    return tuple(stored(row[prefix+j]) for j in 'xyz')


class Moon:
    def __init__(self,initial,frame,omega,tilt=0,away=False,reverse=False,phase=0):
        self.initial,self.frame,self.spin = initial,frame,omega
        self.tilt,self.away,self.reverse,self.phase = tilt,away,reverse,phase

    def setup(self,meter):
        need(self.frame['body']=='Moon' and len(self.initial)==3,'body')
        need(self.phase in (0,1/32) and self.tilt in (-1,0,1),'chart')
        p,m = self.initial[0]
        need(all(int(row['revision'])==int(row['edited'])==0 and
                 row['stage']=='initial' and int(row['owner'])==0 and
                 all(float(state[prefix+k])==0 for k in 'xyz'
                     for prefix in ('w','l','drift_','turn_')) for row,state in self.initial),'domain')
        C = vec(m)
        self.C = C
        self.v = vec(m,'v')
        axis = unit(vec(p,'a'))
        right = unit(cross(axis,AXIS))
        sn,cs = trig(rat(self.tilt,10000))
        def turn(x):
            return add(add(mul(x,cs),mul(cross(right,x),sn)),mul(right,dot(right,x)*(1-cs)))
        if self.away:
            self.v = add(self.v,mul(axis,rat(3,4)))
        self.omega = stored(self.spin)
        rho = norm(C)
        self.gravity = mul(C,rat(-4902800118000)/(rho.sq()*rho))
        self.basis = turn(axis),right,turn(cross(axis,right))
        self.transforms,self.sites,self.angles = {},{},{}

        need(abs(self.omega).h<rat(27,10**7).l and norm(self.v).h<6*ONE and
             norm(self.gravity).h<rat(163,100).l,'speed')
        # Decompose relative speed into nominal axial motion and residual.
        rel = sub(self.v,mul(cross(AXIS,C),self.omega))
        v = rat(1,4) if self.away else rat(-1,2)
        need(norm(sub(rel,mul(self.basis[0],v))).h<rat(1,1000).l,'axial-speed')
        self.increasing = self.away
        self.shapes = []
        self.tapers = []
        for row,state in (self.initial[::-1] if self.reverse else self.initial):
            need(all(row['a'+j]==p['a'+j] and state[j]==m[j] for j in 'xyz'),'axes')
            c = add(C,turn(sub(add(vec(self.frame,'origin_'),vec(row)),C)))
            h,b,d = [stored(row[k]) for k in ('length','radius','top')]
            need(min(h.l,b.l)>0 and d.l>=0 and abs(b-d).h*16<h.l*80,'solid')
            base = sub(c,mul(self.basis[0],h/2))
            for end,r in ((base,b),(add(c,mul(self.basis[0],h/2)),d)):
                a = sub(end,C)
                radial = norm([dot(a,k) for k in self.basis[1:]])+r
                extent = norm((dot(a,self.basis[0]),radial))
                need(extent.h<rat(2493,1000).l,'extent')
            self.tapers.append(abs(b-d)/h)
            self.shapes.append(Shape(int(row['index']),base,b))
        self.shapes.sort(key=lambda s:s.key)
        need([s.key for s in self.shapes]==[0,1,2],'indices')

        meter.take('source')
        self.field = Field(C)
        self.k = rat(self.field.k,100)
        self.width = 0
        self.hashes = sum(r[2] for r in self.field.bands[1:])
        dv = []
        for axis in self.basis:
            arm = mul(axis,rat(1,20))
            dv.append((self.read(add(C,arm),meter,'probe')-self.read(sub(C,arm),meter,'probe'))*10)
        slack = self.k*rat(254,100)+rat(1,10**6)
        need((dv[0]-slack).l>rat(8,10).h,'axial')
        self.across = norm(dv[1:])+slack
        need(self.across.h<rat(16,100).l,'transverse')

    def read(self,x,meter,kind):
        meter.take(kind)
        g = self.field.gap(x)
        self.width = max(self.width,g.h-g.l)
        return g

    def position(self,t,site):
        if site not in self.sites:
            key,r,angle = site
            b = self.shapes[key]
            if angle not in self.angles:
                self.angles[angle] = trig(TAU*rat(*angle.as_integer_ratio()))
            sn,cs = self.angles[angle]
            arm = add(mul(self.basis[1],cs),mul(self.basis[2],sn))
            self.sites[site] = add(b.base,mul(arm,b.radius*rat(*r.as_integer_ratio())))
        if t not in self.transforms:
            dt = rat(t,NS)
            delta = mul(add(self.v,mul(self.gravity,dt/2)),dt)
            self.transforms[t] = delta,trig(-dt*self.omega)
        d,(s,c) = self.transforms[t]
        x,y,z = add(self.sites[site],d)
        return x*c-y*s,x*s+y*c,z

    def gap(self,t,site,meter):
        g = self.read(self.position(t,site),meter,'material')
        return g+I(-PAD.h,PAD.h)
