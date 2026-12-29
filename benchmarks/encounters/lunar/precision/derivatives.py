"""Post-search independent integer recheck of local footprint majorants."""
from itertools import product
from struct import unpack

from directed import I, ONE, TAU
from directed import atan, dot, mul, need, norm, rat, sub
from field import CORNERS, R, smooth, src

REACH = rat(5,2)
MIN = 1730000
P1,P2 = rat(1005,1000),rat(18,10**7)


def widen(x,r):
    return I(x.l-r.h,x.h+r.h)


def maximum(values):
    return max(values,key=lambda x:x.h)


def step(a,b,t):
    a,b = rat(a,100),rat(b,100)
    u = (t-a)/(b-a)
    if u.h<0 or u.l>ONE:
        return rat(0),rat(0)
    u = I(max(0,u.l),min(ONE,u.h))
    return (rat(3,2)-6*(u-rat(1,2)).sq())/(b-a),abs(6-12*u)/(b-a).sq()


def stencil(field,u):
    east = widen(atan(u[0]/u[1]),REACH/1700000)
    north = widen(-atan(u[2]/norm(u[:2])),REACH/1700000)
    need(abs(east).h<rat(1,5).l and abs(north).h<rat(1,10).l,'angles')
    with (src.DATA/'lunar-region.tile').open('rb') as f:
        _,width,_,_,lon,lat,spacing = unpack('<4sHHdddd',f.read(40))
    e,n,s = [rat(*x.as_integer_ratio()) for x in (lon,lat,spacing)]
    need(max(abs(east-e).l,abs(north-n).l)>(s*width*2/(5*R)).h,'survey')
    need(((2048*east/TAU+rat(2047,2)).cell(),
          (rat(1023,2)-2048*north/TAU).cell())==field.cell,'atlas')
    d = maximum(abs(x-field.grid[1][1]) for row in field.grid for x in row)
    return d*rat(15,2)/5000, d*(rat(48,5000**2)+rat(15,2*10**9))


def noise(key,seed,scale,box,posts):
    for bit in CORNERS:
        k = tuple(i+j for i,j in zip(key,bit))
        if k not in posts:
            posts[k] = rat(src.gradient_hash(*k,seed)*2,src.MASK)-1
    def diff(i,j=None):
        a = []
        for c in CORNERS:
            if c[i] or (j is not None and c[j]):
                continue
            def v(*axes):
                return posts[tuple(k+b+int(d in axes) for d,(k,b) in enumerate(zip(key,c)))]
            a.append(abs(v(i)-v() if j is None else v(i,j)+v()-v(i)-v(j)))
        return maximum(a)
    factors = [step(0,100,t-i) for t,i in zip(box,key)]
    first = norm([diff(i)*a for i,(a,b) in enumerate(factors)])
    rows = [diff(i)*b+sum(diff(i,j)*a*v for j,(v,w) in enumerate(factors) if j!=i)
            for i,(a,b) in enumerate(factors)]
    return first*P1*21/1000,(maximum(rows)*P1.sq()/scale+first*P2)*21/1000


def crater(site,seed,scale,q,u):
    h = src.gradient_hash(*site,seed)
    H = tuple(i+rat(((h>>(8*j))&255)*55,25500)-rat(275,1000)
              for j,i in enumerate(site))
    d = sub(H,q)
    if norm(d).l>(rat(39,100).sqrt()+P1*REACH/scale).h:
        return rat(0),rat(0)
    need((norm(d)+P1*REACH/scale).h<rat(7,10).l,'distance')
    radial = dot(d,u)
    radius = rat(56,1000)+rat(184,1000)*rat(h>>24,255).sq()
    a,b = rat(7,10)/MIN,3*norm(H)/(MIN**2)
    c,e = (rat(R,scale)+rat(14,10))/MIN,8*norm(H)/(MIN**2)
    strength = abs(widen(radial,a*REACH))
    t = widen(norm(sub(d,mul(u,radial))),c*REACH)/radius
    f,g = step(23,52,strength)
    S = 1-smooth(rat(23,100),rat(52,100),I(strength.l,strength.l))
    j,k = step(16,100,t)
    p,r = map(maximum,zip(step(74,100,t),step(100,140,t)))
    one = j*19/100+p*49/1000
    floor = max(t.l,rat(16,100).l)
    two = maximum((k*19/100+r*49/1000,one/I(floor,floor)))
    x,y = one*c/radius,two*(c/radius).sq()+one*e/radius
    s = scale*radius
    return s*(S*x+f*a*19/100),s*(S*y+2*x*f*a+(g*a.sq()+f*b)*19/100)


def check_bounds(m,meter):
    rho = norm(m.C)
    need((rho-REACH).l>MIN*ONE and (rho+REACH).h<1740000*ONE,'shell')
    u = mul(m.C,rat(1)/rho)
    grad,hess = stencil(m.field,u)
    hashes = 0
    for scale,seed in ((14000,43),(3150,83),(675,67),(155,23),
                       (6500,16),(1450,57),(330,114),(85,31),(21,19)):
        q = mul(u,rat(R,scale))
        box = [widen(x,P1*REACH/scale) for x in q]
        cells = list(product(*(range(x.l//ONE,x.h//ONE+1) for x in box)))
        if scale in (14000,3150,675,155):
            sites = {tuple(i+j for i,j in zip(cell,c)) for cell in cells for c in CORNERS}
            hashes += len(sites)
            for key in sorted(sites):
                g,k = crater(key,seed,scale,q,u)
                grad,hess = grad+g,hess+k
        else:
            posts = {}
            terms = [noise(key,seed,scale,box,posts) for key in cells]
            hashes += len(posts)
            grad += maximum(g for g,_ in terms)
            hess += maximum(k for _,k in terms)
    height = rho-R-m.read(m.C,meter,'probe')
    all_h = widen(height,grad*REACH)
    need(-12000*ONE<all_h.l and all_h.h<13000*ONE,'clamp')
    slope = (1+grad.sq()).sqrt()
    K = hess+rat(1,MIN)
    need(105*slope.h<150*ONE and 105*K.h<100*m.k.l,'directed-derivative')
    return dict(gradient_verify=slope.h/ONE,K_verify=K.h/ONE,verify_hashes=hashes)
