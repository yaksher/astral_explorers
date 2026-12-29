"""Replay inputs, run bounded searches, then compare with held observations."""
from copy import copy
import csv
import math
import os
from pathlib import Path
import sys

from detector import BUDGETS, Detector, Domain, FLOOR, Frustum, HORIZON

HERE = Path(__file__).resolve().parent
CROSS = HERE.parent/'crossing'
sys.path.insert(0, str(CROSS))
import crossing as ref
from motion import add, cross, dot, mul, sub


def tilt(c, angle):
    def turn(v):
        return add(add(mul(v, math.cos(angle)), mul(cross(c.u,v), math.sin(angle))),
                   mul(c.u, dot(c.u,v)*(1-math.cos(angle))))
    new = copy(c)
    new.centers = [add(c.com, turn(sub(x,c.com))) for x in c.centers]
    new.axis = turn(c.axis)
    new.w = turn(c.w)
    new.base = sub(new.centers[2], mul(new.axis,ref.H))
    new.feature = sub(new.centers[2], mul(new.axis,ref.RING_OFFSET))
    return new


def bodies(c):
    return [Frustum(i, x, c.axis, c.u, c.w, *c.dims[i]) for i,x in enumerate(c.centers)]


def retained_bytes(detector):
    # Python object sizes at return only. Count referenced objects once.
    seen = set()
    def size(x):
        if id(x) in seen:
            return 0
        seen.add(id(x))
        total = sys.getsizeof(x)
        if isinstance(x, dict):
            total += sum(size(k)+size(v) for k,v in x.items())
        elif isinstance(x, (tuple,list,set)):
            total += sum(size(v) for v in x)
        return total
    return sum(size(v) for v in (detector.queries,detector.queue,detector.same_epoch))


def experiment(name, shapes, read, domain, phase=0.):
    if os.environ.get('REVERSE_SOLIDS') == '1':
        shapes = shapes[::-1]
    runs = []
    for budget in BUDGETS:
        detector = Detector(shapes, read, domain, budget, phase)
        result = detector.search()
        assert result['reads'] <= budget
        # Packed payload at 8 bytes per scalar, including observed witness ties.
        result['packed_ceiling_B'] = 48*result['reads']+96*result['heap_peak']+32*result['reads']
        result['python_retained_B'] = retained_bytes(detector)
        runs.append(dict(case=name, budget=budget, **result))
        print(name,budget,result['status'],result['reason'],result['reads'],
              result['prefix_s'],result['span_us'],flush=True)
    return runs


def lunar(c, name, phase=0.):
    def query(t,p):
        return c.field.gap(t,add(p,c.delta(t)))
    return experiment(name,bodies(c),query,Domain(.53),phase)


def write(out, name, rows):
    with (out/(name+'.csv')).open('x') as f:
        w = csv.DictWriter(f, rows[0], lineterminator='\n')
        w.writeheader()
        w.writerows(rows)


def variants(c, name):
    yield name, c, 0.
    yield name+'-phase', c, 1/32
    yield name+'-plus', tilt(c, .0001), 0.
    yield name+'-minus', tilt(c, -.0001), 0.
    if name == 'ground-slow':
        away = copy(c)
        away.v = add(c.v, mul(c.axis, .75))
        yield name+'-away', away, 0.


def verify_case(c, label, name, run):
    """Reference work is separate from the detector and its query accounting."""
    start_calls = c.field.calls
    high = run['witness_s']
    clear = label.endswith('-away')
    if clear:
        spans = [ref.cover(c, k*.003, (k+1)*.003, 0., 'away', label) for k in range(4)]
        assert min(spans)>0 and run['status']!='bracketed' and high==''
        return dict(case=label, reference='clear', lo_s=0., hi_s=HORIZON,
                    field_at_reference_m='', patch_at_reference_m='',
                    field_at_front_m=c.dense(run['prefix_s'])[0], patch_at_front_m=c.tangent(run['prefix_s'])[0],
                    field_at_witness_m='', patch_at_witness_m='', foot_m='', foot_front_m='', T02_time='NA',
                    T02_space='NA', patch_within='NA', reference_reads=c.field.calls-start_calls)
    if label.endswith(('-plus','-minus')):
        center = ref.zero(lambda t:c.dense(t)[0])
        lo,hi = center-4e-6,center+4e-6
        assert ref.cover(c,0.,lo,0.,'tilted-prefix',label)>0 and c.dense(hi)[0]<-FLOOR
        origin = 'fresh-tilt'
    else:
        row, = [r for r in ref.check.rows(CROSS/'brackets.csv')
                if r['case']==name and r['surface']=='field']
        center,lo,hi = map(float,(row['estimate_s'],row['lo_s'],row['hi_s']))
        origin = 'held'
    front = run['prefix_s']
    assert front < hi and high >= lo and run['status']!='clear'
    q = bodies(c)[run['body']]
    position = q.point(-q.height/2,run['radius_m'],run['azimuth_deg']/360)
    assert run['feature'] in ('cap','rim')
    foot = c.values(high,[position])[0]
    at_front = c.values(front,[position])[0]
    assert foot < -FLOOR
    upper_field,upper_patch = c.dense(high)[0],c.tangent(high)[0]
    bracket = run['status']=='bracketed'
    if bracket:
        assert max(at_front,foot)+114*(high-front)**2/8+FLOOR < .001
        # All earlier poses from the prefix to the upper witness included.
        assert ref.cover(c,front,high,-.001,'space',label)>-.001
    return dict(case=label,reference=origin,lo_s=lo,hi_s=hi,
                field_at_reference_m=c.dense(center)[0],patch_at_reference_m=c.tangent(center)[0],
                field_at_front_m=c.dense(front)[0],patch_at_front_m=c.tangent(front)[0],
                field_at_witness_m=upper_field,patch_at_witness_m=upper_patch,foot_m=foot,foot_front_m=at_front,
                T02_time=(high-front <= 1e-6) if bracket else 'open',
                T02_space=True if bracket else 'open',patch_within=upper_patch >= -.00018,
                reference_reads=c.field.calls-start_calls)


