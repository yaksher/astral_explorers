"""Check the portable T-22 baseline against material geometry and impulse balance."""
import argparse
import csv
import gzip
import io
import math
import struct
from pathlib import Path

R, T = 0.625, 0.005843
H = struct.unpack('f', struct.pack('f', 1.70))[0] / 2
BAND, SLOP = 120e-6, 50e-6


def near(value, expected, error=1e-12):
    assert abs(float(value) - expected) < error, (value, expected)


def reference(t, h):
    return R*math.sin(t) - h*(1-math.cos(t))


def crossing(depth):
    return math.asin((0.85+depth)/math.hypot(R, 0.85)) - math.atan2(0.85, R)


def finite(state, which, spin):
    # Rotate the frame by pi about Z when the second tank spins.
    sign = 1 - 2*which
    moving, fixed = ('a','b') if which == 0 else ('b','a')
    c, s = [sign*float(state['n'+moving+k]) for k in 'xy']
    t = float(state['time'])
    near(c, math.cos(t))
    near(s, spin*math.sin(t))
    near(state['n'+fixed+'x'], -sign)
    near(state['n'+fixed+'y'], 0.)
    for key in ('dy','dz','naz','nbz','caz','cbz'):
        near(state[key], 0.)
    near(state['c'+moving+'x'], sign*H*c)
    near(state['c'+moving+'y'], sign*H*s)
    near(state['c'+fixed+'x'], -sign*H)
    near(state['c'+fixed+'y'], 0.)
    face = float(state['dx']) - H
    y = H*s - spin*R*c
    depth = H*c + R*abs(s) - face
    # Closed ball about the extreme point fits in the opposing cylinder.
    margin = R - abs(y)
    assert 0 < depth < min(margin, 2*H-depth)
    # Intersection of both finite disks along the common Z direction.
    seam = (H-face*c)/s
    radial = max(abs(seam), abs((seam-H*s)/c))
    assert radial < R
    chord = 2*math.sqrt(R*R-radial*radial)
    near(state['depth'], depth)
    near(state['axis_x'], depth)
    opening = float(state['vx']) + (float(state['spin_a'])-float(state['spin_b']))*sign*y
    return depth, margin, chord, opening


