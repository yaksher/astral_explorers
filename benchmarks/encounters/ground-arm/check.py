"""Verify the tick 53 ground load against the portable 21-cut-depth fixture."""
import json
import math
import sys

from field import (J, M, R, ROOT, a, add, anchor, archive, b, basis, bed, bowls, change,
                   cross, data, direct, dot, dt, fixed, floor, gap, journal, level, magnitude, mul,
                   n0, normal, o, payload, rec, s, shift, steps, sub, t, unit, v_in, v2, vec,
                   velocity, w, w2, w_hit, wall)
from bound import certificates
from support import patch, product, replay, tensor
from report import kinetic, wall as grid, work


def row(table, **fields):
    [entry] = [r for r in data[table] if all(r[k] == v for k,v in fields.items())]
    return entry


def local(state, arm):
    return tuple(dot(axis, arm) for axis in basis(state))


def account():
    force_error = magnitude(sub(mul(change(a,b,'velocity'),float(a['mass'])), J))
    moment_error = magnitude(sub(tensor(sub(w_hit, w)), M))
    assert force_error < 1e-6 and moment_error < 1e-6
    spin_drag = tensor(sub(w2, w_hit))
    contact = .5*dot(J, add(velocity(anchor), velocity(anchor, True)))
    drag = .5*dot(spin_drag, add(w2,w_hit))
    translation = .5*float(a['mass'])*dot(v_in,v_in) - float(a['k'])
    assert abs(kinetic(b)-kinetic(a)-contact-drag-translation) < 1e-6
    total = work(a,b)
    return dict(mass_kg=float(a['mass']), arm_m=anchor, impulse_Ns=J, norm_Ns=magnitude(J),
                torque_impulse_Nms=M, lever_m=magnitude(M)/magnitude(J),
                shift_m=shift, projected_relative_v=v_in, relative_w=w, final_v=v2,
                contact_w=w_hit, damped_w=w2, damping_Nms=spin_drag,
                contact_J=contact, damping_J=drag, carry_J=translation, total_J=total,
                gravity_and_centrifugal_J=total-contact-drag-translation, proxy=replay())


def edits():
    # Only compare the surrounding journal changes. Both endpoint geometries use 7.
    old, current, later = map(journal, ('6','7','8'))
    assert (len(old),len(current),len(later)) == (358,359,361)
    assert sum(depth for _,_,depth in bed) < 33  # Inside the Earth elevation clamp.
    assert [i for i,(x,y) in enumerate(zip(old,current)) if x != y] == [356]
    assert old[356][:3] == current[356][:3] and current[356][-1]
    assert later[:359] == current and all(r[-1] for r in later[359:])
    prior = row('floor',seq='4125',id='27')
    prior_site = fixed(add(vec(prior['applied']),vec(prior['arm'])),float(prior['time']))
    site, radius, depth, end = current[-1]
    assert prior['journal'] == '6' and prior['time'] == data['clock']['4132']['time']
    assert end is None and magnitude(sub(site,prior_site)) < 1e-8
    center = fixed(o,t)
    for start, r, _, stop in (old[356],current[356],*later[359:]):
        assert magnitude(sub(start,center))-magnitude(sub(start,stop))-r > 14
    assert magnitude(sub(center,site)) > radius*1.5+1.01
    assert abs(level(o)-float(rec['floor'])) < 1e-7
    translated = add(mul(normal((0.,0.,0.)),R), mul(unit(o),gap((0.,0.,0.))))
    assert magnitude(sub(unit(translated),n0)) < 1e-8
    assert abs(magnitude(translated)-R-float(rec['height'])) < 1e-6
    assert magnitude(sub(shift,mul(n0,1e-9-float(rec['gap'])))) < 1e-8
    return dict(site=site, radius_m=radius, depth_m=depth,
                distance_to_pole_m=magnitude(sub(site,fixed(add(o,anchor),t))),
                distance_to_center_m=magnitude(sub(site,center)))


def profile():
    # Preserve the rounded ground feature. Also evaluate the pair solid's rim
    # at exactly the same azimuth and a distinct known submerged witness.
    phi = math.atan2(dot(anchor,s.y),dot(anchor,s.x))
    exact = wall(0.,phi)
    low = min(grid(s), key=gap)
    assert 2.86e-6 < magnitude(sub(exact,anchor)) < 2.87e-6
    assert abs(gap(low)+2.855462848) < 1e-6
    old = data['journals']['6']
    original = bowls(old)
    result = {}
    for name, arm in [('selected',anchor),('end',exact),('buried',low)]:
        site = fixed(add(o,arm),t)
        altitude = magnitude(add(o,arm))-R
        assert magnitude(sub(local(a,arm),local(b,arm))) < 1e-12
        start = dict(local_m=local(a,arm), arm_m=arm,
                     prior_bowls_m=altitude-floor(site,original),
                     prior_full_m=altitude-direct(site,original,old))
        for label, state in [('exterior',row('audit',kind='pose',seq='4132',id='27')),
                             ('free',a), ('projected',b),
                             ('accepted',row('audit',kind='pose',seq='4133',id='27'))]:
            r = product(basis(state),start['local_m'])
            p = add(vec(state['center']),r)
            u = fixed(p,float(state['time']))
            d = magnitude(p)-R
            start[label] = dict(site=u,bowls_m=d-floor(u,bed),full_m=d-direct(u,bed,payload))
        start['vn_in'] = dot(velocity(arm),normal(arm))
        start['vn_out'] = dot(velocity(arm,True),normal(arm,origin=vec(b['center'])))
        result[name] = start
    return result


