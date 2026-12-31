"""Recompute the selected contact, motion and work tables from portable poses."""
import gzip
import hashlib
import json
import math
from pathlib import Path
import struct
import sys

from export import HERE, PAIR, REVS
from bed import R, SPIN, basis, direct, fixed, floor
from hull import Solid, add, bounds, cross, dot, hypot, mul, sub, vec
from reduce import encoded, feature, group

BODIES = ('27', '29')
ZERO = (0., 0., 0.)
OMEGA = (0., 0., -SPIN)
MU = 398600.435507e9
SPECIAL = {'4077','4078','4084','4133','4139','4282','4287','4293','4301',
           '4307','4366','4403','4404','4410','4484','4485'}


def check_markers(data):
    markers = data['markers']
    assert len(markers) == 181
    assert hashlib.sha256(encoded(markers)).hexdigest() == data['digests']['markers']
    for i, row in enumerate(markers):
        assert int(row['tick']) == i and row['reversals'] == '0' and row['limited'] == 'false'
        if i:
            assert row['start_s'] == markers[i-1]['end_s']


def magnitude(x):
    return hypot(*x)


def change(a, b, key='center'):
    return sub(vec(b[key]),vec(a[key]))


def kinetic(row):
    v = sub(vec(row['velocity']), cross(OMEGA, vec(row['center'])))
    w = sub(vec(row['spin']), OMEGA)
    z = tuple(dot(w, axis) for axis in basis(row))
    inertia = [vec(row[k]) for k in ('ix','iy','iz')]
    trans = .5*float(row['mass'])*dot(v,v)
    rot = .5*sum(t*dot(axis,z) for t,axis in zip(z,inertia))
    assert abs(trans-float(row['k'])) < .0001 and abs(rot-float(row['rot'])) < .0001
    return trans+rot


def work(a, b):
    # Same bodies, mass, epoch and Earth origin. Never difference across a vent.
    assert a['id']==b['id'] and a['time']==b['time'] and a['mass']==b['mass']
    p,q = vec(a['center']),vec(b['center'])
    r,s = magnitude(p),magnitude(q)
    d = sub(q,p)
    total = add(p,q)
    height = dot(d,total)/(s+r)
    potential = float(a['mass'])*(MU*height/(r*s)-.5*SPIN**2*dot(d[:2]+(0,),total))
    return (kinetic(b)-kinetic(a))+potential


def shell_ends(row):
    s = Solid(row,8)
    return [add(add(s.com,s.offset),mul(s.z,h)) for h in (-s.h,s.h)]


def snapshot(data, label):
    q,(a,i,b,j) = data['chosen'][label]
    return [data['pieces'][q,str(n),str(k)] for n,k in [(a,i),(b,j)]]


def depth(pair, sides=96):
    lo,hi,_ = bounds(*pair,sides)
    return (lo if lo>0 else None),hi


def controls(data, speed):
    prior = None
    for label, (q,ids) in data['chosen'].items():
        if label.isdecimal():
            continue
        pair = snapshot(data, label)
        lo,hi = depth(pair, 192)
        jump = ''
        if label.startswith('after') or label=='new-pair':
            assert prior and data['clock'][prior[0]]['time']==data['clock'][q]['time']
            jump = max(magnitude(sub(x,y)) for a,b in zip(prior[1],pair)
                       for x,y in zip(shell_ends(a),shell_ends(b)))
            assert jump < 2e-8
            assert any(j['seq']==prior[0] and j['damage']=='1' and
                       (j['id'],j['slot_a'],j['slot_b'])=={
                       'after-27':('12','2','3'), 'after-29':('13','1','2'),
                       'new-pair':('10','8','9')}[label] for j in data['joints'])
        if speed==500:
            assert hi<0
        elif label.startswith('seated'):
            assert 0 < hi < .00001
        elif label!='published':
            assert lo>.5
        prior = q,pair
        yield dict(speed=speed,label=label,seq=q,time=data['clock'][q]['time'],
                   features=' '.join(map(str,ids)),lower_m=lo,upper_m=hi,cap_jump_m=jump)


def indexed(data, kind):
    return group(r for r in data['audit'] if r['kind']==kind)