def inspect(key, events):
    which, spin, speed, dt = key
    immediate = speed < 0
    delayed = speed == 0 and spin != 0
    hits = delayed or immediate
    for mode in ('forward','reverse','live'):
        casts, points, states = events.pop((*key, mode))
        live = mode == 'live'
        assert len(casts) == 1 + (live and immediate)
        assert [p['kind'] for p in points[:5]] == ['first'] + ['available']*4
        near(points[0]['nx'], -1 if mode=='reverse' else 1)
        near(points[0]['ax'], -H if mode=='reverse' else H)
        near(points[0]['bx'], H if mode=='reverse' else -H)
        near(points[0]['opening'], speed)
        near(points[0]['toi'], 0)
        near(points[0]['depth'], 0)
        for k in ('ay','az','by','bz'):
            near(points[0][k], 0)
        openings = sorted(float(p['opening']) for p in points[1:5])
        for p in points[1:5]:
            near(math.hypot(float(p['ay']),float(p['az'])), 0.97*R)
        extent = abs(spin)*0.97*R
        for measured, expected in zip(openings,[speed-extent,speed,speed,speed+extent]):
            near(measured, expected)
        first = casts[0]
        branch = 'uniform+slow' if live else 'forced'
        assert first['route'] == branch + ('+parallel+slide' if speed == 0 else '')
        assert first['result'] == ('hit' if hits else 'clear')
        near(first['dt'], dt)
        if hits:
            near(first['toi'], 0. if immediate else dt)
            if not live:
                near(first['depth'], 0. if immediate else reference(dt,H))
        if not live:
            assert not states and len(points)==5

    phases = ['start','commit'] + (['after'] if hits else []) + (['commit'] if immediate else []) + ['publish']
    assert [s['phase'] for s in states] == phases
    start, pre, final = states[0], states[1], states[-1]
    for k,v in [('dx',2*H),('dy',0),('dz',0),('vx',speed),('depth',0),
                ('spin_a',spin*(1-which)),('spin_b',spin*which)]:
        near(start[k],v)
    for state in states:
        for k,v in [('ma',2250),('mb',2250),('ra',R),('rb',R)]:
            near(state[k],v)
    near(pre['time'], 0 if immediate else dt)
    near(pre['decision'], float(pre['time']))
    near(final['time'], dt)
    rows = [p for p in points if p['kind']=='solved']
    count = 4 if immediate or delayed and dt<T else int(delayed)
    assert len(rows) == count
    if not hits:
        if spin:
            assert float(final['axis_x']) < -0.0022
        else:
            assert abs(float(final['depth'])) < 5e-11
        return None

    active, = [row for row in rows if float(row['push'])>0]
    after = states[2]
    for p in rows:
        near(p['at'], float(pre['time']))
        near(p['toi'], float(pre['time']))
        assert int(pre['seq']) < int(p['seq']) < int(after['seq'])
        # Both angular velocities are about Z. Recompute vB-vA at the solver arms.
        va, vb = float(pre['spin_a']), float(pre['spin_b'])
        x = float(pre['vx']) + va*float(p['ay']) - vb*float(p['by'])
        y = float(pre['vy']) - va*float(p['ax']) + vb*float(p['bx'])
        near(p['opening'], x*float(p['nx'])+y*float(p['ny']), 2e-12)
    for axis in 'xyz':
        j = sum(float(p['j'+axis]) for p in rows)
        near(1125*(float(after['v'+axis])-float(pre['v'+axis])), j, 1e-8)
    if immediate:
        near(active['opening'], -0.65625)
        assert casts[1]['route']=='uniform+slow+prior+supported+parallel+slide'
        assert casts[1]['result']=='clear' and float(final['depth']) < SLOP
        return None

    depth, margin, chord, opening = finite(pre, which, spin)
    published, _, _, residual = finite(final, which, spin)
    near(first['depth'], depth)
    near(depth, reference(dt,H)+2*H-float(pre['dx']))
    near(after['depth'], published)
    # Material intrusion at the loaded row along the fixed cap normal.
    y = (1-2*which)*float(active['ay'])
    c, s = math.cos(dt), spin*math.sin(dt)
    assert max(abs(y),abs((y-H*s)/c)) < R and float(active['az'])==0
    material = (H-y*s)/c - (float(pre['dx'])-H)
    assert 0 < material < depth and residual < 0
    half_angle = math.sin(dt/2)
    disk_offset = float(pre['dx'])*half_angle
    spread = 2*half_angle*(R+disk_offset/2)
    assert (len(rows) == 4) == (c >= 1-1e-6 and spread <= 180e-6)
    assert (depth > BAND) == (dt > crossing(BAND))
    assert (published > BAND) == (dt == 0.00025)
    assert depth > SLOP and published > SLOP
    if dt < T:
        assert max(float(p['depth']) for p in rows) < 1e-15
        near(published, depth)
    else:
        near(active['depth'], depth)
        near(published, SLOP)
    return [which,spin,dt,reference(dt,0.85),depth,margin,chord,opening,len(rows),
            active['opening'],abs(y),material,active['depth'],active['push'],published,residual]


def main():
    if not __debug__:
        raise SystemExit('Checks require assertions')
    parser = argparse.ArgumentParser()
    parser.add_argument('--raw', type=Path)
    args = parser.parse_args()
    results = Path(__file__).with_name('results')
    events = {}
    for i,file in enumerate(('casts.csv','points.csv','states.csv')):
        data = gzip.decompress((results/(file+'.gz')).read_bytes())
        if args.raw:
            assert data == (args.raw/'workers-1'/file).read_bytes() == (args.raw/'workers-4'/file).read_bytes()
        for row in csv.DictReader(io.StringIO(data.decode())):
            key = (int(row['id']), int(row['spin']), float(row['speed']), float(row['request']), row['mode'])
            events.setdefault(key, [[],[],[]])[i].append(row)

    out = io.StringIO()
    writer = csv.writer(out, lineterminator='\n')
    writer.writerow('id spin t ideal_m commit_m margin_m chord_m rim_mps rows row_mps lever_m material_m row_m push_Ns published_m rim_after_mps'.split())
    for which in [0,1]:
        for spin in [-1,1]:
            for dt in [0.0001,0.00025,T]:
                writer.writerow(inspect((which,spin,0.,dt),events))
            for speed in [1.,-0.05]:
                inspect((which,spin,speed,T),events)
        inspect((which,0,0.,T),events)
    assert not events
    assert out.getvalue() == (results/'summary.csv').read_text()
    print('Verified 22 live steps, 44 forced casts, 12 finite overlap cases and 16 impulse balances.')


if __name__=='__main__':
    main()
