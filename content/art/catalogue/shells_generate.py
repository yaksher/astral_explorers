#!/usr/bin/env python3
"""Original fictional exterior artwork, not a hardware or functional model.

Only names/IDs inform broad exterior styling. No catalogue specification,
engineering measurements, mechanical details, or internal features are read.
AEM objects are normalized display sculptures, Y-up, closed blank ends.
"""
import argparse
import hashlib
import math
import struct
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
SIDE = 512
SEG = 48
# All profiles are *invented* art units. Their radii are not hardware sizes.
# ID, silhouette, arbitrary visual color theme, motifs, panels, trim styling.
ROWS = [
    ('18-electron', 'slender', 'carbon', 'cuffs', 8, 'copper'),
    ('18-electron-upper', 'slim_round', 'carbon', 'waist', 6, 'silver'),
    ('18-falcon', 'slender_broad', 'snow', 'cuffs', 10, 'graphite'),
    ('18-falcon-upper', 'short_round', 'snow', 'lower', 8, 'gold'),
    ('19-sii', 'drum', 'ivory', 'blocks', 12, 'graphite'),
    ('19-centaur', 'short_round', 'silver', 'waist', 12, 'gold'),
    ('18-game-small', 'medium', 'ivory', 'cuffs', 6, 'copper'),
    ('18-game-medium', 'medium_broad', 'ivory', 'blocks', 10, 'gold'),
    ('19-game-medium', 'drum', 'snow', 'waist', 8, 'copper'),
    ('20-gr1', 'pod', 'silver', 'cuffs', 6, 'gold'),
    ('20-rcs', 'pill', 'graphite', 'waist', 4, 'silver'),
    ('20-surveyor', 'small_pod', 'ivory', 'lower', 6, 'copper'),
    ('20-mars', 'pod', 'copperfoil', 'blocks', 8, 'silver'),
    ('20-lm-ascent', 'soft_drum', 'silver', 'blocks', 8, 'gold'),
    ('20-lm-descent', 'platform', 'copperfoil', 'lower', 8, 'graphite'),
    ('20-service', 'soft_drum', 'snow', 'cuffs', 12, 'silver'),
    ('21-lvsa', 'taper', 'ivory', 'blocks', 14, 'gold'),
    ('21-strut', 'bar', 'silver', 'cuffs', 4, 'graphite'),
    ('22-lightband', 'collar', 'silver', 'waist', 16, 'gold'),
    ('22-falcon', 'collar_long', 'snow', 'cuffs', 14, 'graphite'),
    ('23-shuttle', 'soft_block', 'copperfoil', 'waist', 6, 'graphite'),
    ('24-atlas-lpf', 'fairing_broad', 'snow', 'lower', 8, 'silver'),
    ('22-electron', 'collar_long', 'carbon', 'lower', 8, 'copper'),
    ('22-sic', 'collar', 'ivory', 'blocks', 16, 'graphite'),
    ('22-sii', 'taper', 'snow', 'waist', 10, 'graphite'),
    ('24-electron', 'fairing', 'carbon', 'lower', 6, 'silver'),
]
# A few distinct closed silhouettes; each curve interpolates monotone art keys.
PROFILES = {
    'slender':        [(0,.110),(.04,.135),(.92,.135),(.97,.129),(1,.113)],
    'slim_round':     [(0,.17),(.06,.205),(.85,.205),(.96,.18),(1,.15)],
    'slender_broad':  [(0,.151),(.055,.175),(.92,.175),(.98,.161),(1,.15)],
    'short_round':    [(0,.23),(.08,.27),(.84,.27),(.96,.25),(1,.22)],
    'drum':           [(0,.345),(.06,.39),(.94,.39),(1,.345)],
    'medium':         [(0,.18),(.055,.224),(.93,.224),(1,.18)],
    'medium_broad':   [(0,.255),(.07,.295),(.93,.295),(1,.255)],
    'pod':            [(0,.105),(.04,.19),(.18,.33),(.82,.33),(.96,.19),(1,.105)],
    'pill':           [(0,.105),(.12,.25),(.30,.31),(.70,.31),(.88,.25),(1,.105)],
    'small_pod':      [(0,.10),(.12,.20),(.85,.20),(1,.10)],
    'soft_drum':      [(0,.30),(.10,.38),(.89,.38),(1,.30)],
    'platform':       [(0,.365),(.13,.475),(.73,.475),(.95,.36),(1,.31)],
    'taper':          [(0,.43),(.07,.47),(.23,.43),(.75,.29),(.93,.245),(1,.22)],
    'bar':            [(0,.065),(.05,.085),(.18,.062),(.82,.062),(.95,.085),(1,.065)],
    'collar':         [(0,.39),(.08,.46),(.19,.47),(.81,.47),(.92,.46),(1,.39)],
    'collar_long':    [(0,.245),(.08,.29),(.90,.29),(1,.245)],
    'soft_block':     [(0,.27),(.20,.45),(.80,.45),(1,.27)],
    'fairing_broad':  [(0,.38),(.08,.43),(.46,.43),(.62,.38),(.79,.27),(.95,.11),(1,.035)],
    'fairing':        [(0,.22),(.065,.255),(.5,.255),(.72,.195),(.93,.09),(1,.025)],
}
PALETTE = {
    'ivory':(225,226,216), 'snow':(231,234,235), 'silver':(164,178,188),
    'carbon':(52,59,66), 'graphite':(77,87,96), 'gold':(179,151,90),
    'copper':(169,117,82), 'copperfoil':(179,147,88),
}


