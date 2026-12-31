"""Check the ordinary, uninterrupted ticks before authorizing a private route."""
import argparse
from collections import defaultdict
import csv
import gzip
import importlib.util
import io
import sys
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE/'results'
sys.path.insert(0,str(HERE.parent/'rim-arrival'))
spec=importlib.util.spec_from_file_location('arrival',HERE.parent/'rim-arrival/check.py')
a=importlib.util.module_from_spec(spec)
spec.loader.exec_module(a)
c,r=a.c,a.r
FILES=(*c.FILES,'proof','events','parity')
TICK=1/60
# Adding 1/60 s to the second epoch and subtracting can round up one ulp.
# The exported game epochs are checked exactly before integrating each chord.
c.TICK=3*TICK-2*TICK


def read(path):
    data=defaultdict(lambda:{name:[] for name in FILES})
    for name in FILES:
        raw=(gzip.decompress((ROOT/(name+'.csv.gz')).read_bytes())
             if path==ROOT else (path/(name+'.csv')).read_bytes())
        # The event stream has a second speed field after position.
        # Give the event's closing speed its own name before parsing.
        if name=='events':
            raw=raw.replace(b',pz,speed,jx,',b',pz,closing,jx,',1)
        for row in csv.DictReader(io.StringIO(raw.decode())):
            key=tuple(row.pop(k) for k in c.KEY)
            data[key][name].append({k:v if k in ('kind','phase','decision','route','part_a','part_b')
                                    else None if v=='NaN' else float(v) for k,v in row.items()})
    return dict(data)


def gate(table):
    failed=[]
    for name in ('center','toward','flush'):
        group=[v for k,v in table.items() if k[0]==name and k[7]=='stock']
        assert len(group)==4
        for v in group:
            p=v['poses']
            assert p[0]['time']==TICK and p[0]['phase']=='start'
            assert [x['time'] for x in p if x['phase']=='publish']==[2*TICK,3*TICK]
            assert not v['proof']
        depths=[max(a.finite(p)[0] for p in v['poses']
                    if p['phase']=='commit' and p['time']<=2*TICK) for v in group]
        print(name,'first tick pre-correction lower m',min(depths),max(depths),file=sys.stderr)
        if min(depths)>c.LIMIT:
            failed.append(name)
    return ','.join(failed)

TARGETS=('center','toward','flush')


def aft(p):
    """Third body is an identical tank. Its +X cap faces A's -X cap."""
    q=dict(p)
    for axis in 'xyz':
        q['d'+axis]=-p['dc'+axis]
        q['na'+axis]=p['nc'+axis]
        q['nb'+axis]=-p['na'+axis]
        q['la'+axis]=p['lc'+axis]
        q['lb'+axis]=p['la'+axis]
    return q


def totals(p):
    # Three equal masses, evaluated about the group centre of mass.
    vs=[c.xyz(p,'v'+i) for i in 'abc']
    ds=[(0.,)*3,c.xyz(p,'d'),c.xyz(p,'dc')]
    ls=[c.xyz(p,'l'+i) for i in 'abc']
    turn=c.add(c.add(*ls[:2]),ls[2])
    energy=sum(c.dot(l,c.xyz(p,'w'+i)) for i,l in zip('abc',ls))/2
    for i,j in ((0,1),(0,2),(1,2)):
        dv=c.sub(vs[i],vs[j])
        energy+=c.MASS*c.dot(dv,dv)/6
        turn=c.add(turn,c.mul(c.cross(c.sub(ds[i],ds[j]),dv),c.MASS/3))
    return turn,energy


