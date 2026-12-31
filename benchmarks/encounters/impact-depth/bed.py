"""Reconstruct a detached S-IC's material rim against immutable impact bowls."""
import csv
import struct
from math import cos, sin, hypot, pi

from hull import add, cross, dot, mul, sub, unit, vec
from record import CRATER, sha

R = 6371008.4
SPIN = 2*pi/86164.0905


def journal(arm):
    folder = CRATER / f'{arm}/detail-500'
    records = folder / 'last.ter'
    counts = folder / 'windows.csv'
    for path in (records, counts):
        assert f'{sha(path)}  {path.relative_to(CRATER)}' in (CRATER / 'SHA256SUMS').read_text().splitlines()
    with counts.open() as f:
        stop = list(csv.DictReader(f))[32 if arm == 'before' else 35]
    count = (30, 20, 10) if arm == 'before' else (223, 26, 197)
    assert tuple(int(stop[key]) for key in ('edits','bowls','skids')) == count
    data = records.read_bytes()
    assert data[:4] == b'TER\x07'
    bowls, skids = [], []
    i = 8
    for _ in range(count[0]):
        body, x, y, z, radius, depth, kind = struct.unpack_from('<B5dB', data, i)
        assert body == 0
        i += 42
        p = x, y, z
        if kind == 1:
            bowls.append((p, radius, depth))
        else:
            assert kind == 2
            end = struct.unpack_from('<3d', data, i)
            i += 24
            skids.append((p, radius + hypot(*sub(p, end)) + 0.1))
    assert (len(bowls), len(skids)) == count[1:]
    return bowls, skids


def smooth(t):
    t = max(0., min(1., t))
    return t*t*(3-2*t)


def direct(site, bowls, payload):
    """Full launch-apron relief from the exact, unfiltered substep journal."""
    data = bytes.fromhex(payload)
    assert data[:4] == b'TER\x07'
    cursor = 8
    found = []
    lip = bed = 0.
    for _ in range(struct.unpack_from('<I', data, 4)[0]):
        body, x,y,z, radius, depth, kind = struct.unpack_from('<B5dB', data, cursor)
        cursor += 42
        assert body == 0
        start = (x,y,z)
        if kind == 1:
            found.append((start,radius,depth))
            continue
        assert kind == 2
        end = struct.unpack_from('<3d',data,cursor)
        cursor += 24
        d, span = sub(site,start), sub(end,start)
        normal = cross(start, span)
        if dot(d, cross(normal,start)) > 0 and dot(sub(site,end),cross(normal,end)) < 0:
            height = dot(d, unit(normal))
            dist = abs(height)*(2/(1+(1-(height/R)**2)**.5))**.5
        else:
            dist = min(hypot(*d),hypot(*sub(site,end)))
        ratio = dist / radius
        lip = max(lip,.1*depth*(1-smooth((ratio-.6)/.4)))
        bed = max(bed,1.1*depth*(1-smooth(ratio/.75)))
    assert cursor == len(data)
    assert found == [(tuple(p),r,d) for p,r,d in bowls]
    return floor(site, found) + lip - bed


def rotate(p, t):
    a = SPIN*t
    x, y, z = p
    return x*cos(a)-y*sin(a), y*cos(a)+x*sin(a), z


def fixed(p, t):
    return rotate(mul(unit(p), R), t)


def floor(p, bowls):
    assert abs(p[0]) < 100 and abs(p[2]) < 100
    y = 0.
    for center, r, h in bowls:
        u = hypot(*sub(p, center))/r
        if u < 1.5:
            y += h*(0.28*smooth((u-.68)/.32)*(1-smooth((u-1)*2))-max(0.,1-u*u)**2)
    return y


def basis(row):
    x, y = vec(row['right']), vec(row['nose'])
    return x, y, cross(x,y)


