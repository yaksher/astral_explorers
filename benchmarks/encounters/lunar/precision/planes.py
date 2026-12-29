"""Analytic controls on aligned stacked frusta and disjoint level pads."""
from directed import ONE, TAU, need, rat, trig
from detect import Search, TIERS
from directed import stored
from model import END, NS, Shape


class Pads:
    # Each tuple is (ID, radius, minimum at the pad, v, a, transverse slope).
    phase = 0.
    k = rat(0)

    def __init__(self,profiles,known=True):
        self.profiles = profiles
        self.known = known

    def setup(self,meter):
        need(self.known,'unmarked')
        rows = sorted(self.profiles)
        self.shapes = [Shape(i,None,b) for i,b,*_ in rows]
        need([s.key for s in self.shapes]==list(range(len(rows))),'ids')
        self.coeff = [row[2:] for row in rows]
        self.across = max((abs(slope) for g,v,a,slope in self.coeff),key=lambda x:x.h)
        spread = [abs(a)*END/(2*NS) for g,v,a,slope in self.coeff]
        velocity = [v for g,v,a,slope in self.coeff]
        self.increasing = all((v-d).l>=0 for v,d in zip(velocity,spread))
        need(self.increasing or all((-v-d).l>=rat(35,100).h and (-v+d).h<=ONE
                                    for v,d in zip(velocity,spread)),'nonmonotone-or-slow')

    def gap(self,t,site,meter):
        meter.take('material')
        i,r,turn = site
        g,v,a,slope = self.coeff[i]
        dt = rat(t,NS)
        x = rat(*r.as_integer_ratio())*trig(TAU*rat(*turn.as_integer_ratio()))[1]
        return g+v*dt+a*(dt-rat(END,2*NS)).sq()/2+self.shapes[i].radius*(abs(slope)+slope*x)


def controls(initial,reverse):
    cases = {
        'rest': (0,0,0,0,True),
        'rest-unmarked': (0,0,0,0,False),
        'near-level': (10,0,0,1,False),
        'near-known': (10,0,0,1,True),
        'separate': (10,2,0,0,True),
        'graze': (20,0,2,0,True),
        'tangent': (0,0,2,0,True),
        'shallow': (-10,0,2,0,True),
        'approach': (1000,-5,0,0,True)
    }
    for case,(gap,speed,acceleration,slope,known) in cases.items():
        z = rat(0)
        profiles = []
        for p,_ in reversed(initial):
            b = stored(p['radius'])
            j = stored(p['top'])
            length = stored(p['length'])
            need((abs(j-b)*slope/10000).h<length.l,'profile')
            off = (rat(5,8)-b)*slope/10000
            profiles.append((int(p['index']),b,z+rat(gap,10**6)+off,rat(speed,10),
                             rat(acceleration),rat(slope,10000)))
            z += length
        for n in TIERS:
            result = Search(Pads(profiles[::-1] if reverse else profiles,known),n).run()
            yield dict(case=case,budget=n,**result)