def closing():
    hit = row('audit',seq='4134',kind='velocity',mutual='true')
    cast = row('audit',seq='4132',kind='cast')
    assert hit['a'] == '27' and hit['b'] == '29' and len(steps) == 32
    assert cast['route'] == 'curved-slide' and cast['normal'] == hit['normal']
    assert hit['time'] == data['clock']['4133']['time'] == data['markers'][53]['end_s']
    assert float(cast['start'])+dt == t and float(cast['start'])+float(cast['hit']) == float(hit['time'])
    tank = row('tanks',seq='4133',id='27')
    assert tank['mass'] == a['mass'] and tank['rupture'] == 'None'
    assert tank['fuel'] == tank['oxidizer'] == '0'
    n = vec(hit['normal'])
    before = arrive = 0.
    for who, field, sign, count in [('27','arm_a',1,4), ('29','arm_b',-1,12)]:
        start, finish = [row('shapes',seq=q,id=who) for q in ['4132','4133']]
        assert start['damage'] == finish['damage'] == '100' and start['pose'] == finish['pose']
        assert start['section'] == finish['section'] == ('Whole' if who=='27' else 'Fore')
        assert finish['instance'] == ('12' if who=='27' else '15')
        material = local(finish, vec(hit[field]))

        def speed(state):
            r = product(basis(state), material)
            return dot(n,add(vec(state['velocity']),cross(vec(state['spin']),r)))

        before += sign*speed(start)
        arrive += sign*speed(finish)
        stamp = float(cast['start'])
        pairs = [(x,y) for x,y in zip(steps[::2],steps[1::2]) if x['id'] == who]
        assert len(pairs) == count
        for free, ground in pairs:
            assert free['id'] == ground['id'] and free['time'] == ground['time']
            assert abs(stamp+float(free['dt'])-float(free['time'])) < 1e-13
            stamp = float(free['time'])
            if free is a:
                arm = product(basis(free), material)
                trans = dot(n,change(a,b,'velocity'))
                turn = dot(n,cross(sub(w_hit,w),arm))
                drag = dot(n,cross(sub(w2,w_hit),arm))
                total = speed(b)-speed(a)
                assert abs(trans+turn+drag-total) < 1e-8
            else:
                assert all(free[k] == ground[k] for k in ['velocity','spin','center','nose','right'])
        assert stamp == float(hit['time'])
    assert abs(arrive-float(hit['closing'])) < 1e-7
    return dict(n=n, arm_27_at_call=arm, projected_start_m_s=before,
                translation_m_s=trans, torque_m_s=turn, rolling_m_s=drag,
                ground_m_s=total, other_m_s=arrive-before-total,
                arrival_m_s=arrive, ground_shift_along_n_m=dot(n,shift),
                pair_push_Ns=float(hit['push']), pair_depth_m=float(hit['depth']))


def report():
    return dict(source=archive['source'], binary=archive['binary'], tick53=data['markers'][53]['state'],
                journal=edits(), impulse=account(), closing=closing(), geometry=profile(),
                exclusion=certificates(), loads={
                    label+'_'+bed_name:patch(translated, full)
                    for translated,label in [(False,'free'),(True,'projected')]
                    for full,bed_name in [(False,'bowls'),(True,'full')]})


def compare(actual, expected, key=''):
    if isinstance(actual,dict):
        assert actual.keys() == expected.keys(), key
        for k,x in actual.items():
            compare(x,expected[k],key+'.'+k)
    elif isinstance(actual,(list,tuple)):
        assert len(actual) == len(expected), key
        for i,x in enumerate(actual):
            compare(x,expected[i],key+str(i))
    elif isinstance(actual,float):
        assert math.isclose(actual,expected,abs_tol=2e-6,rel_tol=2e-7), (key,actual,expected)
    else:
        assert actual == expected, key


if __name__ == '__main__':
    result = report()
    if sys.argv[1:] == ['--show']:
        print(json.dumps(result,indent=2,allow_nan=False))
    else:
        assert not sys.argv[1:]
        compare(result,json.loads((ROOT/'results.json').read_text()))
        print('4133 verified. One row, two tube bounds, four six-load certificates.')