def energy(data):
    states = {(r['seq'],r['id']):r for r in data['audit'] if r['kind']=='pose'}
    velocity,split = [indexed(data,k) for k in ('velocity','split')]
    clock = data['clock']
    actual = group(data['rows'])
    for q, c in clock.items():
        if c['phase']!='direct':
            continue
        k = int(q)+1
        while clock[str(k)]['phase']=='carried':
            k+=1
        solve,wear,settled = map(str,(k,k+1,k+2))
        assert [clock[u]['phase'] for u in [solve,wear,settled]] == ['solve','wear','settled']
        rows = velocity[str(k-1)]
        if not rows:
            assert not any(feature(r)==PAIR for r in actual[solve])
            continue
        [pair] = [r for r in rows if r['mutual']=='true']
        [saved] = [r for r in actual[solve] if feature(r)==PAIR]
        assert all(pair[x]==saved[x] for x in ['push','loss','depth','normal','impulse'])
        walls = [r for r in rows if r['mutual']=='false']
        assert pair['a']=='27' and pair['b']=='29'
        split_rows = split[wear]
        pos = [r for r in split_rows if r['mutual']=='true']
        assert len(pos)==int(float(pair['depth'])>.00005 and float(pair['dt'])>0)
        if pos:
            assert math.isclose(float(pos[0]['rebound']),min(.1,float(pair['depth'])-.00005))
        shift, proposed = [],[]
        hit_work = split_work = error = 0.
        for id,side in zip(BODIES,('vel_a','vel_b')):
            a,b,corr = [states[key,id] for key in [q,wear,settled]]
            assert a['center']==b['center']
            hit_work += work(a,b)
            split_work += work(b,corr)
            impulse = ZERO
            for row in rows:
                if id in (row['a'],row['b']):
                    impulse = add(impulse,mul(vec(row['impulse']),1 if row['b']==id else -1))
            error = max(error, magnitude(sub(impulse, mul(change(a,b,'velocity'),float(a['mass'])))))
            wish = vec(pos[0][side]) if pos else ZERO
            actual_shift = change(b,corr)
            assert magnitude(sub(actual_shift, mul(wish,1/max(1,magnitude(wish)/.1)))) < 2e-9
            shift.append(magnitude(actual_shift))
            proposed.append(magnitude(wish))
        assert error < .00001, (q,error)
        assert abs(hit_work + sum(float(r['loss']) for r in rows)) < .00001
        yield dict(seq=q,tick=c['tick'],time=c['time'],elapsed=c['dt'],solver=solve,
                   iterations=pair['iterations'],sustained=pair['sustained'],
                   depth_m=pair['depth'],closing=pair['closing'],after=pair['after_close'],
                   normal_Ns=pair['push'],loss_J=pair['loss'],floor_rows=len(walls),
                   floor_Ns=sum(float(r['push']) for r in walls),floor_loss_J=sum(float(r['loss']) for r in walls),
                   work_J=hit_work,impulse_residual_Ns=error,
                   limits=len(split_rows)-len(pos),want27_m=proposed[0],want29_m=proposed[1],
                   shift27_m=shift[0],shift29_m=shift[1],split_J=split_work)


def moves(data):
    for q, rows in indexed(data,'step').items():
        steps = {}
        assert len(rows)%2==0
        for a,b in zip(rows[::2],rows[1::2]):
            assert a['stage']=='free' and b['stage']=='ground'
            key = a['id'],a['time']
            assert key not in steps
            steps[key] = (a,b)
        yield q, steps


