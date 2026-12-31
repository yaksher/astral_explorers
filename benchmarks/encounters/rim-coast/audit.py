"""Measure a single uninterrupted coast through three ordinary ticks."""
import argparse
import gzip
import hashlib
from decimal import localcontext
import math
from pathlib import Path
import sys

HERE=Path(__file__).resolve().parent
ROOT=HERE/'results'
sys.path.insert(0,str(HERE.parent/'rim-tick'))
import check as t
import mirror

c,r,a=t.c,t.r,t.a
GAP=.01039585
DT=1/60
TARGETS=('center','toward','reverse')
EPOCHS=[i*DT for i in (2,3,4)]
t.ROOT=ROOT


def gap(time):
    return GAP+2*c.H*math.sin(time/2)**2-c.R*math.sin(time)


def first():
    lo,hi=0.,2*DT
    assert gap(lo)>0>gap(hi)
    assert c.R*math.cos(hi)-c.H*math.sin(hi)>.59
    for _ in range(55):
        mid=(lo+hi)/2
        if gap(mid)>0:
            lo=mid
        else:
            hi=mid
    return hi


def depth(p):
    # Both axes point A -> B. For each support point, the radius of a
    # ball inside the opposing cylinder is a lower bound on finite depth.
    d,u,v=c.xyz(p,'d'),c.xyz(p,'na'),c.mul(c.xyz(p,'nb'),-1.)
    assert c.dot(u,v)>0
    low=0.
    for x,y in ((u,v),(v,u)):
        tangent=c.cross(c.cross(x,y),x)
        arm=c.mul(x,c.H)
        if c.norm(tangent):
            arm=c.add(arm,c.mul(tangent,c.R/c.norm(tangent)))
        q=c.sub(arm,d)
        low=max(low,min(c.H-abs(c.dot(q,y)),c.R-c.norm(c.cross(q,y))))
    high=max(0.,min(a.planes(p)))
    assert low<=high+1e-12
    return low,high


def bounds(poses,direct=False):
    intervals=[t.supported(p,q) for p,q in zip(poses,poses[1:]) if q['time']>p['time']]
    label='publish' if direct else 'commit'
    assert len(intervals)==sum(p['phase']==label for p in poses)
    lower=max(depth(p)[0] for p in poses if p['phase']==label)
    upper=max(map(min,intervals))
    assert lower<=upper
    return dict(arcs=len(intervals),lower_m=lower,upper_m=upper,
                ab_m=max(x for x,y in intervals),ba_m=max(y for x,y in intervals),
                published_m=max(depth(p)[1] for p in poses if p['phase']=='publish'))


def history(key,v):
    name,owner,sign,speed,initial,end,mode,arm=key
    poses,work=v['poses'],v['work']
    start=poses[0]
    assert start['phase']=='start' and start['time']==DT
    assert float(initial)==GAP and abs(start['dx']-2*c.H-GAP)<2e-14
    assert [p['time'] for p in poses if p['phase']=='publish']==[w['time'] for w in work]==EPOCHS
    assert float(end)==EPOCHS[-1] and mode=='tick'
    assert abs(start['vbx']-start['vax']-float(speed))<1e-12
    offset={'toward':a.OFF,'reverse':-a.OFF,'outside':-.0146405}.get(name,0.)
    assert abs(start['dy']+offset*float(sign))<1e-9 and start['dz']==0
    for i,side in enumerate('ab'):
        spin=float(sign) if i==int(owner) else 0.
        expected=(spin*1.0000000000000002,0.,0.) if name=='axial' else (0.,0.,spin)
        assert c.xyz(start,'w'+side)==expected
        assert c.xyz(start,'n'+side)==c.mul(r.X,1-2*i)
    assert not v['proof'] or arm!='stock'
    for p in poses:
        # Retain the previous two-tick alignment check wherever it applies.
        # For the extra tick of free opening, test the full rotation instead.
        if name=='opening':
            angle=(p['time']-DT)*float(sign)
            axis=c.mul(c.xyz(p,'na' if owner=='0' else 'nb'),1-2*int(owner))
            assert c.norm(c.sub(axis,(math.cos(angle),math.sin(angle),0.)))<1e-12
        else:
            assert p['nax']>.999 and p['nbx']<-.999
    assert all(p['seq']>work[0]['seq'] for p in v['points']+v['events'])
    assert work[0]['first_push']==-1 and work[0]['starts']==work[0]['events']==0
    # No relative motion. The stock direct path skips the sweep and
    # commits at publication, so use the whole publication-to-publication arc.
    if name=='still':
        assert [p['phase'] for p in poses]==['start']+['publish']*3
        assert all(w['direct']==1 and w['trials']==w['casts']==0 for w in work)
    else:
        assert [p['phase'] for p in poses if p['time']<=2*DT]==['start','commit','publish']
    for p,q in zip(poses,poses[1:]):
        assert (q['time']>p['time'])==(q['phase']=='commit' or name=='still') and q['time']>=p['time']
        if q['phase']=='publish' and name!='still':
            assert c.unlabelled(p)==c.unlabelled(q)
    pub=poses[2]
    if name in TARGETS+('third','outside'):
        axis=c.xyz(pub,'na' if owner=='0' else 'nb')
        assert abs(abs(axis[1])-math.sin(DT))<1e-14
        assert abs(a.planes(pub)[int(owner)]+gap(DT))<1e-9
        assert depth(pub)==(0.,0.)
    parity,=v['parity']
    assert parity['paused_bytes']==parity['uninterrupted_trace']==1
    assert parity['clear_bytes']==parity['clear_save']==1
    t.events(v)
    return t.ordered(v)


