"""Frozen two-ring control, without game collision or terrain code."""
import csv
import gzip
import json
import sys
from math import cos, hypot, sin, tau
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / 'dist/21-impact-shift'
BASE = OUT / 'inputs/impact-depth'
sys.path.insert(0, str(BASE))
from bed import R, basis, certify_clear, direct, fixed, floor
from hull import add, cross, dot, mul, sub, unit, vec


def frame(row, solid):
    u = vec(solid['shape'][6:])
    assert hypot(*u[:3]) < 1e-12 and u[-1] == u[-2]
    axis = tuple(dot(v, u[3:6]) for v in basis(solid))
    side = unit(cross(axis, (0., 0., 1.)))
    return axis, side, cross(axis, side), u[6], u[7]


def world(row, arm):
    p = vec(row['before'])
    for w, d in zip(basis(row), arm):
        p = add(p, mul(w, d))
    return p


def gap(p, t, beds, journal=None):
    site = fixed(p, t)
    return hypot(*p) - R - (direct(site, beds, journal) if journal else floor(site, beds))


def controls():
    data = json.load(gzip.open(BASE / 'results/witness.json.gz'))['bed']
    for arm, i in [('before',303),('before',304),('before',384),('after',0),('after',1)]:
        fixture = data[arm]
        row = fixture['ground'][i]
        assert row['high_energy'] == 'true' and row['journal']
        solid = fixture['shapes'][row['com']]
        axis, x, z, h, r = frame(row, solid)
        bowls = fixture['bowls'][:int(row['revision'])]
        p, n = vec(row['before']), vec(row['normal'])
        t = float(row['time'])
        tangent = mul(n, R + float(row['height']))
        pole = vec(row['arm'])
        raw = hypot(*add(tangent, pole)) - R
        assert abs(raw - float(row['gap'])) < 2e-6 and raw < 0
        assert gap(add(p,pole), t, bowls, row['journal']) > 5
        rims = []
        for s in [-1., 1.]:
            def point(a):
                local = add(mul(axis,h*s), add(mul(x,r*cos(a)),mul(z,r*sin(a))))
                return gap(world(row,local),t,bowls), a, local
            step = tau/256
            low = min(point(j*step) for j in range(256))
            for _ in range(18):
                step /= 2
                low = min(low, point(low[1]-step), point(low[1]+step))
            rims.append(low)
        d, _, local = min(rims)
        site = world(row,local)
        full = gap(site,t,bowls,row['journal'])
        if arm == 'before' and i == 304:
            prior = fixture['ground'][303]
            assert prior['com'] == row['com'] and prior['journal'] == row['journal']
            t0 = float(prior['time'])
            a = world(prior,local)
            for journal in (None,row['journal']):
                assert gap(a,t0,bowls,journal) > .008 and gap(site,t,bowls,journal) < -.016
            lo, hi = 0., 1.
            for _ in range(40):
                m = (lo + hi)/2
                q = add(a, mul(sub(site,a),m))
                if gap(q,t0+(t-t0)*m,bowls) > 0:
                    lo = m
                else:
                    hi = m
            print(f'Chord estimate only {t0+(t-t0)*hi:.15f} s. Material arm {local}.')
            assert row['touching']=='false' and float(prior['gap']) < float(row['gap'])
        if arm == 'after':
            u = unit(sub(world(row,axis),p))
            low = unit(sub(mul(u,dot(u,p)),p))
            bound = certify_clear(p,u,low,h,r,t,bowls,fixture['skids'])
            assert bound > .7 and row['touching']=='true'
        else:
            bound = ''
        yield [arm,i,t,float(row['gap']),gap(add(p,pole),t,bowls,row['journal']),
               *(v[0] for v in rims),full,bound,hypot(*sub(p,vec(row['applied'])))]


if __name__ == '__main__':
    with (OUT / 'bracket.csv').open('w') as f:
        w = csv.writer(f, lineterminator='\n')
        w.writerow('source,index,time,tangent,pole_full,base,top,low_full,bound,shift'.split(','))
        w.writerows(controls())