def advances(data, contacts):
    clock = data['clock']
    casts = indexed(data,'cast')
    near = group(data['near'])
    steps = dict(moves(data))
    rows = group(data['rows'])
    for q,c in clock.items():
        if c['phase']!='accepted':
            continue
        k = int(q)
        start = str(k-1)
        stop = k+1
        while clock[str(stop)]['phase']!='cut':
            stop+=1
        after = str(stop)
        if k < 4075:
            continue
        pre = snapshot(data,q)
        post = snapshot(data,after)
        free, shifted = [],[]
        distance = dict.fromkeys(BODIES,0.)
        ground = 0.
        for id,end in zip(BODIES, pre):
            total = ZERO
            for (who,_),(a,b) in steps[q].items():
                if id!=who:
                    continue
                delta = change(a,b)
                total = add(total,delta)
                distance[id] += magnitude(delta)
                ground += work(a,b)
            a,b = steps[q][id,c['time']]
            assert magnitude(change(b,end))<1e-8
            free.append(a)
            shifted.append(dict(end,center=' '.join(map(str,sub(vec(end['center']),total)))))
        for original,final in zip(pre,post):
            assert original['shape']==final['shape'] and original['right']==final['right']
        lo,hi = depth(pre,256 if q in SPECIAL else 96)
        lower,upper = depth(post,256 if after in SPECIAL else 96)
        before = depth(free,128)[1]
        residual,unshifted = depth(shifted,128)
        for seq,upper_bound in [(q,hi),(after,upper)]:
            if near[seq]:
                assert abs(upper_bound+float(near[seq][0]['gap']))<3e-6, (seq,upper_bound,near[seq][0]['gap'])
            else:
                assert upper_bound<=1e-4
        direct = str(k+1)
        hit = contacts.get(direct)
        branch = dict(route='none',trial_s='',supported='',prior='',proj27='',proj29='',
                      align='',opening='',initial_m='',cast_m='',limit='')
        if casts[start]:
            [cast] = casts[start]
            assert cast['start']==clock[start]['time']
            assert float(cast['start'])+float(cast['hit']) == float(c['time'])
            assert float(cast['hit']) > 0 and cast['limit']=='inf' and cast['earliest']==cast['dt']
            [direct_hit] = [r for r in rows[direct] if feature(r)==PAIR]
            assert hit and direct_hit['normal']==cast['normal'] and direct_hit['depth']==cast['depth']
            if cast['route']!='ordinary':
                assert cast['dt']==cast['hit'] and float(cast['align'])>.95
                assert abs(float(cast['depth'])-hi) < 3e-6, (q,hi,cast['depth'])
                if cast['route']=='loaded':
                    assert float(cast['align'])>.995 and float(cast['finish'])>0
            branch.update(route=cast['route'],trial_s=cast['dt'],supported=cast['supported'],
                          prior=cast['prior'],proj27=cast['proj_a'],proj29=cast['proj_b'],
                          align=cast['align'],opening=cast['opening'],initial_m=cast['initial'],
                          cast_m=cast['depth'],limit=cast['limit'])
        else:
            assert not hit
        yield dict(tick=c['tick'],seq=q,start=clock[start]['time'],time=c['time'],elapsed=c['dt'],
                   **branch,last_free_upper_m=before,minus_shifts_lower_m=residual,
                   minus_shifts_upper_m=unshifted,
                   moved27_m=distance['27'],moved29_m=distance['29'],bed_J=ground,
                   lower_m=lo,upper_m=hi,post=after,post_lower_m=lower,post_upper_m=upper,
                   solve=hit['solver'] if hit else '',pair_Ns=hit['normal_Ns'] if hit else '')


def bowls(payload):
    data = bytes.fromhex(payload)
    assert data[:4]==b'TER\x07'
    i = 8
    out = []
    for _ in range(struct.unpack_from('<I',data,4)[0]):
        body,x,y,z,r,h,kind = struct.unpack_from('<B5dB',data,i)
        assert body==0 and kind in (1,2)
        i += 42
        if kind==1:
            out.append(((x,y,z),r,h))
        else:
            i+=24
    assert i==len(data)
    return out


def wall(s):
    assert not s.box
    for i in range(64):
        angle = math.tau*i/64
        direction = add(mul(s.x,math.cos(angle)),mul(s.y,math.sin(angle)))
        for j in range(9):
            t = j/8
            yield add(add(s.offset,mul(s.z,(2*t-1)*s.h)), mul(direction,(1-t)*s.r+t*s.s))