def profile_sample(points, y):
    # Piecewise cubic Hermite with monotonic derivatives at internal keys.
    slopes = [(b[1]-a[1])/(b[0]-a[0]) for a,b in zip(points,points[1:])]
    deriv = [slopes[0]]
    for a,b in zip(slopes,slopes[1:]):
        deriv.append(0.0 if a*b <= 0 else 2*a*b/(a+b))
    deriv.append(slopes[-1])
    k = next((i for i in range(len(points)-1) if y <= points[i+1][0]),len(points)-2)
    y0,r0=points[k]; y1,r1=points[k+1]
    d=y1-y0; t=(y-y0)/d; m0=deriv[k]; m1=deriv[k+1]
    r=(2*t**3-3*t*t+1)*r0+(t**3-2*t*t+t)*d*m0+(-2*t**3+3*t*t)*r1+(t**3-t*t)*d*m1
    slope=((6*t*t-6*t)*r0+(3*t*t-4*t+1)*d*m0+(-6*t*t+6*t)*r1+(3*t*t-2*t)*d*m1)/d
    return r,slope


# Purely invented profile sizes chosen for silhouette contrast within a 1-unit box.
HEIGHT = {'slim_round':.78,'short_round':.73,'drum':.84,'pod':.69,'pill':.61,
          'small_pod':.57,'soft_drum':.67,'platform':.39,'taper':.58,'collar':.27,
          'collar_long':.49,'soft_block':.43}
# Shared stylistic profiles may have distinct decorative display proportions.
VARIANT = {'19-centaur':(.90,.86),'19-game-medium':(.90,.88),
           '20-mars':(.90,.92),'20-service':(.85,1.12),
           '22-sii':(.91,.91),'22-sic':(.95,1.20),'22-electron':(.77,.83)}