def triple(poses,points):
    errors=[0.]*5
    pushes=[]
    count=0
    for i,b in enumerate(poses):
        if b['phase']!='before':
            continue
        x,y=poses[i+1:i+3]
        assert x['phase']=='transmitted' and y['phase']=='after'
        assert c.unlabelled(b)==c.unlabelled(poses[i-1])
        rows=[p for p in points if b['seq']<p['seq']<x['seq']]
        count+=len(rows)
        assert rows and all(p['kind']=='solved' and p['at']==b['time'] for p in rows)
        net=(0.,)*3
        worst=0.
        for n,key in enumerate('abc'):
            dv=c.mul(c.sub(c.xyz(x,'v'+key),c.xyz(b,'v'+key)),c.MASS)
            dl=c.sub(c.xyz(x,'l'+key),c.xyz(b,'l'+key))
            net=c.add(net,dv)
            for p in rows:
                if n in (p['i'],p['j']):
                    arm,sign=('a',-1) if n==p['i'] else ('b',1)
                    j=c.mul(c.xyz(p,'j'),sign)
                    dv=c.sub(dv,j)
                    dl=c.sub(dl,c.cross(c.xyz(p,arm),j))
            worst=max(worst,c.norm(dv),c.norm(dl))
        lb,eb=totals(b)
        lx,ex=totals(x)
        ly,ey=totals(y)
        errors=list(map(max,errors,[c.norm(net),worst,c.norm(c.sub(lx,lb)),
                         abs(eb-ex-sum(p['loss'] for p in rows)),c.norm(c.sub(lx,ly))]))
        assert abs(ex-ey)<1e-9
        if any(c.norm(c.xyz(p,'j')) for p in rows):
            pushes.append(b['time'])
    assert count==len(points)
    return pushes,points,errors


def supported(p,q):
    # A rebuilt stock incoming tank has tiny Ixy, not Ixz or Iyz.
    # Only the Z principal moment enters this planar turn. Check it
    # independently and adapt just the input to the symmetric helper.
    if p['iaoz']:
        assert p['iaox']==p['iaoy']==0 and abs(p['iaoz'])<4e-33
        assert p['wax']==p['way']==p['lax']==p['lay']==0
        assert abs(p['laz']-p['iaz']*p['waz'])<1e-12
        p=dict(p,iaoz=0.)
    return r.limits(p,q)


def bounds(poses):
    arcs=[supported(p,q) for p,q in zip(poses,poses[1:]) if p['time']<q['time']]
    pre=max(a.finite(p)[0] for p in poses if p['phase']=='commit')
    pub=[a.finite(p) for p in poses if p['phase']=='publish']
    assert pre<=max(map(min,arcs))
    return dict(pre_m=pre,bound_m=max(map(min,arcs)),both_m=max(map(max,arcs)),
                pub1_m=pub[0][1],pub2_m=pub[1][1])


def proposal(key,v):
    name,owner,sign,*_,arm=key
    h,=v['proof']
    poses=v['poses']
    reject={'incoming':'rate','opening':'rate','still':'rate','reverse':'face',
            'axial':'shape','third':'conflict'}
    decision=arm if arm!='trial' else reject.get(name,'accept')
    assert h['decision']==decision and h['start']==h['dt']==TICK
    precise=int(name in TARGETS+('reverse',))
    prefix=int(decision in ('accept','veto','changed') and name!='flush')
    scalar=precise*(1 if decision=='invalid' or name=='flush' else 5)
    assert [h[x] for x in ('precise','scalar','prefixes','rechecks')]==[
        precise,scalar,prefix,prefix+(name=='flush')]
    if not precise:
        return
    assert h['stock']==TICK and h['lower']>.622
    if name!='flush':
        assert 0<h['seed']<.001 and a.separation(h['seed'])>0
        if decision=='invalid':
            return
        lo,hi=h['lo'],h['hi']
        assert 0<lo<a.first()<hi<.001 and hi-lo<=2.001e-12
        error=abs(poses[0]['dx']-2*c.H-.0001)+.5e-5*hi**2
        assert a.separation(lo)>error and a.separation(hi)<-error
        assert h['left']<0<h['right']
        assert abs(h['left']+a.separation(lo))<1e-14 and abs(h['right']+a.separation(hi))<1e-14
        offset={'center':0.,'toward':a.OFF,'reverse':-a.OFF}[name]
        margin,normal,loss=a.expected(offset,poses[0]['iax'])
        assert abs(h['margin']-margin)<1e-9 and (h['margin']>0)==(name!='reverse')
        if decision!='accept':
            return
    else:
        assert h['seed']==h['lo']==h['hi']==h['margin']==0
    actual,row=v['points']
    b,x=[next(p for p in poses if p['phase']==n) for n in ('before','transmitted')]
    assert actual['kind']=='actual' and row['kind']=='solved'
    assert actual['at']==row['at']==b['time']==TICK+h['hi']
    assert actual['toi']==row['toi']==h['hi']
    assert 0<=actual['depth']==row['depth']<1e-11 and row['opening']<-.624
    assert actual['seq']<h['seq']<b['seq']<row['seq']
    assert all(c.xyz(actual,f)==c.xyz(row,f) for f in ('n','a','b'))
    i,j='ab' if owner=='0' else 'ba'
    u,n=c.xyz(b,'n'+i),c.mul(c.xyz(b,'n'+j),-1)
    donor,receiver=c.xyz(row,i),c.xyz(row,j)
    assert c.xyz(row,'n')==r.X and n==c.mul(r.X,1 if i=='a' else -1)
    assert abs(c.dot(donor,u)-c.H)<1e-13 and abs(c.norm(c.cross(donor,u))-c.R)<1e-13
    assert abs(c.H+c.dot(receiver,n)-row['depth'])<1e-14
    assert abs(c.R-c.norm(c.cross(receiver,n))-h['margin'])<1e-9
    assert abs(a.planes(b)[int(owner)]-row['depth'])<1e-14
    assert c.norm(c.sub(c.sub(c.xyz(row,'a'),c.xyz(row,'b')),c.xyz(b,'d')))<1e-13
    if name!='flush':
        assert abs(row['jx']-normal)<1e-6 and abs(row['loss']-loss)<1e-6
    return a.balance(b,x,row,float(sign))


