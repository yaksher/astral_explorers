"""Run the bounded trial, then audit outputs against separate prior references."""
import math
import os
from pathlib import Path
import sys
from types import SimpleNamespace

from footprint import Bound, ROOT, local
from search import END, EPS, Search, TIERS

HERE = Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/'refine'))
import trial as old
from motion import carry

ref = old.ref


def run_case(label, shapes, read, origin, phase=0., **kw):
    if os.getenv('REVERSE_SOLIDS') == '1':
        shapes = shapes[::-1]
    for budget in TIERS:
        det = Search(shapes,read,origin,budget,phase,**kw)
        row = det.run()
        assert row['total'] <= budget
        row['retained_B'] = old.retained_bytes(SimpleNamespace(
            queries=det.cache,queue=det.pending,same_epoch=det.sources))
        row['feature'] = ''
        if row['solid'] != '':
            row['feature'] = 'rim' if row['radius_m']==det.bodies[row['solid']].bottom else 'cap'
        print(label,budget,row['status'],row['reason'],row['total'],
              row['prefix_s'],row['span_us'],flush=True)
        yield dict(case=label,budget=budget,**row),det


def controls(c):
    ordered = []
    z = 0.
    for s in reversed(old.bodies(c)):
        ordered.append(old.Frustum(s.key,(0.,0.,z+s.height/2),(0.,0.,1.),(1.,0.,0.),(0.,1.,0.),
                                   s.height,s.bottom,s.top))
        z += s.height
    for label in ('rest','rest-unmarked','near-level','near-known','separate','graze','tangent',
                  'shallow','approach'):
        read,d = old.flat(ordered[0],label if label!='near-known' else 'near-level')
        plane = Bound(0.,0.,d.acceleration) if d.level else None
        if label=='near-known':
            plane = Bound(.0001,0.,0.)
        for row,_ in run_case(label,ordered,read,(0.,0.,0.),plane=plane,local_moon=False):
            if label in ('rest','rest-unmarked','near-level','tangent'):
                assert row['status']=='unresolved'
            if label in ('graze','near-known','separate'):
                assert row['status']!='bracketed' and row['upper_s']==''
            if label in ('shallow','approach'):
                actual = .002 if label=='approach' else END/2-math.sqrt(.00001)
                assert row['status']!='clear' and row['prefix_s']<=actual
                assert not row['upper_s'] or actual<=row['upper_s']
            yield row


def check(c,label,name,row,bound):
    # Refine's reference rechecks consult crossing after the last cold tier.
    alias = dict(row,body=row['solid'],witness_s=row['upper_s'])
    r = old.verify_case(c,label,name,alias)
    if r['reference']!='clear':
        assert r['lo_s'] <= r['hi_s']
        assert row['prefix_s']<r['lo_s'] and row['upper_s']>=r['lo_s']
        r['lo_minus_prefix_us'] = (r['lo_s']-row['prefix_s'])*1e6
        r['upper_minus_hi_us'] = (row['upper_s']-r['hi_s'])*1e6
        r['witness_depth_um'] = -r['field_at_witness_m']*1e6
        clear = [v['lower_m'] for v in ref.OUT.get('cover',[])
                 if v['case']==label and v['interval']=='space']
        r['whole_lower_m'] = min(clear) if clear else ''
        if row['status']=='bracketed':
            dt = row['upper_s']-row['prefix_s']
            r['local_lower_m'] = -.53*bound.slope*dt-EPS
            r['local_upper_m'] = max(r['foot_front_m'],r['foot_m'])+EPS+114*dt*dt/8
            assert -.001 < r['local_lower_m'] < r['local_upper_m'] < .001
    return r


def main():
    if not __debug__:
        raise RuntimeError('Assertions required')
    for line in (HERE/'inputs.sha256').read_text().splitlines():
        digest, file = line.split()
        assert ref.digest(ROOT/file)==digest, file
    a = ref.arguments()
    a.out.mkdir(parents=True)
    for key in ('HOME','TMPDIR','XDG_DATA_HOME','XDG_CONFIG_HOME'):
        root = a.out/key
        root.mkdir()
        os.environ[key] = str(root)
    parity = []
    inputs = ref.authenticate(a.audit,a.bed,a.lunar,a.out)
    results,checks,bands,bounds,flat,sparse = [],[],[],[],[],[]
    for name,(poses,_) in inputs.items():
        src = a.bed/'prior'/name
        frame = ref.check.rows(src/'frame.csv')[0]
        assert frame['body']=='Moon' and float(frame['body_radius_m'])==1737400.
        assert len(poses[0])==3 and all(int(p['edited'])==int(p['revision'])==0 for p,_ in poses[0])
        origin = ref.vec(frame,'origin_')
        field = ref.Counted(a.audit/'sample',src,origin)
        try:
            original = ref.Coast(field,poses[0])
            ref.launch(name,original,poses)
            for label,c,phase in old.variants(original,name):
                def query(t,p):
                    return c.field.gap(t,ref.add(p,c.delta(t)))
                rel = ref.sub(c.v,ref.cross((0.,0.,field.omega),c.com))
                assert ref.norm(rel)<.501 and abs(field.omega)<2.7e-6
                assert ref.norm(c.v)<6 and 1.62 < ref.norm(c.a) < 1.63
                before = field.calls
                runs = list(run_case(label,old.bodies(c),query,c.com,phase,local_moon=True))
                assert field.calls-before==sum(row['reads'] for row,_ in runs)
                results.extend(row for row,_ in runs)
                row,det = runs[-1]
                assert all(d.sources==det.sources and d.bound==det.bound for _,d in runs)
                bounds.append(dict(case=label,atlas_x=det.cell[0],atlas_y=det.cell[1],
                                   slope=det.bound.slope,curvature_per_m=det.bound.curvature,
                                   check_error_m=det.height_error,axial_lower=det.up,
                                   transverse_upper=det.across,gradient_error=det.error,
                                   initial_rel_mps=ref.norm(rel),gravity_mps2=ref.norm(c.a)))
                if label==name:
                    for scale,cells,posts,active,h,g,k in det.sources:
                        bands.append(dict(case=name,scale_m=scale,cells=cells,posts=posts,
                                          craters=active,height_m=h,slope=g,curvature_per_m=k))
                checks.append(check(c,label,name,row,det.bound))
                if label==name:
                    sparse.extend(old.sparse_checks(c,name,row))
            # Extra source parity probes after the searches.
            # These sample the radius-2.49 m sphere in the rotating frame.
            for t in (0.,END):
                for axis in (original.axis,original.u,original.w):
                    for sign in (-1,1):
                        point = ref.add(original.com,ref.mul(axis,2.49*sign))
                        actual = field.gap(t,carry(point,field.omega*t))
                        _,value,_,_ = local(point,.001)
                        assert abs(actual-value) < EPS
                        parity.append(dict(case=name,t_s=t,x=point[0],y=point[1],z=point[2],
                                           read_m=actual,source_m=value,error_m=actual-value))
            if not flat:
                flat.extend(controls(original))
        finally:
            field.close()
    for key,rows in [('results',results),('comparison',checks),('bands',bands),
                     ('bounds',bounds),('flat',flat),('layouts',sparse),('parity',parity)]:
        old.write(a.out,key,rows)
    for key in ('identity','placement','compare','cover'):
        old.write(a.out,key,ref.OUT[key])
        if key!='cover':
            assert (a.out/(key+'.csv')).read_bytes()==(old.CROSS/(key+'.csv')).read_bytes()


if __name__=='__main__':
    main()
