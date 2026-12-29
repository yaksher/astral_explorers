"""Run with Python assertions enabled. All paths are local and read-only except OUT."""
import csv
from hashlib import sha256
from pathlib import Path
import subprocess
import sys

from motion import unit, vec, carry, cross, norm, sub, add, mul, parse, advance
from surface import Terrain, envelope, measure, sparse, H, B

HERE = Path(__file__).resolve().parent
STOCK = HERE.parents[1] / 'strike/audit/stock'
LIMIT = .00018
PAIR_LIMIT = .00005


def rows(src):
    with src.open() as f:
        return list(csv.DictReader(f))


def check_identity(row, frame, index):
    for k in ['step','owner','index','stage']:
        assert row[k] == frame[k]
    assert row['end_s'] == frame['time_s']
    assert row['owner'] == '0' and int(row['index']) == index
    assert row['source_id'] == ('2' if index == 2 else '1')
    assert row['mass'] == ('250' if index == 2 else '800') and frame['mass'] == '1050'
    assert row['revision'] == '0' and row['edited'] == '0'
    assert all(frame[k] == '0' for k in ['full','substrate','selected','v1'])
    if index == 2:
        assert abs(float(row['length'])-2*H) < 1e-14
        assert float(row['radius']) == float(row['top']) == B