def ordered(v):
    seq=sorted((p['seq'],name,p) for name,rows in v.items() for p in rows)
    assert [n for n,_,_ in seq]==list(range(len(seq)))
    return [(name,{k:x for k,x in p.items() if k!='seq'})
            for _,name,p in seq if name not in ('proof','parity')]


def events(v):
    prev=-1
    count=0
    for w in v['work']:
        rows=[p for p in v['points'] if prev<p['seq']<w['seq'] and p['kind']=='solved']
        hits=[p for p in v['events'] if prev<p['seq']<w['seq']]
        count+=len(hits)
        assert w['starts']==len(hits) and w['events']==count
        assert w['first_push']==min((p['at'] for p in rows if c.norm(c.xyz(p,'j'))),default=-1.)
        # Two solves can share an epoch. Keep the solve order and only
        # group the rows of one pair in that solve, just as resolve does.
        starts=[]
        for b,x in zip(v['poses'],v['poses'][1:]):
            if b['phase']!='before' or not prev<b['seq']<w['seq']:
                continue
            groups=defaultdict(list)
            for p in rows:
                if b['seq']<p['seq']<x['seq']:
                    groups[p['i'],p['j']].append(p)
            for patch in groups.values():
                def push(p):
                    return c.dot(c.xyz(p,'j'),c.xyz(p,'n'))
                strong=[p for p in patch if p['opening']<-.25 and push(p)>0]
                if strong:
                    starts.append((max(strong,key=push),patch))
        for n,(e,(row,patch)) in enumerate(zip(hits,starts,strict=True)):
            assert e['publish']==w['time'] and e['index']==n
            assert e['part_a']==e['part_b']=='Part(2)' and e['closing']>.25
            assert (row['at'],row['i'],row['j'])==(e['time'],e['i'],e['j'])
            assert -row['opening']==e['closing']
            assert abs(sum(p['loss'] for p in patch)-e['loss'])<1e-8
            assert c.norm(c.sub(c.vecsum(patch,'j'),c.xyz(e,'j')))<1e-8
        prev=w['seq']
    assert count==len(v['events'])==v['poses'][-1]['events']


