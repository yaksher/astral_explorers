"""Offline, signed rim accounting for the two accepted FiveF1 transfers."""
from math import acos, atan2, cos, degrees, hypot, pi, sin
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT.parent / 'attachment-depth'))
from measure import (HERE, Solid, add, bound, check_socket, cross, crossing, dot,
                     encoded, group, mul, norm, pair, read, release, rotate,
                     shapes, sub, transfer, vec, verify_chord)
from record import sha

SOURCE = HERE / 'results/steps.json.gz'
DIGEST = '921fa09f33a5a551fdb7b756a517c06d94de15fbdf01c76deaee7056de7de0b3'
X, Y, Z = (1., 0., 0.), (0., 1., 0.), (0., 0., 1.)
R = 5.029200077056885
SPOKE = atan2(1, 20)  # Same near-loaded direction on both unbent shoulders.


def value(f, angle):
    return f[0] + f[1]*cos(angle) + f[2]*sin(angle)


def maximum(f):
    return f[0] + hypot(*f[1:])


def wave(twist):
    # Positive Y closes the socket with normal -Y. Material spoke X cos + Z sin.
    return twist[1], R*twist[5], -R*twist[3]


def credit(height, signed_set):
    """No credit in an opening and no credit beyond the intrusion."""
    return min(max(0., height), max(0., signed_set))


def remaining(g, p):
    """Extrema of min(g, g-p) piecewise, then preserve all existing openings."""
    diff = sub(g, p)
    candidates = [atan2(z, x) for _, x, z in [g, diff]]
    magnitude = hypot(*p[1:])
    if magnitude and abs(p[0]) <= magnitude:
        centre = atan2(p[2], p[1])
        span = acos(-p[0]/magnitude)
        candidates.extend((centre-span, centre+span))
    def residual(theta):
        height = value(g, theta)
        return height-credit(height, value(p, theta))
    theta = max(candidates, key=residual)
    return residual(theta), theta


def inside(a, b):
    """Body-local cap separation, incl. finite rotations and the baked offset."""
    return add(add(sub(b.offset, a.offset), mul(b.z, b.h)), mul(a.z, a.h))


def within(twist, arm, spoke):
    return add(twist[:3], cross(twist[3:], add(arm, spoke)))


def moved(start, time):
    def predict(who):
        x, v, a = [vec(start[f'{who}_{s}']) for s in 'xva']
        return tuple(d+time*(u+.5*time*r) for d, u, r in zip(x, v, a))
    return predict('t'), predict('e')


def row_at(speed, seq, tag, time, a, row, pieces, pose, labels):
    """Check a single material epoch against the recorded solids."""
    t, e = pose
    ra, rb = vec(a['ra']), vec(a['rb'])
    travel = sub(within(e, rb, (0.,)*3), within(t, ra, (0.,)*3)) + sub(e[3:], t[3:])
    if tag != 'cross':
        assert max(abs(x-y) for x, y in zip(travel, vec(row['travel']))) < 1e-11
    tank, engine = [Solid(r, 8) for r in pieces]
    assert tank.r == tank.s == engine.r == engine.s == R
    assert norm(sub(tank.z, rotate(t[3:], Y))) < 1e-11
    assert norm(sub(engine.z, rotate(e[3:], Y))) < 1e-11
    delta = inside(tank, engine)
    x, z = [rotate(e[3:], u) for u in [X, Z]]
    g = dot(delta, tank.z), R*dot(x, tank.z), R*dot(z, tank.z)
    rest = vec(row['rest'])
    p = wave(rest)
    s = wave(travel)
    elastic = sub(s, p)
    geom_peak = maximum(g)
    residual, theta = remaining(g, p)
    # A positive projected depth only applies at a material label that
    # actually projects into the finite tank footprint.
    def radial_margin(angle):
        point = add(delta, mul(add(mul(x, cos(angle)), mul(z, sin(angle))), R))
        height = dot(point, tank.z)
        assert abs(height-value(g, angle)) < 1e-12
        return R-norm(sub(point, mul(tank.z, height)))
    peak_angle = atan2(g[2], g[1])
    for angle in [theta, peak_angle, 0., SPOKE]:
        assert radial_margin(angle) >= -1e-10
    lower, upper = bound(pieces, 192)
    assert lower and abs(upper-geom_peak) < 1e-8
    # Independent all-angle interval using a fixed grid and an upper
    # bound on derivative magnitude on either side of the clipping kink.
    count = 4096
    samples = []
    for i in range(count):
        angle = i*(2*pi/count)
        spoke = (R*cos(angle), 0., R*sin(angle))
        closure = sub(within(e, rb, spoke), within(t, ra, spoke))[1]
        assert abs(closure-value(s, angle)) < 1e-12
        set_y = within(rest, (0.,)*3, spoke)[1]
        height = value(g, angle)
        samples.append(height-credit(height, set_y))
    sampled = max(samples)
    assert radial_margin(samples.index(sampled)*(2*pi/count)) >= -1e-10
    enclosure = sampled+pi/count*max(hypot(*g[1:]), hypot(*sub(g, p)[1:]))
    assert sampled-1e-12 <= residual <= enclosure+1e-12
    native = dict(speed=speed, seq=seq, stage=tag, time_s=time)
    for label, angle in [('+X', 0.), ('+Z', pi/2), ('-X', pi), ('-Z', -pi/2),
                         ('20X+Z', SPOKE), ('opposite', SPOKE+pi)]:
        permanent = value(p, angle)
        geometric = value(g, angle)
        margin = radial_margin(angle)
        # Keep signed heights even off the edge. An outboard positive
        # projection is not an intrusion witness.
        extra = geometric-credit(geometric, permanent)
        labels.append(dict(**native, label=label, rigid_m=geometric,
                           footprint_margin_m=margin,
                           travel_m=value(s, angle), set_m=permanent,
                           elastic_m=value(elastic, angle),
                           unaccounted_m=extra if margin>=0 or geometric<=0 else None))
    return dict(**native, owner=a['owner'], joint=a['id'],
                centre_m=g[0], tilt_m=hypot(*g[1:]), angle_deg=degrees(peak_angle),
                rigid_lower_m=lower, rigid_upper_m=upper, nominal_m=maximum(s),
                set_centre_m=p[0], set_tilt_m=hypot(*p[1:]),
                set_min_m=p[0]-hypot(*p[1:]), set_max_m=maximum(p),
                elastic_peak_m=maximum(elastic),
                residual_m=residual, residual_deg=degrees(theta),
                margin_m=radial_margin(theta), grid_lower_m=sampled,
                grid_upper_m=enclosure, min_budget_m=lower-max(0., maximum(p)),
                damage=row['damage'], spent_J=row['dissipated'])


