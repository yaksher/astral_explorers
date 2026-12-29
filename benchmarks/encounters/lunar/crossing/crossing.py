"""Counterfactual incoming rigid coast, separate rotating-field and tangent zeros."""
import argparse
import csv
from hashlib import sha256
from math import atan2, ceil, cos, degrees, hypot, sin, tau
import os
from pathlib import Path
import struct
import subprocess
import sys

HERE = Path(__file__).resolve().parent
SUPPORT = HERE.parent / 'support'
ROOT = HERE.parents[3]
sys.path.insert(0, str(SUPPORT))
import check
from motion import add, advance, cross, dot, mul, norm, sub, unit, vec
from surface import B, H, R, Terrain, Z, closest, patch

CASES = ('ground-landing', 'ground-slow')
MU = 4902.800118e9
EPS = 1e-6
# Endpoint minus rounded midpoint and half-height on the local tank profile.
def f32(x):
    return struct.unpack('f', struct.pack('f', x))[0]


RING_OFFSET = f32(f32(1.6)+f32(1.7))-f32(f32(1.6)+f32(1.7)/2)-f32(1.7)/2
FIELD_ACC = 114.
PATCH_ACC = 120000.
STOP = .012
FIXTURE = 'src/ground/fast_ground.rs'
OUT = {}


def report(table, **row):
    OUT.setdefault(table, []).append(row)


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def authenticate(audit, bed, lunar, out):
    paths = [
        (SUPPORT/'launch.csv', '1e1e1aed48e2e0fe1977bae9caf369a51e117d63cc2b87862d941feb9e703a2d'),
        (ROOT/FIXTURE, '2fb5fa6bd649a92ca6183373da7b07a168d4eecc37c4a933c117cc43c62b7179'),
        (bed/'observer'/'flight-tests', '038995282ec60c77d277005dbfd8ff51db1ae93c221feb91e8f79bdd1ad4cba7'),
        (audit/'sample', '36925b1ac1088e9aaf58d6d9d6321f48e8c0f71e401bbfec9af60264b2708c54'),
    ]
    for path, expected in paths:
        assert digest(path) == expected, path
        report('identity', case='both', file=path.name, sha256=expected)
    reference = (ROOT/FIXTURE).read_text()
    assert (lunar/'final/source'/FIXTURE).read_text() == reference
    block = reference[reference.index('    f.attitude.basis = rotation::Basis'):
                      reference.index('    (f, p)')]
    assert 'for _ in 0..4 {' in block and 'f.sweep(props, Some(Vec3::ZERO)).gap(f.arc(), 0.)' in block
    assert block in (bed/'observer/source'/FIXTURE).read_text()
    assert (SUPPORT/'launch.csv').read_bytes() == (lunar/'public-check/launch.csv').read_bytes()
    pins = check.rows(SUPPORT/'launch.csv')
    assert RING_OFFSET == 2.**-23
    for row in pins:
        data = (bed/'prior'/row['case']/row['file']).read_bytes().splitlines(keepends=True)
        assert sha256(b''.join(data[:4])).hexdigest() == row['sha256']
    for name in CASES:
        src = bed/'prior'/name
        dest = out/name
        dest.mkdir(parents=True)
        env = {k: v for k, v in os.environ.items() if not k.startswith(('BED_', 'GROUND_'))}
        env.update(GROUND_CASE=name, GROUND_OUT=str(out), ASTRAL_PHYSICS_THREADS='1')
        with (dest/'test.log').open('xb') as log:
            subprocess.run([bed/'observer/flight-tests', 'flight::ground::fast_ground::fast_ground',
                            '--exact', '--nocapture', '--test-threads=1'], cwd=ROOT, env=env,
                           stdout=log, stderr=subprocess.STDOUT, check=True)
        for file in ('frame.csv', 'frames.csv', 'path.csv', 'events.csv', 'ticks.csv', 'tick-1.bin'):
            assert (dest/file).read_bytes() == (src/file).read_bytes(), file
            report('identity', case=name, file=file, sha256=digest(src/file))
        for file in src.glob('tick-*.bin'):
            assert (dest/file.name).read_bytes() == file.read_bytes(), file
    # Bind the original raw clocks, shapes and all publication bytes to the reviewed audit.
    return {name: check.inputs(name, audit, bed, lunar/'final')[:2] for name in CASES}


