"""Original decorative shell art, normalized game-art coordinates; not engineering geometry."""
from pathlib import Path
from math import cos, sin, sqrt, tau
import argparse
import struct
import tomllib
import json

ROOT = Path(__file__).resolve().parent
N = 48
# Soft decorative bevels close a simple stylized cylinder; no internal or functional detail.
RINGS = [(0.,.46),(.015,.49),(.035,.50),(.965,.50),(.985,.49),(1.,.46)]


def unit(v):
    d = sqrt(sum(x*x for x in v))
    return tuple(x/d for x in v)


def mesh():
    vertices, indices = [], []
    for i,(y,r) in enumerate(RINGS):
        inc = []
        for j in (i-1,i):
            if 0 <= j < len(RINGS)-1:
                y0,r0=RINGS[j]; y1,r1=RINGS[j+1]
                inc.append(unit((y1-y0, -(r1-r0))))
        nr,ny=unit(tuple(sum(v[i] for v in inc) for i in range(2)))
        for j in range(N+1):
            t=tau*(j%N)/N; co,si=cos(t),sin(t)
            vertices.append((r*co,y,r*si,nr*co,ny,nr*si,j/N,.04+(1-y)*.86,1))
    for i in range(len(RINGS)-1):
        for j in range(N):
            a=i*(N+1)+j;b=a+1;d=a+N+1;c=d+1
            indices.extend((a,d,c,a,c,b))
    # End plates are deliberately flat opaque cosmetic closures, not fittings.
    for top in (False,True):
        y,r=RINGS[-1 if top else 0]; sign=1. if top else -1.
        base=len(vertices); v=.94 if top else .98
        vertices.append((0.,y,0.,0.,sign,0.,.5,v,1))
        for j in range(N):
            t=tau*j/N
            vertices.append((r*cos(t),y,r*sin(t),0.,sign,0.,.5,v,1))
        for j in range(N):
            a=base+1+j;b=base+1+(j+1)%N
            indices.extend((base,b,a) if top else (base,a,b))
    return vertices,indices


def texture():
    out=bytearray()
    for py in range(512):
        v=py/512
        for px in range(512):
            u=px/512
            # Art-only rolled ivory/graphite panels. Alternating long upper
            # panels and offset lower roll blocks are an original motif.
            p=(v-.04)/.86
            sector=px//64
            dark=(.09 < p < .25 and sector%2==0) or (.77 < p < .93 and sector%2==1) or .43 < p < .47
            if v>=.92:
                rgb=(197,194,179) if v<.96 else (58,60,62)
            else:
                rgb=(42,44,46) if dark else (228,224,207)
                # Narrow decorative ochre accent and subtle seams; no functional markings.
                if .465 <= p <= .470 or .735 <= p <= .739:
                    rgb=(156,123,75)
                if any(abs(p-t)<.002 for t in (.06,.255,.39,.48,.61,.74,.94)):
                    rgb=tuple(int(c*.84) for c in rgb)
                if px%128==0 and .26<p<.74:
                    rgb=tuple(int(c*.90) for c in rgb)
                # Small original fictional-lettering mark, not a real
                # agency logo or operational marking (5x7 pixel glyphs).
                glyphs=(('01110','10001','10001','11111','10001','10001','10001'),
                        ('11111','10000','10000','11110','10000','10000','11111'))
                mx,my=21-(px-95),py-264
                if 0<=mx<22 and 0<=my<14:
                    glyph=mx//12;gx=(mx%12)//2;gy=my//2
                    if glyph<2 and gx<5 and glyphs[glyph][gy][gx]=='1': rgb=(64,63,58)
                if 119<=px<121 and 264<=py<278: rgb=(156,123,75)
                grain=((px*17+py*31+px*py*7)%7)-3
                tone=1.5*sin(tau*u*8)+grain*.5+2*sin(tau*p)
                rgb=tuple(max(0,min(255,round(c+tone))) for c in rgb)
            out.extend((*rgb,255))
    return bytes(out)