def history(speed, case, labels):
    previous = None
    seen = False
    for q, events in group(case['audit']).items():
        a, b, c, fit = [r for r in events if r.get('grid') == '0']
        assert a['normal'] == '0 -1 0' and float(a['lever']) == R
        for r in (a, b, c, fit):
            check_socket(r)
        if previous:
            for key in ['rest', 'dissipated', 'damage', 'ra', 'rb']:
                assert previous[key] == a[key]
        else:
            assert vec(a['rest']) == vec(a['travel']) == (0.,)*6
            yield row_at(speed, q, 'start', float(a['start']), a, a, shapes(a),
                         moved(a, 0.), labels)
        assert a['rest'] == b['rest'] and a['damage'] == b['damage']
        assert a['dissipated'] == b['dissipated']
        assert float(c['dissipated']) >= float(b['dissipated'])
        assert c['rest'] == fit['rest'] and c['dissipated'] == fit['dissipated']
        assert b['tank'] == c['tank'] and b['engine'] == c['engine']
        moving, rate = verify_chord(a, b)
        if not seen:
            bracket = crossing(moving, rate, float(a['h']))
            if bracket is not None:
                _, dt, _ = bracket
                yield row_at(speed, q, 'cross', float(a['start'])+dt, a, a,
                             moving(dt), moved(a, dt), labels)
                seen = True
        for tag, state in [('commit', b), ('material', c)]:
            yield row_at(speed, q, tag, float(a['start'])+float(a['h']), a, state,
                         shapes(state), (vec(state['t_x']), vec(state['e_x'])), labels)
        previous = fit
    assert seen and previous['opened'] == 'true'


def inertia(mass, height):
    """Member::bake and Mass::new use the complete cylinder with axis Y."""
    return mass*R**2/2, mass*(R**2/4+height**2/12)


def angular(tensor, axis, w):
    axial, side = tensor
    return add(mul(w, side), mul(axis, (axial-side)*dot(w, axis)))


def ledger(speed, case):
    for seq, events in group(case['audit']).items():
        a, b, c, fit = [r for r in events if r.get('grid') == '0']
        free, bed = [r for r in events if r['type'] == 'pose']
        pulse, work, left = map(float, (a['initial'], b['work'], fit['remaining']))
        decay = float(b['fraction'])  # one native substep per return
        assert 0 <= work <= pulse and abs(left-(pulse-work)*(1-decay)) < 1e-6
        assert free['tank'] == bed['tank'] and free['engine'] == bed['engine']
        assert b['damage'] == a['damage']
        # No instant fold of a socket already open at commit. The subsequent
        # history update can still change its rest before the row is cut.
        rest0, rest1 = vec(a['rest']), vec(c['rest'])
        def kinetic(who):
            m = float(fit[who+'_kg'])
            I = inertia(m, 36.46424102783203 if who=='t' else 5.5981597900390625)
            rate = vec(fit[who+'_v'])
            return .5*(m*dot(rate, rate)+dot(rate[3:], angular(I, Y, rate[3:])))
        assert abs(float(fit['t_kg'])-2039925.01) < 1e-8 and float(fit['e_kg']) == 57696.95
        yield dict(speed=speed, seq=seq, owner=a['owner'], joint=a['id'],
                   failed=c['failed'], opened=b['opened'], wear0=a['damage'], wear1=c['damage'],
                   engine0=free['engine_damage'], engine1=bed['engine_damage'],
                   set_dy_m=rest1[1]-rest0[1], set_rx_change_rad=rest1[3]-rest0[3],
                   set_rz_change_rad=rest1[5]-rest0[5], incoming_J=pulse, pulse_work_J=work, left_J=left,
                   pulse_decay_J=pulse-work-left, spent_delta_J=float(c['dissipated'])-float(a['dissipated']),
                   spent_total_J=c['dissipated'], tank_mode_J=kinetic('t'), engine_mode_J=kinetic('e'))


