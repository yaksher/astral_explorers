"""Reconstruct the fitted cylinders and audit the native seam law."""
import gzip
import json
from pathlib import Path
import sys

from attachment import (HERE, REVS, Solid, add, axial, bounds, cross, dot, group, hypot,
                        mul, owners, shapes, sub, transfer, vec)
from reduce import encoded


def at_shape(p,a):
    [s] = [r for r in p if r['instance']==a]
    return s


def pair(data,q):
    p=data['shapes'][q]
    return [at_shape(p,'15'),next(r for r in p if r['instance']=='16')]


def bound(p,n=96):
    lo,hi,_=bounds(*p,n)
    return lo if lo>0 else None,hi


def norm(v):
    return hypot(*v)


def rotate(w,p):
    # Quaternion [w/2,1] normalized, as in frame::PartPose.
    r=mul(w,.5)
    return add(p,mul(cross(r,add(cross(r,p),p)),2/(1+dot(r,r))))


def chord(row):
    """Evaluate the accepted Step::commit polynomial in its original body frame."""
    a,b=[Solid(s,8) for s in shapes(row)]
    first=sub(a.offset,vec(row['t_x'])[:3])
    second=add(first,sub(vec(row['ra']),vec(row['rb'])))
    local=[]
    speed=0.
    for id,solid,origin in [('t',a,first),('e',b,second)]:
        x,v,g=[vec(row[f'{id}_{k}']) for k in 'xva']
        w=mul(x[3:],-1)
        r=rotate(w,sub(sub(solid.offset,origin),x[:3]))
        axis=rotate(w,solid.z)
        local.append((origin,x,v,g,r,axis,solid))
        reach=norm(r)+hypot(solid.h,solid.s)
        v1=[u+float(row['h'])*z for u,z in zip(v,g)]
        speed+=max(norm(o[:3])+reach*norm(o[3:]) for o in [v,v1])
    def moving(t):
        out=[]
        for origin,x,v,g,r,axis,s in local:
            d=[u+t*(v0+.5*t*a0) for u,v0,a0 in zip(x,v,g)]
            center=add(add(origin,d[:3]),rotate(d[3:],r))
            values=(*center,*rotate(d[3:],axis),s.h,s.r,s.s)
            out.append(dict(center='0 0 0',shape='taper '+' '.join(map(str,values))))
        return out
    return moving,speed


def verify_chord(start,end):
    moving,speed=chord(start)
    h=float(start['h'])
    for a,b in zip(moving(h),shapes(end)):
        u,v=[Solid(r,8) for r in (a,b)]
        assert norm(sub(u.offset,v.offset))<1e-9 and norm(sub(u.z,v.z))<1e-10
    for member in ['t','e']:
        x,v,g=[vec(start[f'{member}_{k}']) for k in 'xva']
        x1,v1=[vec(end[f'{member}_{k}']) for k in 'xv']
        assert all(abs(X-(u+h*(v0+.5*h*a)))<1e-12 and abs(V-(v0+h*a))<1e-10
                   for u,v0,a,X,V in zip(x,v,g,x1,v1))
    return moving,speed


def crossing(moving,speed,h,limit=.300):
    # At each midpoint choose the tank end plane as a fixed world direction
    # for this subinterval. The two shape speeds bound projection change.
    def search(a,b):
        mid=(a+b)/2
        if sum(axial(moving(mid)))+speed*(b-a)/2 < limit-1e-10:
            return None
        if b-a<5e-8:
            return a
        t=search(a,mid)
        return t if t is not None else search(mid,b)
    lower=search(0.,h)
    if lower is None:
        return None
    for us in (1,2,4,8):
        upper=lower+us*1e-6
        if upper>h:
            break
        penetration,_=bound(moving(upper),256)
        if penetration and penetration>limit:
            return lower,upper,penetration
    raise AssertionError('first crossing unresolved')


