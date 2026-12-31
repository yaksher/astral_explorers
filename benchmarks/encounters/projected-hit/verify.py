"""Reconstruct ground, pair and correction geometry from the selected four advances."""
import csv
import gzip
import hashlib
import io
import json
from math import dist, hypot
import struct
import subprocess
import sys

from trace import HERE, OUT, guard
from geometry import DEPTH, independent

BOUNDS = independent()
G = dict(BOUNDS.__globals__)
vec, add, sub, mul, dot, cross = [G[k] for k in ('vec','add','sub','mul','dot','cross')]
# Reuse the independent apron terrain evaluator, without the old data loader.
src = subprocess.check_output(['git','show',DEPTH+':benchmarks/encounters/impact-depth/bed.py'],cwd=guard.ROOT)
assert hashlib.sha256(src).hexdigest()=='f9447b0ea361dfc4f13e163583c6a4e80d1b8d3c9e38f1fa4dd7aa12dbdb5795'
s=src.decode()
G.update(struct=struct)
exec(s[s.index('R = 6371'):s.index('def journal(')]+s[s.index('def smooth('):s.index('def basis(')],G)

POSE='mass center velocity spin right nose com kinetic potential shape'
FIELDS={
    'state':'stage time digest journal pending bodies',
    'pose':'stage id onset push damage '+POSE,
    'cast':'tick start dt t depth normal arm_a arm_b curved',
    'predicted':'stage id elapsed center shape',
    'row':'stage a b feature_a feature_b elapsed depth normal arm_a arm_b closing push impulse loss rebound',
    'reached':'pushed projected kept along opening',
    'fresh':'stage gap normal arm_a arm_b',
    'clear':'stage',
    'bracket':'lo hi',
    'probe':'stage start time norm residual',
    'neighbor':'stage id index center offset radius shape',
    'edit':'phase time journal pending',
    'step':'stage id phase start time dt high full selected onset push pending '+POSE+' full_gap full_arm selected_gap selected_arm',
    'floor':'stage id time dt gap free proposed actual incoming outgoing tangent height touching damage continuous wall buildings impulse torque old_push old_onset push onset count',
    'point':'stage id time arm normal separating push friction vn',
}


def unpack(records):
    data=[]
    for seq,kind,*values in csv.reader(io.StringIO(records['trace'])):
        if kind=='history':
            kind=values.pop(2)
        data.append(dict(seq=seq,kind=kind,**dict(zip(FIELDS[kind].split(),values,strict=True))))
    return data


def many(seq,kind,stage=None,**kw):
    if stage: kw['stage']=stage
    return [r for r in DATA if r['seq']==str(seq) and r['kind']==kind
            and all(r[k]==v for k,v in kw.items())]


def one(*args,**kw):
    [r]=many(*args,**kw)
    return r


def pose_pair(seq,stage,kind='pose'):
    return [one(seq,kind,stage,id=i) for i in ('27','29')]


def step_pair(seq,stage,phase):
    pair=[many(seq,'step',stage,id=i,phase=phase)[-1] for i in ('27','29')]
    assert pair[0]['time']==pair[1]['time']==one(seq,'state',stage)['time']
    return pair


def length(a,b):
    return dist(vec(a),vec(b))


def depth(pair,sides=96):
    lo,hi,_=BOUNDS(*pair,sides)
    return (lo if lo>0 else '',hi)


def opening(pair,row):
    a,b=pair
    def tip(p,arm):
        return add(vec(p['velocity']),cross(vec(p['spin']),vec(arm)))
    return dot(sub(tip(b,row['arm_b']),tip(a,row['arm_a'])),vec(row['normal']))


def terrain(records):
    for name,raw in records['beds'].items():
        payload=bytes.fromhex(raw)
        assert payload[:4]==b'TER\x07'
        n=struct.unpack_from('<I',payload,4)[0]
        assert n==int(name.split('-')[0])
        yield dict(journal=name,edits=n,sha256=hashlib.sha256(payload).hexdigest())
    for r in DATA:
        if r['kind'] in ('state','edit'):
            assert r['journal'] in records['beds']
        if r['kind']!='step': continue
        assert r['high']=='true' and r['full']==one(r['seq'],'state','start')['journal']
        # Filter troughs from the unmodified journal. Retain every impact
        # in its original order and compare with the actual selected view.
        full=bytes.fromhex(records['beds'][r['full']])
        selected=bytes.fromhex(records['beds'][r['selected']])
        bowls=[]
        offset=8
        while offset<len(full):
            row=struct.unpack_from('<B5dB',full,offset)
            assert row[0]==0 and row[6] in (1,2)
            offset+=42
            if row[6]==2:
                offset+=24
            else:
                bowls.append((row[1:4],row[4],row[5]))
        assert offset==len(full)
        assert selected==full[:4]+struct.pack('<I',len(bowls))+b''.join(
            struct.pack('<B5dB',0,*p,rad,h,1) for p,rad,h in bowls)
        for k in ('selected','full'):
            p=add(vec(r['center']),vec(r[k+'_arm']))
            site=G['fixed'](p,float(r['time']))
            gap=hypot(*p)-G['R']-G['direct'](site,bowls,records['beds'][r[k]])
            assert abs(gap-float(r[k+'_gap']))<2e-6, (r,gap)
        assert abs(potential(r)-float(r['potential']))<.02  # Two ulps of radial rounding on a 534 t tank.


