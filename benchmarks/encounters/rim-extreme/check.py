"""Verify the single-rim comparison from immutable library-test traces."""
import argparse
import csv
import gzip
import importlib.util
import io
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent
REF = HERE.parent / 'cap-patch'
ROOT = HERE / 'results'
spec = importlib.util.spec_from_file_location('four_arms', REF / 'check.py')
c = importlib.util.module_from_spec(spec)
spec.loader.exec_module(c)
X = (1., 0., 0.)
TARGETS = ('aligned', 'diagonal', 'oblique', 'mixed', 'slow')
ARMS = ('stock', 'patch', 'rim')


def read():
    old = c.rows(c.ROOT)
    original = c.ROOT
    try:
        c.ROOT = ROOT
        new = c.rows(ROOT)
    finally:
        c.ROOT = original
    # All previous stock and four-arm rows must replay on the same inputs.
    for key, streams in old.items():
        for name, saved in streams.items():
            current = new[key][name]
            if name == 'poses':
                current = [{k: v for k, v in row.items() if not k.startswith(('ia','ib'))}
                           for row in current]
            assert saved == current, (key, name)
    assert len(old) == 288
    return new


def limits(a, b):
    """Enclose both directed supports over the accepted arc independently."""
    # Use the same chord bounds as cap-patch with axes computed directly
    # from each exported inertia tensor and angular momentum.
    dt = b['time'] - a['time']
    d = c.xyz(a, 'd')
    chord = c.sub(c.xyz(b, 'd'), d)
    assert 0 < dt <= c.TICK and c.norm(chord) <= 2*dt
    assert max(c.norm(d), c.norm(c.xyz(b, 'd'))) < 2
    turns = []
    for member in 'ab':
        inertia = c.xyz(a, 'i'+member)
        assert inertia == c.xyz(b, 'i'+member) and inertia[0] == inertia[2]
        assert c.xyz(a, 'i'+member+'o') == (0., 0., 0.)
        ell = c.xyz(a, 'l'+member)
        assert c.norm(c.sub(ell, c.xyz(b, 'l'+member))) < 1e-8
        rate = c.norm(ell)/inertia[0]
        assert rate <= 1.1
        n = c.xyz(a, 'n'+member)
        axis = c.mul(ell, 1/c.norm(ell)) if rate else X
        def turn(t, axis=axis, rate=rate, n=n):
            q, s = math.cos(rate*t), math.sin(rate*t)
            return c.add(c.add(c.mul(n, q), c.mul(c.cross(axis, n), s)),
                         c.mul(axis, (1-q)*c.dot(axis, n)))
        assert c.norm(c.sub(turn(dt), c.xyz(b, 'n'+member))) < 1e-10
        turns.append(turn)
    count = math.ceil(dt/0.0001)
    ab = ba = 0.
    for i in range(count+1):
        t = dt*i/count
        u, v = turns[0](t), c.mul(turns[1](t), -1)
        r = c.add(d, c.mul(chord, i/count))
        plane = c.H*(1+c.dot(u, v)) + c.R*c.norm(c.cross(u,v))
        ab = max(ab, plane-c.dot(r, v))
        ba = max(ba, plane-c.dot(r, u))
    error = 16*(dt/count)**2/8 + 1e-5*dt**2/8 + 1e-8
    return ab+error, ba+error


def minimum(s):
    dv = c.sub(c.xyz(s, 'vb'), c.xyz(s, 'va'))
    g = c.cross(X, c.sub(c.xyz(s, 'wb'), c.xyz(s, 'wa')))
    rate = c.norm(g)
    assert rate > 0
    return dv[0]-c.R*rate, c.mul(g, -c.R/rate)


def relative(s, row):
    return c.add(c.sub(c.xyz(s,'vb'), c.xyz(s,'va')),
                 c.sub(c.cross(c.xyz(s,'wb'), c.xyz(row,'b')),
                       c.cross(c.xyz(s,'wa'), c.xyz(row,'a'))))