def inspect(key,v,stock):
    name,owner,sign,speed,gap,end,mode,arm=key
    poses,work=v['poses'],v['work']
    target=name in TARGETS and arm=='trial'
    trace=ordered(v)
    assert poses[0]['time']==TICK and poses[0]['phase']=='start'
    assert abs(poses[0]['dx']-2*c.H-float(gap))<2e-14
    assert abs(poses[0]['vbx']-poses[0]['vax']-float(speed))<1e-12
    for i,side in enumerate('ab'):
        spin=float(sign) if i==int(owner) else 0.
        # At the axial moment, applying inertia then its inverse adds one ulp.
        expected=(spin*1.0000000000000002,0.,0.) if name=='axial' else (0.,0.,spin)
        assert c.xyz(poses[0],'w'+side)==expected
        assert c.xyz(poses[0],'n'+side)==c.mul(r.X,1-2*i)
    offset={'toward':a.OFF,'reverse':-a.OFF}.get(name,0.)
    assert abs(poses[0]['dy']+offset*float(sign))<1e-9 and poses[0]['dz']==0
    assert [p['time'] for p in poses if p['phase']=='publish']==[w['time'] for w in work]==[2*TICK,3*TICK]
    assert poses[-1]['time']==float(end) and mode=='tick'
    for p,q in zip(poses,poses[1:]):
        assert (q['time']>p['time'])==(q['phase']=='commit') and q['time']>=p['time']
        if q['phase']=='publish':
            assert c.unlabelled(p)==c.unlabelled(q)
    assert all(w['limited']==w['coupled']==0 for w in work)
    assert [w['retries'] for w in work]==[0,int(name=='incoming' and owner=='0')]
    parity,=v['parity']
    assert parity['stock_bytes']==int(not target)
    assert parity['paused_bytes']==parity['uninterrupted_trace']==1
    assert v['casts'][0]==stock['casts'][0] and v['casts'][0]['dt']==TICK
    if not target:
        assert trace==ordered(stock)
    if arm=='stock':
        assert not v['proof']
    post=proposal(key,v) if arm!='stock' else None
    events(v)
    result=bounds(poses)
    if name=='third':
        # B and C stay outside even the sum of the circumscribed spheres.
        assert min(p['dx']-p['dcx'] for p in poses)>3.
        assert 3.-1e-5*TICK**2/8>2*(c.H*c.H+c.R*c.R)**.5
        pushes,rows,err=triple(poses,v['points'])
        result.update({'aft_'+k:x for k,x in bounds(list(map(aft,poses))).items()})
        assert [e['j'] for e in v['events']]==[2,1,2]
        x,y,z=v['events']
        assert abs(x['time']-TICK-50e-6)<2e-12 and x['time']<y['time']==z['time']<TICK+a.first()
        assert v['casts'][0]['toi']==TICK and TICK+v['casts'][1]['toi']==x['time']
        assert result['aft_bound_m']<=c.LIMIT and max(result['aft_pub1_m'],result['aft_pub2_m'])<=c.POSE
        assert result['bound_m']<=c.LIMIT and max(result['pub1_m'],result['pub2_m'])<=c.POSE
    else:
        # ledger expects 'selected' as the label for a zero-time origin.
        starts=[dict(p,phase='selected') if p['phase'] in ('publish','start') else p for p in poses]
        pushes,rows,err=c.ledger(starts,v['points'])
    assert max(err[:4])<1e-7
    charge=v['proof'][0] if v['proof'] else defaultdict(int)
    result.update(first_push_s=pushes[0] if pushes else -1.,pushes=len(pushes),
                  starts=len(v['events']),starts1=work[0]['starts'],losses=sum(p['loss']>0 for p in rows),
                  jx=c.vecsum(rows,'j')[0],loss_J=sum(p['loss'] for p in rows),
                  casts=sum(w['casts'] for w in work)+charge['precise'],
                  trials=sum(w['trials'] for w in work),prefixes=charge['prefixes'],
                  scalar=charge['scalar'],rechecks=charge['rechecks'])
    result.update(zip(('linear','body','angular','energy','projection'),err))
    if target:
        assert v['casts'][0]['route']=='uniform' and v['casts'][0]['toi']==TICK
        assert len(pushes)==len(rows)==result['starts1']==result['starts']==result['losses']==1
        assert err[-1]==0 and poses[-1]['event_time']==pushes[0]
        assert result['bound_m']<=c.LIMIT and result['pub1_m']==result['pub2_m']==0
        assert all(p['kind']=='clear' for p in v['casts'][1:])
        assert (result['casts'],result['trials'])==((4,3) if name=='flush' else (7,5))
        assert work[1]['casts']==work[1]['trials']==1
        assert len(v['casts'])==result['trials']
        assert sum(p['phase']=='commit' for p in poses)==result['trials']-(name=='flush')
        result['post_mps']=post
    elif name in TARGETS+('reverse',):
        assert result['pre_m']>c.LIMIT and pushes==[2*TICK]
    elif name in ('opening','still','axial'):
        assert not rows and not pushes and not v['events'] and result['pre_m']==0
    elif name=='incoming':
        assert pushes[0]==TICK and result['losses']==(2 if owner=='0' else 1)
    return result