def reference(v):
    """Independent planar coast and signed supports until the first material hit."""
    D=mirror.D
    start=v['poses'][0]
    origin=mirror.coast((D(0),mirror.RADIUS,(mirror.MU/mirror.RADIUS).sqrt(),D(0)),D(DT),8)
    u=origin[:2]+(D(start['vax']),D(start['vay']))
    w=(u[0]+D(start['dx']),u[1]+D(start['dy']),D(start['vbx']),D(start['vby']))
    assert start['vax']==start['vbx'] and start['vay']==start['vby']
    sign=start['waz']+start['wbz']
    assert abs(sign)==1
    def sample(time,n=4):
        x,y=(mirror.coast(q,D(time),n) for q in (u,w))
        dx,dy=float(y[0]-x[0]),sign*float(y[1]-x[1])
        cos,sin=math.cos(time),math.sin(time)
        # In donor coordinates the moving axis turns up and the receiver
        # faces left. Offset is the receiver centre's signed Y displacement.
        g=dx-2*c.H+2*c.H*math.sin(time/2)**2-c.R*sin
        h=(dx-c.H)*cos-c.H+(dy-c.R)*sin
        near=c.R-abs(c.H*sin-c.R*cos-dy)
        far=c.R-abs((dx-c.H)*sin+(c.R-dy)*cos)
        return (g,h,near,far,float(y[3]-x[3]))
    # Both gaps decrease on [0,2*DT]. The latter zero is a material hit
    # only if its rim lies inside the opposite disk.
    roots=[]
    for i in (0,1):
        lo,hi=0.,2*DT
        assert sample(lo)[i]>0>sample(hi)[i]
        for _ in range(46):
            mid=(lo+hi)/2
            if sample(mid)[i]>0:
                lo=mid
            else:
                hi=mid
        roots.append(hi)
    which=int(roots[1]>roots[0])
    hit=roots[which]
    both=sample(hit)
    assert max(both[:2])<=0 and both[2+which]>0.
    assert max(abs(x-y) for x,y in zip(both,sample(hit,8)))<1e-15
    pub=v['poses'][2]
    assert abs((pub['vby']-pub['vay'])-sample(DT)[4])<1e-15
    return dict(plane_s=roots[0],margin_m=sample(roots[0])[2],receiver_s=roots[1],
                other_gap_m=sample(roots[0])[1],radius_left_m=both[2+which],arrival_s=hit)


def summarize(key,v):
    history(key,v)
    poses,work,points=v['poses'],v['work'],v['points']
    result=bounds(poses,key[0]=='still')
    if key[0]=='third':
        pushes,rows,error=t.triple(poses,points)
        result.update({'aft_'+f:n for f,n in bounds(list(map(t.aft,poses))).items()})
    else:
        origins=[dict(p,phase='selected') if p['phase'] in ('publish','start') else p for p in poses]
        pushes,rows,error=c.ledger(origins,points)
    assert max(error[:4])<1e-7
    result.update(zip(('net','body','angular','energy','projection'),error))
    result.update(first_s=pushes[0]-2*DT if pushes else -1.,pushes=len(pushes),
                  starts=len(v['events']),losses=sum(p['loss']>0 for p in rows),
                  loss_J=sum(p['loss'] for p in rows),jx=c.vecsum(rows,'j')[0])
    result.update({k:sum(w[k] for w in work) for k in ('trials','casts','retries','limited','support','exact','forwards')})
    if key[0] in TARGETS+('outside',):
        result.update(reference(v))
        result['offset_s']=result['first_s']+DT-result['arrival_s']
        result['delay_s']=result['arrival_s']-DT
        first=next(p for p in poses if p['phase']=='before' and p['time']==pushes[0])
        result['signed_m']=min(a.planes(first))
        result['clear_m']=-a.planes(poses[2])[int(key[1])]
    return result


