"""Reconstruct finite T-22 cap depth and audit every rigid impulse."""
import argparse
from collections import defaultdict
import csv
import gzip
import io
import math
from pathlib import Path
import struct

H = struct.unpack('f', struct.pack('f', 0.85))[0]
R = 0.625
MASS = 2250
TICK = 1/60
LIMIT, POSE = 120e-6, 50e-6
FILES = ('points', 'casts', 'poses', 'work')
ROOT = Path(__file__).resolve().parent / 'results'


def xyz(row, field):
    return tuple(row[field+c] for c in 'xyz')


def add(a, b):
    return tuple(x+y for x, y in zip(a, b))


def sub(a, b):
    return tuple(x-y for x, y in zip(a, b))


def mul(a, k):
    return tuple(x*k for x in a)


def dot(a, b):
    return sum(x*y for x, y in zip(a, b))


def cross(a, b):
    x, y, z = a
    i, j, k = b
    return y*k-z*j, z*i-x*k, x*j-y*i


def norm(a):
    return math.sqrt(dot(a, a))


def finite(d, u, v):
    """A's facing cap against B. Both input axes point A->B."""
    c = dot(u, v)
    s = norm(cross(u, v))
    assert c > 0.999
    # Support-plane excess is an upper bound. Verify that a closed ball
    # around the actual rim witness also fits inside B before claiming depth.
    depth = H*(1+c) + R*s - dot(d, v)
    p = mul(u, H)
    if s > 1e-12:
        p = add(p, mul(cross(cross(u, v), u), R/s))
    r = sub(p, d)
    axial = H + dot(r, v)
    radial = R - norm(cross(r, v))
    return max(0., min(axial, radial, 2*H-axial)), max(0., depth)


def geometry(s):
    d, u, v = xyz(s, 'd'), xyz(s, 'na'), mul(xyz(s, 'nb'), -1)
    a, b = finite(d, u, v)
    x, y = finite(d, v, u)  # reverse both position and direction
    return max(a, x), min(b, y)


def energy(r):
    v = sub(xyz(r, 'vb'), xyz(r, 'va'))
    return MASS/4*dot(v, v) + sum(dot(xyz(r, 'w'+i), xyz(r, 'l'+i)) for i in 'ab')/2


def turn(s, member):
    n, w, ell = [xyz(s, f+member) for f in ('n', 'w', 'l')]
    # Infer L/I_perp from the exported state of the free symmetric cylinder.
    spin = norm(cross(w, n))
    if spin < 1e-13:
        return lambda t: n
    axis = mul(ell, 1/norm(ell))
    rate = spin / norm(cross(axis, n))
    assert rate <= 1.1

    def at(t):
        c, z = math.cos(rate*t), math.sin(rate*t)
        return add(add(mul(n, c), mul(cross(axis, n), z)), mul(axis, (1-c)*dot(axis, n)))
    return at


def bound(start, end):
    """Bound both directed supports over one accepted free arc."""
    dt = end['time'] - start['time']
    assert 0 < dt <= TICK
    da, db = xyz(start, 'd'), xyz(end, 'd')
    delta = sub(db, da)
    assert max(norm(da), norm(db)) < 2 and norm(delta) <= 2*dt
    a, b = [turn(start, member) for member in 'ab']
    for member, pose in zip('ab', (a, b)):
        assert norm(sub(pose(dt), xyz(end, 'n'+member))) < 1e-10
        assert norm(sub(xyz(start, 'l'+member), xyz(end, 'l'+member))) < 1e-8
    # Bound the smooth terms and the vector inside the norm separately.
    # The upper chord of the latter remains valid even at zero relative tilt.
    count = math.ceil(dt/0.0001)
    first = second = 0.
    for i in range(count+1):
        d = add(da, mul(delta, i/count))
        u, v = a(dt*i/count), mul(b(dt*i/count), -1.)
        plane = H*(1+dot(u,v)) + R*norm(cross(u,v))
        first = max(first, plane-dot(d, u))
        second = max(second, plane-dot(d, v))
    return min(first, second) + 16*(dt/count)**2/8 + 1e-5*dt**2/8 + 1e-8