def mesh(ident,shape):
    points = PROFILES[shape]
    radial,vertical=VARIANT.get(ident,(1.,1.))
    height=HEIGHT.get(shape,1.)*vertical
    ys = sorted(set([i/24 for i in range(25)] + [p[0] for p in points]))
    # Cosmetic elliptic silhouette for small enclosure sculptures; not a fit.
    squash = .68 if shape == 'soft_block' else .88 if shape == 'pod' else 1.
    verts=[]; indices=[]
    for y in ys:
        r,slope = profile_sample(points,y); r*=radial; slope*=radial/height
        for k in range(SEG+1):
            c=math.cos(math.tau*(k%SEG)/SEG); s=math.sin(math.tau*(k%SEG)/SEG)
            n=math.sqrt(c*c+slope*slope+(s/squash)**2)
            verts.append((r*c,y*height,r*s*squash,c/n,-slope/n,s/squash/n,k/SEG,y,1))
    stride=SEG+1
    for i in range(len(ys)-1):
        for j in range(SEG):
            a=i*stride+j; b=a+stride
            indices.extend((a,b,b+1,a,b+1,a+1))
    for y,sign in [(0,-1),(1,1)]:
        r,_=profile_sample(points,y); r*=radial; base=len(verts)
        v=.025 if y==0 else .975
        verts.append((0,y*height,0,0,sign,0,.22,v,1))
        for j in range(SEG):
            c=math.cos(math.tau*j/SEG); s=math.sin(math.tau*j/SEG)
            verts.append((r*c,y*height,r*s*squash,0,sign,0,.22,v,1))
        for j in range(SEG):
            a=base+1+j; b=base+1+(j+1)%SEG
            indices.extend((base,a,b) if sign<0 else (base,b,a))
    raw=bytearray(struct.pack('<4sIII',b'AEM1',len(verts),len(indices),1))
    for vert in verts: raw.extend(struct.pack('<8fI',*vert))
    raw.extend(struct.pack(f'<{len(indices)}I',*indices)); raw.extend(struct.pack('<I',1))
    return bytes(raw),ys


def texture(row):
    _,shape,theme,motif,panels,accent = row
    y,x=np.mgrid[:SIDE,:SIDE]; u=(x+.5)/SIDE; v=(y+.5)/SIDE
    def smooth(a,b,p):
        t=np.clip((p-a)/(b-a),0,1); return t*t*(3-2*t)
    def band(a,b,feather=.003): return smooth(a-feather,a+feather,v)*(1-smooth(b-feather,b+feather,v))
    base=np.asarray(PALETTE[theme],float); silver=np.asarray(PALETTE['silver'],float)
    trim=np.asarray(PALETTE[accent],float); dark=np.asarray(PALETTE['graphite'],float)*.65
    col=np.broadcast_to(base,(SIDE,SIDE,3)).copy()
    def blend(color,mask):
        nonlocal col
        col += (color-col)*mask[...,None]
    collars=np.maximum(band(0,.055),band(.945,1.))
    blend(silver if theme!='silver' else dark,.81*collars)
    blend(dark,np.maximum(band(.058,.074),band(.925,.941)))
    if motif=='cuffs':
        blend(trim,np.maximum(band(.11,.143),band(.86,.882)))
    elif motif=='waist':
        blend(trim,band(.455,.520)*.77); blend(dark,np.maximum(band(.445,.451),band(.524,.532)))
    elif motif=='lower':
        blend(trim,band(.112,.169)*.90); blend(dark,band(.177,.186)*.72)
    else:
        blend(trim,np.maximum(band(.118,.165),band(.825,.859))*.65)
        block=((np.floor(u*panels)%2)==0)*band(.18,.33)*.36
        blend(dark,block)
    p=(u*panels+.5)%1-.5
    seam=(4*np.exp(-((p-.017)/.014)**2)-10*np.exp(-((p+.012)/.011)**2))*(1-collars)
    if theme=='carbon':
        grain=2*np.sin(math.tau*(u*92+v*132))*np.sin(math.tau*(u*92-v*132))
    elif theme=='copperfoil':
        grain=2.8*np.sin(math.tau*(u*29+v*47))*np.sin(math.tau*(u*47-v*29))
    else:
        grain=1.5*np.sin(math.tau*(u*51+v*67))*np.sin(math.tau*(u*71-v*39))
    brushed=1.4*np.sin(math.tau*v*97)*collars
    col += (seam+grain+brushed+1.6*np.cos(math.tau*u*panels))[...,None]
    rgba=np.empty((SIDE,SIDE,4),np.uint8); rgba[:,:,:3]=np.clip(np.rint(col),0,255); rgba[:,:,3]=255
    rgba[:,-1]=rgba[:,0]
    return rgba.tobytes()


