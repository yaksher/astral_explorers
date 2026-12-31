"""One accepted floor call in model 457. Axes are inertial, origin is Earth."""
import gzip
import json
import math
from pathlib import Path
import struct
import sys

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT.parent / 'cut-depth'))
from report import (HERE, OMEGA, REVS, R, Solid, add, basis, bowls, change, check_markers,
                    cross, direct, dot, fixed, floor, magnitude, mul, sub, vec)
from hull import unit
from record import sha

source = HERE / 'results/poses.json.gz'
assert sha(source) == 'ce82068c3fd8f5b29b23a4aad63234e215889165687c70925fb990e3d7374ab1'
with gzip.open(source) as stream:
    archive = json.load(stream)
assert archive['source'] == REVS['after']
data = archive['500']
check_markers(data)
steps = [r for r in data['audit'] if r['seq'] == '4133' and r['kind'] == 'step']
[rec] = [r for r in data['floor'] if r['seq'] == '4133' and r['id'] == '27']
a, b = steps[:2]
assert a['time'] == b['time'] == rec['time'] == '0.9008047199034023'
assert a['id'] == b['id'] == '27' and a['tick'] == '53'
assert a['stage'] == 'free' and b['stage'] == 'ground'
assert a['center'] == rec['before'] and b['center'] == rec['applied'] == rec['proposed']
assert a['high'] == rec['high_energy'] == rec['touching'] == rec['coast_same'] == 'true'
assert rec['continuous'] == rec['coast_set'] == rec['rim'] == rec['damaged'] == 'false'
assert rec['buildings'] == rec['separating'] == '0' and rec['points'] == '1'
assert all(a[k] == b[k] for k in 'mass shape right nose com ix iy iz'.split())
s = Solid(a, 8)
assert not s.box and s.r == s.s and magnitude(s.offset) < 1e-12
o = vec(a['center'])
t = float(a['time'])
dt = float(a['dt'])
shift = change(a, b)
assert rec['journal'] == '7'
payload = data['journals']['7']
bed = bowls(payload)
assert len(bed) == int(rec['revision']) == 43
# Use the projected surface carry during the impulse, exactly as Hull::solve_from.
v_in = sub(vec(a['velocity']), cross(OMEGA, vec(b['center'])))
w = sub(vec(a['spin']), OMEGA)
v2 = sub(vec(b['velocity']), cross(OMEGA, vec(b['center'])))
w2 = sub(vec(b['spin']), OMEGA)
# Debris::check_rest runs after the contact impulse. Independently check this
# recovery against angular momentum and the 24-pass row before using it.
w_hit = mul(w2, 1+dt)
anchor = vec(rec['arm'])
J = vec(rec['impulse'])
M = cross(anchor, J)
n0 = vec(rec['normal'])
MU = .45


def journal(key):
    raw = bytes.fromhex(data['journals'][key])
    count, = struct.unpack_from('<I', raw, 4)
    i = 8
    rows = []
    for _ in range(count):
        body, x, y, z, radius, depth, kind = struct.unpack_from('<B5dB', raw, i)
        assert body == 0 and radius > 0 and depth > 0 and kind in (1, 2)
        i += 42
        end = None
        if kind == 2:
            end = struct.unpack_from('<3d', raw, i)
            i += 24
        rows.append(((x,y,z), radius, depth, end))
    assert len(raw) == i
    return rows


def velocity(arm, after=False):
    return add(v2, cross(w_hit, arm)) if after else add(v_in, cross(w, arm))


def radial(phi):
    return add(mul(s.x, math.cos(phi)), mul(s.y, math.sin(phi)))


def wall(distance, phi):
    """Distance measured along the axis from the negative cap."""
    return add(s.offset, add(mul(s.z, distance-s.h), mul(radial(phi), s.r)))


def level(point, full=False):
    site = fixed(point, t)
    return direct(site, bed, payload) if full else floor(site, bed)


def gap(arm, full=False, origin=o):
    p = add(origin, arm)
    return magnitude(p)-R-level(p, full)


def normal(arm, full=False, origin=o, dx=1.):
    """terrain.rs one-metre stencil centred on the local radial floor."""
    point = add(origin, arm)
    up = unit(point)
    east = unit((up[1], -up[0], 0.))
    north = cross(up, east)
    center = mul(up, R+level(point, full))
    n = up
    for direction in (east, north):
        delta = mul(direction, dx)
        slope = (level(add(center, delta), full)-level(sub(center, delta), full))/(2*dx)
        n = sub(n, mul(direction, slope))
    return unit(n)