def rows(root):
    def parse(key, value):
        if value == 'NaN':
            return None
        if key in ('phase', 'kind', 'route', 'limited'):
            return value
        return float(value)

    table = defaultdict(lambda: {name: [] for name in FILES})
    for name in FILES:
        p = root/(name+'.csv')
        data = gzip.decompress(Path(str(p)+'.gz').read_bytes()) if root == ROOT else p.read_bytes()
        for r in csv.DictReader(io.StringIO(data.decode())):
            key = tuple(r.pop(k) for k in KEY)
            table[key][name].append({k: parse(k, v) for k, v in r.items()})
    return dict(table)


def opening(s, p):
    v = sub(xyz(s, 'vb'), xyz(s, 'va'))
    a, b = [cross(xyz(s, 'w'+i), xyz(p, i)) for i in 'ab']
    return dot(add(v, sub(b, a)), xyz(p, 'n'))


def angular(s):
    v = sub(xyz(s, 'vb'), xyz(s, 'va'))
    return add(add(xyz(s, 'la'), xyz(s, 'lb')), mul(cross(xyz(s, 'd'), v), MASS/2))


def vecsum(rows, field):
    return tuple(sum(p[field+k] for p in rows) for k in 'xyz')


def unlabelled(record):
    return {key:value for key,value in record.items() if key not in ('phase','seq')}


def ledger(poses, points):
    """Separate actual momentum transfer from any later pose projection."""
    residual = [0.]*5
    pushes = []
    rows = [p for p in points if p['kind']=='solved']
    seen = 0
    for i, before in enumerate(poses):
        if before['phase'] != 'before':
            continue
        assert poses[i-1]['phase'] in ('commit', 'selected')
        assert unlabelled(poses[i-1]) == unlabelled(before)
        transmit, after = poses[i+1:i+3]
        assert transmit['phase']=='transmitted' and after['phase']=='after'
        batch = [p for p in rows if before['seq'] < p['seq'] < transmit['seq']]
        seen += len(batch)
        assert batch and before['time']==transmit['time']==after['time']
        assert all(p['at']==before['time'] and abs(p['opening']-opening(before,p))<1e-10
                   and p['loss'] >= 0. for p in batch)
        j = vecsum(batch, 'j')
        loss = sum(p['loss'] for p in batch)
        da, db = [mul(sub(xyz(transmit, 'v'+k), xyz(before, 'v'+k)), MASS) for k in 'ab']
        assert xyz(before,'d') == xyz(transmit,'d')
        errors = (norm(add(da,db)), max(norm(add(da,j)),norm(sub(db,j))),
                  norm(sub(angular(transmit),angular(before))),
                  abs(energy(before)-energy(transmit)-loss),
                  norm(sub(angular(after),angular(transmit))))
        residual = list(map(max, residual, errors))
        assert abs(energy(after)-energy(transmit)) < 1e-10
        if norm(j)>0:
            assert any(p['opening']<0 and dot(xyz(p,'j'),xyz(p,'n'))>0 for p in batch)
            pushes.append(before['time'])
        if after['events'] > before['events']:
            assert after['event_time']==before['time'] and xyz(after,'j')==j
            assert abs(after['loss']-loss)<1e-10
    assert seen == len(rows) and len(pushes)==len(set(pushes))
    assert max(residual[:4])<1e-7
    return pushes, rows, residual


