"""After the detector, recertify time by a cold, shifted, whole-disk cover."""
from directed import ONE, add, mul, need, norm, rat, sub
from detect import Count
from derivatives import check_bounds
from model import NS

K = rat(6,100)
W = rat(18,100)


def cover(m,t,meter):
    # Repeat the axial test at a different step with more conservative K and W.
    slopes = []
    for axis in m.basis:
        d = mul(axis,rat(1,100))
        slopes.append((m.read(add(m.C,d),meter,'probe')-m.read(sub(m.C,d),meter,'probe'))*50)
    span = K*rat(251,100)+rat(1,10**6)
    need((slopes[0]-span).l>rat(79,100).h and (norm(slopes[1:])+span).h<W.l,'audit-basis')
    need(all((W*d).h<rat(79,100).l for d in m.tapers),'audit-profile')
    floors,leaves = [],0
    for s in m.shapes:
        cache = {}
        def value(r,a):
            site = (s.key,r,(a+1/128)%1 if r else 0.)
            if site not in cache:
                cache[site] = m.gap(t,site,meter).l
            return cache[site]
        stack = [(0.,1.,i/16,(i+1)/16) for i in range(16)]
        floor = 100*ONE
        while stack:
            l,r,a,b = stack.pop()
            x = min(value(u,v) for u in (l,r) for v in (a,b))
            # 6.284 > tau. No interpolated time estimates or queue state.
            dr = s.radius*rat(*(r-l).as_integer_ratio())
            da = rat(6284,1000)*rat(*(b-a).as_integer_ratio())
            R = s.radius*rat(*r.as_integer_ratio())
            radial = (K*dr.sq()/8).h
            arc = ((W*R+K*R.sq())*da.sq()/8).h
            if x>radial+arc:
                floor = min(floor,x-radial-arc)
                leaves += 1
                continue
            need(x>0 and r-l>2**-32 and b-a>2**-32,'audit-floor')
            # Quads until either coordinate dominates by at least 4x.
            mid,side = (l+r)/2,(a+b)/2
            radii = [(l,r)] if arc>4*radial else [(l,mid),(mid,r)]
            angles = [(a,b)] if radial>4*arc else [(a,side),(side,b)]
            stack.extend((x,y,u,v) for x,y in radii for u,v in angles)
        floors.append(floor)
    return floors,leaves


def independent(m,search,case,held,c):
    witness,site = search.upper
    meter = Count(50000)
    m.setup(meter)
    charges = check_bounds(m,meter)
    start = 0 if m.increasing else search.lo
    floors,leaves = cover(m,start,meter)
    out = dict(case=case,epoch_ns=start,leaves=leaves,
               **{'floor%d_nm'%i:v*NS/ONE for i,v in enumerate(floors)})
    t0 = c.field.calls
    if site:
        y = m.gap(witness,site,meter)
        x = m.gap(start,site,meter)
        assert x.l>0 and y.h<0
        assert float(held['lo_s'])*NS<=witness and float(held['hi_s'])*NS>=start
        # Whole minimum can't fall faster than 1 m/s. Witness decreases throughout.
        low = min(floors)*NS/ONE - (witness-start)
        high = x.h*NS/ONE
        dtime = witness-start <= 1000
        dspace = low>=-1e6 and high<=1e6
        out.update(upper_ns=witness,hi_lower_nm=y.l*NS/ONE,hi_upper_nm=y.h*NS/ONE,
                   time_gate=dtime,space_gate=dspace,lower_nm=low,upper_nm=high,
                   held_lo_us=float(held['lo_s'])*1e6,held_hi_us=float(held['hi_s'])*1e6)
        for label,t in [('front',start),('upper',witness)]:
            # Reconstruct the same material coordinates separately in binary64.
            from trial import bodies
            i,r,a = site
            b = bodies(c)[i]
            q = b.point(-b.height/2,b.bottom*r,a)
            g = c.values(t/NS,[q])[0]
            out[label+'_reader_nm'] = g*NS
            out[label+'_dense_nm'] = c.dense(t/NS)[0]*NS
            out[label+'_patch_mm'] = c.tangent(t/NS)[0]*1e3
            assert abs(g-(x if label=='front' else y).mid())<1e-6
        out['patch_within'] = out['upper_patch_mm']>=-.18
        out['executable'] = 'unresolved' if out['upper_reader_nm']>=-1000 else 'requires-prefix'
    else:
        assert held["reference"]=="clear" and m.increasing
        out.update(time_gate='NA',space_gate='NA',executable='NA')
    out.update(**charges,check_slots=meter.total(),check_probe=meter.probe,check_material=meter.material,
               reader_calls=c.field.calls-t0)
    return out