def impulse(poses, row):
    """One physical point on both disks. Follow the solved arms without rotation."""
    before, after = [next(p for p in poses if p['phase']==tag) for tag in ('before','transmitted')]
    assert before['time'] == after['time'] == row['at'] == row['toi'] == row['depth'] == 0.
    vn, arm = minimum(before)
    next_vn, next_arm = minimum(after)
    assert vn < -1e-12 and abs(row['opening']-vn) < 1e-11
    assert c.xyz(row, 'n') == X
    j = c.xyz(row, 'j')
    # The two full tanks have equal transverse inertia. Transverse
    # friction cannot contribute to their relative normal velocity.
    ia, ib = (c.xyz(before, k) for k in ('ia','ib'))
    assert ia == ib and ia[0] == ia[2]
    expected = -vn / (2/c.MASS + 2*c.R**2/ia[0])
    for side, sign in zip('ab', (-1, 1)):
        p = c.xyz(row, side)
        assert c.norm(c.sub(p, c.add(arm, c.mul(X, -sign*c.H)))) < 1e-13
        change = c.sub(c.xyz(after,'l'+side), c.xyz(before,'l'+side))
        assert c.norm(c.sub(change, c.mul(c.cross(p,j),sign))) < 1e-8
    start, end = relative(before, row), relative(after, row)
    work = -c.dot(j, c.mul(c.add(start,end), .5))
    assert abs(work-row['loss']) < 1e-7 and work > 0.
    slip = c.sub(j, c.mul(X,j[0]))
    assert j[0] > 0 and abs(c.norm(slip) - .45*j[0]) < 1e-10
    assert c.dot(slip, start) < 0 and c.dot(slip, end) < 0
    assert abs(expected-j[0]) < 1e-8
    assert next_vn >= -1e-8 and c.norm(c.sub(next_arm,arm)) < 1e-13
    return vn, next_vn, c.norm(c.sub(next_arm,arm)), expected, c.norm(slip)


def inspect(key, records):
    name, owner, rate, speed, gap, end, mode, arm = key
    target = name in TARGETS
    selected = target and arm == 'rim'
    poses, points, casts, work = [records[k] for k in ('poses', 'points', 'casts', 'work')]
    seq = sorted(r['seq'] for group in records.values() for r in group)
    assert seq == list(range(len(seq)))
    assert poses[0]['phase'] == 'start' and poses[0]['time'] == 0
    assert poses[-1]['phase'] == 'publish' and poses[-1]['time'] == float(end)
    assert abs(poses[0]['dx'] - 2*c.H - float(gap)) < 1e-12
    assert all(w['limited']=='false' and w['coupled']==w['retries']==0 for w in work)
    assert all(c.norm(c.xyz(p,'i'+i+'o')) < 4e-33 for p in poses for i in 'ab')
    assert all(abs(low-high)<1e-12 for low,high in map(c.geometry, poses))
    assert poses[0]['dy']==poses[0]['dz']==0
    assert abs(poses[0]['vbx']-poses[0]['vax']-float(speed)) < 1e-12
    assert c.norm(c.xyz(poses[0], 'wb' if owner=='0' else 'wa'))==0
    assert abs(c.norm(c.xyz(poses[0], 'wa' if owner=='0' else 'wb'))-abs(float(rate)))<1e-12
    assert len(work)==1+(mode=='split')
    pushes, solved, residual = c.ledger(poses, points)
    assert sum(w['starts'] for w in work)==poses[-1]['events']
    previous = -1.
    for w in work:
        times = [t for t in pushes if previous < t <= w['time']]
        assert w['first_push'] == min(times, default=-1.)
        previous = w['time']
    arcs = []
    for a, b in zip(poses, poses[1:]):
        if b['time'] > a['time']:
            assert b['phase']=='commit'
            arcs.append(limits(a,b))
        if b['phase']=='publish':
            assert a['phase'] in ('commit','after') and c.unlabelled(a)==c.unlabelled(b)
    assert len(arcs)==len(work)
    commits = [c.geometry(p) for p in poses if p['phase']=='commit']
    publishes = [c.geometry(p) for p in poses if p['phase']=='publish']
    max_ab, max_ba = map(max, zip(*arcs))
    pre = max(d[0] for d in commits)
    upper = max(min(pair) for pair in arcs)
    assert pre <= upper and (pre>c.LIMIT or upper<=c.LIMIT)
    assert (max(p[0] for p in publishes)>c.POSE)==(max(p[1] for p in publishes)>c.POSE)
    published = max(p[1] for p in publishes)
    results = dict(commit_m=pre, upper_m=upper, ab_m=max_ab, ba_m=max_ba,
                   published_m=published, over_pose_m=max(0.,published-c.POSE),
                   first_push_s=work[0]['first_push'],
                   loads=len(pushes), starts=poses[-1]['events'], rows=len(solved),
                   loss_J=sum(p['loss'] for p in solved), event_J=poses[-1]['loss'],
                   Jx_Ns=c.vecsum(solved, 'j')[0],
                   **{field:sum(w[field] for w in work) for field in ('trials','casts','retries')},
                   **dict(zip(c.METRICS[-5:],residual)))
    if selected:
        assert points[0]['kind']=='static'
        assert points[0]['opening']==points[0]['toi']==points[0]['depth']==0
        assert sum(p['phase']=='selected' for p in poses)==1
        assert c.unlabelled(poses[0])==c.unlabelled(poses[1])
        assert pushes==[0.] and len(solved)==1 and residual[-1]==0
        assert len(casts)==len(work) and 'supported+prior' in casts[0]['route']
        start = 0.
        for q, w in zip(casts, work):
            assert q['kind']=='clear' and q['start']==start and q['dt']==w['time']-start>0
            assert w['trials']==w['curved']==1 and w['casts']==1+(start==0)
            assert w['batches']==w['candidates']==w['casts']+1
            start = w['time']
        anchor, = [p for p in points if p['kind']=='rim']
        row, = solved
        assert all(c.xyz(anchor,k)==c.xyz(row,k) for k in ('a','b','n'))
        vn, after, shift, prediction, slip = impulse(poses, row)
        assert abs(vn-anchor['opening']) < 1e-12
        assert results['starts']==int(vn < -0.25)
        assert results['event_J']==(row['loss'] if vn < -0.25 else 0.)
        assert all(p['event_time']==(0. if vn < -0.25 else -1.)
                   and p['events']==results['starts'] and p['loss']==results['event_J']
                   for p in poses if p['phase']=='publish')
        assert max(max_ab,max_ba)<=c.LIMIT and results['published_m']<=c.POSE
        plane = 0.
        for p in poses:
            assert not c.geometry(p)[1]
            if p['phase']=='publish':
                u, v = c.xyz(p,'na'), c.mul(c.xyz(p,'nb'),-1)
                plane = max(plane, c.finite(c.xyz(p,'d'),u,v)[1], c.finite(c.xyz(p,'d'),v,u)[1])
        assert plane <= c.POSE
        results.update(before_mps=vn, after_mps=after, moved_m=shift, predicted_Ns=prediction,
                       initial_Ns=row['jx'], friction_Ns=slip, published_plane_m=plane)
    elif not target:
        assert not any(p['phase']=='selected' for p in poses)
        assert not any(p['kind']=='rim' for p in points)
        expected = [0.] if name=='incoming' else []
        if name=='gap' and float(end)==.00025:
            expected = [.00025]
        assert pushes==expected and results['starts']==len(expected)
    elif arm=='patch' and name!='slow':
        # Compare the original disk after the four-point solve too.
        post = next(p for p in poses if p['phase']=='transmitted')
        results.update(after_mps=minimum(post)[0])
    return results