def validate(data,rgba,ys):
    magic,n,ni,layers=struct.unpack_from('<4sIII',data)
    if (magic,layers)!=(b'AEM1',1) or ni%3 or len(data)!=16+n*36+ni*4+4:
        raise ValueError('bad AEM framing')
    if len(rgba)!=SIDE*SIDE*4:
        raise ValueError('bad texture length')
    tex=np.frombuffer(rgba,dtype=np.uint8).reshape(SIDE,SIDE,4)
    if not (np.all(tex[:,:,3]==255) and np.array_equal(tex[:,0],tex[:,-1]) and np.ptp(tex[:,:,:3])>0):
        raise ValueError('invalid opacity/seam')
    records=np.frombuffer(data,dtype=np.dtype([('f','<f4',(8,)),('mat','<u4')]),count=n,offset=16)
    v=records['f'].astype(float); ids=np.frombuffer(data,dtype='<u4',count=ni+1,offset=16+n*36)
    if not (ids[-1]==1 and np.all(ids[:-1]<n) and np.all(records['mat']==1) and np.all(np.isfinite(v))):
        raise ValueError('bad vertex, index or map')
    if not (np.all(v[:,1]>=0) and np.all(v[:,1]<=1) and np.all(v[:,0]**2+v[:,2]**2<=.500001**2) and np.all(v[:,6:]>=0) and np.all(v[:,6:]<=1)):
        raise ValueError('outside normalized art envelope')
    if not np.allclose(np.sum(v[:,3:6]**2,axis=1),1,rtol=0,atol=2e-6): raise ValueError('nonunit normal')
    for k in range(len(ys)):
        a,b=v[k*(SEG+1)],v[k*(SEG+1)+SEG]
        if not (np.array_equal(a[:6],b[:6]) and a[6]==0 and b[6]==1 and a[7]==b[7]): raise ValueError('UV seam')
    body=len(ys)*(SEG+1)
    for end,k in enumerate((0,len(ys)-1)):
        cap=body+end*(SEG+1)+1; shell=k*(SEG+1)
        if not np.array_equal(v[cap:cap+SEG,:3],v[shell:shell+SEG,:3]):
            raise ValueError('closed cap silhouette does not match shell')
    tri=ids[:-1].reshape(-1,3); p=v[tri,:3]
    cross=np.cross(p[:,1]-p[:,0],p[:,2]-p[:,0]); normals=v[tri,3:6].sum(axis=1)
    if np.any(np.sum(cross*cross,axis=1)<=1e-15) or np.any(np.sum(cross*normals,axis=1)<=0): raise ValueError('triangle winding')
    return v,tri


def render(v,tri,rgba,size=360):
    side=size*2
    tex=np.frombuffer(rgba,dtype=np.uint8).reshape(SIDE,SIDE,4)[...,:3].astype(float)/255.
    toward=np.array([1.5,.92,2.6]); toward/=np.linalg.norm(toward)
    right=np.cross([0.,1.,0.],toward);right/=np.linalg.norm(right); up=np.cross(toward,right)
    local=v[:,:3]-[0,(v[:,1].min()+v[:,1].max())*.5,0]; scale=side*.73
    screen=np.column_stack((side*.5+scale*(local@right),side*.48-scale*(local@up),local@toward))
    yy,xx=np.mgrid[:side,:side]; fade=np.clip(1-((xx-side*.5)**2+(yy-side*.42)**2)/(side*.8)**2,0,1)
    img=np.stack([23+25*fade,32+28*fade,43+31*fade],axis=-1); depth=np.full((side,side),-np.inf)
    key=np.array([-.66,.88,.82]); key/=np.linalg.norm(key); fill=np.array([.95,.27,-.22]);fill/=np.linalg.norm(fill)
    half=key+toward;half/=np.linalg.norm(half)
    for ix in tri:
        p=screen[ix]; lo=np.maximum(0,np.floor(p[:,:2].min(axis=0)).astype(int));hi=np.minimum(side-1,np.ceil(p[:,:2].max(axis=0)).astype(int))
        if np.any(lo>hi):continue
        X,Y=np.meshgrid(np.arange(lo[0],hi[0]+1)+.5,np.arange(lo[1],hi[1]+1)+.5)
        a,b,c=p; denominator=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
        if abs(denominator)<1e-10:continue
        w0=((b[1]-c[1])*(X-c[0])+(c[0]-b[0])*(Y-c[1]))/denominator
        w1=((c[1]-a[1])*(X-c[0])+(a[0]-c[0])*(Y-c[1]))/denominator;w2=1-w0-w1
        z=w0*a[2]+w1*b[2]+w2*c[2]; region=depth[lo[1]:hi[1]+1,lo[0]:hi[0]+1]
        mask=(w0>=-1e-9)&(w1>=-1e-9)&(w2>=-1e-9)&(z>region)
        if not np.any(mask):continue
        weights=np.stack([w0[mask],w1[mask],w2[mask]],axis=-1)
        n=weights@v[ix,3:6];n/=np.linalg.norm(n,axis=1,keepdims=True)
        uv=np.clip(weights@v[ix,6:8],0,1)*(SIDE-1); tx,ty=uv[:,0],uv[:,1]
        x0,y0=tx.astype(int),ty.astype(int);x1,y1=np.minimum(x0+1,SIDE-1),np.minimum(y0+1,SIDE-1)
        u0,v0=(tx-x0)[:,None],(ty-y0)[:,None]
        color=(tex[y0,x0]*(1-u0)+tex[y0,x1]*u0)*(1-v0)+(tex[y1,x0]*(1-u0)+tex[y1,x1]*u0)*v0
        diffuse=.32+.74*np.maximum(0,n@key)+.18*np.maximum(0,n@fill);spec=.15*np.maximum(0,n@half)**26
        rgb=np.clip((color**2.2*diffuse[:,None]+spec[:,None])**(1/2.2),0,1)
        img[lo[1]:hi[1]+1,lo[0]:hi[0]+1][mask]=rgb*255;region[mask]=z[mask]
    return Image.fromarray(np.clip(np.rint(img),0,255).astype(np.uint8),'RGB').resize((size,size),Image.Resampling.LANCZOS)