def potential(r):
    x=vec(r['center'])
    spin=cross((0.,0.,-G['SPIN']),x)
    R=G['R']
    return float(r['mass'])*((hypot(*x)-R)*(398600.435507e9/R)/hypot(*x)-.5*dot(spin,spin))


def energy(before,after):
    return {k:sum(float(b[k])-float(a[k]) for a,b in zip(before,after,strict=True))
            for k in ('kinetic','potential')}


def compare_sources():
    vendor='a3dbd2096aa7c1c2e0fddb8b438d8f68ce0db683:benchmarks/encounters/cut-depth/results/'
    archived=subprocess.check_output(['git','show',vendor+'advances.csv'],cwd=guard.ROOT)
    [stock]=[r for r in csv.DictReader(archived.decode().splitlines()) if r['seq']=='4078']
    control=ground(2,'short')
    assert stock['start']==one(2,'cast')['start'] and stock['time']==control['time_s']
    assert float(stock['moved27_m'])==control['shift_m']
    assert float(stock['pair_Ns'])==float(one(2,'row','solved',a='27')['push'])
    assert abs(float(stock['upper_m'])-control['upper_m'])<1e-8
    # Match every saved focal solid before and after the intervening solves.
    with gzip.open(guard.HERE/'results/poses.json.gz') as f:
        old=json.load(f)['58']
    for r in old['shapes']:
        if r['tick']!='58' or r['seq'] not in ('19','20','21'): continue
        phase='accepted' if r['phase']=='motion' else r['phase']
        pose=one(r['seq'],'pose',phase,id=r['id'])
        assert pose['shape']==r['shape'] and pose['center']==r['center']
        assert r['time']==one(r['seq'],'state',phase)['time']
    for seq in (19,20,21):
        c=one(seq,'cast')
        [path]=[r for r in old['paths'] if r['seq']==str(seq) and r['tick']=='58']
        assert c['start']==path['start'] and c['dt']==path['dt'] and c['t']==path['time']
        assert c['depth']==path['depth']
    for seq in (2,19,20,21):
        start=one(seq,'state','start')['journal']
        assert all(r['journal']==start for r in many(seq,'state'))
        assert start.startswith('348-' if seq==2 else '389-')
    edits=many(0,'edit')
    assert [int(r['journal'].split('-')[0]) for r in edits]==[338,348,348,352,352,353,389,401]
    assert edits[1]['journal']==one(2,'state','start')['journal']
    assert edits[-2]['journal']==one(20,'state','start')['journal']


def ground(seq,stage):
    a=step_pair(seq,stage,'free')
    b=step_pair(seq,stage,'ground')
    for old,new,end in zip(a,b,pose_pair(seq,stage)):
        assert old['shape']==new['shape']
        assert all(new[k]==end[k] for k in POSE.split()),(seq,stage,old['id'])
    assert a[1]['center']==b[1]['center']
    [x,y]=a
    h=one(seq,'floor',stage,id='27')
    point=one(seq,'point',stage,id='27')
    assert x['center']==h['free'] and b[0]['center']==h['actual']
    assert h['count']=='1' and h['wall']=='false' and h['buildings']=='0'
    push=float(point['push'])
    assert (point['separating']=='true')==(float(point['vn'])>1e-7)
    touching=h['touching']=='true'
    assert touching==(push!=0 or point['separating']=='false')
    assert h['actual']==h['proposed' if touching else 'free']
    assert h['push']==(h['time'] if touching else h['old_push'])
    if seq==20:
        assert h['onset']==(h['time'] if touching else '-inf')
    # Check the measured resultant and displacement separately.
    impulse=vec(h['impulse'])
    change=mul(sub(vec(h['outgoing']),vec(h['incoming'])),float(x['mass']))
    assert dist(impulse,change)<1e-6
    assert dist(add(mul(vec(point['normal']),push),vec(point['friction'])),impulse)<1e-6
    change=energy(a,b)
    proposed=length(h['free'],h['proposed'])
    actual=length(h['free'],h['actual'])
    assert abs(proposed+float(h['gap']))<2e-8
    _,clear=depth(a)
    lower,upper=depth(b,192 if seq==2 else 96)
    if not (seq==2 and stage=='proposal'): assert clear<0,(seq,stage,clear)
    if seq in (19,20):
        assert clear<-.04 and ((upper<0 and actual==0) or (lower>1 and actual>1))
    return dict(seq=seq,stage=stage,dt_s=h['dt'],time_s=h['time'],free_upper_m=clear,
                point_opening_mps=point['vn'],separating=point['separating'],
                normal_Ns=push,net_Ns=hypot(*impulse),proposal_m=proposed,shift_m=actual,
                lower_m=lower,upper_m=upper,old_push=h['old_push'],new_push=h['push'],onset=h['onset'],
                full_before_m=x['full_gap'],selected_before_m=x['selected_gap'],
                full_after_m=b[0]['full_gap'],selected_after_m=b[0]['selected_gap'],
                delta_K_J=change['kinetic'],delta_U_J=change['potential'])