def end_delta(a, b):
    """Relative position, velocity and angular velocity differences."""
    def relative_velocity(p):
        return c.sub(c.xyz(p,'vb'), c.xyz(p,'va'))
    def change(x, y):
        return c.norm(c.sub(x, y))
    return (change(c.xyz(a,'d'), c.xyz(b,'d')),
            change(relative_velocity(a), relative_velocity(b)),
            max(change(c.xyz(a,i), c.xyz(b,i)) for i in ('wa','wb')))


def summary(data):
    out = io.StringIO()
    fields = list(dict.fromkeys(k for result in data.values() for k in result))
    writer = csv.writer(out, lineterminator='\n')
    writer.writerow(c.KEY+fields)
    for key, result in data.items():
        if key[1]=='0' and float(key[2])>=0:
            writer.writerow([*key, *(format(result[f], '.12g') if f in result else ''
                                     for f in fields)])
    return out.getvalue()


def raw(directory):
    for name in c.FILES:
        saved = gzip.decompress((ROOT/(name+'.csv.gz')).read_bytes())
        for n in (1,4):
            assert saved == (directory/f'workers-{n}'/(name+'.csv')).read_bytes()


def symmetry(table, key):
    """Reflect spin and exchange owners in relative coordinates."""
    name, owner, rate = key[:3]
    reference = (name,'0',rate.lstrip('-'))+key[3:]
    sign = -1 if float(rate)<0 else 1
    # Rotate by pi around X for a transverse sign flip. For mixed XZ
    # rotation reflect in the XZ plane instead. Spin is an axial vector.
    polar = (1,sign,1 if name=='mixed' else sign)
    axial = (sign,1,sign) if name=='mixed' else polar

    def check(actual, original, transform, eps=0.):
        wanted = tuple(a*b for a,b in zip(original,transform))
        assert c.norm(c.sub(actual, wanted))<=eps

    def dv(p):
        return c.sub(c.xyz(p,'vb'),c.xyz(p,'va'))

    def axis(p, side):
        return c.mul(c.xyz(p,'n'+side), 1 if side=='a' else -1)

    for a,b in zip(table[key]['poses'],table[reference]['poses'],strict=True):
        assert a['phase']==b['phase'] and a['time']==b['time']
        check(c.xyz(a,'d'), c.xyz(b,'d'), polar, 1e-12)
        check(dv(a), dv(b), polar, 1e-11)
        check(c.xyz(a,'j'), c.xyz(b,'j'), polar)
        for i,j in zip('ab' if owner=='0' else 'ba', 'ab'):
            check(axis(a,i), axis(b,j), polar)
            check(c.xyz(a,'w'+i), c.xyz(b,'w'+j), axial)


