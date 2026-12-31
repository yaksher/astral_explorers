"""Export selected witnesses and summaries from checked 1/4-worker captures."""
from collections import defaultdict
import csv
import gzip
import hashlib
from io import StringIO
import json
from pathlib import Path
import sys

from bed import history, journal
from hull import Solid, add, bounds, cross, dot, hypot, mul, sub, vec
from record import CRATER, REVS, sha


def records(root, name):
    path = root / f'{name}.csv'
    with (path.open() if path.exists() else gzip.open(str(path)+'.gz', 'rt')) as f:
        yield from csv.DictReader(f)


def encoded(rows):
    out = StringIO()
    writer = csv.DictWriter(out, fieldnames=list(rows[0]), lineterminator='\n')
    writer.writeheader()
    writer.writerows(rows)
    return out.getvalue().encode()


def group(rows):
    groups = defaultdict(list)
    for row in rows:
        groups[row['seq']].append(row)
    return groups


def feature(row):
    return tuple(int(row[k]) for k in ('a', 'i', 'b', 'j'))


def worst(rows):
    return min(rows, key=lambda r: float(r['gap']), default=None)


def maximum(row):
    return max(0., -float(row['gap'])) if row else 0.


def parity(arm, speed, path):
    pins = {name: h for h, name in (l.split('  ', 1) for l in
            (CRATER / 'SHA256SUMS').read_text().splitlines())}
    digests = {}
    for workers in [1, 4]:
        reference = CRATER / arm / f'saturn-{workers}/{speed}-markers.csv'
        assert sha(reference) == pins[str(reference.relative_to(CRATER))]
        folder = path / f'{speed}-{workers}'
        for name in ['markers', 'shapes', 'clock', 'tanks', 'near', 'starts', 'rows', 'floor', 'joints']:
            file = folder / f'{name}.csv'
            with (file.open('rb') if file.exists() else gzip.open(f'{file}.gz', 'rb')) as stream:
                digest = hashlib.file_digest(stream, 'sha256').hexdigest()
            assert digest == digests.setdefault(name, digest), (folder, name)
        assert sha(reference) == digests['markers']
    return digests