class Counted(Terrain):
    calls = 0

    def gaps(self, t, points):
        self.calls += len(points)
        return super().gaps(t, points)


def arc(u, v, r, theta):
    return add(mul(u, r*cos(theta)), mul(v, r*sin(theta)))


class Coast:
    """Only the launch rows supply data, including for the no-response extension."""
    def __init__(self, field, initial):
        self.field = field
        p, m = initial[2]
        self.com, self.v, self.axis = vec(m), vec(m, 'v'), vec(p, 'a')
        self.u = unit(cross(self.axis, Z))
        self.w = cross(self.axis, self.u)
        self.a = mul(self.com, -MU/norm(self.com)**3)
        self.centers = []
        self.dims = []
        for row, state in initial:
            assert row['stage'] == 'initial' and row['end_s'] == '0'
            assert vec(row, 'a') == self.axis and vec(state) == self.com
            assert all(norm(vec(state, k)) == 0 for k in ('w', 'l', 'drift_', 'turn_'))
            self.centers.append(add(field.origin, vec(row)))
            self.dims.append(tuple(float(row[k]) for k in ('length', 'radius', 'top')))
        assert abs(sum(d[0] for d in self.dims[:2])-1.6) < 1e-7
        self.feature = sub(self.centers[2], mul(self.axis, RING_OFFSET))
        self.base = sub(self.centers[2], mul(self.axis, H))
        assert norm(add(sub(self.v, cross((0, 0, field.omega), self.com)), mul(self.axis, .5))) < 1e-10
        assert norm(sub(patch(field, 0, field.origin)[1], self.axis)) < 1e-8
        assert norm(self.v) < 6 and norm(self.a) < 1.7
        assert max(norm(sub(c, self.com))+hypot(h/2, max(r, b))
                   for c, (h, r, b) in zip(self.centers, self.dims)) < 3
        assert norm(sub(self.com, field.origin)) < 2.2

    def delta(self, t):
        return mul(add(self.v, mul(self.a, t/2)), t)

    def values(self, t, sites, shift=0., clock=1):
        d = add(self.delta(t), mul(self.axis, shift))
        return self.field.gaps(t*clock, [add(x, d) for x in sites])

    def rim(self, a, r=B):
        return add(self.base, arc(self.u, self.w, r, a))

    def tangent(self, t, shift=0., clock=1):
        d = add(self.delta(t), mul(self.axis, shift))
        g, n = patch(self.field, t*clock, add(self.com, d))
        offset = sub(sub(g, mul(n, R)), d)  # pull back to t=0 material coordinates
        q = closest(offset, self.feature, self.axis)
        lower = min(norm(sub(c, offset))-R-hypot(h/2, max(r, b))
                    for c, (h, r, b) in zip(self.centers[:2], self.dims))
        assert lower > .8
        if clock == 1 and shift == 0:
            assert abs(dot(sub(q, self.feature), self.axis)+H) < 1e-8
            assert abs(norm(sub(q, self.feature))-hypot(B, H)) < 1e-8
            assert norm(sub(q, offset)) <= norm(sub(closest(offset, self.centers[2], self.axis), offset))
            assert norm(sub(g, self.field.origin)) < 3.5
            assert norm(sub(g, add(self.com, d))) < 2.4
            assert max(norm(sub(add(c, d), g))+hypot(h/2, max(r, b))
                       for c, (h, r, b) in zip(self.centers, self.dims)) < 4.9
        return norm(sub(q, offset))-R, q, offset, lower

    def dense(self, t, shift=0., clock=1):
        # A finite upper witness. Only the separate space-time covers supply lower bounds.
        step = tau/256
        def pick(angles):
            pts = [self.rim(a) for a in angles]
            return min(zip(self.values(t, pts, shift, clock), angles))
        gap, a = pick([j*step for j in range(256)])
        for _ in range(6):
            gap, a = pick([a+j*step/4 for j in range(-4, 5)])
            step /= 4
        return gap, a % tau


