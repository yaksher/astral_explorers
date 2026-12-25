"""Conservative scenery-only proxy predicate, *not* a host implementation."""
import math, struct, collections, pathlib

def excluded(s):
    # Strict input envelope so all float shader intermediates remain finite;
    # preserve the old dispatch for anything outside this normal chart range.
    if s[2] != 2.: return None
    w,h,cx,cy,f=s[0],s[1],s[16],s[17],s[18]
    x,y,z,r,depth,key=s[35],s[36],s[37],s[38],s[29],s[42]
    if not all(math.isfinite(v) for v in (w,h,cx,cy,f,x,y,z,r,depth,key)):return None
    if not (64<=w<=8192 and 64<=h<=8192 and 0<=cx<=w and 0<=cy<=h and 32<=f<=32768 and 1000<=r<=1e12 and 0<=depth<=1e12 and 0<=key<=32767 and key==int(key) and int(key)&127<=19): return None
    if max(abs(x),abs(y),abs(z))>1e18:return None
    # Use the actual shader's Earth depth override, not physical model depth.
    if int(key)&127==0:depth=70000.
    top=r+depth
    # Padded chart half-spaces include every full-resolution point and all
    # low-resolution texture-center sample coordinates; +/-4px is far more
    # than f32 rounding on these bounded dimensions/lenses.
    xmin=(-cx-4.)/f;xmax=(w-cx+4.)/f
    ymin=(cy-h-4.)/f;ymax=(cy+4.)/f
    planes=[(0.,0.,1.),(1.,0.,-xmin),(-1.,0.,xmax),(0.,1.,-ymin),(0.,-1.,ymax)]
    # Large numerical slack: 16 times outer radius, and another 1% of
    # camera-relative coordinate L1 magnitude. Exact conservative *geometric*
    # statement given in qualification; native numerical validation separate.
    margin=16*top + .01*(abs(x)+abs(y)+abs(z))
    result=[]
    for a,b,c in planes:
        d=-(a*x+b*y+c*z)/math.sqrt(a*a+b*b+c*c)
        if d>margin:result.append((d/margin,d,margin))
    return max(result) if result else None

if __name__=='__main__':
    raw=pathlib.Path('scenes.bin').read_bytes();fmt='<4B92f';r=struct.calcsize(fmt);assert len(raw)%r==0
    counts=collections.defaultdict(lambda:[0,0]); hits=[];miss=[]
    for i,row in enumerate(struct.iter_unpack(fmt,raw)):
        body,air,zoom,_=row[:4];s=row[4:];hit=excluded(s)
        for k in ('ALL','airless' if not air else 'atmospheric',f'body{body}',f'zoom{zoom}'):
            counts[k][0]+=1;counts[k][1]+=bool(hit)
        if hit:hits.append((hit[0],i,body,zoom,s))
        else:miss.append((i,body,zoom,s))
    for k,(n,h) in counts.items():print(k,n,h,round(100*h/n,2))
    print('lowest guard margin ratio',min(x[0] for x in hits),'highest',max(x[0] for x in hits))
    hits.sort(key=lambda x:x[0]);print('lowest hit',hits[0][:4], 'highest hit',hits[-1][:4]);print('total records',len(raw)//r)
    # Preserve lowest-margin diverse focus positives and a nonempty negative.
    chosen=[];bodies=set()
    for ratio,i,b,z,s in hits:
        if b not in bodies:
            chosen.append((i,b,z,s));bodies.add(b)
    # Include 4 lowest-margin fixtures plus one highest margin; choose a
    # focused Earth unexcluded control with directly visible atmosphere.
    samples=[(x[1],x[2],x[3],x[4]) for x in hits[:4]+hits[-1:]]+chosen
    neg=next(x for x in miss if x[1]==0)
    unique={x[0]:x for x in samples};unique[neg[0]]=neg
    with open('chosen-scenes.bin','wb') as f:
        for i,b,z,s in unique.values():f.write(struct.pack('<I92f',int(excluded(s) is not None),*s))
    print('positive/negative fixture records',len(unique)-1,1)