class Case:
    def __init__(self, arm, speed, base):
        self.key = dict(arm=arm, speed=speed)
        self.folder = base / f'{speed}-4'
        self.clock = {r['seq']: r for r in records(self.folder, 'clock')}
        self.near = group(records(self.folder, 'near'))
        self.floor = group(records(self.folder, 'floor'))
        self.rows = group(records(self.folder, 'rows'))
        self.timeline = defaultdict(list)
        self.at = defaultdict(list)
        self.chosen = {}
        t = 0.
        for seq, row in self.clock.items():
            assert row['common'] == 'true' and float(row['time']) >= t
            t = float(row['time'])
            self.at[row['time']].append(seq)
            if row['phase'] in ('cut', 'publish'):
                self.timeline[int(row['tick'])].append(seq)
        assert list(self.timeline) == list(range(181))
        markers = list(records(self.folder,'markers'))
        assert len(markers) == 181
        for k,row in enumerate(markers):
            assert row['reversals']=='0' and row['limited']=='false'
            assert row['end_s']==self.clock[self.timeline[k][-1]]['time']

    def peak(self, tick):
        return worst(r for seq in self.timeline[tick] for r in self.near[seq])

    def ticks(self):
        for tick, seqs in self.timeline.items():
            last = self.clock[seqs[-1]]
            assert last['phase'] == 'publish'
            hit = self.peak(tick)
            assert hit is None or float(hit['gap']) <= 0.000051
            yield dict(**self.key, tick=tick, end_s=last['time'], samples=len(seqs),
                       peak_s=self.clock[hit['seq']]['time'] if maximum(hit) else '',
                       pair=' '.join(map(str, feature(hit))) if maximum(hit) else '',
                       peak_m=maximum(hit), end_m=maximum(worst(self.near[seqs[-1]])))

    def select(self, label, seq, pair):
        row = self.clock[seq]
        assert row['detail'] == 'true' and label not in self.chosen
        self.chosen[label] = (seq, pair)

    def phase(self, seq, kind):
        found = [q for q in self.at[self.clock[seq]['time']] if self.clock[q]['phase'] == kind]
        return found[0]

    def previous(self, seq):
        return str(max(int(q) for q, r in self.clock.items() if int(q) < int(seq)
                       and r['phase'] in ('cut', 'publish', 'exterior', 'settled')
                       and float(r['time']) < float(self.clock[seq]['time'])))

    def opening(self):
        peak = self.peak(0)
        a, i, b, j = pair = feature(peak)
        assert (i, j) == (12, 0)
        for body in [0, 1]:
            self.select(f'seated-{body}', '1', (body, 54, body, 55))
        first = next(q for q in self.timeline[0]
                     if any(feature(r) == pair for r in self.near[q]))
        self.select('before-cut', str(int(first)-1), (a, 12, a, 13))
        self.select('new-pair', first, pair)
        self.select('opening-peak', peak['seq'], pair)

    def snapshot(self):
        requests = defaultdict(set)
        for seq, (a, i, b, j) in self.chosen.values():
            requests[seq].update({(str(a),str(i)), (str(b),str(j))})
        solids = {}
        ground = []
        if self.key['speed'] == 500:
            if self.key['arm'] == 'before':
                ground = [r for q, rows in self.floor.items() if self.clock[q]['phase']=='accepted'
                          for r in rows if r['id']=='11' and float(r['time'])<=.541690617701888]
            else:
                for k in (34,35):
                    seq = self.chosen[f'accepted-{k}'][0]
                    ground += [r for r in self.floor[seq] if r['id']=='11'
                               and r['time']==self.clock[seq]['time']]
        frames = {r['com'] for r in ground}
        material = {}
        for row in records(self.folder, 'shapes'):
            seq, key = row['seq'], (row['id'],row['i'])
            if seq in requests and key in requests[seq]:
                solids[seq, *key] = row
            if key == ('11','0') and row['com'] in frames and self.clock[seq]['phase']=='accepted':
                # A substep may precede the last dent of the accepted advance.
                # Match its material frame by local mass center, not final pose.
                old = material.setdefault(row['com'], row)
                assert old['pose'] == row['pose'] and old['shape'].split()[-3:] == row['shape'].split()[-3:]
        if ground:
            assert material.keys() == frames
            bowls, skids = journal(self.key['arm'])
            self.bed = dict(ground=ground, shapes=material, bowls=bowls, skids=skids)
        tanks = group(r for r in records(self.folder, 'tanks') if r['seq'] in requests)
        joints = group(r for r in records(self.folder, 'joints') if r['seq'] in requests)
        for label, (seq, pair) in self.chosen.items():
            a, i, b, j = map(str, pair)
            ids = {a, b}
            instant = self.at[self.clock[seq]['time']]
            def bodies(rows):
                return [r for r in rows if r['id'] in ids]
            yield dict(**self.key, label=label, clock=self.clock[seq],
                       solids=[solids[seq,a,i], solids[seq,b,j]],
                       support=next((r for r in self.near[seq] if feature(r) == pair), None),
                       members=bodies(tanks[seq]), joints=bodies(joints[seq]),
                       floor=bodies(r for q in instant if self.clock[q]['phase']=='accepted'
                                    for r in self.floor[q] if r['time'] == self.clock[q]['time']),
                       contacts=[dict(phase=self.clock[q]['phase'], **r)
                                 for q in instant for r in self.rows[q]
                                 if r['a'] in ids or r['b'] in ids])

    def choose(self):
        self.opening()
        if self.key['speed'] == 250:
            for k in range(31,36):
                p = self.peak(k)
                self.select(f'peak-{k}', p['seq'], feature(p))
            return
        if self.key['arm'] == 'before':
            # Follow original S-IC instance 15 of each launch stack. Keep
            # the parked stack first even as its debris ID changes order.
            for q, ids in [
                (13, (1,29,0,29)), (14, (5,16,3,16)),
                (25, (5,16,3,16)), (26, (9,12,7,12)),
                (569, (9,12,7,12)), (570, (11,0,7,12)),
                (896, (11,0,7,12)), (897, (11,0,12,3)),
                (1858, (11,0,12,3)), (1859, (11,0,12,3))]:
                self.select(f'lineage-{q}', str(q), ids)
            self.select('aft-born', '1859', (11,0,19,0))
            peak = self.peak(32)
            at = peak['seq']
            pair = feature(peak)
            assert pair == (11,0,12,3) and self.clock[at]['time'] == '0.541690617701888'
            self.select('previous', self.previous(at), pair)
            for phase in ('accepted', 'direct', 'wear', 'settled', 'cut'):
                self.select(phase, self.phase(at, phase), pair)
            for phase in ('direct', 'cut'):
                self.select('wing-'+phase, self.phase(at, phase), (12,1,25,0))
            self.select('aft', at, (11,0,19,0))
            self.select('aft-prior', self.previous(at), (11,0,19,0))
            self.select('aft-accepted', self.phase(at,'accepted'), (11,0,19,0))
            split = next(s for s in self.timeline[32] if self.clock[s]['bodies'] == '29')
            self.select('fore-attached', str(int(split)-1), pair)
            pair = (11,0,28,0)
            self.select('fore-detached', split, pair)
            for k in range(32,36):
                self.select(f'end-{k}', self.timeline[k][-1], pair)
            self.follow(32, pair)
            for k in (31,33,34):
                p = self.peak(k)
                self.select(f'peak-{k}', p['seq'], feature(p))
        else:
            for k in (31,32,34,35,56):
                p = self.peak(k)
                pair = feature(p)
                seq = p['seq']
                self.select(f'prior-{k}', self.previous(seq), pair)
                self.select(f'accepted-{k}', self.phase(seq, 'accepted'), pair)
                self.select(f'peak-{k}', seq, pair)
            for k in (35,56):
                pair = feature(self.peak(k))
                for j in range(k,k+3):
                    self.select(f'end-{j}', self.timeline[j][-1], pair)
                self.follow(k, pair)
            self.select('end-60', self.timeline[60][-1], feature(self.peak(56)))

    def follow(self, k, pair):
        event = float(self.clock[self.peak(k)['seq']]['time'])
        for j in (1,2):
            seq = next(q for seqs in self.timeline.values() for q in seqs
                       if float(self.clock[q]['time']) >= event+j/60)
            self.select(f'elapsed-{k}-{j}',seq,pair)