def lever(record,owner,sign):
    """Sensitivity only. A change to one measured lever never enters the run."""
    b=next(p for p in record['poses'] if p['phase']=='before')
    row,=record['points']
    receiver='b' if owner=='0' else 'a'
    ulp=math.ulp(float(mirror.RADIUS))
    def calculated(shift):
        inverse=2/c.MASS
        for side in 'ab':
            y=row[side+'y']+(shift if side==receiver else 0.)
            inverse+=y*(y-.45*sign*row[side+'x'])/b['i'+side+'z']
        return -row['opening']/inverse
    assert abs(calculated(0)-row['jx'])<1e-9
    return b['dy'],calculated(-ulp if owner=='0' else ulp)


def mirror_pairs(table,results):
    # Feed one measured impulse and the unbroken time from placement to
    # hit into the prior coast check. Drop the pre-impact publication only
    # from its post-impact loop, since reference() checks it independently.
    for k,current in table.items():
        if k[0] not in TARGETS+('outside',) or k[2]!='1' or k[-1]!='stock':
            continue
        opposite=table[k[:2]+('-1',)+k[3:]]
        def prediction(record):
            post=dict(record,poses=[p for p in record['poses']
                      if p['phase']!='publish' or p['time']!=EPOCHS[0]])
            fine=mirror.reconstruct(post,8)
            coarse=mirror.reconstruct(post,4)
            assert max(abs(a-b) for a,b in zip(fine[2],coarse[2]))<mirror.D('1e-20')
            return fine
        one,two=prediction(current),prediction(opposite)
        residual=[float(x+y) for x,y in zip(one[1],two[1])]
        expected=[float(x+y) for x,y in zip(one[2],two[2])]
        j,k2=(x['points'][0] for x in (current,opposite))
        jump=float(one[0]+two[0])
        err=max(abs(x-y) for x,y in zip(residual,expected))
        assert err<1e-15
        assert abs(jump-2*(j['jy']+k2['jy'])/c.MASS)<2e-16
        assert abs(jump)>1e-11 and abs(residual[-1])>1e-11
        results[k].update(jx_delta=j['jx']-k2['jx'],jy_sum=j['jy']+k2['jy'],
                          jump_sum=jump,after_y=residual[0],end_y=residual[-1],
                          coast_end_y=expected[-1],coast_err=err)
        if k[0] in TARGETS:
            plus,one_arm=lever(current,k[1],1)
            minus,two_arm=lever(opposite,k[1],-1)
            assert plus+minus==-2*math.ulp(float(mirror.RADIUS))
            results[k].update(dy_sum=plus+minus,adjusted_jx_delta=one_arm-two_arm)
            assert abs(one_arm-two_arm)<1.5e-10


def saved(table,directory):
    # One little-endian u32 length then the unaltered KSS per line of the manifest.
    stream=gzip.decompress((ROOT/'clear.kss.gz').read_bytes())
    names={f'{k[0]}-{k[1]}-{k[2]}.kss' for k in table}
    for line in (ROOT/'saves.sha256').read_text().splitlines():
        sha,name=line.split()
        names.remove(name)
        size=int.from_bytes(stream[:4],'little')
        data,stream=stream[4:4+size],stream[4+size:]
        assert data.startswith(b'KSS\x34') and len(data)==size
        assert hashlib.sha256(data).hexdigest()==sha
        if directory:
            for n in (1,4):
                assert data==(directory/f'screen-{n}'/name).read_bytes()
    assert not names and not stream
    if directory:
        for name in t.FILES:
            file=name+'.csv'
            raw=gzip.decompress((ROOT/(file+'.gz')).read_bytes())
            for n in (1,4):
                assert raw==(directory/f'screen-{n}'/file).read_bytes()
        print('matched both worker exports and 28 clear saves')