def inputs(name, audit, bed, observer):
    src = bed/'prior'/name
    raw = observer/'raw'/name
    assert 'test result: ok. 1 passed' in (raw/'test.log').read_text()
    grid = subprocess.check_output([audit/'sample', src])
    checks = [p for p in rows(STOCK/'inputs.csv') if p['case'] == name]
    for p in checks:
        f = p['file']
        if f == 'grid':
            data = grid
        else:
            data = (src/f).read_bytes()
            for arm in ['stock','prior']:
                assert data == (audit/'raw'/arm/name/f).read_bytes()
            if f.startswith('tick'):
                assert data == (bed/'prior-plain'/name/f).read_bytes() == (raw/f).read_bytes()
        assert sha256(data).hexdigest() == p['sha256'], (name, f)
    ticks = rows(src/'ticks.csv')
    assert len(ticks) == (120 if name=='ground-landing' else 4)
    assert len(checks) == len(ticks)+8
    t = 0.
    for i, row in enumerate(ticks,1):
        assert int(row['tick']) == i and float(row['start_s']) == t
        assert row['end_s'] == row['requested_s'] and row['limited']=='false'
        t = float(row['end_s'])
        assert abs(t-i/60) < 1e-14
        assert (row['revision'],row['debris'],row['mass_kg']) == ('0','0','1050')
        assert row['status'] == ('Landed' if i>=9 else 'Flying')
        assert row['interrupt'] == ('true' if i==9 else 'false')
    pairs = rows(src/'pairs.csv')
    assert all(float(p['depth_m']) <= PAIR_LIMIT for p in pairs) and not pairs
    poses = {}
    steps = rows(src/'events.csv')
    points = rows(src/'path.csv')
    frames = rows(src/'frames.csv')
    assert len(points)==len(frames)==3*len(steps)
    historical = []
    grids = csv.DictReader(grid.decode().splitlines())
    for j, (p, m) in enumerate(zip(points, frames)):
        check_identity(p, m, j%3)
        assert int(p['step']) == j//3 and steps[j//3]['stage'] == p['stage']
        if p['scope']=='free' or p['stage']=='target':
            continue
        g = next(grids)
        assert (p['step'],p['index']) == (g['step'],g['index'])
        assert abs(float(g['legacy_m'])-float(p['terrain_gap_m'])) < 1e-8
        assert float(p['gap_m']) >= -LIMIT and float(p['hull_gap_m']) >= -LIMIT
        if j%3 == 2:
            assert abs(float(p['gap_m']) - float(p['hull_gap_m'])) < 1.25e-7
        if j%3 != 2:
            assert float(g['grid_m']) > 1
        historical.append(float(g['grid_m']))
        poses.setdefault(j//3, []).append((p,m))
    expected, = [x for x in rows(STOCK/'summary.csv') if x['case']==name]
    assert next(grids,None) is None
    assert len(historical)==int(expected['poses']) and min(historical)==float(expected['selected_m'])
    assert steps[2]['stage']=='free-hi' and steps[2]['hi_s']==expected['free_hi_s']
    assert float(steps[3]['end_s']) < float(steps[2]['hi_s'])
    return poses, float(steps[2]['hi_s']), parse(raw/'test.log')


def verify_endpoints(arcs, poses, origin):
    starts = [k for k in poses if poses[k][2][0]['stage']=='response']
    assert len(arcs)+1 == len(starts)
    assert all(arc.end == following.start for arc, following in zip(arcs, arcs[1:]))
    errors = [0.]*4
    for arc, step in zip(arcs, starts):
        arrival = next(k for k in poses if k>step and poses[k][2][0]['stage']=='arrival')
        for t,k in [(arc.start,step),(arc.end,arrival)]:
            p,m = poses[k][2]
            assert float(p['end_s'])==t
            r,c,u = arc.pose(t)
            diffs = [norm(sub(r,vec(m))), norm(sub(c,add(origin,vec(p)))),
                     norm(sub(u,vec(p,'a'))), norm(sub(r,arc.r_end)) if k!=step else 0.]
            errors = list(map(max,errors,diffs))
    assert all(e<limit for e,limit in zip(errors,[5e-8,5e-8,1e-12,1e-9])), errors
    return errors


def verify_park(field, poses, parked, q, gap):
    anchor = poses[73]
    assert len(parked)==111
    counts, = [r for r in rows(STOCK/'sweep.csv') if r['case']=='ground-landing']
    assert int(counts['unknown'])==3*len(parked)
    origin = field.origin
    errors = [0.]*6
    for i,(epoch,t,vs) in enumerate(parked,1):
        assert epoch==.15 and vs[:3]==parked[0][2][:3]
        assert norm(sub(vs[0],vec(anchor[2][1]))) < 1e-10
        assert abs(t-(9+i)/60)<1e-14
        angle = field.omega*(t-epoch)
        for j in (1,2):
            assert norm(sub(carry(vs[j],angle),vs[j+2]))<1e-13
        for k in [73+3*i-2,73+3*i-1,73+3*i]:
            for (ref,_),(p,m) in zip(anchor, poses[k]):
                assert float(p['end_s'])==t and p['scope']=='world'
                assert p['stage']==('tick' if k==73+3*i else 'accepted')
                assert all(abs(float(ref[f])-float(p[f]))<1e-13 for f in ['length','radius','top'])
                spin = (0,0,field.omega)
                assert norm(vec(m,'drift_'))==norm(vec(m,'turn_'))==0
                diffs = [norm(sub(carry(vs[0],angle),vec(m))),
                         norm(sub(carry(add(origin,vec(ref)),angle),add(origin,vec(p)))),
                         norm(sub(carry(vec(ref,'a'),angle),vec(p,'a'))),
                         norm(sub(vec(m,'v'),cross(spin,vec(m)))),
                         norm(sub(vec(m,'w'),spin)),
                         abs(float(p['gap_m'])-float(ref['gap_m']))]
                errors = list(map(max,errors,diffs))
        # Transport one rim point from the original epoch, never a refreshed angle.
        assert abs(field.gap(t,carry(q,angle))-gap)<1e-8
    assert all(e<limit for e,limit in zip(errors,[5e-8,5e-8,1e-12,1e-10,1e-12,1e-7])),errors
    # Stale timestamp and inertially fixed craft are both invalid.
    assert abs(field.gap(t,q)-gap)>.001
    return errors


def audit_case(name, audit, bed, observer, out):
    poses, hi, (arcs, parked) = inputs(name,audit,bed,observer)
    src = bed/'prior'/name
    origin = vec(rows(src/'frame.csv')[0],'origin_')
    field = Terrain(audit/'sample',src,origin)
    errors = verify_endpoints(arcs,poses,origin)
    print('minimum hull clearance',min(float(step[2][0]['hull_gap_m']) for step in poses.values()))
    print(name,'arcs',len(arcs),'endpoint errors COM/tank/axis/coast',errors)
    # Pin the state after fixture placement, before any live step.
    for filename in ['path.csv','frames.csv']:
        data = (src/filename).read_bytes().splitlines(keepends=True)
        out['launch'].append(dict(case=name,file=filename,sha256=sha256(b''.join(data[:4])).hexdigest()))
    for p,m in poses[0]:
        c = add(origin,vec(p))
        calls, sample, floor = envelope(field,0,c,vec(p,'a'),float(p['length']),
                                         float(p['radius']),float(p['top']),p['index']=='2')
        out['release'].append(dict(case=name,stage='initial',index=p['index'],calls=calls,
                                   min_mm=sample*1000,floor_mm=floor*1000))

    def verify_clear(label,t,pose):
        _, c, u = pose
        calls, sample, floor = envelope(field,t,c,u,2*H,B,B,True)
        out['release'].append(dict(case=name,stage=label,index=2,calls=calls,
                                   min_mm=sample*1000,floor_mm=floor*1000))

    def observe(label,t,pose,detail=False):
        metrics,q,_ = measure(field,t,*pose,512 if detail else 128)
        assert metrics['patch'] >= -LIMIT
        row = dict(case=name,stage=label,time_s=t)
        if detail:
            assert metrics['radius']==B
            for result in sparse(field,t,pose[1],pose[2],metrics['radial']):
                out['sparse'].append({**row,**result})
            out['surface'].append({**row,**{k:round(v if k in ('slope_deg','angle') else 1e3*v,7)
                                            for k,v in metrics.items()}})
        return metrics,q

    def natural(k):
        p,m = poses[k][2]
        return vec(m), add(origin,vec(p)),vec(p,'a')

    # Torque-free first coast starts with zero spin, zero deflection and no pulse.
    r0,c0,u0 = natural(0)
    v0 = vec(poses[0][2][1],'v')
    assert norm(vec(poses[0][2][1],'w'))==0
    def coast(t):
        r,_ = advance((r0,v0), t, lambda s: [s[1], mul(s[0],-arcs[0].mu/norm(s[0])**3)])
        return r,add(r,sub(c0,r0)),u0

    first = arcs[0].start
    assert all(norm(sub(a,b))<5e-8 for a,b in zip(coast(first),natural(3)))
    omega = (0,0,field.omega)
    assert norm(add(sub(v0,cross(omega,r0)),mul(u0,.5))) < 1e-10
    assert norm(sub(unit(cross(u0,(0,0,1))),arcs[0].state[2])) < 1e-12
    observe('initial',0,natural(0),True)
    if not parked:
        verify_clear('coast-end',first,coast(first))
    observe('approach-half',.0005,coast(.0005),True)
    observe('approach',.001,coast(.001),True)
    if not parked:
        observe('slide',.062,arcs[-1].pose(.062),True)
    detail = {3,4,13,14,34,35,38} if not parked else {3,4,13,14,69,70,73,406}
    patch_error = 0
    # Check the registered patch against retained arrival and response points.
    for k, record in poses.items():
        p,m = record[2]
        if not k or (k>73 and k!=406):
            continue
        t = float(p['end_s'])
        metrics,q = observe(str(k)+'-'+p['stage'],t,natural(k),k in detail)
        if p['stage']=='response':
            prev = poses[k-1][2][1]
            assert prev['stage']=='arrival' and prev['time_s']==m['time_s']
            out['contacts'][-1]['com_shift_mm']=round(norm(sub(vec(m),vec(prev)))*1000,8)
        patch_error=max(patch_error, abs(float(p['gap_m'])-metrics['patch']))
        if k==73:
            print('parked errors COM/tank+pod/axis/v/spin/patch',
                  verify_park(field,poses,parked,q,metrics['radial']))
        if p['stage'] in ['arrival','response']:
            speed=norm(sub(vec(m,'v'),cross((0,0,field.omega),vec(m))))
            spin=norm(sub(vec(m,'w'),(0,0,field.omega)))
            turn=add(vec(m,'w'),vec(m,'turn_'))
            def point_speed(point):
                v=add(add(vec(m,'v'),vec(m,'drift_')),cross(turn,sub(point,vec(m))))
                return norm(sub(v,cross(omega,point)))
            patch_point=add(origin,vec(p,'s'))
            out['contacts'].append(dict(case=name,step=k,stage=p['stage'],time_s=t,
                                        com_shift_mm='',speed_mps=round(speed,9),spin_rad_s=round(spin,9),
                                        foot_mps=round(point_speed(patch_point),9),
                                        low_mps=round(point_speed(q),9),
                                        patch_mm=round(metrics['patch']*1e3,7),
                                        radial_mm=round(metrics['radial']*1e3,7)))
    print('patch reconstruction error',patch_error)
    assert patch_error < 1e-8
    for n in (1,2):
        t = hi+n/60
        arc, = [a for a in arcs if a.start<t<a.end]
        pose = arc.pose(t)
        assert all(norm(sub(x,y))<1e-9 for x,y in zip(pose,arc.pose(t,2)))
        observe('T+'+str(n),t,pose,True)
        if not parked:
            verify_clear('T+'+str(n),t,pose)
    # Narrow a sign change for a sampled witness only. Neither clear samples
    # nor the bracket identify the first penetrating surface point globally.
    path,lo,up = (coast,0.,first) if parked else (arcs[-1].pose,arcs[-1].start,arcs[-1].end)
    def gap(t):
        return measure(field,t,*path(t),512)[0]['radial']
    assert gap(lo)>0>gap(up)
    while up-lo>1e-7:
        mid=(lo+up)/2
        if gap(mid)>0:
            lo=mid
        else:
            up=mid
    print('sample sign',lo,up,gap(lo),gap(up))
    field.close()


if __name__ == '__main__':
    if not __debug__:
        sys.exit('Run without -O')
    audit, bed, observer, dest = map(Path,sys.argv[1:])
    out = {k:[] for k in ['surface','sparse','contacts','release','launch']}
    for name in ['ground-slow','ground-landing']:
        audit_case(name,audit,bed,observer,out)
    dest.mkdir(parents=True,exist_ok=False)
    for key,items in out.items():
        with (dest/(key+'.csv')).open('w') as f:
            writer=csv.DictWriter(f,fieldnames=list(items[0]),lineterminator='\n')
            writer.writeheader()
            writer.writerows(items)
