"""Unmodified synchronized displacement experiment, no game integration."""
from collections import defaultdict
import gzip
import json

from capture import HERE, INPUT, OUT, PIN
from geometry import (Bed, BUDGET, PAD, add, bounds, cylinder_lower, dot,
                      first_hit, fixed, magnitude, mul, pack, point, report, solid,
                      sub, sweep, transfer, unit, vec, wall)


BASE=INPUT/'cut-depth/results'
PAIR=('27','29')


def one(rows):
    row,=rows
    return row


class Data:
    def __init__(self):
        with gzip.open(BASE/'poses.json.gz') as f:
            archive=json.load(f)
        self.v=v=archive['500']
        assert archive['source']=='525f8ccf0a14e21313cb15b7510b9045006962ab'
        for speed in ('250','500'):
            report.check_markers(archive[speed])
        with gzip.open(HERE/'results/neighbors.json.gz') as f:
            cap=json.load(f)
        assert cap['pin']==PIN and cap['workers']==['1','4']
        assert all(cap['digests'][k]==v['digests'][k] for k in ('starts','markers'))
        self.cap=cap
        self.clock=v['clock']
        self.beds={k:Bed(raw) for k,raw in v['journals'].items()}
        self.shapes={(r['seq'],r['id']):r for r in v['shapes'] if r['i']=='0'}
        self.steps=defaultdict(list)
        self.poses={}
        for r in v['audit']:
            if r['kind']=='step':
                self.steps[r['seq'],r['id'],r['stage']].append(r)
            if r['kind']=='pose':
                self.poses[r['seq'],r['id']]=r
        self.sites={}
        for id in PAIR:
            start=self.shapes['4403',id]
            for q in ['4078','4133','4403','4404','4410','4552']:
                s=self.shapes[q,id]
                assert s['pose']==start['pose']
                assert magnitude(sub(vec(s['com']),vec(start['com'])))<1e-12
            for r in v['tanks']:
                if r['id']==id and r['seq']=='4403':
                    for z in v['tanks']:
                        if z['id']==id and 4403<=int(z['seq'])<=4410:
                            assert all(r[k]==z[k] for k in ('mass','fuel','oxidizer','local','fuel_shift'))
        # Label prior arms exactly where they were selected. An individual
        # debris solve can have several substeps before a pair acceptance.
        for q,id in [('4078','27'),('4078','29'),('4133','27'),('4404','27'),('4552','29')]:
            r=one(z for z in v['floor'] if z['seq']==q and z['id']==id and
                  (q=='4133' or z['time']==self.clock[q]['time']))
            pose=one(s for s in self.steps[q,id,'free'] if s['time']==r['time'])
            arm=vec(r['arm'])
            s=solid(pose)
            axis=dot(sub(arm,s.offset),s.z)
            overshoot=abs(axis)-s.h
            assert 2e-6<overshoot<4e-6
            # The original ground feature extends a few micrometres past
            # the pair cap. Keep it and separately track the true pair rim.
            self.sites[id,'pole'+q]=transfer(pose,arm)
            actual=sub(arm,mul(s.z,overshoot if axis>0 else -overshoot))
            self.sites[id,'rim'+q]=transfer(pose,actual)
        for id in PAIR:
            a=self.free('4404',id)
            bed=self.beds['12']
            t=float(a['time'])
            # Label the recorded grid point of minimum substrate height once.
            grid=report.wall(solid(a))
            arm=min(grid,key=lambda x:report.magnitude(add(vec(a['center']),x))-report.R-
                    report.floor(fixed(add(vec(a['center']),x),t),bed.bowls))
            self.sites[id,'wall']=transfer(a,arm)
        self.sites['27','fresh']=wall(self.free('4404','27'),109,6)

    def free(self,q,id):
        r=self.steps[q,id,'free'][-1]
        assert r['time']==self.clock[q]['time'] and r['high']=='true'
        return r

    def accepted(self,q,id):
        r=self.steps[q,id,'ground'][-1]
        assert r['center']==self.shapes[q,id]['center']
        return r

    def log(self,q,id,t):
        return one(z for z in self.v['floor'] if z['seq']==q and z['id']==id and z['time']==t)

    def path(self,id):
        # The measurement for 4133 is an internal substep, not the final free pose.
        yield '4078','free','1',self.free('4078',id)
        yield '4078','ground','1',self.accepted('4078',id)
        if id=='27':
            yield '4133','failed_pole','7',self.steps['4133',id,'free'][0]
        for q in ('4383','4390','4397','4404'):
            for a,b in zip(self.steps[q,id,'free'],self.steps[q,id,'ground'],strict=True):
                assert a['time']==b['time'] and a['high']==b['high']=='true'
                if id=='27':
                    event=self.log(q,id,a['time'])
                    assert event['journal']=='12' and event['coast_same']=='true'
                    assert event['revision']=='43' and event['points']=='1'
                    if b['time']!=self.clock['4404']['time']:
                        assert event['separating']=='1' and event['touching']=='false'
                        assert a['center']==b['center'] and a['velocity']==b['velocity']
                yield q,'free','12',a
                if a['center']!=b['center']:
                    yield q,'ground','12',b
            post=str(int(q)+6)
            assert self.clock[post]['phase']=='cut'
            yield post,'cut','12',dict(self.shapes[post,id],time=self.clock[post]['time'])
        # Same positions viewed with the pre- and post-commit snapshot.
        # Never assume a truncated later stroke gives the old journal.
        for q,first,second in [('4382','11','12'),('4419','12','13'),('4463','13','14')]:
            for j in [first,second]:
                yield q,'view'+j,j,dict(self.shapes[q,id],time=self.clock[q]['time'])
        for q,j in [('4454','13'),('4502','14')]:
            yield q,'recovery',j,dict(self.shapes[q,id],time=self.clock[q]['time'])
        yield '4552','free','15',self.free('4552',id)
        yield '4552','ground','15',self.accepted('4552',id)

    def material(self):
        for id in PAIR:
            for q,stage,j,row in self.path(id):
                bed=self.beds[j]
                t=float(row['time'])
                for (body,name),arm in self.sites.items():
                    if body!=id:
                        continue
                    p=point(row,arm)
                    s=solid(row)
                    x=sub(sub(p,s.com),s.offset)
                    axial=dot(x,s.z)
                    excess=max(0.,abs(axial)-s.h)
                    if name.startswith('pole'):
                        assert 2e-6<excess<4e-6
                    else:
                        assert excess<PAD
                    assert abs(magnitude(sub(x,mul(s.z,axial)))-s.r)<PAD
                    subgap,fullgap=bed.gaps(p,t)
                    yield dict(id=id,seq=q,stage=stage,time=t,journal=j,entries=bed.count,
                        bowls=len(bed.bowls),point=name,arm_local=pack(arm),cap_excess_m=excess,
                        selected_m=subgap,full_m=fullgap)

    def feasibility(self):
        bed=self.beds['12']
        free=self.free('4404','27')
        assert bed.count==389 and len(bed.bowls)==43
        n=self.shapes['4403','27']
        for name in ('fresh','wall','pole4404','pole4133'):
            arm=self.sites['27',name]
            p=point(free,arm)
            t=float(free['time'])
            selected,full=bed.gaps(p,t)
            start,old=bed.gaps(point(n,arm),float(self.clock['4403']['time']))
            loose=bed.upper(p,t,BUDGET,1)
            upper=bed.upper(p,t,BUDGET,64)
            if name=='fresh':
                assert min(start,old)>.009 and max(selected,full)<-.131
                assert max(loose)<-.002 and max(upper)<-.027
            yield dict(site=name,initial_selected=start,initial_full=old,
                       selected=selected,full=full,loose_selected=loose[0],loose_full=loose[1],
                       upper_selected=upper[0],upper_full=upper[1],
                       nearest_skid_m=min(bed.skid_bound(fixed(p,t)))[0])
        # Certify clearance for the complete 29 body throughout any allowed
        # translation, separately from the finite material point samples.
        a=self.free('4404','29')
        assert min(cylinder_lower(a,t,bed))>.18

    def neighbors(self):
        for q in ('4078','4404','4552'):
            all_rows=[r for r in self.cap['neighbors'] if r['seq']==q]
            assert len({r['id'] for r in all_rows})==int(self.clock[q]['bodies'])
            for id in PAIR:
                a=self.free(q,id)
                b=self.accepted(q,id)
                assert a['shape']==b['shape']
                for other in all_rows:
                    if other['id'] in PAIR:
                        continue
                    # Every point on any path confined to the displacement ball.
                    start=sweep(a,other,a,other)
                    actual=sweep(a,other,b,other)
                    assert min(start-BUDGET,actual)>0
                    end=split=''
                    if q=='4404':
                        after=one(z for z in self.cap['neighbors'] if z['seq']=='4410' and
                                  (z['id'],z['i'])==(other['id'],other['i']))
                        assert after['shape']==other['shape'] and after['center']==other['center']
                        cut=self.shapes['4410',id]
                        split=sweep(b,other,cut,other)
                        end=sweep(b,other,b,other)-BUDGET
                        assert min(split,end)>0
                    yield dict(seq=q,moving=id,neighbor=other['id'],i=other['i'],
                               free_ball_m=start-BUDGET,actual_m=actual,accepted_ball_m=end,split_m=split)

    def pair(self):
        for q in ('4078','4404','4552'):
            a,b=(self.free(q,id) for id in PAIR)
            u,v=(self.accepted(q,id) for id in PAIR)
            assert b['center']==v['center']
            start=bounds(a,b,128)
            end=bounds(u,v,256)
            before=after=clear=''
            if q!='4552':
                before,after=first_hit(a,b,u)
            else:
                clear=sweep(a,b,u,v)
                assert clear>.24
            lower27=lower_both=''
            if q=='4404':
                # Minkowski depth decreases by at most the relative travel.
                lower27=end[0]-BUDGET-PAD
                lower_both=end[0]-2*BUDGET-PAD
                assert lower_both>.878
            yield dict(seq=q,time=a['time'],initial_upper=start[1],
                       shift=magnitude(sub(vec(u['center']),vec(a['center']))),
                       prefix_m=before,overlap_by_m=after,whole_clearance=clear,inner=end[0],plane=end[1],
                       remaining27=lower27,remaining_both=lower_both)

    def history(self):
        # The earlier run has no original unfiltered bytes. Impact cuts
        # append in order. A skid may extend its end, preserving its depth.
        bed=self.beds['0']
        cap=max(h for _,_,_,h in bed.skids)
        for r in self.cap['early']:
            if r['id']=='27':
                assert r['pose']==self.shapes['4403','27']['pose']
        for r in self.cap['prior']:
            if r['id']!='27' or int(r['tick'])<42:
                continue
            t=float(r['time'])
            c=vec(r['before'])
            assert r['high_energy']=='true' and r['com']==self.shapes['4403','27']['com']
            bowls=bed.bowls[:int(r['revision'])]
            assert abs(report.floor(fixed(c,t),bowls)-float(r['floor']))<PAD
            for name in ('fresh','wall','rim4404'):
                p=point(dict(r,center=r['before']),self.sites['27',name])
                gap=magnitude(p)-report.R-report.floor(fixed(p,t),bowls)
                yield dict(tick=r['tick'],time=t,bowls=len(bowls),site=name,
                    selected=gap,full_lower=gap-.1*cap-PAD,full_upper=gap+1.1*cap+PAD,
                    tangent=r['gap'],separating=r['separating'],points=r['points'],
                    shift=magnitude(sub(vec(r['applied']),c)))

    def energy(self):
        # Difference only within one instant, holding the inlet inertial
        # velocity fixed for the placement term. Include spin in delta K.
        def terms(q,id,phase,a,b,extra):
            assert a['mass']==b['mass'] and a['time']==b['time']
            mass=float(a['mass'])
            k=report.kinetic(b)-report.kinetic(a)
            work=report.work(a,b)
            vel=vec(a['velocity'])
            def linear(r):
                v=sub(vel,report.cross(report.OMEGA,vec(r['center'])))
                return .5*mass*dot(v,v)
            frame=linear(b)-linear(a)
            impulse=mass*magnitude(sub(vec(b['velocity']),vel))
            if phase=='split':
                assert impulse==0. and a['spin']==b['spin'] and abs(k-frame)<PAD
            opening=''
            if phase=='ground' and extra:
                assert abs(impulse-magnitude(vec(extra['impulse'])))<1e-5
                if extra['points']=='1' and extra['arm']:
                    u=sub(vel,report.cross(report.OMEGA,vec(a['center'])))
                    arm=report.cross(sub(vec(a['spin']),report.OMEGA),vec(extra['arm']))
                    opening=dot(add(u,arm),vec(extra['normal']))
                    if id=='27' and q in ('4397','4404','4552'):
                        assert (opening>0)==(extra['separating']=='1')
            yield dict(seq=q,id=id,phase=phase,time=a['time'],opening_mps=opening,
                       tangent=extra.get('gap',''),separating=extra.get('separating',''),
                       touching=extra.get('touching',''),impulse_Ns=impulse,
                       shift_m=magnitude(sub(vec(b['center']),vec(a['center']))),
                       placement_k=frame,potential=work-k,response_k=k-frame,net=work)
        for q in ('4078','4397','4404','4552'):
            for id in PAIR:
                for a,b in zip(self.steps[q,id,'free'],self.steps[q,id,'ground'],strict=True):
                    extra=[r for r in self.v['floor'] if (r['seq'],r['id'],r['time'])==(q,id,a['time'])]
                    assert len(extra)<=1
                    yield from terms(q,id,'ground',a,b,extra[0] if extra else {})
            if q=='4552':
                continue
            for id in PAIR:
                def pose(offset):
                    return self.poses[str(int(q)+offset),id]
                yield from terms(q,id,'coupled',pose(0),pose(3),{})
                yield from terms(q,id,'split',pose(3),pose(4),{})

    def timeline(self):
        t=float(self.clock['4404']['time'])
        chosen=['4077','4078','4084','4287','4397','4403','4404','4410','4419','4463','4507','4552']
        for n in (1,2):
            q=next(q for q,c in self.clock.items() if c['phase']=='cut' and float(c['time'])>=t+n/60)
            chosen.append(q)
        for q in sorted(chosen,key=int):
            a,b=[self.shapes[q,id] for id in PAIR]
            lower,upper,_=bounds(a,b,256)
            z=self.clock[q]
            solves=[r for r in self.v['audit'] if r['kind']=='velocity'
                    and r['seq']==str(int(q)+1) and r['mutual']=='true']
            assert len(solves)<=1
            event=solves[0] if solves else {}
            if q=='4404':
                assert event['push']=='0' and float(event['closing'])<-15.
                assert self.v['markers'][58]['starts']=='0'
            yield dict(seq=q,tick=z['tick'],time=z['time'],phase=z['phase'],
                       lower=lower if lower>0 else '',upper=upper,
                       closing=event.get('closing',''),normal_Ns=event.get('push',''),
                       loss=event.get('loss',''))


def encode(rows):
    from reduce import encoded
    return encoded(list(rows))


def reduce(d):
    for name in ('pair','feasibility','material','history','energy','timeline','neighbors'):
        yield name,encode(getattr(d,name)())


if __name__=='__main__':
    import sys
    d=Data()
    for name,data in reduce(d):
        dest=OUT/'report'/(name+'.csv')
        dest.parent.mkdir(parents=True,exist_ok=True)
        dest.write_bytes(data)
        path=HERE/'results'/dest.name
        if sys.argv[1:]==['--write']:
            path.write_bytes(data)
        else:
            assert path.read_bytes()==data,name
        print(name,len(data.splitlines())-1)