def audit(table):
    assert len(table)==636
    data = {k:inspect(k,v) for k,v in table.items()}
    ctrl, split = [], []
    for key, p in data.items():
        name, owner, rate, speed, gap, end, mode, arm = key
        if mode=='tick':
            assert table[key]==table[key[:6]+('direct',arm)]
        if arm=='stock':
            continue
        stock = key[:-1]+('stock',)
        baseline = data[stock]
        assert p['casts']==baseline['casts']+1 and p['trials']==baseline['trials']
        if name not in TARGETS:
            assert p==dict(baseline, casts=baseline['casts']+1)
            for field in ('casts','poses'):
                assert [dict(x,seq=0) for x in table[key][field]]==[
                    dict(x,seq=0) for x in table[stock][field]]
            if arm=='rim':
                ctrl.append(key)
        elif arm=='rim':
            symmetry(table, key)
            ref = data[(name,'0',rate.lstrip('-'))+key[3:]]
            for field in ('initial_Ns','loss_J','starts','friction_Ns','after_mps'):
                assert p[field]==ref[field]
            if mode=='split':
                direct = key[:6]+('direct',arm)
                # Each continuation also logs its unsolved query witnesses.
                assert [x for x in table[key]['points'] if x['at'] is not None]==[
                    x for x in table[direct]['points'] if x['at'] is not None]
                split.append(end_delta(table[key]['poses'][-1],table[direct]['poses'][-1]))
    assert len(ctrl)==72 and len(split)==40
    misses = [key[0] for key in ctrl if data[key]['published_m']>c.POSE]
    assert sorted(misses)==['gap']*4+['incoming']*4
    for arm, expected in zip(ARMS, [(104,64,48), (52,4,32), (0,0,0)]):
        group = [p for k,p in data.items() if k[0] in TARGETS and k[7]==arm]
        assert len(group)==140
        exceeds = sum(p['commit_m']>c.LIMIT for p in group)
        # A classification for reporting only. Count strict misses first.
        pub = [p['published_m']-c.POSE for p in group if p['published_m']>c.POSE]
        tiny = sum(x<=1e-11 for x in pub)
        assert (exceeds,len(pub)-tiny,tiny)==expected
        print(arm, 'of 140 histories | interval failures',exceeds,
              '| strict pose misses',len(pub),'including',tiny,'within 10 pm')
    rim = [p for k,p in data.items() if k[0] in TARGETS and k[7]=='rim']
    assert sum(p['starts'] for p in rim)==112
    assert sum(p['trials'] for p in rim)==180
    assert sum(p['after_mps']<0 for p in rim)==28
    assert max(p['upper_m'] for p in rim)<3.028e-8
    print('72 unchanged controls | strict pose misses',len(misses))
    print('single point | worst m/s',min(p['after_mps'] for p in rim),
          '| max movement m',max(p['moved_m'] for p in rim))
    for f in ('ab_m','ba_m','upper_m','published_m','published_plane_m',*c.METRICS[-5:]):
        print('max', f, max(p[f] for p in rim))
    differences = tuple(map(max,zip(*split)))
    assert differences[:2]==(0.,0.) and differences[2]<1e-15
    print('split max m, m/s, rad/s', differences)
    return data


if __name__=='__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--raw', type=Path)
    args = parser.parse_args()
    if args.raw:
        raw(args.raw)
    assert summary(audit(read()))==(ROOT/'summary.csv').read_text()
    print('636 histories and summary verified')
