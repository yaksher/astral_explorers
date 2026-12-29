"""Original decorative catalogue airframe artwork. Fictional visual units, no functional geometry."""
from pathlib import Path
from math import cos, sin, tau, sqrt
import argparse, struct, sys
import numpy as np
from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from art_seam import encode_seams

ROOT=Path(__file__).resolve().parent
N=40
# All dimensions below are invented artwork proportions, not real component dimensions.
RECORDS={
'39-sic-fin':('Decorative upright panel','plate', 'fin'),
'40-dove-cockpit':('Rounded civil cabin nose','loft','dove-cockpit'),
'40-dove-cabin':('Classic windowed cabin skin','loft','dove-cabin'),
'40-dove-lf':('Classic blank decorative body skin','loft','dove-blank'),
'40-atr-cockpit':('Broad modern civil cabin nose','loft','atr-cockpit'),
'40-atr-cabin':('Modern windowed cabin skin','loft','atr-cabin'),
'40-atr-lf':('Modern blank decorative body skin','loft','atr-blank'),
'43-skyhawk-wing':('Straight decorative side panel','plate','straight'),
'44-737-wing':('Swept-style decorative side panel','plate','swept'),
'45-cub-rudder':('Rounded upright tail artwork','plate','rudder'),
'46-archer-stabilator':('Wide low decorative tail artwork','plate','tail'),
'47-shuttle-elevon':('Broad angular decorative panel','plate','angular'),
'48-caravan-gear':('Single-wheel decorative exterior','gear','single'),
'48-dash8-gear':('Twin-wheel decorative exterior','gear','twin'),
'41-hf120':('Compact nacelle artwork','loft','compact-nacelle'),
'42-pw1524g':('Broad nacelle artwork','loft','broad-nacelle'),
'later-pt6a-140':('Classical propeller-nose artwork','prop','propeller-nose'),
}
IVORY=(227,224,209);GRAPHITE=(47,50,54);OCHRE=(171,133,74)

def unit(v):
    d=sqrt(sum(z*z for z in v));return tuple(z/d for z in v)

class Mesh:
    def __init__(self):self.v=[];self.i=[]
    def vertex(self,p,n,uv):
        self.v.append((*p,*unit(n),*uv,1));return len(self.v)-1
    def tri(self,a,b,c):self.i.extend((a,b,c))
    def quad(self,a,b,c,d):self.tri(a,b,c);self.tri(a,c,d)
    def encode(self):
        data=struct.pack('<4sIII',b'AEM1',len(self.v),len(self.i),1)+b''.join(struct.pack('<8fI',*v) for v in self.v)+struct.pack(f'<{len(self.i)}I',*self.i)+struct.pack('<I',1)
        validate(data);return data

def validate(data):
    magic,n,k,l=struct.unpack_from('<4sIII',data)
    assert magic==b'AEM1' and l==1 and k%3==0 and len(data)==16+36*n+4*k+4
    v=list(struct.iter_unpack('<8fI',data[16:16+n*36]));i=struct.unpack_from(f'<{k}I',data,16+n*36)
    assert all(x[-1]==1 and .99<=sum(y*y for y in x[3:6])<=1.01 for x in v)
    assert min(i)>=0 and max(i)<n
    for j in range(0,k,3):
        a,b,c=[v[t] for t in i[j:j+3]]
        u=[b[k]-a[k] for k in range(3)];w=[c[k]-a[k] for k in range(3)]
        cross=(u[1]*w[2]-u[2]*w[1],u[2]*w[0]-u[0]*w[2],u[0]*w[1]-u[1]*w[0])
        assert sum(cross[k]*(a[k+3]+b[k+3]+c[k+3]) for k in range(3))>0