def arguments():
    parser = argparse.ArgumentParser()
    for arg in ('audit', 'bed', 'lunar', 'out'):
        parser.add_argument(arg, type=lambda x: Path(x).resolve())
    return parser.parse_args()


def main():
    if not __debug__:
        raise RuntimeError('Assertions are required')
    args = arguments()
    args.out.mkdir(parents=True)
    inputs = authenticate(args.audit, args.bed, args.lunar, args.out)
    for name, (poses, hi) in inputs.items():
        src = args.bed/'prior'/name
        origin = vec(check.rows(src/'frame.csv')[0], 'origin_')
        field = Counted(args.audit/'sample', src, origin)
        try:
            coast = Coast(field, poses[0])
            analyze(name, coast, poses, hi)
        finally:
            field.close()
    for file, rows in OUT.items():
        with (args.out/(file+'.csv')).open('x') as f:
            writer = csv.DictWriter(f, rows[0], lineterminator='\n')
            writer.writeheader()
            writer.writerows(rows)


def temporal_floor(a, b, h, M):
    """Minimum endpoint chord minus M*t*(h-t)/2."""
    c = M*h*h/2
    return min(a, b) - max(0., c-abs(a-b))**2/(4*c) if c else min(a, b)


def cover(coast, start, end, threshold, label, name, rate=0., reference=0., margin=0.):
    """Subdivide the meridian and angle, never infer the interior from a single epoch."""
    times = [start, end] if end != start else [start]
    least = 10.
    for i, (length, r0, r1) in enumerate(coast.dims):
        for band, za, zb, ra, rb in [
            ('bottom', -length/2, -length/2, 0., r0),
            ('top', length/2, length/2, 0., r1),
            ('side', -length/2, length/2, r0, r1)]:
            cache = {}
            leaves = 0
            unresolved = []
            low = 10.
            min_sample = 10.
            def point(u, v):
                return add(coast.centers[i], add(mul(coast.axis, za+u*(zb-za)),
                           arc(coast.u, coast.w, ra+u*(rb-ra), tau*v)))
            def corners(a, b, c, d):
                return [(u, v%1 if ra or u else 0.) for u in (a, b) for v in (c, d)]
            boxes = [(0., 1., k/8, (k+1)/8) for k in range(8)]
            while boxes:
                need = sorted({k for box in boxes for k in corners(*box) if k not in cache})
                if need:
                    sites = [point(*p) for p in need]
                    samples = [[f+rate*(t-reference) for f in coast.values(t, sites)] for t in times]
                    for key, x, y in zip(need, samples[0], samples[-1]):
                        cache[key] = temporal_floor(x, y, end-start, FIELD_ACC)
                        min_sample = min(min_sample, x, y)
                    assert len(cache) < 500000
                    assert min(cache.values()) > threshold+EPS, (name, band, label, min(cache.values()))
                nxt = []
                for a, b, c, d in boxes:
                    radius = max(ra+a*(rb-ra), ra+b*(rb-ra))
                    ds2 = ((zb-za)**2+(rb-ra)**2)*(b-a)**2
                    mer = 16*ds2/8
                    ang = (16*radius**2+64*radius)*(tau*(d-c))**2/8
                    bound = min(cache[k] for k in corners(a, b, c, d))-EPS-mer-ang
                    # Localize every possible touch in the field bracket using the
                    # same tilted leaves, undoing the tilt at the latest bracket time.
                    possible = rate and bound <= rate*margin
                    if bound > threshold and not (possible and (ds2 > .0005**2 or d-c > 1/2048)):
                        if possible:
                            assert i == 2 and band != 'top'
                            extent = (1-a)*rb if band == 'bottom' else b*length
                            unresolved.append((c*360, d*360, extent))
                        leaves += 1
                        low = min(low, bound)
                    elif mer >= ang:
                        nxt.extend([(a, (a+b)/2, c, d), ((a+b)/2, b, c, d)])
                    else:
                        nxt.extend([(a, b, c, (c+d)/2), (a, b, (c+d)/2, d)])
                boxes = nxt
            if unresolved:
                report('feature', case=name, band=band, possible_boxes=len(unresolved),
                       angle_lo_deg=min(v[0] for v in unresolved),
                       angle_hi_deg=max(v[1] for v in unresolved),
                       from_lip_m=max(v[2] for v in unresolved))
            report('cover', case=name, interval=label, start_s=start, end_s=end, solid=i,
                   rate=rate, reference_s=reference, band=band, leaves=leaves, queries=len(cache)*len(times), min_sample_m=min_sample,
                   lower_m=low)
            least = min(least, low)
    return least