def rim(row, solid, bowls, skids, certify=False):
    # The singleton keeps its deflected part frame. Undo only the rigid
    # endpoint orientation to obtain the axis for this accepted substep.
    assert solid['id'] == row['id'] == '11' and row['com'] == solid['com']
    values = vec(solid['shape'][6:])
    assert hypot(*values[:3]) < 1e-12 and values[-2] == values[-1]
    axis = (0., 0., 0.)
    for old, new in zip(basis(solid), basis(row)):
        axis = add(axis, mul(new, dot(old, values[3:6])))
    h, r = values[6:8]
    t = float(row['time'])
    p = vec(row['before'])
    n = vec(row['normal'])
    origin = mul(n, R + float(row['height']))
    end = add(origin, mul(axis, -h if dot(origin,axis)>0 else h))
    recomputed = hypot(dot(end,axis),hypot(*cross(end,axis))-r) - R
    bed = bowls[:int(row['revision'])]
    assert abs(floor(fixed(p,t),bed)-float(row['floor'])) < 1e-7
    residual = recomputed - float(row["gap"])
    assert abs(residual) < 2e-6
    # Compare the radial low point of the translated sphere with the bed
    # under that *same arm*. The called ground profile rounds in f32.
    pole = add(p, add(sub(end,origin), mul(unit(sub(mul(axis,dot(origin,axis)),origin)), r)))
    pole_site = fixed(pole,t)
    pole_gap = hypot(*pole)-R-floor(pole_site,bed)
    def margin(site):
        return min(hypot(*sub(site,center))-reach for center,reach in skids)
    # Start at the low pole, then search around the material end ring.
    rim_center = add(p, mul(axis, -h if dot(p,axis)>0 else h))
    low = unit(sub(mul(axis,dot(p,axis)),p))
    tangent = cross(axis,low)
    def sample(angle):
        b = add(rim_center, mul(add(mul(low,cos(angle)),mul(tangent,sin(angle))), r))
        site = fixed(b,t)
        level = floor(site,bed)
        return hypot(*b)-R-level, site, level, angle, b
    step = 2*pi/64
    hit = min(sample(i*step) for i in range(64))
    for _ in range(20):
        step /= 2
        hit = min(hit, sample(hit[3]+step), sample(hit[3]-step))
    clear, xyz, level, _, low_point = hit
    actual = actual_pole = tangent = pole_error = ''
    if row['journal']:
        assert row['points']=='1' and row['high_energy']=='true'
        contact = add(p, vec(row['arm']))
        tangent = hypot(*add(origin,vec(row['arm'])))-R
        assert abs(tangent-float(row['gap'])) < 2e-6
        pole_error = hypot(*sub(pole,contact))
        # The game constructs the end ring and collision cylinder at f32
        # resolution. Use the recorded arm, preserving the 3.815 µm mismatch.
        assert pole_error < 4e-6
        pole_site = fixed(contact,t)
        pole_gap = hypot(*contact)-R-floor(pole_site,bed)
        actual_pole = hypot(*contact)-R-direct(pole_site,bed,row['journal'])
        actual = clear+level-direct(xyz,bed,row['journal'])
    v = sub(vec(row['v_before']), (p[1]*SPIN, -p[0]*SPIN, 0.))
    energy = 0.5*float(row['mass'])*hypot(*v)**2
    lower = ''
    if certify:
        lower = certify_clear(p, axis, low, h, r, t, bed, skids)
    return dict(lower=lower,seq=row['seq'], time=t, revision=row['revision'], gap=float(row['gap']),
                touching=row['touching'], separating=row['separating'], x=xyz[0], z=xyz[2],
                radius=r, bed=level, clearance=clear, skid_margin=margin(xyz), residual=residual,
                energy_j=energy, pole_x=pole_site[0], pole_z=pole_site[2], pole_gap=pole_gap,
                pole_margin=margin(pole_site), local_center=sub(rotate(p,t),(0.,R,0.)),
                local_axis=rotate(axis,t), local_v=rotate(v,t),
                tangent=tangent, pole_error=pole_error, direct_pole=actual_pole, direct_rim=actual,
                low_arm=tuple(dot(sub(low_point,p),v) for v in basis(row)),
                tracked_rim='', tracked_substrate='',
                shift=hypot(*sub(vec(row['applied']),p)))