def loft(m,rings,aspect=1.,offset=(0.,0.,0.),axis='y',n=N):
    # Cosmetic closed outer skin, separate opaque end plates, not interior geometry.
    def trans(p,direction=False):
        x,y,z=p
        if axis=='x':x,y,z=y,-x,z
        elif axis=='z':x,y,z=x,-z,y
        return (x+(0 if direction else offset[0]),y+(0 if direction else offset[1]),z+(0 if direction else offset[2]))
    base=len(m.v);ylo,yhi=rings[0][0],rings[-1][0]
    for q,(y,r) in enumerate(rings):
        vs=[]
        for j in (q-1,q):
            if 0<=j<len(rings)-1:
                y0,r0=rings[j];y1,r1=rings[j+1];vs.append(unit((y1-y0,-(r1-r0))))
        nr,ny=unit(tuple(sum(a[i] for a in vs) for i in range(2)))
        for j in range(n+1):
            t=tau*(j%n)/n;c,s=cos(t),sin(t)
            m.vertex(trans((r*c,y,aspect*r*s)),trans((nr*c,ny,nr*s/aspect),True),(j/n,.02+.74*(yhi-y)/(yhi-ylo)))
    for q in range(len(rings)-1):
        for j in range(n):
            a=base+q*(n+1)+j;b=a+1;d=a+n+1;c=d+1;m.quad(a,d,c,b)
    caps=[]
    for top in (False,True):
        y,r=rings[-1 if top else 0];sign=1 if top else -1
        center=len(m.v);cx=.125 if top else .375;cy=.875
        m.vertex(trans((0.,y,0.)),trans((0.,sign,0.),True),(cx,cy))
        start=len(m.v)
        for j in range(n):
            t=tau*j/n;c,s=cos(t),sin(t)
            m.vertex(trans((r*c,y,aspect*r*s)),trans((0.,sign,0.),True),(cx+.105*c,cy+.105*s))
        for j in range(n):
            a=start+j;b=start+(j+1)%n;m.tri(center,b,a) if top else m.tri(center,a,b)
        caps.append(start)
    return base,caps

def tube(length,r=.5):return [(-length/2,r*.94),(-length/2+.035,r), (length/2-.035,r),(length/2,r*.94)]

PROFILES={
'dove-cockpit':[(-.70,.47),(-.62,.50),(-.12,.50),(.20,.42),(.48,.30),(.60,.16),(.64,.08)],
'atr-cockpit':[(-.72,.48),(-.64,.50),(-.10,.50),(.23,.48),(.46,.36),(.59,.22),(.63,.12)],
'dove-cabin':tube(1.80),'dove-blank':tube(1.15),
'atr-cabin':tube(2.03),'atr-blank':tube(1.35),
'compact-nacelle':[(-.68,.38),(-.60,.45),(-.30,.50),(.44,.50),(.59,.46),(.64,.40)],
'broad-nacelle':[(-.54,.39),(-.48,.48),(-.20,.50),(.31,.50),(.48,.48),(.55,.43)],
'propeller-nose':[(-.69,.42),(-.63,.48),(.03,.50),(.42,.42),(.64,.25),(.71,.17)],
}

# Flat decorative silhouettes, not airfoils, aerodynamic geometry or interfaces.
OUTLINES={
'fin':[(-.49,-.33),(.48,-.33),(.35,.27),(-.19,.36)],
'straight':[(-.52,-.22),(.52,-.19),(.47,.25),(-.48,.30)],
'swept':[(-.60,-.30),(.62,-.06),(.55,.19),(-.28,.46),(-.48,.32)],
'rudder':[(-.30,-.43),(.32,-.42),(.39,.03),(.24,.39),(-.04,.48),(-.27,.23)],
'tail':[(-.62,-.24),(.62,-.24),(.49,.22),(-.48,.22)],
'angular':[(-.60,-.26),(.60,-.19),(.37,.34),(-.48,.32)],
}