def batch(number,out,verify=False):
    # Five groups of 6,5,5,5,5; each can be regenerated independently.
    ranges=[(0,6),(6,11),(11,16),(16,21),(21,26)]
    start,end=ranges[number-1]; selected=ROWS[start:end]
    cell=340; sheet=Image.new('RGB',(3*cell,2*(cell+53)+46),(24,32,43)); draw=ImageDraw.Draw(sheet)
    font=ImageFont.load_default(size=19);small=ImageFont.load_default(size=15)
    draw.text((16,12),f'CATALOGUE / EXTERIOR STUDIES {number:02d}    |    fictional display art',fill=(226,232,237),font=font)
    for idx,row in enumerate(selected):
        ident,shape,*_=row; aem,ys=mesh(ident,shape); rgba=texture(row); v,tri=validate(aem,rgba,ys)
        dst=out/ident
        if not verify: dst.mkdir(parents=True,exist_ok=True)
        if verify:
            if (dst/'model.aem').read_bytes()!=aem or (dst/'1.rgba').read_bytes()!=rgba:
                raise ValueError(f'{ident}: generated bytes differ')
        else:
            (dst/'model.aem').write_bytes(aem); (dst/'1.rgba').write_bytes(rgba)
        x=(idx%3)*cell; y=(idx//3)*(cell+53)+46
        sheet.paste(render(v,tri,rgba,cell),(x,y));draw.text((x+12,y+cell+8),ident,fill=(218,227,233),font=font)
        draw.text((x+12,y+cell+27),f'{len(v)} verts / {len(tri)} tris',fill=(142,161,176),font=small)
        print(ident,len(v),len(tri),hashlib.sha256(aem).hexdigest(),hashlib.sha256(rgba).hexdigest(),flush=True)
    sheet_path=out/f'shells-contact-{number}.png'
    if verify:
        import io
        buffer=io.BytesIO(); sheet.save(buffer,format='PNG')
        if sheet_path.read_bytes()!=buffer.getvalue():
            raise ValueError('generated contact sheet bytes differ')
    else:
        sheet.save(sheet_path)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--batch',type=int,choices=range(1,6),required=True);p.add_argument('--out',type=Path,default=HERE);p.add_argument('--verify',action='store_true');args=p.parse_args()
    args.out.mkdir(parents=True,exist_ok=True);batch(args.batch,args.out,args.verify)

if __name__=='__main__': main()
