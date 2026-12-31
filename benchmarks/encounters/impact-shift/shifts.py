"""Check the same two solids before and after the last accepted translation."""
from math import hypot
import struct
from bracket import OUT, R, gap, fixed
from hull import add, bounds, sub, unit, mul, cross, dot, vec
from burial import bowls
from screen import records
from results import movement, table


def clearance(shape, p, t, cuts, journal):
    """Independent whole-cylinder check against all possible positive relief."""
    q=vec(shape[6:])
    assert hypot(*q[:3])<1e-12 and q[7]==q[8]
    radius,half=q[7],q[6]
    axis=q[3:6]
    n=unit(p)
    lower=hypot(*p)-R-half*abs(dot(n,axis))-radius*hypot(*cross(n,axis))
    span=hypot(half,radius)
    reach=span*R/(hypot(*p)-span)+1e-6
    site=fixed(p,t)
    rim=sum(.28*depth for center,r,depth in cuts if hypot(*sub(site,center))<=1.5*r+reach)
    raw=bytes.fromhex(journal)
    lip=0.
    i=8
    while i<len(raw):
        *_,depth,kind=struct.unpack_from('<B5dB',raw,i)
        i+=42
        if kind==2:
            i+=24
            lip=max(lip,.1*depth)
    return lower-rim-lip


def interventions(root, source, trial, checks):
    d=root/source/(trial+'-witness-500-1')
    clock={r['seq']:r for r in records(d,'clock')}
    projections={}
    for r in records(d,'audit',True):
        if r[1]=='11' and r[2]=='audit' and float(r[8])>0:
            projections[r[0]]=r
    shapes={(int(r['seq']),int(r['id']),int(r['i'])):r for r in records(d,'shapes')
            if int(r['seq']) in checks and int(r['id']) in (11,12,19,28,29)}
    for seq, (id,i) in checks.items():
        s=clock[str(seq)]
        a,b=shapes[seq,11,0],shapes[seq,id,i]
        lo,hi,_=bounds(a,b,128)
        data={}
        if s['phase']=='accepted':
            r=projections[str(seq)]
            assert r[3]==s['time'] and r[7]=='65936.37'
            # Cancelling the last translation preserves the current facing
            # and local mass reference. Assert they are the same cylinder.
            assert hypot(*sub(vec(a['center']),vec(r[18])))<1e-7
            assert max(abs(x-y) for x,y in zip(vec(a['shape'][6:]),vec(r[24][6:])))<1e-7
            before=dict(a,center=r[17])
            low,high,_=bounds(before,b,128)
            k,u=vec(r[9])
            kn,un=vec(r[10])
            assert max(map(float,r[21:24]))<1e-5
            row,=[v for v in records(d,'floor') if v['seq']==r[0] and v['id']=='11'
                    and v['time']==r[3]]
            assert row['coast_same']=='true' and row['high_energy']=='true'
            frame,pot=movement(dict(center=row['before'],velocity=row['v_before']),
                               row['applied'],float(row['mass']))
            assert abs(pot-(un-u))<1e-5
            data=dict(free_inner=low,free_upper=high,shift=float(r[8]),delta_k=kn-k,delta_u=un-u,
                      position_k=frame,impulse_k=kn-k-frame,
                      grid_min_m=row['min_floor'],tangent_m=row['gap'],
                      arm_full=vec(r[12])[0] if r[11] else '',arm_selected=vec(r[12])[1],
                      impulse=hypot(*vec(r[19])),linear_residual=r[21],angular_residual=r[22],
                      moment_residual=r[23],whole_bound='',prior_full=vec(r[11])[0] if r[11] else '')
            if row['journal']:
                raw=row['journal']
                bed=list(bowls(raw))
                t=float(r[3])
                arm=add(vec(r[17]),vec(r[15]))
                data['arm_full']=gap(arm,t,bed,raw)
                assert abs(gap(arm,t,bed)-data['arm_selected'])<1e-7
                data['whole_bound']=clearance(r[24],vec(r[17]),t,bed,raw)
                if source=='dry4':
                    assert data['whole_bound']>.8
            if r[6]=='material' and source=='stock2':
                raw=row['journal']
                bed=list(bowls(raw))
                t,dt=map(float,r[3:5])
                arm=vec(r[15])
                p=add(vec(r[17]),arm)
                for j in [None, raw]:
                    assert abs(gap(vec(r[16]),t-dt,bed,j)-vec(r[11])[0])<1e-7
                    assert abs(gap(p,t,bed,j)-vec(r[12])[0])<1e-7
                    assert abs(gap(add(vec(r[18]),arm),t,bed,j))<1e-7
                up=unit(p)
                east=unit(cross(up,(0.,0.,1.)))
                north=cross(up,east)
                def slope(x):
                    v=mul(x,.01)
                    return (gap(add(p,v),t,bed)-gap(sub(p,v),t,bed))*50
                n=unit(add(up,add(mul(east,slope(east)),mul(north,slope(north)))))
                assert hypot(*sub(n,vec(r[14])))<2e-7
        yield dict(source=source,arm=trial,seq=seq,tick=s['tick'],epoch=s['time'],phase=s['phase'],
                   opponent=f'{id}/{i}',inner=lo,upper=hi,**data)