def check_socket(r):
    assert r['reversed']=='false' and r['continuous']=='true'
    assert (r['t'],r['e'])==(r['a'],r['b'])==(r['parent'],r['child'])
    assert r['nseated']=='0' and r['reseated']==r['coupled']=='false'
    assert (r['refine']=='true')==(float(r['initial'])>0)
    xa,xb=vec(r['t_x']),vec(r['e_x'])
    a=add(xa[:3],cross(xa[3:],vec(r['ra'])))
    b=add(xb[:3],cross(xb[3:],vec(r['rb'])))
    d=sub(b,a)
    turn=sub(xb[3:],xa[3:])
    n=vec(r['normal'])
    assert n==(0,-1,0) and r['orientation']=='1'
    axial=dot(n,d)
    lever,fracture,crush=[float(r[k]) for k in ('lever','fracture','sleeve')]
    assert abs(lever-5.029200077)<1e-9
    assert abs(fracture-.100584002)<1e-9 and abs(crush-.301752005)<1e-9
    assert norm(sub(d,vec(r['travel'])))<1e-12
    assert norm(sub(turn,vec(r['travel'])[3:]))<1e-12
    mixed=hypot(norm(sub(d,mul(n,.5*axial))),lever*norm(turn))
    assert abs(axial+float(r['closing']))<1e-12
    assert abs(mixed-float(r['metric']))<1e-12
    assert (axial>=fracture or mixed>=fracture+crush)==(r['opened']=='true')
    assert -axial<2*(fracture+crush)+fracture
    return mixed


def native(data,speed,refined,thresholds):
    crossed=False
    for q,events in group(data['audit']).items():
        grids={k:[r for r in events if r.get('grid')==k] for k in ['0','1','2','4']}
        a,b,c,d=grids['0']
        assert [r['phase'] for r in grids['0']]==['start','commit','material','fit']
        assert all(dict(r,grid='1')==s for r,s in zip(grids['0'],grids['1'],strict=True))
        assert b['travel']==c['travel'] and b['engine']==c['engine'] and b['tank']==c['tank']
        for r in grids['0']:
            check_socket(r)
        assert b['rest']==a['rest'] and b['damage']==a['damage']
        assert b['opened']==c['opened'] and a['opened']=='false'
        assert abs(sum(axial(shapes(b)))-sum(axial(shapes(d))))<2e-9
        assert float(b['work'])<=float(a['initial'])+1e-6
        assert float(d['remaining'])>=0
        moving,rate=verify_chord(a,b)
        if not crossed:
            bracket=crossing(moving,rate,float(a['h']))
            if bracket:
                x,y,depth=bracket
                thresholds.append(dict(speed=speed,seq=q,from_s=float(a['start'])+x,
                                       confirmed_s=float(a['start'])+y,lower_m=depth,
                                       speed_bound=rate,native_break_s=data['clock'][str(transfer(speed))]['time']))
                crossed=True
        free,bed=[r for r in events if r['type']=='pose']
        assert free['phase']=='free' and bed['phase']=='bed'
        assert free['tank']==bed['tank'] and free['engine']==bed['engine']
        assert free['time']==data['clock'][q]['time']==bed['time']
        assert abs(float(a['start'])+float(a['h'])-float(free['time']))<1e-12
        assert abs(sum(axial(shapes(d)))-sum(axial(shapes(free))))<1e-10
        assert abs(sum(axial(pair(data,q)))-sum(axial(shapes(free))))<1e-10
        lo,hi=bound(shapes(b),192)
        center,tilt=axial(shapes(b))
        assert abs(hi-center-tilt)<1e-6
        for k in ['1','2','4']:
            grid=grids[k]
            assert grid[-1]['phase']=='fit' and grid[0]['phase']=='start'
            first,last=grid[0],grid[-1]
            for key in ('t','e','id','t_x','e_x','t_v','e_v','travel','rest','initial','damage',
                        'remaining','tank','engine','t_force','e_force','t_torque','e_torque'):
                assert first[key]==a[key], (speed,q,k,key)
            lo2,hi2=bound(shapes(last),96)
            refined.append(dict(speed=speed,seq=q,grid=k,active_steps=sum(r['phase']=='commit' for r in grid),
                                requested_s=a['dt'],elapsed_s=last['elapsed'],joint=last['id'],
                                failures=last['failed'],opened=last['opened'],metric_m=last['metric'],
                                start_m=sum(axial(shapes(first))),lower_m=lo2,upper_m=hi2,
                                initial_J=last['initial'],remaining_J=last['remaining'],
                                work_J=sum(float(r['work']) for r in grid if r['phase']=='commit')))
        f=[r for r in data['floor'] if r['seq']==q and r['id']==a['owner']]
        assert len(f)<=1
        shift=norm(sub(vec(bed['center']),vec(free['center'])))
        dv=mul(sub(vec(bed['velocity']),vec(free['velocity'])),float(free['kg']))
        impulse=vec(f[0]['impulse']) if f else (0.,0.,0.)
        assert norm(sub(impulse,dv))<1e-4, (q,impulse,dv)
        yield dict(speed=speed,seq=q,owner=a['owner'],start=a['start'],end=bed['time'],dt=a['h'],
                   slots=a['t']+' '+a['e'],joint=a['id'],failed=c['failed'],refine=a['refine'],
                   depth0_m=sum(axial(shapes(a))),center_m=center,tilt_m=tilt,lower_m=lo,upper_m=hi,
                   close_m=c['closing'],metric_m=c['metric'],opened=c['opened'],
                   rest_change_m=norm(sub(vec(c['rest']),vec(a['rest']))),
                   rest_change_rad=norm(sub(vec(c['rest'])[3:],vec(a['rest'])[3:])),
                   damage0=a['damage'],damage=c['damage'],dissipated_J=float(c['dissipated'])-float(a['dissipated']),
                   kg=a['kg'],tank_kg=a['t_kg'],engine_kg=a['e_kg'],pulse_J=a['initial'],
                   work_J=b['work'],remaining_J=c['remaining'],bed_shift_m=shift,bed_Ns=norm(impulse),
                   engine0=free['engine_damage'],engine1=bed['engine_damage'])
    assert crossed