def projection(s):
    """Remove only the observed final contact translation at this instant."""
    for shape in s['solids']:
        hits = [r for r in s['floor'] if r['id']==shape['id'] and r['applied']!=r['before']]
        if not hits:
            yield shape
            continue
        [hit] = hits
        assert hit['applied'] == shape['center'] and hit['damaged'] == 'false'
        for name in ['com','right','nose']:
            assert hit[name] == shape[name]
        yield dict(shape,center=hit['before'])


def with_translations(samples):
    for s in samples:
        name = s['label']
        if name in ('accepted','aft-accepted','accepted-32','accepted-34','accepted-35'):
            yield dict(s,label=name.replace('accepted','free'), support=None, solids=list(projection(s)))
        yield s


def geometry(samples):
    for s in with_translations(samples):
        a,b = s['solids']
        lo, hi, n = bounds(a,b,256)
        c = s['clock']
        support = s['support']
        rigid = ''
        if support:
            va,vb = [add(vec(m['velocity']),cross(vec(m['spin']),vec(support[k])))
                     for m,k in zip((a,b), ('arm_a','arm_b'))]
            rigid = dot(sub(va,vb),vec(support['normal']))
        yield dict(arm=s['arm'],speed=s['speed'],label=s['label'],tick=c['tick'],s=c['time'],
                   a=a['id'],i=a['i'],b=b['id'],j=b['i'],
                   support_m=-float(support['gap']) if support else '',
                   inner_m=lo,plane_m=hi,nx=n[0],ny=n[1],nz=n[2],rigid_closing=rigid)