def inspect(key, records):
    name, owner, rate, speed, gap, end, mode, arm = key
    end = float(end)
    target = name in ('aligned','diagonal')
    selected = target and arm=='patch'
    poses, points, casts, work = [records[k] for k in ('poses','points','casts','work')]
    seq = sorted(r['seq'] for group in records.values() for r in group)
    assert seq == list(range(len(seq)))
    assert poses[0]['phase']=='start' and poses[0]['time']==0 and poses[-1]['phase']=='publish'
    assert abs(poses[0]['dx']-2*H-float(gap))<1e-12
    assert poses[-1]['time']==end and len(work)==1+(mode=='split')
    first = poses[0]
    assert first['dy']==first['dz']==0 and abs(first['vbx']-first['vax']-float(speed))<1e-12
    assert norm(xyz(first, 'wb' if owner=='0' else 'wa'))==0
    assert abs(norm(xyz(first, 'wa' if owner=='0' else 'wb'))-abs(float(rate)))<1e-12
    assert all(p['limited']=='false' and p['retries']==p['coupled']==0 for p in work)
    assert sum(p['starts'] for p in work)==poses[-1]['events']<=1
    assert sum(p['phase']=='selected' for p in poses)==int(selected)
    pushes, rows, residual = ledger(poses, points)
    previous = -1.
    for w in work:
        times = [t for t in pushes if previous < t <= w['time']]
        assert w['first_push'] == min(times, default=-1.)
        previous = w['time']
    intervals = [bound(a,b) for a,b in zip(poses,poses[1:]) if b['time']>a['time']]
    assert len(intervals)==len(work)
    for a,b in zip(poses,poses[1:]):
        if b['phase']=='publish':
            assert a['phase'] in ('commit','after') and unlabelled(a)==unlabelled(b)
    pre = max(geometry(p)[0] for p in poses if p['phase']=='commit')
    published = max(geometry(p)[0] for p in poses if p['phase']=='publish')
    assert pre <= max(intervals)
    assert all(abs(x-y)<1e-11 for x,y in map(geometry,poses))
    early = [p for p in rows if p['at']==0.]
    post = rim = None
    if target:
        expected = -0.97*R / (math.sqrt(2) if name=='diagonal' else 1.)
        assert abs(min(p['opening'] for p in points[1:5])-expected)<1e-12
    if selected:
        assert pushes[0]==0 and poses[-1]['events']==1
        assert len(early)==4 and casts[0]['start']==0 and 'supported+prior' in casts[0]['route']
        assert casts[0]['route'].startswith('curved' if name=='diagonal' else 'uniform')
        assert all(p['at']==0 and p['toi']==0 for p in early)
        assert all(w['trials']==1 and w['casts']==1+(i==0) for i,w in enumerate(work))
        assert [p['kind'] for p in points[:5]]==['static']+['sample']*4
        assert points[0]['opening']==points[0]['toi']==points[0]['depth']==0
        samples = points[1:5]
        for p,q in zip(samples,early):
            assert all(xyz(p,k)==xyz(q,k) for k in ('a','b','n'))
            assert abs(p['opening']-q['opening'])<1e-12
        assert min(p['opening'] for p in samples)<-0.025
        initial = next(p for p in poses if p['phase']=='after')
        post = min(opening(initial,p) for p in samples)
        delta_w = sub(xyz(initial,'wb'),xyz(initial,'wa'))
        rim = initial['vbx']-initial['vax'] - R*math.hypot(*delta_w[1:])
        assert abs(post)<1e-9 and rim<0
        if name=='aligned':
            assert pushes==[0.] and -0.009 < rim < -0.008
        else:
            assert len(pushes)==1+len(work) and -0.128 < rim < -0.127
            assert all(-0.25<p['opening']<0 for p in rows if p['at']>0 and p['jx']>0)
    elif target:
        assert casts[0]['route']=='uniform+slow+parallel+slide'
        assert casts[0]['toi']==work[0]['first_push']==work[0]['time']
        assert points[0]['kind']=='seed' and points[0]['opening']==0
        assert all(p['kind']=='available' for p in points[1:5])
        if mode!='split':
            assert abs(pre-(R*math.sin(end)-H*(1-math.cos(end))))<1e-9
    elif name in ('stationary','axial','opening','tiny_gap'):
        assert not pushes and not rows
        if name=='tiny_gap' and arm=='patch':
            assert points[0]['kind']=='static' and not any(p['kind']=='sample' for p in points)
    elif name=='gap':
        assert pushes==([] if end==0.0001 else [end]) and not early
    elif name=='incoming':
        assert len(early)==4 and pushes==[0.] and poses[-1]['events']==1
    else:
        assert name=='slow' and pushes==[end] and not early
    return [pre, max(intervals), published, work[0]['first_push'], len(pushes), poses[-1]['events'],
            sum(w['casts'] for w in work), sum(w['trials'] for w in work), sum(w['retries'] for w in work),
            post, rim, vecsum(early,'j')[0], vecsum(rows,'j')[0], poses[-1]['loss'], sum(p['loss'] for p in rows),
            *residual]