def all_rows(root=OUT):
    fore=(12,3)
    yield from interventions(root,'stock1','base',{3002:fore})
    yield from interventions(root,'stock1','trial',{2863:fore,2872:fore,2896:fore})
    yield from interventions(root,'stock2','trial',{2863:fore,3296:(28,0),3303:(28,0),
                                                3766:(28,0),4003:(28,0),4729:(28,0)})
    yield from interventions(root,'dry4','base',{3030:(29,0),3063:(29,0)})


def cluster(root=OUT):
    """Trace 10/11 in the dry cell trial across ground, velocity and position solves."""
    d=root/'dry5/trial-witness-500-1'
    stages=[1960,1962,1965,1966,1968]
    clock={int(r['seq']):r for r in records(d,'clock') if int(r['seq']) in stages}
    poses={(int(r['seq']),int(r['id'])):r for r in records(d,'shapes')
           if int(r['seq']) in stages and r['id'] in ('10','11') and r['i']=='0'}
    masses={int(r['id']):float(r['mass']) for r in records(d,'tanks')
            if r['seq']=='1962' and r['id'] in ('10','11') and r['slot']=='0'}
    floor,=[r for r in records(d,'floor') if r['id'] in ('10','11') and r['seq']=='1962']
    assert floor['id']=='10' and not floor['journal']
    assert floor['time']==clock[1962]['time'] and floor['applied']==poses[1962,10]['center']
    proof,=[r for r in records(d,'audit',True) if r and r[0]=='1962' and r[1]=='11']
    assert proof[2]=='clear' and float(proof[7])>float(proof[8])+4.
    assert proof[9]==poses[1962,11]['center']
    solve,=[r for r in records(d,'rows') if (r['seq'],r['a'],r['b'])==('1964','10','11')]
    for seq,free in [(1960,False),(1962,True),(1962,False),(1965,False),(1966,False),(1968,False)]:
        a,b=poses[seq,10],poses[seq,11]
        state=clock[seq]
        phase=state['phase']
        frame=pot=travel=wall=''
        hit={}
        if free:
            phase='undo_ground_translation'
            a=dict(a,center=floor['before'])
        elif seq==1962:
            frame,pot=movement(dict(center=floor['before'],velocity=floor['v_before']),
                               floor['applied'],masses[10])
            travel=hypot(*sub(vec(floor['applied']),vec(floor['before'])))
            wall=floor['min_floor']
        if seq==1965:
            hit=solve
        if seq==1966:
            frame=pot=travel=0.
            for id in (10,11):
                old=poses[1965,id]
                new=poses[1966,id]
                assert all(old[k]==new[k] for k in ('velocity','spin','shape','nose','right'))
                k,u=movement(old,new['center'],masses[id])
                frame+=k
                pot+=u
                travel+=hypot(*sub(vec(old['center']),vec(new['center'])))
        lo,hi,_=bounds(a,b,128)
        yield dict(seq=seq,time=state['time'],phase=phase,inner=lo,upper=hi,shift_sum=travel,
                   position_k=frame,delta_u=pot,floor_min=wall,
                   **{k:hit.get(k,'') for k in ('closing','push','loss')})


if __name__=='__main__':
    table(OUT/'report/shifts.csv',all_rows())
    table(OUT/'report/cluster.csv',cluster())