def plate(m,outline,depth=.07,offset=(0.,0.,0.),angle=0.):
    # Beveled closed art slab with flat broad faces; no engineered profile.
    center=np.mean(outline,axis=0);P=np.array(outline,dtype=float);n=len(P)
    area=sum(P[i,0]*P[(i+1)%n,1]-P[(i+1)%n,0]*P[i,1] for i in range(n))
    if area<0:P=P[::-1]
    def tr(v,d=False):
        x,y,z=v;c,s=cos(angle),sin(angle);x,y=x*c-y*s,x*s+y*c
        return (x+(0 if d else offset[0]),y+(0 if d else offset[1]),z+(0 if d else offset[2]))
    mn=P.min(axis=0);mx=P.max(axis=0)
    def uv(p):return tuple(.06+.65*(p-mn)/(mx-mn))
    normals=[]
    for j in range(n):
        a=P[j]-P[j-1];b=P[(j+1)%n]-P[j]
        normals.append(unit((a[1]/np.linalg.norm(a)+b[1]/np.linalg.norm(b),-a[0]/np.linalg.norm(a)-b[0]/np.linalg.norm(b))))
    base=len(m.v)
    for z,inset,nz in [(-depth/2,.86,-.7),(-depth*.23,1.,-.25),(depth*.23,1.,.25),(depth/2,.86,.7)]:
        for j,p in enumerate(P):
            q=center+(p-center)*inset;nx,ny=normals[j]
            m.vertex(tr((*q,z)),tr((nx,ny,nz),True),uv(q))
    for k in range(3):
        for j in range(n):
            a=base+k*n+j;b=base+k*n+(j+1)%n;c=b+n;d=a+n;m.quad(a,b,c,d)
    for top in (False,True):
        z=depth/2 if top else -depth/2;sign=1 if top else -1
        base=len(m.v);m.vertex(tr((*center,z)),tr((0,0,sign),True),uv(center))
        for p in P:
            q=center+(p-center)*.86;m.vertex(tr((*q,z)),tr((0,0,sign),True),uv(q))
        for j in range(n):
            a=base+1+j;b=base+1+(j+1)%n;m.tri(base,a,b) if top else m.tri(base,b,a)


def make_mesh(family,style):
    m=Mesh();seams=None
    if family=='loft':
        rings=PROFILES[style];base,caps=loft(m,rings,aspect=.91 if 'dove' in style else 1.)
        # For circular fictional tube skins only: end rim visual metadata.
        if style in ('atr-cabin','atr-blank'):
            def run(first,count,normal):return dict(first=first,count=count,weight=1.,normal=normal)
            seams=dict(version=1,lower=dict(radius=.5,runs=[run(0,2*(N+1),'radial'),run(caps[0],N,'cap')]),upper=dict(radius=.5,runs=[run(2*(N+1),2*(N+1),'radial'),run(caps[1],N,'cap')]))
    elif family=='plate':plate(m,OUTLINES[style])
    elif family=='gear':
        # A generic dark wheel artwork and blunt decorative upright; no
        # actuators, suspension joints, axle specification or functional details.
        positions=[-.26,.26] if style=='twin' else [0.]
        for x in positions:loft(m,tube(.19,.32),offset=(x,-.15,0),axis='x',n=28)
        if style=='twin':
            # Blunt graphic connector closes the silhouette; not a joint,
            # axle or suspension reconstruction.
            loft(m,tube(.52,.09),offset=(0.,-.15,0),axis='x',n=20)
        loft(m,tube(.75,.075),offset=(0.,.20,0),n=20)
    elif family=='prop':
        loft(m,PROFILES[style]);
        # Original flat petal silhouette on a decorative exterior disc;
        # deliberately no twist, pitch, airfoil, hub internals or sizing.
        for i in range(3):
            start=len(m.v)
            plate(m,[(-.07,.05),(.07,.05),(.13,.54),(-.10,.60)],.035,angle=tau*i/3)
            for j in range(start,len(m.v)):
                x,y,z,nx,ny,nz,u,v,layer=m.v[j]
                m.v[j]=(x,z+.76,-y,nx,nz,-ny,u,v,layer)
    return m,seams