def material(s):
    a = Solid(s['solids'][0],8)
    b = Solid(s['solids'][1],8)
    ac = add(a.com,a.offset)
    bc = add(b.com,b.offset)
    def local(v):
        # First S-IC axis with orthogonal transverse directions, not world up.
        return tuple(dot(v,n) for n in (a.x,a.y,a.z))
    return dict(a_com=a.com, a_center=ac, a_base=sub(ac,mul(a.z,a.h)),
                a_top=add(ac,mul(a.z,a.h)), b_com=b.com, b_center=bc,
                b_base=sub(bc,mul(b.z,b.h)), b_top=add(bc,mul(b.z,b.h)),
                rel=local(sub(bc,ac)), axis=local(b.z))


def motions(samples):
    sets = [
        ('before',['previous','free','accepted','direct','wear','settled','cut']),
        ('before',['fore-attached','fore-detached']),
        ('before',['before-cut','new-pair']),
        ('after',['prior-32','free-32','accepted-32','peak-32']),
        ('after',['prior-34','free-34','accepted-34','peak-34']),
        ('after',['prior-35','free-35','accepted-35','peak-35'])]
    witness = {(s['arm'],s['label']):s for s in with_translations(samples) if s['speed']==500}
    for arm,labels in sets:
        old = None
        for label in labels:
            s = witness[arm,label]
            pose = material(s)
            change = {name: hypot(*sub(p,(old or pose)[name])) for name,p in pose.items()
                      if name not in ('rel','axis')}
            yield dict(arm=arm,label=label,s=s['clock']['time'],**change,
                       rel=' '.join(map(str,pose['rel'])),axis=' '.join(map(str,pose['axis'])))
            old = pose


def tables(bundle):
    samples = bundle['samples']
    geo = list(geometry(samples))
    index = {(r['arm'],r['speed'],r['label']):r for r in geo}
    assert len(index) == len(geo)
    stock = {k:r for (arm,v,k),r in index.items() if arm=='before' and v==500}
    dry = {k:r for (arm,v,k),r in index.items() if arm=='after' and v==500}
    assert stock['free']['plane_m'] < 1e-6
    assert stock['accepted']['inner_m'] > 4.521
    assert 4.421 < stock['cut']['inner_m'] <= stock['cut']['plane_m'] < 4.422
    assert abs(stock['cut']['support_m']-4.421738547) < 1e-9
    assert stock['wing-direct']['plane_m'] < .00006
    assert stock['end-32']['inner_m'] > 1.246 and stock['end-33']['plane_m'] < 0
    assert stock['end-34']['plane_m'] < -.3
    assert dry['free-32']['plane_m'] < -.08 and dry['peak-32']['inner_m'] > .447
    assert dry['free-35']['plane_m'] < .415 and dry['peak-35']['inner_m'] > 1.027
    assert dry['peak-56']['inner_m'] > 1.46 and dry['end-58']['inner_m'] > .848
    assert dry['accepted-35']['rigid_closing'] < -12.
    assert dry['accepted-34']['rigid_closing'] < -4.
    contact = {(s['arm'],s['label']):s for s in samples if s['speed']==500}
    a = contact['before','accepted']
    assert [feature(r) for r in a['contacts'] if r['phase']=='direct']==[(11,0,19,0)]
    assert not any(r['phase']=='carried' for r in a['contacts'])
    [row] = [r for r in a['contacts'] if r['phase']=='solve' and feature(r)==(11,0,12,3)]
    assert float(row['push'])>1.7e6 and 43.<float(row['closing'])<44.
    for label in ('previous','direct','wear','settled','cut'):
        b = contact['before',label]
        assert len(a['members'])==len(b['members'])==5
        for x,y in zip(a['members'],b['members']):
            assert all(x[k]==y[k] for k in x if k not in ('seq','center','com'))
            if label=='previous' and x['id']=='12':
                assert hypot(*sub(vec(x['com']),vec(y['com']))) < 8e-9
            else:
                assert x['com']==y['com']
    for k in (34,35):
        s = contact['after',f'accepted-{k}']
        assert not any(feature(r)==(11,0,29,0) for r in s['contacts'])
    for arm in REVS:
        for v in (500,250):
            assert index[arm,v,'seated-1']['plane_m'] < 5e-6
            assert index[arm,v,'before-cut']['inner_m'] > .499
            assert abs(index[arm,v,'before-cut']['plane_m']-index[arm,v,'new-pair']['plane_m']) < 1e-7
    rows = []
    for arm in REVS:
        for i,r in enumerate(history(arm,bundle['bed'][arm])):
            if r['tangent'] != '':
                rows.append(dict(arm=arm,index=i,**r))
    assert rows[1]['direct_rim'] > .008 and rows[2]['direct_rim'] < -.016
    assert rows[6]['direct_pole']>10.9 and rows[6]['direct_rim'] < -2
    assert rows[8]['direct_pole']>6 and rows[8]['lower']>1.5
    return {'geometry':geo,'motion':list(motions(samples)),'bed':rows}