def projections(data):
    # Same epoch as Hull::solve_from, using the raw journal captured upstream
    # of for_contact. Do not substitute a later journal or the centre's level.
    steps = dict(moves(data))
    for r in data['floor']:
        q = r['seq']
        if r['id']!='27' or q not in ('4078','4133','4287','4301','4344','4397','4404','4552'):
            continue
        a,b = steps[q]['27',r['time']]
        assert r['high_energy']=='true' and r['points']=='1' and r['coast_set']=='false'
        assert r['coast_same']=='true' and r['before']==a['center'] and r['applied']==b['center']
        payload = data['journals'][r['journal']]
        bed = bowls(payload)
        assert len(bed)==int(r['revision'])
        t = float(r['time'])
        def gap(p, both=False):
            site = fixed(p,t)
            alt = magnitude(p)-R
            subgap = alt-floor(site,bed)
            if both:
                return subgap,alt-direct(site,bed,payload)
            return subgap
        p = vec(a['center'])
        assert abs(floor(fixed(p,t),bed)-float(r['floor'])) < 2e-7
        arm = vec(r['arm'])
        pole,pole_full = gap(add(p,arm),True)
        grid = list(wall(Solid(a,64)))
        low, sample = min((gap(add(p,d)),d) for d in grid)
        low_full = gap(add(p,sample),True)[1]
        if int(r['samples']):
            assert abs(low-float(r['min_floor'])) < 2e-6
        after = min(gap(add(vec(b['center']),d)) for d in grid)
        assert abs(magnitude(change(a,b,'velocity'))*float(a['mass'])-
                   magnitude(vec(r['impulse'])))<1e-5
        yield dict(seq=q,time=r['time'],separating=r['separating'],touch=r['touching'],
                   tangent_m=r['gap'],pole_bowls_m=pole,pole_full_m=pole_full,
                   wall_bowls_m=low,wall_same_site_full_m=low_full,wall_after_bowls_m=after,
                   shift_m=magnitude(change(a,b)),impulse_Ns=magnitude(vec(r['impulse'])),
                   work_J=work(a,b),journal=r['journal'])


def material(data):
    # Track both end centres as well as the centres of mass. These phase differences
    # at one epoch detect geometry replacement independent of the support query.
    for q,c in data['clock'].items():
        if q not in SPECIAL:
            continue
        for r in snapshot(data,q):
            p,m = shell_ends(r)
            [tank] = [t for t in data['tanks'] if t['seq']==q and t['id']==r['id']]
            assert r['damage']=='100' and tank['fuel_shift']=='0 0 0'
            assert (r['id']=='27') == (tank['rupture']=='None')
            yield dict(seq=q,phase=c['phase'],time=c['time'],id=r['id'],kg=tank['mass'],
                       fuel_kg=tank['fuel'],oxidizer_kg=tank['oxidizer'],com=r['com'],
                       position=r['center'],base=' '.join(map(str,p)),top=' '.join(map(str,m)))


def loading(data):
    steps = dict(moves(data))
    rows = indexed(data,'velocity')
    for q in ['4078','4133','4287','4301','4404']:
        initial, final = snapshot(data,str(int(q)-1)), snapshot(data,q)
        [hit] = [r for r in rows[str(int(q)+1)] if r['mutual']=='true']
        n = vec(hit['normal'])
        def plane(a,b):
            left,right = Solid(a,8),Solid(b,8)
            delta = sub(add(right.com,right.offset),add(left.com,left.offset))
            return left.project(n,True)[1]-right.project(n,True)[0]-dot(delta,n)
        def speed(state, local):
            arm = ZERO
            for axis,t in zip(basis(state),local):
                arm = add(arm,mul(axis,t))
            return dot(n, add(vec(state['velocity']),cross(vec(state['spin']),arm)))
        # Keep the two solver arms fixed in their own body frames. The
        # nearest material points may be different earlier in the interval.
        start_close = end_close = ground_delta = travel = moved = 0.
        for a,b,side,sign in zip(initial,final,['arm_a','arm_b'],[1,-1]):
            local = tuple(dot(vec(hit[side]),axis) for axis in basis(b))
            start_close += sign*speed(a,local)
            end_close += sign*speed(b,local)
            travel += sign*dot(n,change(a,b))
            for (id,_),(free,ground) in steps[q].items():
                if id==a['id']:
                    ground_delta += sign*(speed(ground,local)-speed(free,local))
                    moved += sign*dot(n,change(free,ground))
        assert abs(float(hit['closing'])-end_close) < 1e-7
        start,finish = plane(*initial),plane(*final)
        yield dict(seq=q,epoch=hit['time'],projected_start_m=start,
                   center_motion_m=travel-moved,ground_translation_m=moved,
                   rotation_m=finish-start-travel,projected_finish_m=finish,
                   arm_start_m_s=start_close,bed_delta_m_s=ground_delta,
                   other_delta_m_s=end_close-start_close-ground_delta,closing_m_s=end_close)