def flat(shape, label):
    h = shape.height
    # Axis is +Z, so the full solid has a simple known minimum on the lower cap.
    coefficients = {
        'rest':(0.,0.,0.,0.,True),
        'rest-unmarked':(0.,0.,0.,0.,False),
        'near-level':(10e-6+shape.bottom*.0001,0.,0.,.0001,False),
        'separate':(10e-6,.2,0.,0.,True),
        'graze':(20e-6,0.,2.,0.,True),
        'tangent':(0.,0.,2.,0.,True),
        'shallow':(-10e-6,0.,2.,0.,True),
        'approach':(.001,-.5,0.,0.,True),
    }
    gap,v,k,slope,known = coefficients[label]
    def query(t,p):
        return p[2]+gap+v*t+k*(t-HORIZON/2)**2/2+slope*p[0]
    return query,Domain(.5, level=known,acceleration=k)


def controls(c):
    # Three stacked solids with the same dimensions as at launch.
    ordered = []
    z = 0.
    for s in reversed(bodies(c)):
        ordered.append(Frustum(s.key,(0.,0.,z+s.height/2),(0.,0.,1.),(1.,0.,0.),(0.,1.,0.),
                               s.height,s.bottom,s.top))
        z += s.height
    for label in ('rest','rest-unmarked','near-level','separate','graze','tangent','shallow','approach'):
        read,domain = flat(ordered[0],label)
        rows = experiment(label,ordered,read,domain)
        for run in rows:
            if label in ('rest','rest-unmarked','tangent'):
                assert run['status']=='unresolved'
            if label in ('graze','separate','near-level'):
                assert run['status']!='bracketed' and run['witness_s']==''
            if label in ('shallow','approach'):
                actual = .002 if label=='approach' else HORIZON/2-math.sqrt(.00001)
                assert run['status']!='clear' and run['prefix_s']<=actual
                assert not run['witness_s'] or actual<=run['witness_s']
        yield from rows


def sparse_checks(c, name, run):
    # Re-evaluate the frozen sampling layouts after all candidate runs.
    row, = [r for r in ref.check.rows(CROSS/'brackets.csv')
            if r['case']==name and r['surface']=='field']
    center = float(row['estimate_s'])
    held = [x for x in ref.check.rows(CROSS/'sparse.csv') if x['case']==name]
    margin = 3e-6 if name=='ground-landing' else 2.1e-6
    actual = ref.sparse(name,c,center,margin)
    assert len(held)==len(actual)==4
    for old,values in zip(held,actual):
        for k,v in values.items():
            assert old[k] == str(v), k
        yield dict(case=name,rim=values['rim'],half=values['half'],phase=values['phase_cells'],
                   layout_queries=values['bisect_queries']+values['prefix_queries'],
                   onset_s=values['onset_s'],delay_us=values['delay_us'],
                   miss_us=values['definite_miss_us'],
                   overshoot_m=values['witness_depth_at_site_onset_m'],
                   detector_status=run['status'], detector_reads=run['reads'],
                   detector_span_us=run['span_us'] if run['status']=='bracketed' else '')


def main():
    if not __debug__:
        raise RuntimeError('Requires Python assertions')
    a = ref.arguments()
    a.out.mkdir(parents=True)
    for key in ('HOME','TMPDIR','XDG_DATA_HOME','XDG_CONFIG_HOME'):
        directory = a.out/key
        directory.mkdir()
        os.environ[key] = str(directory)
    inputs = ref.authenticate(a.audit,a.bed,a.lunar,a.out)
    results, checks, flat_rows, sparse = [], [], [], []
    for name,(poses,_) in inputs.items():
        src = a.bed/'prior'/name
        origin = ref.vec(ref.check.rows(src/'frame.csv')[0],'origin_')
        field = ref.Counted(a.audit/'sample',src,origin)
        try:
            original = ref.Coast(field,poses[0])
            ref.launch(name,original,poses)
            for label,c,phase in variants(original,name):
                before = field.calls
                runs = lunar(c,label,phase)
                assert field.calls-before == sum(r['reads'] for r in runs)
                results.extend(runs)
                checks.append(verify_case(c,label,name,runs[-1]))
            nominal, = [row for row in results if row['case']==name and row['budget']==BUDGETS[-1]]
            sparse.extend(sparse_checks(original,name,nominal))
            if not flat_rows:
                flat_rows.extend(controls(original))
        finally:
            field.close()
    write(a.out,'layouts',sparse)
    write(a.out,'results',results)
    write(a.out,'comparison',checks)
    write(a.out,'flat',flat_rows)
    for key in ['identity','placement','compare','cover']:
        write(a.out,key,ref.OUT[key])
        if key!='cover':
            assert (a.out/(key+'.csv')).read_bytes()==(CROSS/(key+'.csv')).read_bytes()


if __name__=='__main__':
    main()
