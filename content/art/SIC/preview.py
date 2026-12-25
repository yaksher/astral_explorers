"""Neutral two-view art proof rendered from the generated mesh and RGBA map."""
from pathlib import Path
import struct
import numpy as np
from PIL import Image, ImageDraw, ImageFont
from math import sin,cos,radians

ROOT=Path(__file__).resolve().parent
SS=2
W,H=1040*SS,900*SS


def unit(x): return x/np.linalg.norm(x)


def mesh_data(mesh):
    magic,n,k,m=struct.unpack_from('<4sIII',mesh)
    assert magic==b'AEM1' and m==1
    data=np.array([v[:8] for v in struct.iter_unpack('<8fI',mesh[16:16+n*36])])
    ids=np.array(struct.unpack_from(f'<{k}I',mesh,16+n*36)).reshape(-1,3)
    return data,ids

def render_vertices(data,ids,tex,yaw,center,canvas,depth,*, y_center=465, span=700, scale=None, elevation=12, focus=(0.,0.,0.)):
    angle=radians(yaw);el=radians(elevation)
    view=unit(np.array([sin(angle)*cos(el),sin(el),cos(angle)*cos(el)]))
    right=unit(np.cross([0.,1.,0.],view));up=unit(np.cross(view,right))
    pos=data[:,:3]-np.asarray(focus);norm=data[:,3:6];uv=data[:,6:8]
    projected=np.stack((pos@right,pos@up,pos@view),axis=1)
    if scale is None:
        scale=span*SS/(projected[:,1].max()-projected[:,1].min())
    else:
        scale*=SS
    xy=np.stack((center*SS+projected[:,0]*scale,y_center*SS-projected[:,1]*scale),axis=1)
    height,width=depth.shape
    light=unit(-.60*right+.85*up+.65*view)
    z=projected[:,2]
    for tri in ids:
        p=xy[tri];a,b,c=p
        xmin=max(0,int(np.floor(p[:,0].min())));xmax=min(width-1,int(np.ceil(p[:,0].max())))
        ymin=max(0,int(np.floor(p[:,1].min())));ymax=min(height-1,int(np.ceil(p[:,1].max())))
        if xmin>xmax or ymin>ymax:continue
        xx,yy=np.meshgrid(np.arange(xmin,xmax+1)+.5,np.arange(ymin,ymax+1)+.5)
        den=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
        if abs(den)<1e-9:continue
        w0=((b[1]-c[1])*(xx-c[0])+(c[0]-b[0])*(yy-c[1]))/den
        w1=((c[1]-a[1])*(xx-c[0])+(a[0]-c[0])*(yy-c[1]))/den
        w2=1-w0-w1
        zz=w0*z[tri[0]]+w1*z[tri[1]]+w2*z[tri[2]]
        region=depth[ymin:ymax+1,xmin:xmax+1]
        mask=(w0>=-1e-7)&(w1>=-1e-7)&(w2>=-1e-7)&(zz>region)
        if not mask.any():continue
        weights=np.stack((w0[mask],w1[mask],w2[mask]),axis=1)
        ns=weights@norm[tri]; ns/=np.linalg.norm(ns,axis=1,keepdims=True)
        us=weights@uv[tri]
        ix=np.floor(us[:,0]*512).astype(int)%512;iy=np.floor(us[:,1]*512).astype(int)%512
        color=tex[iy,ix,:3].astype(float)/255
        # Soft studio key, neutral fill and a slight broad highlight.
        diffuse=np.maximum(0,ns@light)
        highlight=np.maximum(0,ns@unit(light+view))**18
        lit=np.clip(color*(.57+.47*diffuse[:,None])+.055*highlight[:,None],0,1)
        region[mask]=zz[mask]
        canvas[ymin:ymax+1,xmin:xmax+1][mask]=np.uint8(lit*255+.5)


def render(mesh,tex,yaw,center,canvas,depth):
    data,ids=mesh_data(mesh)
    render_vertices(data,ids,tex,yaw,center,canvas,depth)


if __name__=='__main__':
    mesh=(ROOT/'model.aem').read_bytes();tex=np.frombuffer((ROOT/'1.rgba').read_bytes(),dtype=np.uint8).reshape(512,512,4)
    y=np.linspace(0,1,H)[:,None,None]; bg=np.array([43,48,55])[None,None,:]*(1-y)+np.array([25,29,34])[None,None,:]*y
    canvas=np.broadcast_to(bg,(H,W,3)).copy().astype(np.uint8)
    depth=np.full((H,W),-np.inf)
    render(mesh,tex,20,280,canvas,depth);render(mesh,tex,72,760,canvas,depth)
    im=Image.fromarray(canvas).resize((1040,900),Image.Resampling.LANCZOS);draw=ImageDraw.Draw(im)
    try:
        big=ImageFont.truetype('DejaVuSans.ttf',27);small=ImageFont.truetype('DejaVuSans.ttf',15)
    except OSError: big=small=ImageFont.load_default()
    draw.text((40,28),'S-IC  /  EXTERIOR ART STUDY',font=big,fill=(228,227,219))
    draw.text((40,64),'Original stylized skin · neutral game-model proof',font=small,fill=(157,165,173))
    draw.text((216,848),'QUARTER VIEW',font=small,fill=(170,178,184))
    draw.text((700,848),'ALTERNATE VIEW',font=small,fill=(170,178,184))
    im.save(ROOT/'preview.png')