def probes():
    for seq in (2,19,20):
        rows=many(seq,'probe')
        assert len(rows)==(12 if seq==20 else 2)
        start=one(seq,'state','start')
        for r in rows:
            assert r['start']==start['time']
            yield ground(seq,r['stage'])
        for stage in ('short','accepted'):
            a,b=[one(seq,'state',p) for p in ('p2',stage)]
            assert a['digest']==b['digest'] and a['time']==b['time']
        for kind in ('step','floor','point','pose','neighbor'):
            def without_stage(stage):
                return [{k:v for k,v in r.items() if k!='stage'} for r in many(seq,kind,stage)]
            assert without_stage('short')==without_stage('p2')
        yield ground(seq,'proposal')
    band=one(20,'bracket')
    assert band['lo']==one(20,'probe','p11')['time'] and band['hi']==one(20,'probe','p12')['time']
    assert 0<float(band['hi'])-float(band['lo'])<3.4e-9
    assert one(20,'point','p11',id='27')['separating']=='true'
    assert one(20,'point','p12',id='27')['separating']=='false'


def paths():
    # Pair::at puts A at the origin. Preserve this frame for position errors.
    for seq in (2,19,20):
        h=one(seq,'cast')
        assert h['curved']=='true' and h['depth']=='0'
        for phase,stage in [('start','start'),('half','p1'),('hit','short'),('end','proposal')]:
            est=pose_pair(seq,phase,'predicted')
            obs=pose_pair(seq,stage)
            free=obs if phase=='start' else step_pair(seq,stage,'free')
            def delta(pair): return sub(vec(pair[1]['center']),vec(pair[0]['center']))
            def axis(p): return vec(p['shape'].split(' ',1)[1])[3:6]
            low,high=depth(obs,192 if seq==2 else 96)
            _,predict=depth(est)
            if phase=='start': assert high<-.04
            if phase=='hit': assert abs(predict)<1e-6
            if phase in ('start','end'): assert dist(delta(est),delta(obs))<1e-7
            yield dict(seq=seq,phase=phase,elapsed_s=est[0]['elapsed'],pred_upper_m=predict,
                       free_upper_m=depth(free)[1],actual_lower_m=low,actual_upper_m=high,
                       free_error_m=dist(delta(est),delta(free)),actual_error_m=dist(delta(est),delta(obs)),
                       axis27_error=dist(axis(est[0]),axis(obs[0])),axis29_error=dist(axis(est[1]),axis(obs[1])))