def zero(f):
    a, b = 0., STOP
    assert f(a) > 0 and f(b) < 0
    for _ in range(23):
        mid = (a+b)/2
        if f(mid) > 0:
            a = mid
        else:
            b = mid
    return (a+b)/2


def patch_bound(coast, a, b, upper=False):
    # Pointwise lower bounds at both knots apply to every fixed material point.
    # Upper bounds instead follow one material point across the entire interval.
    count = ceil((b-a)/1e-5)
    fixed = closest(coast.tangent((a+b)/2)[2], coast.centers[2], coast.axis) if upper else None
    bounds = []
    other = 10.
    for k in range(count+1):
        gap, _, offset, cap = coast.tangent(a+(b-a)*k/count)
        bounds.append(norm(sub(fixed, offset))-R if upper else gap)
        other = min(other, cap)
    charge = EPS+PATCH_ACC*((b-a)/count)**2/8
    assert other-charge > .8
    return max(bounds)+charge if upper else min(bounds)-charge


def launch(name, c, poses):
    # Ideal relative reconstruction. Binary replay above retains the game's world rounding.
    r = c.field.origin
    for i in range(4):
        g, n = patch(c.field, 0, r)
        offset = sub(sub(g, mul(n, R)), sub(r, c.com))
        q = closest(offset, c.feature, c.axis)
        gap = norm(sub(q, offset))-R
        r = add(r, mul(c.axis, .001-gap))
        report('placement', case=name, iteration=i+1, before_m=gap, adjustment_m=.001-gap,
               remaining_m=norm(sub(r, c.com)))
    assert norm(sub(r, c.com)) < EPS
    for k in (0, 3):
        p, m = poses[k][2]
        t = float(p['end_s'])
        d = c.delta(t)
        gap, _, _, _ = c.tangent(t)
        assert abs(float(p['hull_gap_m'])-gap) < 5e-8
        for j, (solid, state) in enumerate(poses[k]):
            assert norm(sub(add(c.centers[j], d), add(c.field.origin, vec(solid)))) < 5e-8
            assert norm(sub(c.axis, vec(solid, 'a'))) < 1e-12
            assert all(norm(vec(state, key)) == 0 for key in ('drift_', 'turn_', 'w'))
        assert norm(sub(add(c.com, d), vec(m))) < 5e-8
        report('compare', case=name, step=k, epoch_s=t, com_residual_m=norm(sub(add(c.com, d), vec(m))),
               held_patch_m=float(p['hull_gap_m']), reconstructed_m=gap,
               speed_inertial_mps=norm(vec(m, 'v')))
    assert poses[3][2][0]['stage'] == 'arrival' and poses[4][2][0]['stage'] == 'response'
    assert poses[3][2][0]['end_s'] == poses[4][2][0]['end_s']
    assert norm(sub(vec(poses[4][2][1], 'v'), vec(poses[3][2][1], 'v'))) > .1
    for t in (.001, .002, .006, STOP):
        state = (c.com, c.v)
        for _ in range(2):
            state = advance(state, t/2, lambda x: [x[1], mul(x[0], -MU/norm(x[0])**3)])
        assert norm(sub(add(c.delta(t), c.com), state[0])) < 1e-9


