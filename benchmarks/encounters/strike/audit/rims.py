"""Inspect each negative arrival and both adjacent states of a released section."""
from pathlib import Path
import sys

from review import series
from audit import emit, require
from bounds import cover
from capture import solid
from incident import rim, query


def near(s, top, i):
    # Refine the winning arc on each posed solid, never reuse a world angle
    # as a label on the rotating material.
    yield from rim(s, top, indices=(i+j/1024 for j in range(-1024,1025)))


def refit(reader, folder, row, arrival, kind):
    p, f, sites = row
    s = solid(p)
    bed = f['full']
    args = [bed, f['time_s']]
    angles = query(reader, folder, [[*args, *q] for top in (False, True) for q in rim(s, top)])
    i = min(range(len(angles)), key=angles.__getitem__)
    top, arc = divmod(i, 4096)
    points = list(near(s, top, arc))
    values = query(reader, folder, [[*args, *q] for q in points])
    j = min(range(len(values)), key=values.__getitem__)
    x, y, z = points[j]
    result = dict(arm=folder.parent.name, arrival=arrival, which=kind, step=p['step'],
                  time_s=f['time_s'], part=p['part'], owner=p['owner'], index=p['index'],
                  bed=bed, patch_m=p['gap_m'], grid_m=sites[bed]['grid_m'],
                  rim4096_m=angles[i], rim_local_m=values[j], top=top, arc=arc,
                  offset=j-1024, x=x, y=y, z=z)
    if kind == 'previous':
        result.update(reach_m=0., threshold_m=.00018, shape=s)
        cover(reader, folder, [result])
    return result


def triples(folder, grid):
    history = {}
    for row in series(folder, grid):
        p, f, sites = row
        if p['part'] not in ('2-Fore', '2-Aft'):
            continue
        key = p['owner'], p['index'], p['part']
        trail = history.setdefault(key, [])
        trail.append(row)
        del trail[:-3]
        if p['stage'] != 'response' or len(trail) < 3:
            continue
        previous, incoming, outgoing = trail
        q, g, samples = incoming
        if float(samples[g['full']]['grid_m']) >= 0:
            continue
        require(q['stage'] == 'arrival' and q['end_s'] == p['end_s'], 'unordered arrival')
        require(previous[1]['full'] == g['full'] == f['full'], 'bed changed during arrival')
        require(abs(float(previous[0]['end_s']) - float(q['start_s'])) <= 2e-12,
                'missing motion boundary')
        for name, state in zip(('previous','incoming','outgoing'), trail, strict=True):
            yield state, q['step'], name


if __name__ == '__main__':
    reader, raw, out = map(Path, sys.argv[1:])
    entries = []
    for arm in ('stock', 'wall', 'refit'):
        folder = raw / arm / 'ground-normal'
        for args in triples(folder, out / arm / 'ground-normal.csv'):
            entries.append(refit(reader, folder, *args))
    emit(out / 'rims.csv', entries)