def texture(family,style):
    yy,xx=np.mgrid[0:512,0:512]
    tone=1.4*np.sin(tau*xx/64)+2*np.sin(tau*yy/512)+((xx*17+yy*31+xx*yy*7)%7-3)*.55
    img=Image.fromarray(np.uint8(np.clip(np.array(IVORY)[None,None,:]+tone[:,:,None],0,255))) .convert('RGBA')
    d=ImageDraw.Draw(img)
    # Body/cap atlas, stylized seams and restrained trim. Window placement
    # is graphic rhythm only, not real cabin layout or equipment counts.
    if family in ('loft','prop','gear'):
        for y in (22,70,325,367):d.line((0,y,511,y),fill=(184,179,163,255),width=2)
        for x in range(0,512,128):d.line((x,22,x,367),fill=(210,205,186,255),width=1)
        if 'dove' in style or 'atr' in style:
            d.rectangle((0,205,511,215),fill=(*GRAPHITE,255))
            d.rectangle((0,216,511,219),fill=(*OCHRE,255))
            if 'cockpit' in style:
                # Broad fictional glazing patches, not real windscreen layout.
                for x in (93,221,349,477):
                    half=23 if 'dove' in style else 31
                    d.rounded_rectangle((x-half,72,x+half,143),radius=8 if 'dove' in style else 3,fill=(*GRAPHITE,255),outline=(106,112,115,255),width=2)
                    if 'atr' in style:d.line((x,75,x,140),fill=(170,174,171,255),width=2)
            if 'cabin' in style:
                for x in (112,368):
                    for y in range(46,342,48 if 'dove' in style else 41):
                        d.rounded_rectangle((x-14,y,x+14,y+23),radius=5,fill=(*GRAPHITE,255),outline=(112,117,120,255),width=2)
                        d.line((x-10,y+3,x+9,y+3),fill=(135,146,148,255),width=1)
            if 'blank' in style:
                for x in (112,368):d.rectangle((x-15,180,x+15,200),fill=(*OCHRE,255))
        elif 'nacelle' in style or 'propeller' in style:
            d.rectangle((0,30,511,58),fill=(*GRAPHITE,255));d.rectangle((0,59,511,64),fill=(*OCHRE,255))
            d.rectangle((0,330,511,390),fill=(130,132,128,255))
            if 'broad' in style:d.rectangle((0,192,511,205),fill=(*GRAPHITE,255))
        else:
            d.rectangle((0,10,511,382),fill=(*GRAPHITE,255));d.rectangle((0,140,511,240),fill=(87,90,89,255))
        # End-plate texture regions. Opaque motifs only, no machinery.
        for cx in (64,192):
            color=(*GRAPHITE,255) if ('nacelle' in style or family in ('gear','prop')) else (*IVORY,255)
            d.ellipse((cx-56,448-56,cx+56,448+56),fill=(*OCHRE,255));d.ellipse((cx-51,397,cx+51,499),fill=color)
            if 'nacelle' in style or 'propeller' in style:
                for t in range(0,360,60):d.arc((cx-40,408,cx+40,488),t,t+38,fill=(126,130,132,255),width=5)
                d.ellipse((cx-14,434,cx+14,462),fill=(101,104,105,255))
            if family=='gear':
                d.ellipse((cx-31,417,cx+31,479),fill=(142,143,139,255));d.ellipse((cx-13,435,cx+13,461),fill=(*GRAPHITE,255))
    else:
        d.rectangle((8,28,501,62),fill=(*GRAPHITE,255));d.rectangle((8,63,501,67),fill=(*OCHRE,255))
        if style in ('fin','angular','swept'):d.rectangle((270,40,333,385),fill=(*GRAPHITE,255))
        elif style in ('rudder','tail'):d.rectangle((42,40,91,385),fill=(*GRAPHITE,255))
        for y in (130,260,350):d.line((30,y,375,y),fill=(181,177,163,255),width=2)
        d.rectangle((115,284,150,290),fill=(*OCHRE,255))
    return img.tobytes()


def build(record,check=False):
    label,family,style=RECORDS[record];m,seams=make_mesh(family,style)
    d=ROOT/record
    data=m.encode();rgba=texture(family,style);assert len(rgba)==512*512*4 and all(x==255 for x in rgba[3::4])
    if check:
        assert (d/'model.aem').read_bytes()==data and (d/'1.rgba').read_bytes()==rgba,record
        if seams:assert (d/'seams.toml').read_bytes()==encode_seams(seams)
    else:
        d.mkdir(exist_ok=True);(d/'model.aem').write_bytes(data);(d/'1.rgba').write_bytes(rgba)
        if seams:(d/'seams.toml').write_bytes(encode_seams(seams))
    print(record,len(m.v),len(m.i)//3)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('ids',nargs='*',choices=list(RECORDS));p.add_argument('--check',action='store_true');a=p.parse_args()
    for record in a.ids or RECORDS:build(record,a.check)