def history(arm, fixture):
    ground = fixture['ground']
    data = []
    for i, r in enumerate(ground):
        solid = fixture['shapes'][r['com']]
        data.append(rim(r, solid, fixture['bowls'], fixture['skids'],
                        arm == 'after' or i < 304))
    assert all(r['energy_j'] > 250000. for r in data)
    assert all(r['high_energy']=='true' for r in ground)
    assert sum(bool(r['journal']) for r in ground) == (7 if arm=='before' else 2)
    if arm == 'before':
        assert len(data) == 385
        assert all(r['skid_margin'] > 0 for r in data)
        assert all(r['before'] == r['applied'] and r['v_before'] == r['v_after']
                   and r['points'] == r['separating'] == '1' and r['touching']=='false'
                   and r['impulse']=='0 0 0' and r['coast_same']=='true' for r in ground[:-1])
        assert all(abs(float(b['time'])-float(b['dt'])-float(a['time'])) < 1e-13
                   for a,b in zip(ground, ground[1:]))
        assert data[303]['clearance'] > .008 and data[304]['clearance'] < -.016
        # Follow exactly the same material point across the sign change.
        assert ground[303]['journal']==ground[304]['journal']
        assert ground[303]['com']==ground[304]['com']
        for i in [303,304]:
            row = ground[i]
            p = vec(row['before'])
            for v,amount in zip(basis(row),data[304]['low_arm']):
                p = add(p,mul(v,amount))
            site = fixed(p,float(row['time']))
            bed = fixture['bowls'][:int(row['revision'])]
            data[i]['tracked_rim'] = hypot(*p)-R-direct(site,bed,row['journal'])
            data[i]['tracked_substrate'] = hypot(*p)-R-floor(site,bed)
        assert data[303]['tracked_rim'] > .008 and data[304]['tracked_rim'] < -.016
        assert data[-1]['clearance'] < -2 and data[-1]['shift'] > 5
    return data


def certify_clear(center, axis, low, half, radius, time, bowls, skids):
    """Cover the solid cylinder with boxes. Use only an upper bound on relief."""
    up = unit(center)
    lateral = cross(axis, low)
    # Axial, downward and transverse coordinates about the material center.
    cells = [((-half, half), (-radius, radius), (-radius, radius))]
    minimum = float('inf')
    while cells:
        cell = cells.pop()
        (a,b), (l,h), (u,v) = cell
        # Clip against an enclosing chord of the circular cross-section.
        least = max(u, -v, 0.)
        h = min(h, (max(0., radius**2-least**2))**.5)
        if l > h:
            continue
        elevation = (hypot(*center)-R + min(a*dot(axis,up), b*dot(axis,up)) +
                     h*dot(low,up) - 1e-7)
        mid = add(center, add(mul(axis, .5*(a+b)),
                  add(mul(low,.5*(l+h)), mul(lateral,.5*(u+v)))))
        # Projecting to the reference sphere is at most 1.0001-Lipschitz
        # here. This also covers the centers of the enclosing boxes.
        lengths = (b-a,h-l,v-u)
        reach = .5*hypot(*lengths)*1.0001
        assert abs(hypot(*mid)-R)+reach < 100
        p = fixed(mid,time)
        assert abs(p[0])+reach < 100 and abs(p[2])+reach < 100
        # Ignore all excavation, sum upper bounds on the lips, and
        # include the largest possible stroke lip if one could reach.
        limit = 0.
        for site, r, d in bowls:
            distance = hypot(*sub(p,site))
            x, y = (distance-reach)/r, (distance+reach)/r
            if x < 1.5 and y > .68:
                limit += .28*d*smooth((y-.68)/.32)*(1-smooth((x-1)*2))
        if any(hypot(*sub(p, start)) <= extent+reach for start, extent in skids):
            limit += .08
        if elevation > limit:
            minimum = min(minimum, elevation-limit)
            continue
        assert max(lengths) > 1e-6, (time, cell, elevation, limit)
        i = lengths.index(max(lengths))
        box = ((a,b),(l,h),(u,v))
        lo, hi = box[i]
        for span in ((lo,(lo+hi)/2), ((lo+hi)/2,hi)):
            cells.append(box[:i]+(span,)+box[i+1:])
    return minimum