def cut(speed, case):
    custody = release(case, speed)
    k = transfer(speed)
    for seq, records in case['shapes'].items():
        if int(seq) > k+5:
            continue
        for r in records:
            assert r['section'] == 'Whole'
            assert (r['axial'], r['inset_x'], r['inset_z']) == ('0', '0', '0')
    last = [r for r in case['audit'] if r.get('grid') == '0' and r['phase'] == 'fit'][-1]
    tank, engine = pair(case, str(k+1))
    old = pair(case, str(k))[1]
    solved = pair(case, str(k+5))[1]
    axis = Solid(engine, 8).z
    tank_turn, engine_turn = vec(last['t_x'])[3:], vec(last['e_x'])[3:]
    y, x = vec(old['nose']), vec(old['right'])
    axes = x, y, cross(x, y)
    def local(vector):
        return tuple(dot(ax, vector) for ax in axes)
    assert norm(sub(local(axis), rotate(engine_turn, Y))) < 1e-10
    assert norm(sub(local(Solid(tank, 8).z), rotate(tank_turn, Y))) < 1e-10
    # Release retains the full finite pose. Recheck the labelled point in
    # world space, subtracting body COMs before adding the two offsets.
    tilt = rotate(engine_turn, (cos(SPOKE), 0., sin(SPOKE)))
    lever = R * dot(tilt, rotate(tank_turn, Y))
    at_cut = [Solid(item, 8) for item in shapes(last)]
    expected = dot(inside(*at_cut), at_cut[0].z) + lever
    for seq in [k, k+1, k+5]:
        left, right = pair(case, str(seq))
        assert right['pose'] == old['pose']
        assert (right['right'], right['nose']) == (old['right'], old['nose'])
        t, e = [Solid(item, 8) for item in (left, right)]
        offset = add(sub(e.com, t.com), inside(t, e))
        seen = dot(offset, t.z) + R*dot(tilt, local(t.z))
        assert abs(seen - expected) < 2e-9
    arm = sub(vec(engine['center']), vec(old['center']))
    drift = add(vec(old['velocity']), cross(vec(old['spin']), arm))
    rate = vec(last['e_v'])
    dv = norm(sub(local(sub(vec(engine['velocity']), drift)), rate))
    dw = norm(sub(local(sub(vec(engine['spin']), vec(old['spin']))), rate[3:]))
    assert dv < 2e-9 and dw < 1e-10
    mt, me = float(last['t_kg']), float(last['e_kg'])
    h = 2*Solid(tank, 8).h
    assert h == 36.46424102783203
    it, ie = inertia(mt, h), inertia(me, 5.5981597900390625)
    assert abs(mt - (65936.37 + float(custody['fuel_kg']) + float(custody['oxidizer_kg']))) < 1e-8
    assert me == custody['detached_kg']
    [row] = [r for r in case['rows'] if r['seq']==str(k+3) and r['b']==engine['id']]
    delivered = cross(vec(row['arm_b']), vec(row['impulse']))
    change = angular(ie, axis, sub(vec(solved['spin']), vec(engine['spin'])))
    error = norm(sub(change, delivered))
    assert error < 1e-5
    return dict(**custody, tank_member_kg=mt, tank_axial_kgm2=it[0], tank_side_kgm2=it[1],
                engine_axial_kgm2=ie[0], engine_side_kgm2=ie[1], velocity_error_ms=dv,
                spin_error_rad_s=dw, angular_impulse_error_Nms=error)


def results():
    assert sha(SOURCE) == DIGEST
    data = read(SOURCE.parent)
    output = dict(rim=[], labels=[], flow=[], cut=[])
    for speed in [250, 500]:
        case = data[str(speed)]
        output['rim'].extend(history(speed, case, output['labels']))
        output['flow'].extend(ledger(speed, case))
        output['cut'].append(cut(speed, case))
    return output


if __name__ == '__main__':
    assert sys.argv[1:] in ([], ['--write'])
    for name, rows in results().items():
        path = ROOT/'results'/(name+'.csv')
        content = encoded(rows)
        if sys.argv[1:]:
            path.write_bytes(content)
        else:
            assert path.read_bytes() == content, path
        print(name, len(rows))