KEY = 'case owner rate speed gap end mode arm'.split()
METRICS = ('commit_m upper_m published_m first_push_s push_epochs events casts trials retries '
           'sample_after_mps rim_after_mps initial_x_Ns total_x_Ns event_J row_J '
           'net_Ns transfer_Ns spin_Nms work_J projection_Nms').split()


def audit(table):
    assert len(table)==288
    data = {key: dict(zip(METRICS, inspect(key, records))) for key, records in table.items()}
    changed, intervals, publications = [], [], []
    for key, stats in data.items():
        name, owner, rate, speed, gap, end, mode, arm = key
        if mode=='tick':
            assert table[key] == table[key[:6]+('direct',arm)]
        if arm=='stock':
            continue
        baseline = data[key[:-1]+('stock',)]
        assert stats['casts']==baseline['casts']+1 and stats['trials']==baseline['trials']
        if name not in ('aligned','diagonal'):
            for group in ('casts','poses'):
                raw = table[key][group]
                base = table[key[:-1]+('stock',)][group]
                assert [dict(r, seq=0) for r in raw] == [dict(r, seq=0) for r in base]
            assert stats==dict(baseline, casts=baseline['casts']+1)
            continue
        changed.append(key)
        comparison = data[(name,'0','1',speed,gap,end,mode,arm)]
        for column in ('commit_m','published_m','initial_x_Ns','total_x_Ns','row_J'):
            assert abs(stats[column]-comparison[column])<1e-9
        if stats['commit_m']>LIMIT:
            intervals.append(key)
        else:
            assert stats['upper_m']<=LIMIT
        if stats['published_m']>POSE:
            publications.append(key)
        if mode=='split':
            final = table[key]['poses'][-1]
            direct = table[key[:6]+('direct',arm)]['poses'][-1]
            diff = norm(sub(xyz(final,'d'),xyz(direct,'d')))
            assert (diff>0.0003 if name=='diagonal' else diff<1e-11)
    assert len(changed)==56 and len(intervals)==28 and len(publications)==20
    print(f'{len(table)//2} matched pairs, {len(changed)} selected, {len(intervals)} above 120 µm, '
          f'{len(publications)} above 50 µm at publication')
    print('Maximum residuals over all solves')
    for field in METRICS[-5:]:
        print(field, max(r[field] for r in data.values()))
    # Representative nonnegative sign and owner 0. Raw streams retain both.
    buf = io.StringIO()
    writer = csv.writer(buf, lineterminator='\n')
    writer.writerow(KEY+METRICS)
    for k,v in sorted(data.items(), key=lambda item: (item[0][0], float(item[0][5]), item[0][6])):
        if k[1]=='0' and float(k[2])>=0:
            writer.writerow(list(k)+[format(x,'.14g') if x is not None else '' for x in v.values()])
    return buf.getvalue()


if __name__=='__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--raw', type=Path, help='also verify both worker exports in dist/20-cap-patch')
    args = parser.parse_args()
    result = audit(rows(ROOT))
    assert result==(ROOT/'summary.csv').read_text()
    if args.raw:
        for name in FILES:
            expected = gzip.decompress((ROOT/(name+'.csv.gz')).read_bytes())
            for n in (1,4):
                assert expected==(args.raw/f'workers-{n}'/(name+'.csv')).read_bytes()
        print('Both worker exports match the archived streams.')
