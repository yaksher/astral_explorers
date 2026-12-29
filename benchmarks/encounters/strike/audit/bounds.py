"""Spatial cells with a stated slope envelope and conditional reach around natural tick deadlines."""
import subprocess
from itertools import combinations
from math import dist, hypot

from controls import HS  # installs the shared offline geometry path
from audit import require
from capture import solid, vector
from geometry import gap_bounds, sub

# Each bracket is specific to this anchor and body. Never apply the stock
# step numbers to an altered chronology, or assume a reused ring ID rotates
# like a marked material particle.
ANCHORS = {
    'ground-normal': {(995, 0, 2): .001, (996, 0, 2): -.040,
                      (1009, 0, 2): -.230, (1010, 0, 2): -.230},
    'ground-oblique': {(824, 0, 0): .100, (825, 0, 0): -.150, (826, 0, 0): -.150},
}


def cover(reader, folder, requests):
    lines = []
    for row in requests:
        pose = row['shape']
        values = [row['bed'], row['time_s'], *pose.center, *pose.axis, pose.length, pose.base,
                  pose.top, row['reach_m'], row['threshold_m']]
        lines.append(' '.join(map(str, values)) + '\n')
    if lines:
        output = subprocess.run([reader, folder, 'cover'], input=''.join(lines), text=True,
                                check=True, capture_output=True, timeout=120).stdout
        for row, result in zip(requests, output.splitlines(), strict=True):
            count, upper, lower = result.split()
            row.update(cells=int(count), cell_witness_m=float(upper),
                       lower_m=None if lower == 'unknown' else float(lower))
            del row['shape']


def pose_rate(p, f, origin, omega):
    # Express the size of an explicit *hypothesis*, not a measurement of
    # intermediate velocities. Include both inertial and bed-relative travel.
    form = solid(p)
    arm = dist(form.center, sub(vector(f), origin)) + form.bound
    linear = hypot(*vector(f, 'v')) + hypot(*vector(f, 'drift_'))
    turn = hypot(*vector(f, 'w')) + hypot(*vector(f, 'turn_'))
    return linear + arm * turn + abs(omega) * (hypot(*vector(f)) + arm)


def motion(p, f, q, g, origin, omega):
    t0, t1 = float(p['end_s']), float(q['end_s'])
    start, end = solid(p), solid(q)
    chord = dist(start.center, end.center) + max(start.bound, end.bound) * dist(start.axis, end.axis)
    chord += abs(start.length - end.length) / 2 + max(abs(start.base-end.base), abs(start.top-end.top))
    speed = max(pose_rate(p, f, origin, omega), pose_rate(q, g, origin, omega), chord/(t1-t0))
    return speed, (start, end)


def deadline(rows, goal, tick, origin, omega):
    # One row per solid per bed. Both ends must belong to the same accepted
    # body step, with no intermediate response, edit, cut or ownership change.
    guards, positions = [], {}
    for key, ((p, f), (q, g)) in sorted(rows.items()):
        t0, t1 = float(p['end_s']), float(q['end_s'])
        require(t0 < goal <= t1, 'invalid deadline interval')
        require(abs(float(q['start_s']) - t0) <= 2e-12, 'gap in body history')
        require(g['frozen'] == 'true' and q['stage'] in ('motion', 'arrival'),
                'unobserved motion to target')
        require(all(p[k] == q[k] for k in ('owner', 'source_id', 'part', 'index', 'mass')),
                'remap across deadline')
        require(f['full'] == g['full'] and f['substrate'] == g['substrate'],
                'terrain changed inside moving interval')
        speed, _ = motion(p, f, q, g, origin, omega)
        anchor = min((p, q), key=lambda r: abs(float(r['end_s']) - goal))
        when = float(anchor['end_s'])
        limit = 1.25 * speed
        reach = limit * abs(goal - when) + 2e-6
        shape = solid(anchor)
        positions[key] = (shape, reach)
        for bed in sorted(set(g[k] for k in ('full', 'substrate'))):
            guards.append(dict(step=anchor['step'], owner=anchor['owner'], part=anchor['part'],
                index=anchor['index'], bed=bed, time_s=when, tick=tick, deadline_s=goal,
                lo_step=p['step'], hi_step=q['step'], lo_s=t0, hi_s=t1,
                selected=g['selected'], full=g['full'], substrate=g['substrate'],
                rate_proxy_mps=speed, assumed_max_mps=limit, reach_m=reach,
                threshold_m=0., shape=shape))
    planes = []
    for (a, (s, da)), (b, (t, db)) in combinations(positions.items(), 2):
        if a[0] != b[0]:
            lower, _ = gap_bounds(s, t)
            planes.append(lower - da - db)
    for row in guards:
        row['pair_floor_m'] = min(planes, default=None)
    return guards