def visual_envelope():
    # Existing game-only visual envelope. No engineering values are
    # authored here, and the source manifest is read-only.
    manifest=tomllib.loads((ROOT.parents[1]/'parts.toml').read_text())
    spec=next(p for p in manifest['parts'] if p['name']=='SIC')
    return float(spec['width']),float(spec['height'])


def exported_mesh():
    vertices,indices=mesh();w,h=visual_envelope()
    out=[]
    for x,y,z,nx,ny,nz,u,v,layer in vertices:
        normal=unit((nx/w,ny/h,nz/w))
        out.append((x*w,(y-.5)*h,z*w,*normal,u,v,layer))
    return out,indices


def seams_metadata():
    # End runs are visual metadata only. The side crease, bevel and
    # coincident decorative cap rim may straighten together. Cap centre
    # vertices retain their authored positions and normals.
    w,_=visual_envelope()
    radius=struct.unpack('<f',struct.pack('<f',w/2))[0]
    side=3*(N+1)
    cap_base=len(RINGS)*(N+1)
    def run(first,count,normal):
        return dict(first=first,count=count,weight=1.0,normal=normal)
    return dict(version=1,
        lower=dict(radius=radius,runs=[run(0,side,'radial'),run(cap_base+1,N,'cap')]),
        upper=dict(radius=radius,runs=[run(side,side,'radial'),run(cap_base+N+2,N,'cap')]))


def write_assets():
    vertices, indices=exported_mesh(); tex=texture()
    data=struct.pack('<4sIII',b'AEM1',len(vertices),len(indices),1)
    data+=b''.join(struct.pack('<8fI',*v) for v in vertices)
    data+=struct.pack(f'<{len(indices)}I',*indices)+struct.pack('<I',1)
    (ROOT/'model.aem').write_bytes(data);(ROOT/'1.rgba').write_bytes(tex)
    (ROOT/'seams.json').write_text(json.dumps(seams_metadata(),indent=2)+'\n')
    validate(data,tex)
    print(f'{len(vertices)} vertices, {len(indices)//3} triangles, {len(data)} mesh bytes, {len(tex)} texture bytes')


def validate(data,tex):
    magic,n,k,m=struct.unpack_from('<4sIII',data)
    assert magic==b'AEM1' and m==1 and k%3==0 and len(data)==16+36*n+4*k+4
    assert len(tex)==512*512*4 and all(a==255 for a in tex[3::4])
    vs=list(struct.iter_unpack('<8fI',data[16:16+n*36]))
    ids=struct.unpack_from(f'<{k}I',data,16+n*36)
    assert all(0.99<=sum(x*x for x in v[3:6])<=1.01 and v[-1]==1 for v in vs)
    assert min(ids)>=0 and max(ids)<n
    # Check outward triangle orientation against the averaged display normal.
    for i in range(0,k,3):
        a,b,c=(vs[j] for j in ids[i:i+3])
        u=[b[j]-a[j] for j in range(3)];v=[c[j]-a[j] for j in range(3)]
        face=(u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0])
        assert sum(face[j]*(a[j+3]+b[j+3]+c[j+3]) for j in range(3))>0
    w,h=visual_envelope()
    assert all(abs(v[0])<=.50001*w and abs(v[1])<=.50001*h and abs(v[2])<=.50001*w for v in vs)
    assert struct.unpack_from('<I',data,len(data)-4)==(1,)


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check',action='store_true',help='verify saved assets and exact deterministic regeneration')
    args=parser.parse_args()
    if args.check:
        data=(ROOT/'model.aem').read_bytes();tex=(ROOT/'1.rgba').read_bytes();validate(data,tex)
        vs,ids=exported_mesh(); expected=struct.pack('<4sIII',b'AEM1',len(vs),len(ids),1)+b''.join(struct.pack('<8fI',*v) for v in vs)+struct.pack(f'<{len(ids)}I',*ids)+struct.pack('<I',1)
        assert data==expected and tex==texture()
        assert json.loads((ROOT/'seams.json').read_text())==seams_metadata()
        print('Exact regeneration and AEM1 structural validation passed.')
    else: write_assets()