def check(folder):
    saved = json.loads(gzip.decompress((folder/'witness.json.gz').read_bytes()))
    for name, rows in tables(saved).items():
        assert encoded(rows) == (folder/(name+'.csv')).read_bytes()
    print('Verified saved terrain, motion and independent hull witnesses.')


def export(before,after,out):
    out.mkdir()
    controls, ticks, samples, impulses, beds = [], [], [], [], {}
    for arm,base in [('before',before),('after',after)]:
        assert (base/'overlay.txt').read_text().splitlines()[0] == REVS[arm]+' '+arm
        binary = sha(base/'tests')
        assert binary == (base/'tests.sha256').read_text().split()[0]
        for speed in (500,250):
            files = parity(arm,speed,base)
            case = Case(arm,speed,base)
            case.choose()
            samples.extend(case.snapshot())
            if speed==500:
                beds[arm] = case.bed
                for q,rs in case.rows.items():
                    c = case.clock[q]
                    if c['phase']!='solve':
                        continue
                    for r in rs:
                        linked = arm=='before' and .537 < float(c['time']) <= .541690617701888 and '11' in (r['a'],r['b'])
                        pair = arm=='after' and .587 < float(c['time']) < .596 and feature(r)==(11,0,29,0)
                        if linked or pair:
                            impulses.append(dict(arm=arm,time=c['time'],**r))
            calls = list(case.ticks())
            ticks += calls
            hit = max(calls,key=lambda r:r['peak_m'])
            phases = sum(len(seqs) for seqs in case.timeline.values())
            assert len(calls)==181 and all(r['peak_m']<.000051 for r in calls[31:36] if speed==250)
            controls.append(dict(**case.key,source=REVS[arm],workers='1 4',samples=phases,
                                 peak_tick=hit['tick'],peak_m=hit['peak_m'],tests=binary,**files))
            print('verified',arm,speed,phases,flush=True)
    bundle = dict(samples=samples,bed=beds)
    payload = json.dumps(bundle,sort_keys=True,separators=(',',':')).encode()
    (out/'witness.json.gz').write_bytes(gzip.compress(payload,mtime=0))
    for name,rows in dict(controls=controls,ticks=ticks,impulses=impulses,**tables(bundle)).items():
        (out/(name+'.csv')).write_bytes(encoded(rows))


if __name__ == '__main__':
    if len(sys.argv)==2:
        check(Path(sys.argv[1]))
    else:
        export(*map(Path,sys.argv[1:]))