def mirror(table,key):
    name,owner,sign=key[:3]
    ref=(name,'0','1')+key[3:]
    diffs=[]
    def reflect(v):
        return v[0],v[1]*float(sign),v[2]*float(sign)
    def relative(p):
        return c.sub(c.xyz(p,'vb'),c.xyz(p,'va'))
    for x,y in zip(table[key]['poses'],table[ref]['poses'],strict=True):
        assert (x['phase'],x['time'])==(y['phase'],y['time'])
        assert c.norm(c.sub(c.xyz(x,'d'),reflect(c.xyz(y,'d'))))<=1e-12
        assert c.xyz(x,'j')==reflect(c.xyz(y,'j'))
        for i,j in zip('ab' if owner=='0' else 'ba','ab'):
            assert c.xyz(x,'n'+i)==c.mul(reflect(c.xyz(y,'n'+j)),1 if i==j else -1)
            assert c.xyz(x,'w'+i)==reflect(c.xyz(y,'w'+j))
        diffs.append(c.norm(c.sub(relative(x),reflect(relative(y)))))
    return max(diffs)


def audit(table):
    expected=set()
    for name in TARGETS+('reverse','incoming','opening','still','axial','third'):
        for owner in ('1' if name=='third' else '01'):
            for sign in (('0',) if name=='still' else ('-1','1')):
                for arm in (('stock','trial','veto','invalid','changed') if name=='center' else ('stock','trial')):
                    speed={'incoming':'-0.05','opening':'1'}.get(name,'0')
                    gap='0' if name in ('incoming','flush') else '0.0001'
                    expected.add((name,owner,sign,speed,gap,'0.05','tick',arm))
    assert set(table)==expected
    assert gate(table)==','.join(TARGETS)
    results={}
    for key,v in table.items():
        results[key]=inspect(key,v,table[key[:-1]+('stock',)])
        if key[0] in TARGETS and key[-1]=='trial':
            results[key]['mirror_dv']=mirror(table,key)
    keep=[s for s in results.values() if 'mirror_dv' in s]
    same=sum(v['parity'][0]['stock_bytes']==1 for k,v in table.items() if k[-1]!='stock')
    print('histories',len(results),'stock',sum(k[-1]=='stock' for k in table),
          'accepted',len(keep),'fallback',same)
    print('accepted maxima', {f:max(abs(s[f]) for s in keep) for f in keep[0]})
    # Keep the strict screen from the shorter study and retain its failures.
    print('mirror >1e-11 m/s',sum(s['mirror_dv']>1e-11 for s in keep))
    print('stock publish >50 um',[(k[:3],tick) for k,s in results.items() if k[-1]=='stock'
                                   for tick in ('pub1_m','pub2_m') if s[tick]>c.POSE])
    return results


def summary(results):
    out=io.StringIO()
    fields=list(dict.fromkeys(k for result in results.values() for k in result))
    writer=csv.writer(out,lineterminator='\n')
    writer.writerow(c.KEY+fields)
    for key,s in results.items():
        writer.writerow([*key,*(format(s[f],'.12g') if f in s else '' for f in fields)])
    return out.getvalue()


def raw(path,table):
    for name in FILES:
        data=gzip.decompress((ROOT/(name+'.csv.gz')).read_bytes())
        stock=b''.join(line for i,line in enumerate(data.splitlines(keepends=True))
                       if i==0 or line.split(b',')[7]==b'stock')
        for n in (1,4):
            assert data==(path/f'workers-{n}'/(name+'.csv')).read_bytes()
            assert stock==(path/f'screen-{n}'/(name+'.csv')).read_bytes()
    assert read(path/'screen-1')=={k:v for k,v in table.items() if k[-1]=='stock'}
    print('stock screen and both full exports match archived bytes')


if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('--screen',type=Path)
    parser.add_argument('--raw',type=Path)
    args=parser.parse_args()
    if not __debug__:
        raise SystemExit('Run without -O')
    if args.screen:
        screen=read(args.screen)
        assert len(screen)==32 and all(k[-1]=='stock' for k in screen)
        print(gate(screen))
    else:
        table=read(ROOT)
        if args.raw:
            raw(args.raw,table)
        text=summary(audit(table))
        assert text==(ROOT/'summary.csv').read_text()