def gaps_on_solid(c, t):
    offset = c.tangent(t)[2]
    return norm(sub(closest(offset, c.centers[2], c.axis), offset))-R


def gaps(name, c, t, label):
    radial, angle = c.dense(t)
    old, foot, offset, _ = c.tangent(t)
    solid = closest(offset, c.centers[2], c.axis)
    rim = c.rim(angle)
    assert abs(norm(sub(foot, c.feature)) - hypot(H, B)) < 1e-8
    arm = sub(foot, c.feature)
    assert abs(dot(arm, c.axis)+H) < 1e-8
    inset = add(c.rim(angle, B-.00002), mul(c.axis, .00002))
    ffoot, inner = c.values(t, [solid, inset])
    report('gaps', case=name, epoch=label, time_s=t, field_m=radial, field_angle_deg=degrees(angle),
           patch_m=old, patch_angle_deg=degrees(atan2(dot(arm, c.w), dot(arm, c.u)))%360,
           solid_patch_m=norm(sub(solid, offset))-R, field_at_solid_foot_m=ffoot,
           patch_at_field_witness_m=norm(sub(rim, offset))-R, inset_field_m=inner)
    return radial, old


def sparse(name, c, t, margin):
    rows = []
    for count in (16, 32):
        for phase in (0, .5):
            sites = [c.base]+[c.rim(tau*(k+phase)/n, r) for n, r in ((count, B), (count//2, B/2))
                              for k in range(n)]
            def minimum(s):
                return min(c.values(s, sites))
            calls = c.field.calls
            estimate = zero(minimum)
            root_calls = c.field.calls-calls
            assert root_calls == 25*len(sites)
            half = min(2.4e-6, margin)
            lo, hi = estimate-half, estimate+half
            prefix = min(temporal_floor(x, y, lo, FIELD_ACC)
                         for x, y in zip(c.values(0, sites), c.values(lo, sites)))-EPS
            negative = minimum(hi)+EPS
            assert prefix > 0 and negative < 0
            gap = minimum(t)
            overshoot = -c.dense(estimate)[0]
            missed = max(0., lo-t-margin)
            if missed:
                fixed = c.rim(c.dense(t+margin)[1])
                x, y = (c.values(s, [fixed])[0] for s in (t+margin, lo))
                assert temporal_floor(-x, -y, missed, FIELD_ACC) > EPS
            rows.append(dict(case=name, rim=count, half=count//2, phase_cells=phase,
                             per_pose=len(sites), bisect_queries=root_calls, prefix_queries=3*len(sites),
                             onset_s=estimate, lo_s=lo, hi_s=hi, prefix_lower_m=prefix, hi_upper_m=negative,
                             delay_us=(estimate-t)*1e6, definite_miss_us=missed*1e6,
                             gap_at_field_estimate_m=gap, witness_depth_at_site_onset_m=overshoot))
    return rows


def conflicts(name, c):
    if name == 'ground-landing':
        a, b = .001, .0018
        angle = c.dense((a+b)/2)[1]
        fixed = add(c.rim(angle, B-.00002), mul(c.axis, .00002))
        x, y = (c.values(t, [fixed])[0] for t in (a, b))
        field = max(x, y)+EPS+FIELD_ACC*(b-a)**2/8
        tangent = patch_bound(c, a, b)
        assert field < -.00018 and tangent > 0
        side = 'field-inside-patch-clear'
    else:
        a, b = .0026, .003
        field = cover(c, a, b, .002, 'conflict', name)
        tangent = patch_bound(c, a, b, True)
        assert field > 0 and tangent < -.00018
        side = 'patch-inside-field-clear'
    report('conflict', case=name, start_s=a, end_s=b, condition=side,
           field_bound_m=field, patch_bound_m=tangent)


def controls(name, c, arrival):
    for label, shift, clock in [('shift', .00025, 1), ('frozen', 0., 0)]:
        begin = c.tangent(0., shift, clock)[0]
        end = c.tangent(arrival, shift, clock)[0]
        assert abs(end) > 1e-5
        if shift:
            assert abs(begin-c.tangent(0.)[0]) > .0002
        def f(t):
            return c.dense(t, shift, clock)[0]
        def p(t):
            return c.tangent(t, shift, clock)[0]
        report('controls', case=name, error=label, extra_m=shift, clock_scale=clock,
               patch_at_start_m=begin, patch_at_arrival_m=end, field_at_arrival_m=f(arrival),
               patch_sign_estimate_s=zero(p) if p(STOP) < 0 else '',
               field_sign_estimate_s=zero(f) if f(STOP) < 0 else '',
               patch_at_stop_m=p(STOP), field_at_stop_m=f(STOP))


def analyze(name, c, poses, hi):
    launch(name, c, poses)
    arrival = float(poses[3][2][0]['end_s'])
    calls = c.field.calls
    t = zero(lambda s:c.dense(s)[0])
    dense_cost = c.field.calls-calls
    calls = c.field.calls
    p = zero(lambda s:c.tangent(s)[0])
    patch_cost = c.field.calls-calls
    assert dense_cost == 25*(256+6*9) and patch_cost == 25*5
    assert abs(p-arrival) < 1e-7
    assert abs(c.tangent(hi)[0]+RING_OFFSET) < 5e-8
    assert abs(gaps_on_solid(c, hi)) < 5e-8
    assert abs(c.tangent(0)[0]-.001) < 5e-8
    assert (t < arrival) == (name == 'ground-landing')
    for label, x in [('initial', 0.), ('arrival', arrival), ('field', t), ('patch', p), ('free-hi', hi)]:
        field, old = gaps(name, c, x, label)
        if label == 'patch':
            cover(c, p, p, field-3e-6, 'at-patch', name)
    # A prefix lower bound and a negative material witness fence the FIRST crossing.
    margin = 3e-6 if name == 'ground-landing' else 2.1e-6
    calls = c.field.calls
    lower = cover(c, 0, t-margin, .1e-6, 'prefix', name)
    neg = c.dense(t+margin)[0]+EPS
    assert lower > 0 and neg < 0
    report('brackets', case=name, surface='field', estimate_s=t, lo_s=t-margin, hi_s=t+margin,
           clear_lower_m=lower, inside_upper_m=neg, bisect_queries=dense_cost,
           bracket_queries=c.field.calls-calls)
    calls = c.field.calls
    lower = patch_bound(c, 0, p-8e-6)
    neg = c.tangent(p+8e-6)[0]+EPS
    assert lower > 0 and neg+RING_OFFSET < 0
    report('brackets', case=name, surface='patch', estimate_s=p, lo_s=p-8e-6, hi_s=p+8e-6,
           clear_lower_m=lower, inside_upper_m=neg, bisect_queries=patch_cost,
           bracket_queries=c.field.calls-calls)
    # Bound a detrended field through the LAST sparse estimate. The tilt is algebraic.
    rows = sparse(name, c, t, margin)
    rate = .503 if name == 'ground-landing' else .578
    last = max(row['hi_s'] for row in rows)
    floor = cover(c, t-margin, last, -3e-6, 'tilted', name, rate, t, margin)
    for row in rows:
        row['depth_upper_m'] = -floor+rate*(row['onset_s']-t)
        assert row['witness_depth_at_site_onset_m'] < row['depth_upper_m']
        report('sparse', **row)
    report('clocks', case=name, arrival_s=arrival, free_hi_s=hi, free_1_s=hi+1/60, free_2_s=hi+2/60,
           field_1_s=t+1/60, field_2_s=t+2/60)
    conflicts(name, c)
    controls(name, c, arrival)
    print(name, 'field', t, 'patch', p, 'query count incl. checks', c.field.calls, flush=True)


if __name__ == '__main__':
    main()