def contact(key,v,s):
    name,owner,sign=key[:3]
    rows=v['points']
    assert s['pushes']==s['starts']==s['losses']==len(rows)==1
    assert s['arcs']==6 and s['projection']==s['published_m']==0
    assert [w['starts'] for w in v['work']]==[0,1,0]
    assert [p['kind'] for p in v['casts']]==['clear','hit']+['clear']*4
    hit=v['casts'][1]
    assert hit['start']==2*DT and hit['dt']==3*DT-2*DT
    row,=rows
    assert row['at']==hit['start']+hit['toi'] and row['depth']==0
    # Explicitly retain strict early contacts. Do not round them to zero.
    assert -50e-9<s['signed_m']<0 and s['offset_s']<0
    b,x=[next(p for p in v['poses'] if p['phase']==label) for label in ('before','transmitted')]
    mover,receiver='ab' if owner=='0' else 'ba'
    if name=='outside':
        assert s['margin_m']<0<s['other_gap_m']
        assert s['plane_s']<s['first_s']+DT<s['receiver_s']
        rim,face=receiver,mover
    else:
        assert s['margin_m']>0 and s['receiver_s']<DT<s['first_s']+DT<s['plane_s']
        rim,face=mover,receiver
    n=c.xyz(row,'n')
    assert c.norm(c.sub(n,c.mul(c.xyz(b,'n'+face),1 if face=='a' else -1)))<1e-12
    def left(i):
        axis,arm=c.xyz(b,'n'+i),c.xyz(row,i)
        assert abs(c.dot(axis,arm)-c.H)<1e-9
        return c.R-c.norm(c.cross(axis,arm))
    assert abs(left(rim))<1e-9 and abs(left(face)-s['radius_left_m'])<5e-9
    j=c.xyz(row,'j')
    normal=c.dot(n,j)
    slide=c.sub(j,c.mul(n,normal))
    u,z=r.relative(b,row),r.relative(x,row)
    assert normal>0 and abs(c.norm(slide)-.45*normal)<1e-9
    assert c.dot(u,slide)<0 and c.dot(z,slide)<0
    s.update(post_mps=c.dot(z,n),work_err=abs(-.5*c.dot(j,c.add(u,z))-row['loss']))
    assert abs(s['post_mps'])<1e-8 and s['work_err']<1e-8


def decision(table):
    names=TARGETS+('outside','third','opening','still','axial')
    expect={(n,i,sign) for n in names for i in ('1' if n=='third' else '01')
            for sign in (('0',) if n=='still' else ('-1','1'))}
    assert len(table)==len(expect)==28 and {k[:3] for k in table}==expect
    results={}
    for k,v in table.items():
        assert k[-1]=='stock' and not v['proof']
        assert float(k[3])==int(k[0]=='opening')
        s=summarize(k,v)
        results[k]=s
        assert s['upper_m']<=c.LIMIT and s['published_m']<=c.POSE
        assert s['retries']==s['limited']==0
        if k[0] in TARGETS+('outside',):
            contact(k,v,s)
            assert [w['exact'] for w in v['work']]==[0,4,int(k[0]!='outside')]
            assert [w['casts'] for w in v['work']]==[1,5,1]
            assert [w['trials'] for w in v['work']]==[1,4,1]
            assert s['support']==6 and s['forwards']==1
        elif k[0]=='third':
            assert s['aft_upper_m']<=c.LIMIT and s['aft_published_m']<=c.POSE
            assert min(p['dx']-p['dcx'] for p in v['poses'])>3.
            x,y,z=v['events']
            assert [e['j'] for e in (x,y,z)]==[2,1,2]
            assert v['casts'][3]['toi']<v['casts'][2]['toi']
            assert x['time']==2*DT+v['casts'][3]['toi']
            assert x['time']<y['time']==z['time']<2*DT+v['casts'][2]['toi']
            assert (s['casts'],s['trials'],s['forwards'])==(24,8,2)
        else:
            assert s['pushes']==s['starts']==s['losses']==0
            assert (s['trials'],s['casts'],s['support'],s['exact'],s['forwards'])=={
                'opening':(3,3,0,3,0),'axial':(3,3,3,0,0),'still':(0,0,0,0,0)
            }[k[0]]
    mirror_pairs(table,results)
    print('stock handles the finite-depth screen, stop before any candidate')
    print('strict early',sum(s.get('offset_s',0)<0 for s in results.values()),
          'strict late Y mirror misses',sum(abs(s.get('end_y',0))>1e-11 for s in results.values()))
    return results


if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('--raw',type=Path)
    args=parser.parse_args()
    if not __debug__:
        raise SystemExit('Run without -O')
    table=t.read(ROOT)
    saved(table,args.raw)
    with localcontext() as ctx:
        ctx.prec=42
        results=decision(table)
    assert t.summary(results)==(ROOT/'summary.csv').read_text()
