"""Check the outer footprint of actual edits using independent body-fixed rays."""
from math import cos, sin, tau, hypot, sqrt
from pathlib import Path
import struct
import sys

from controls import records
from audit import emit, require
from geometry import scale, unit, sub, add, cross
from incident import query


def impacts(path):
    data = path.read_bytes()
    require(data[:4] == b'TER\x07', 'unsupported bed encoding')
    n, = struct.unpack_from('<I', data, 4)
    pos = 8
    for _ in range(n):
        _, x,y,z,radius,depth,profile = struct.unpack_from('<B5dB',data,pos)
        pos += 42
        require(profile in (0,1,2), 'unexpected profile')
        if profile == 2:
            pos += 24
        yield ((x,y,z),radius,depth,profile)
    require(pos == len(data), 'incomplete terrain')


def footprint(center, r, factor):
    # Locate an exact chord-distance circle on the reference sphere.
    radius = hypot(*center)
    a = unit(center)
    u = unit(cross(a, (1.,0.,0.) if abs(a[0]) < .9 else (0.,0.,1.)))
    v = cross(a,u)
    h = (r*factor)**2/(2*radius)
    circle = sqrt(h*(2*radius-h))
    for i in range(16):
        theta = (i+.25)*tau/16
        yield add(scale(radius-h,a),scale(circle,add(scale(cos(theta),u),scale(sin(theta),v))))


def probe(reader,raw,edits):
    seen = set()
    for row in records(edits):
        case, old, new = (row[k] for k in ('case','old_bed','new_bed'))
        if (case,old,new) in seen:
            continue
        seen.add((case,old,new))
        folder = raw/case
        info, = records(folder/'frame.csv')
        origin = tuple(float(info['origin_'+k]) for k in 'xyz')
        previous, current = (list(impacts(folder/'beds'/(k+'.bin'))) for k in (old,new))
        # Attribute the profile only for an isolated append.
        if current[:-1] != previous or current[-1][-1]!=1:
            continue
        center,radius,depth,_ = current[-1]
        for factor in (1.25,1.75,2.,2.45,2.51):
            points = [sub(point,origin) for point in footprint(center, radius, factor)]
            # The cut centre is already body-fixed. Epoch zero queries that
            # direction without folding spin into a second transform.
            values = query(reader, folder, [(k,0.,*p) for k in (old,new) for p in points])
            rises = [a-b for a,b in zip(values[:16],values[16:],strict=True)]
            yield dict(case=case, step=row['after'], old=old, new=new, radius_m=radius,
                       depth_m=depth, radial_ratio=factor, min_rise_m=min(rises),max_rise_m=max(rises))


if __name__=='__main__':
    reader,raw,folder = map(Path,sys.argv[1:])
    emit(folder/'support.csv',list(probe(reader,raw,folder/'changes.csv')))