def movement(old,new):
    """Largest displacement of either end centre of any of the seven solids."""
    result=0.
    for l,r in zip(old,new,strict=True):
        a,b=[Solid(s,8) for s in (l,r)]
        assert l['instance']==r['instance']
        assert (a.h,a.r,a.s)==(b.h,b.r,b.s)
        dc=add(sub(b.com,a.com),sub(b.offset,a.offset))
        result=max(result,*(norm(add(dc,mul(sub(b.z,a.z),e*a.h))) for e in [-1,1]))
    return result


def release(data,speed):
    k=transfer(speed)
    q,r,z=map(str,(k,k+1,k+5))
    before,after,solved=[data['shapes'][s] for s in (q,r,z)]
    shift=movement(before,after)
    solve_shift=movement(after,solved)
    assert max(shift,solve_shift)<2e-9
    assert all(i['pose']==j['pose'] for i,j in zip(before,after))
    a,b=pair(data,q)
    t,e=pair(data,r)
    assert a['id']==b['id'] and t['id']!=e['id']
    assert [a['i'],b['i'],t['i'],e['i']]==['12','13','12','0']
    def joint(seq):
        return [j for j in data['joints'] if j['seq']==seq and j['id']==a['id']
                and j['slot_a']==a['slot'] and j['slot_b']==b['slot']]
    # Child slot 9 is reused by another member after the engine departs.
    assert [j['damage'] for j in joint(q)]==['1']
    assert e['slot']=='0' and not any(j['seq']==r and j['id']==e['id'] for j in data['joints'])
    def member(s,row):
        [value]=[j for j in data['tanks'] if j['seq']==s and j['id']==row['id']
                 and j['slot']==row['slot']]
        return value
    tank=member(q,a)
    assert tank['rupture']==member(r,t)['rupture']=='None'
    rupture=member(z,pair(data,z)[0])['rupture']
    assert rupture.startswith('Some(Sudden') if speed==500 else rupture=='None'
    for key in ('fuel','oxidizer','fuel_shift'):
        assert tank[key]==member(r,t)[key]==member(z,pair(data,z)[0])[key]
    m,mt,me=[float(j['mass']) for j in (tank,member(r,t),member(r,e))]
    assert abs(m-mt-me)<1e-8
    def momentum(p,kg):
        return mul(vec(p['velocity']),kg)
    residual=norm(sub(momentum(a,m),add(momentum(t,mt),momentum(e,me))))
    assert residual<1e-5
    rows=[j for j in data['rows'] if j['seq']==str(k+3)]
    [contact]=[j for j in rows if j['a']==t['id'] and j['b']==e['id']]
    assert data['clock'][str(k+3)]['dt']=='0'
    assert data['clock'][q]['time']==data['clock'][z]['time']
    assert data['near'][0]['seq']==r and float(contact['depth'])==-float(data['near'][0]['gap'])
    assert abs(float(contact['depth'])-sum(axial((t,e))))<1e-9
    errors=[]
    for p,o,mass in zip((t,e),pair(data,z),(mt,me)):
        diff=mul(sub(vec(o['velocity']),vec(p['velocity'])),mass)
        for j in rows:
            if p['id'] in (j['a'],j['b']):
                diff=add(diff,mul(vec(j['impulse']),1 if p['id']==j['a'] else -1))
        errors.append(norm(diff))
    assert max(errors)<1e-5
    bells=max(bound((a,j),48)[1] for j in before[2:])
    assert bells<0
    return dict(speed=speed,uncut=q,cut=r,solve=contact['seq'],time=data['clock'][r]['time'],
                tank=t['id'],engine=e['id'],transfer_m=shift,solve_m=solve_shift,bells_upper_m=bells,
                parent_kg=m,retained_kg=mt,detached_kg=me,fuel_kg=tank['fuel'],oxidizer_kg=tank['oxidizer'],
                transfer_error_Ns=residual,depth_m=contact['depth'],closing_m_s=contact['closing'],
                normal_Ns=contact['push'],impulse_Ns=contact['impulse'],loss_J=contact['loss'],
                other_Ns=' '.join(j['impulse'] for j in rows if j!=contact and float(j['push'])),
                solve_error_Ns=max(errors),tank_damage=pair(data,z)[0]['damage'],rupture=rupture)


