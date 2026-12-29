"""Repeat same-epoch edits and arrivals with shape and translation varied separately."""
from dataclasses import replace
from math import cos, sin, tau, hypot, dist
import subprocess
from pathlib import Path
import sys
from controls import records
from audit import emit, require
from capture import vector, solid
from geometry import add, sub, unit, scale, cross


def query(reader, folder, requests):
    text = ''.join(' '.join(map(str, row)) + '\n' for row in requests)
    out = subprocess.run([reader, folder, 'query'], text=True, input=text, capture_output=True,
                         check=True, timeout=60)
    answers = list(map(float, out.stdout.splitlines()))
    require(len(answers) == len(requests), 'ray query missing')
    return answers


def pose(s):
    return (*s.center, *s.axis, s.length, s.base, s.top)


def rim(s, top, count=4096, indices=None):
    k = min(range(3), key=lambda i: abs(s.axis[i]))
    u = unit(cross(s.axis, tuple(float(j == k) for j in range(3))))
    v = cross(s.axis, u)
    radius = s.top if top else s.base
    mid = add(s.center, scale(s.length*(.5 if top else -.5), s.axis))
    for i in range(count) if indices is None else indices:
        a = i*tau/count
        yield add(mid, add(scale(radius*cos(a), u), scale(radius*sin(a), v)))


def split(reader, folder, arm):
    previous = {}
    for p, f in zip(records(folder/'path.csv'), records(folder/'frames.csv'), strict=True):
        if p['scope']=='free' or p['stage']=='target':
            continue
        key = p['owner'], p['index'], p['part']
        if p['stage']=='response':
            q, g = previous[key]
            require(q['stage']=='arrival' and p['end_s']==q['end_s'] and
                    f['full']==g['full'], 'response changed clock, bed or identity')
            before, after = solid(q), solid(p)
            delta = sub(vector(f), vector(g))
            moved = replace(before, center=add(before.center, delta))
            reset = replace(before, center=after.center, axis=after.axis)
            args = [f['full'], f['time_s']]
            values = query(reader, folder, [[*args, *pose(s)] for s in (before,moved,reset,after)])
            rings = query(reader, folder, [[*args, *point] for s in (before,after)
                                           for top in (False,True) for point in rim(s,top)])
            yield dict(arm=arm, case=folder.name, arrival=q['step'], response=p['step'], time_s=p['end_s'],
                       owner=p['owner'],part=p['part'],index=p['index'],bed=f['full'],
                       com_shift_m=hypot(*delta), center_shift_m=dist(before.center,after.center),
                       relative_shift_m=dist(moved.center,after.center), axis_chord=dist(before.axis,after.axis),
                       length_change_m=after.length-before.length, base_change_m=after.base-before.base,
                       top_change_m=after.top-before.top, before_m=values[0], translated_m=values[1],
                       recentered_m=values[2], after_m=values[3],
                       rim4096_before_m=min(rings[:8192]), rim4096_after_m=min(rings[8192:]))
        previous[key] = p,f


if __name__=='__main__':
    reader, folder, out = map(Path,sys.argv[1:])
    emit(out, list(split(reader,folder,folder.parent.name)))