def rows():
    for seq in (2,19,20,21):
        h=one(seq,'cast')
        a=pose_pair(seq,'accepted')
        reached=many(seq,'reached')
        if seq!=21:
            [check]=reached
            assert (check['kept']=='true')==(float(check['along'])>=-1e-6)==(seq!=19)
            assert check['projected']=='true'
            old=one(seq,'row','proposed')
            assert old['depth']=='0' and h['normal']==old['normal']
            assert abs(opening(a,old)-float(check['opening']))<1e-7
        else:
            assert not reached
        b=pose_pair(seq,'separate') if seq!=19 else pose_pair(seq,'cut')
        direct=many(seq,'row','solved',a='27',b='29')
        fresh=many(seq,'fresh','accepted')
        if seq==19:
            assert not direct and not fresh and not many(seq,'row','retained')
            assert one(seq,'state','cut')['digest']==one(20,'state','start')['digest']
        else:
            [solved]=direct
            [q]=fresh
            retained=one(seq,'row','retained')
            assert retained['depth']==solved['depth']==h['depth']
            assert abs(opening(a,solved)+float(solved['closing']))<1e-6
            assert -float(q['gap'])>0
            if seq==20:
                assert solved['push']==solved['loss']=='0' and opening(a,q)>0
                assert solved['normal']==retained['normal']==old['normal']
                assert retained['arm_a']==old['arm_a']!=solved['arm_a']
                assert -float(q['gap'])>1 and -float(solved['closing'])>12
                assert one(seq,'state','cut')['digest']==one(21,'state','start')['digest']
                assert a[0]['center']==b[0]['center'] and a[1]['center']==b[1]['center']
            if seq==21:
                assert abs(float(solved['depth'])+float(q['gap']))<1e-8
                assert float(solved['depth'])>1 and solved['push']=='0'
        assert bool(many(seq,'row','correction'))==(seq==21)
        dk=energy(a,b)
        yield dict(seq=seq,projected=reached and check['projected'] or '',
                   pushed=reached and check['pushed'] or '',kept=reached and check['kept'] or '',
                   along_m=reached and check['along'] or '',old_m=h['depth'],
                   measured_m=-float(q['gap']) if fresh else '',
                   old_open_mps=check['opening'] if reached else '',
                   solved_open_mps=-float(solved['closing']) if direct else '',
                   fresh_open_mps=opening(a,q) if fresh else '',
                   normal_Ns=solved['push'] if direct else '',loss_J=solved['loss'] if direct else '',
                   correction27_m=length(a[0]['center'],b[0]['center']),
                   correction29_m=length(a[1]['center'],b[1]['center']),
                   cut_upper_m=depth(pose_pair(seq,'cut'))[1],
                   delta_K_J=dk['kinetic'],delta_U_J=dk['potential'])


def radius(s):
    kind,values=s['shape'].split(' ',1)
    vals=vec(values)
    if kind=='taper':
        return hypot(vals[6],max(vals[7:]))
    assert kind=='box'
    return hypot(*vals[12:])


def crossing():
    # Only the translation from the free to the projected centre at a
    # fixed orientation. Other solids stay at the accepted epoch's poses.
    for seq in (2,19,20):
        for stage in ('p1','short'):
            x,y=step_pair(seq,stage,'free')
            z,w=step_pair(seq,stage,'ground')
            assert x['shape']==z['shape'] and y['shape']==w['shape'] and y['center']==w['center']
            h=length(x['center'],z['center'])
            probes=many(seq,'neighbor',stage)
            closest=float('inf')
            ids=set()
            sat=0
            for n in probes:
                ids.add(int(n['id']))
                # A single separating plane with margin above h is
                # sufficient for every point on this translation.
                center=add(vec(n['center']),vec(n['offset']))
                margin=dist(vec(x['center']),center)-radius(n)-radius(x)-hypot(*vec(x['shape'][6:])[:3])
                if margin<h+1e-6:
                    sat+=1
                    margin=-depth([x,n],32)[1]
                assert margin>h+1e-6,(seq,stage,n['id'],n['index'])
                closest=min(closest,margin-h)
            first=-depth([x,y])[1]
            assert ids==set(range(31))-{27,29} and len(probes)==120
            last=depth([z,w],192 if seq==2 else 96)
            assert first>0
            # A plane certifies no crossing up to first. The final
            # inscribed depth certifies overlap from h-lower onward.
            if last[0]:
                assert 0<first<h-last[0]<h
            else:
                assert last[1]<0 and first>h
            yield dict(seq=seq,stage=stage,translation_m=h,other_ids=len(ids),other_solids=len(probes),
                       plane_tests=sat,other_clearance_m=closest,first_possible_m=first,
                       inside_after_m=h-last[0] if last[0] else '',crossed='29' if last[0] else '')


def tables(records):
    global DATA
    DATA=unpack(records)
    compare_sources()
    output={}
    for table,values in [('journals',terrain(records)),('ground',probes()),('paths',paths()),
                         ('rows',rows()),('shift',crossing())]:
        values=list(values)
        text=io.StringIO()
        w=csv.DictWriter(text,list(values[0]),lineterminator='\n')
        w.writeheader()
        w.writerows(values)
        output[table]=text.getvalue()
    return output


if __name__=='__main__':
    assert __debug__
    folder=HERE/'results'
    if len(sys.argv)>1:
        folder=(OUT/sys.argv[1]).resolve()
        assert folder.parent==OUT
    with gzip.open(folder/'records.json.gz') as f:
        data=json.load(f)
    for name,text in tables(data).items():
        dest=folder/f'{name}.csv'
        if len(sys.argv)>1:
            with dest.open('x') as f:
                f.write(text)
        else:
            assert text==dest.read_text(),name
        print('checked',name)