def timeline(data,speed):
    k=transfer(speed)
    initial=data['shapes']['1']
    prior=sum(axial(pair(data,'1')))
    assert abs(prior-4.73856926e-6)<1e-12
    steps=group(data['audit'])
    for q,clock in data['clock'].items():
        if clock['phase'] in ('accepted','cut','initial','publish'):
            assert q in data['shapes']
        if q not in data['shapes']:
            continue
        a,b=pair(data,q)
        assert (a['id'],b['id'])==owners(speed,q)
        if int(q)<=k+5:
            assert all(i['shape'].split()[-3:]==j['shape'].split()[-3:]
                       for i,j in zip(initial,data['shapes'][q],strict=True))
        if int(q)<=k:
            depth=sum(axial((a,b)))
            if q in steps:
                assert abs(sum(axial(shapes(steps[q][0])))-prior)<2e-9
            else:
                assert abs(depth-prior)<2e-9
            prior=depth
        if clock['phase'] not in ('accepted','cut','initial','publish') and int(q) not in (k,k+5):
            continue
        lo,hi=bound((a,b),128)
        yield dict(speed=speed,seq=q,tick=clock['tick'],time=clock['time'],phase=clock['phase'],
                   tank=a['id'],engine=b['id'],lower_m=lo,upper_m=hi)


def recovery(rows,speed):
    """Show the recorded poses bracketing elapsed ticks without interpolation."""
    release=next(r for r in rows if int(r['seq'])==transfer(speed)+1)
    peak=max((r for r in rows if r['tick']=='0'),key=lambda r:r['upper_m'])
    for start,base in [('release',release),('peak',peak)]:
        for ticks in (1,2):
            t=float(base['time'])+ticks/60
            before=next(r for r in reversed(rows) if float(r['time'])<=t)
            after=next(r for r in rows if float(r['time'])>=t)
            yield dict(speed=speed,event=start,origin=base['seq'],ticks=ticks,target_s=t,
                       prior=before['seq'],prior_s=before['time'],prior_m=before['upper_m'],
                       next=after['seq'],next_s=after['time'],next_m=after['upper_m'])


def reduce(cases):
    assert cases['source']==REVS['after']
    out={n:[] for n in ['native','grids','crossing','release','timeline','recovery']}
    for speed in (250,500):
        data=cases[str(speed)]
        assert len(data['digests'])==10
        assert data['latest']['first_mismatch']==(161 if speed==250 else None)
        for i,m in enumerate(data['markers']):
            assert m['limited']=='false' and m['reversals']=='0'
            for name in ('natural','dry-natural'):
                assert data['latest'][name][1][i]['state']==m['state']
        rows=list(native(data,speed,out['grids'],out['crossing']))
        assert len(rows)==(11 if speed==250 else 6)
        assert all(r['opened']=='false' and float(r['damage'])<1 for r in rows[:-1])
        assert rows[-1]['opened']=='true' and rows[-1]['failed']==rows[-1]['joint']=='9'
        out['native'].extend(rows)
        out['release'].append(release(data,speed))
        times=list(timeline(data,speed))
        out['timeline'].extend(times)
        out['recovery'].extend(recovery(times,speed))
    return out


def read(folder):
    with gzip.open(folder/'steps.json.gz') as stream:
        return json.load(stream)


def main(args):
    folder=Path(args[0])
    writing=args[1:]==['--write']
    assert not args[1:] or writing
    for name,rows in reduce(read(folder)).items():
        path=folder/(name+'.csv')
        content=encoded(rows)
        if writing:
            path.write_bytes(content)
        else:
            assert path.read_bytes()==content,path
        print(name,len(rows))


if __name__=='__main__':
    main(sys.argv[1:])