def recovery(data, advances):
    published = {int(row['tick']):q for q,row in data['clock'].items() if row['phase']=='publish'}
    for tick in range(53,61):
        items = [r for r in advances if int(r['tick'])==tick]
        peak = max(items,key=lambda r:r['upper_m'])
        post = max(items,key=lambda r:r['post_upper_m'])
        q = published[tick]
        assert data['markers'][tick]['end_s']==data['clock'][q]['time']
        row = dict(tick=tick,pre_seq=peak['seq'],peak_m=peak['upper_m'],
                   post_seq=post['post'],post_peak_m=post['post_upper_m'],
                   end_time=data['clock'][q]['time'],end_m=depth(snapshot(data,q))[1])
        for n in [1,2]:
            # First actual cut at or beyond the elapsed bound. No invented pose.
            goal = float(peak['time'])+n/60
            later = next(r for r in advances if float(r['time'])>=goal)
            row[f'target{n}_s'] = goal
            row[f'cut{n}_s'] = later['time']
            row[f'depth{n}_m'] = later['post_upper_m']
        yield row


def report(path):
    data = json.load(gzip.open(path/'poses.json.gz'))
    assert data['source']==REVS['after']
    controls_table = []
    for speed in (250,500):
        v = data[str(speed)]
        check_markers(v)
        v['pieces'] = {(r['seq'],r['id'],r['i']):r for r in v['shapes']}
        controls_table.extend(controls(v, speed))
    # Every listed 27/29 pose from ticks 52–62 is a single unchanged member.
    assert not any(int(r['seq'])>=4049 for r in v['joints'])
    for id,part,section in [('27','Part(30)','Whole'),('29','Part(28)','Fore')]:
        shapes = [r for r in v['shapes'] if r['id']==id and int(r['seq'])>=4049]
        assert {r['pose'] for r in shapes} == {shapes[0]['pose']}
        for row in shapes:
            assert (row['i'],row['slot'],row['part'],row['section'],row['damage']) == (
                '0','0',part,section,'100')
            assert magnitude(Solid(row,8).offset)<1e-12
        assert len({tuple(r['shape'].split()[-3:]) for r in shapes}) == 1
        tanks = [r for r in v['tanks'] if r['id']==id and int(r['seq'])>=4049]
        assert len(tanks)==len(shapes)
        for a,b in zip(tanks,tanks[1:]):
            assert float(a['mass']) >= float(b['mass'])
            assert magnitude(change(a,b,'com')) < 1e-12
            assert a['birth']==b['birth'] and a['fuel_shift']==b['fuel_shift']=='0 0 0'
    contacts = list(energy(v))
    counted = [r for r in contacts if float(r['normal_Ns'])>0 and float(r['closing'])>.25]
    assert len(counted)==len(v['starts'])
    for start, row in zip(v['starts'],counted):
        assert start['time']==row['time'] and start['closing']==row['closing']
    motion = list(advances(v, {r['seq']:r for r in contacts}))
    return dict(controls=controls_table,contacts=contacts,advances=motion,ground=list(projections(v)),
                endpoints=list(material(v)),loading=list(loading(v)),recovery=list(recovery(v,motion)))


if __name__ == '__main__':
    folder = Path(sys.argv[1])
    write = sys.argv[2:]==['--write']
    assert write or len(sys.argv)==2
    for name, rows in report(folder).items():
        file = folder/f'{name}.csv'
        raw = encoded(rows)
        if write:
            file.write_bytes(raw)
        assert file.read_bytes()==raw,file
        print(f'{name} {len(rows)}')
