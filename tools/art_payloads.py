#!/usr/bin/env python3
"""Original stylized civilian catalogue exteriors; geometry is fictional art.
No stock gameplay dimensions, internal machinery or mechanical interfaces.
"""
from __future__ import annotations
import argparse
import hashlib
import math
from pathlib import Path
import struct
import sys
import tomllib

import numpy as np
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "content/art/catalogue"
sys.path.insert(0, str(ROOT / "content/art/SIVB"))
from generate import render_panel  # shared neutral art rasterizer, not simulation

BATCHES = [
    ["26-marco", "27-voyager-bus", "28-friendship7", "29-columbia", "30-eagle-cabin", "31-mercury-ringsail"],
    ["31-apollo-ringsail", "32-perseverance-battery", "33-sojourner-deck", "34-hubble-sa3", "35-mmrtg", "36-hubble-wheels"],
    ["25-dragon", "25-ida2", "37-surveyor", "38-eagle", "later-sojourner-wheel", "later-perseverance-wheel"],
    ["later-nstar", "later-columbus", "later-iss-oru", "later-mastcam-z", "later-voyager-hga", "later-canadarm2"],
]
# Texture tiles are artistic colors and motifs, not materials or engineering.
PALETTE = [
    (217,216,203), (167,173,170), (57,65,74), (167,145,91),
    (194,191,174), (48,69,96), (76,82,84), (225,222,209),
    (126,132,133), (33,46,65), (181,161,113), (76,70,66),
    (201,202,192), (111,118,121), (149,151,141), (211,208,195),
]
IVORY,SILVER,GRAPHITE, GOLD, CLOTH, BLUE, DARK, WHITE, GREY, GLASS, OCHRE, RUBBER, PANEL, TRIM, FABRIC, LIGHT = range(16)


def texture(key):
    """RGBA atlas with original repetitive visual motifs; row order increases V."""
    seed = int.from_bytes(hashlib.sha256(key.encode()).digest()[:2], "little")
    rgba = np.zeros((512,512,4),dtype=np.uint8)
    rgba[...,3] = 255
    v,u=np.indices((128,128))
    palette=list(PALETTE)
    if key=="later-perseverance-wheel":
        palette[RUBBER]=(151,155,153)  # stylized pale metallic exterior
    for tile,base in enumerate(palette):
        x,y=(tile%4)*128,(tile//4)*128
        tone=2*np.sin((u+seed%13)*.15)+1.8*np.cos((v+seed%17)*.11)+.7*np.sin((u+v)*.7)
        rgba[y:y+128,x:x+128,:3]=np.clip(np.array(base)+tone[...,None],0,255)
    im=Image.fromarray(rgba,"RGBA");d=ImageDraw.Draw(im)
    for tile in range(16):
        x,y=(tile%4)*128,(tile//4)*128
        base=palette[tile]
        dark=tuple(max(0,c-24) for c in base)+(255,)
        light=tuple(min(255,c+14) for c in base)+(255,)
        if tile in (BLUE,):
            for i in range(8,128,16):
                d.line((x+i,y+2,x+i,y+125), fill=(107,132,154,255))
                d.line((x+2,y+i,x+125,y+i), fill=(96,116,141,255))
        elif tile in (PANEL,IVORY,SILVER,GOLD,OCHRE):
            d.rectangle((x+7,y+7,x+120,y+120),outline=dark,width=1)
            d.line((x+9,y+9,x+118,y+9),fill=light)
            for xx in (x+12,x+115):
                for yy in (y+12,y+115):d.ellipse((xx-1,yy-1,xx+1,yy+1),fill=dark)
        elif tile in (CLOTH,FABRIC):
            for i in range(12,128,24):d.line((x+4,y+i,x+123,y+i),fill=dark)
        elif tile == RUBBER:
            for i in range(8,128,16):d.line((x+i,y+3,x+i,y+124),fill=dark,width=2)
        elif tile == GLASS:
            d.rectangle((x+4,y+4,x+123,y+123),outline=light,width=2)
            d.line((x+14,y+25,x+110,y+25),fill=light,width=1)
    return np.asarray(im).copy()


def uv(tile,u,v):
    # Leave tile gutters so bilinear sampling cannot bleed other palettes.
    return (((tile%4)*128+3+122*u)/512, ((tile//4)*128+3+122*v)/512)


def rot(axis):
    # Local Y-up to a decorative display axis, not an articulation model.
    if axis == "y":return np.eye(3)
    if axis == "x":return np.array([[0,1,0],[-1,0,0],[0,0,1]],float)
    if axis == "z":return np.array([[1,0,0],[0,0,-1],[0,1,0]],float)
    raise ValueError(axis)


class Mesh:
    def __init__(self):self.v=[];self.i=[]
    def vertex(self,p,n,tile,u,v,center,matrix):
        pos=matrix@np.array(p)+np.array(center)
        normal=matrix@np.array(n);normal/=np.linalg.norm(normal)
        self.v.append((*pos,*normal,*uv(tile,u,v),1))
        return len(self.v)-1
    def lathe(self, profile, tile, center=(0,0,0), cap=None, segments=40, axis="y"):
        """Closed decorative round contour; profile is a fictional local silhouette."""
        mat=rot(axis);start=len(self.v);stride=segments+1
        lo,hi=profile[0][0],profile[-1][0]
        maxr=max(r for y,r in profile)
        for j,(y,r) in enumerate(profile):
            left,right=profile[max(j-1,0)],profile[min(j+1,len(profile)-1)]
            slope=(right[1]-left[1])/(right[0]-left[0])
            color=tile[j] if isinstance(tile,list) else tile
            # Use a single tile per lathe side to avoid cross-tile UV interpolation.
            assert not isinstance(tile,list)
            for k in range(stride):
                th=math.tau*(k%segments)/segments;c,s=math.cos(th),math.sin(th)
                self.vertex((r*c,y,r*s),(c,-slope,s),color,k/segments,(y-lo)/(hi-lo),center,mat)
        for j in range(len(profile)-1):
            for k in range(segments):
                a=start+j*stride+k;b=a+stride
                self.i.extend((a,b,b+1,a,b+1,a+1))
        for top in [False,True]:
            y,r=profile[-1 if top else 0];n=1 if top else -1
            color=tile if cap is None else cap
            base=self.vertex((0,y,0),(0,n,0),color,.5,.5,center,mat)
            for k in range(segments):
                th=math.tau*k/segments;c,s=math.cos(th),math.sin(th)
                self.vertex((r*c,y,r*s),(0,n,0),color,.5+.47*c,.5+.47*s,center,mat)
            for k in range(segments):
                a,b=base+1+k,base+1+(k+1)%segments
                self.i.extend((base,b,a) if top else (base,a,b))
    def cylinder(self,r,h,tile,center=(0,0,0),cap=None,axis="y",segments=32):
        b=min(h*.14,r*.13)
        self.lathe([(-h/2,r-b),(-h/2+b*.55,r-b*.25),(-h/2+b,r),
                    (h/2-b,r),(h/2-b*.55,r-b*.25),(h/2,r-b)],tile,center,cap,segments,axis)
    def box(self,w,h,d,tile,center=(0,0,0),cap=None,axis="y"):
        """Rounded rectangle skin with smooth curve normals, caps separate."""
        hx,hz=w/2,d/2;b=.16*min(hx,hz); edge=min(h*.20,b)
        outline=[]
        for corner in range(4):
            mid=corner*math.pi/2+math.pi/4
            cx=math.copysign(hx-b,math.cos(mid));cz=math.copysign(hz-b,math.sin(mid))
            for j in range(5):
                th=corner*math.pi/2+j*math.pi/8;c,s=math.cos(th),math.sin(th)
                outline.append((cx+b*c,cz+b*s,c,s))
        m=len(outline);mat=rot(axis);start=len(self.v)
        rings=[(-h/2,.94),(-h/2+edge,.995),(h/2-edge,.995),(h/2,.94)]
        for j,(y,r) in enumerate(rings):
            left,right=rings[max(0,j-1)],rings[min(len(rings)-1,j+1)]
            slope=(right[1]-left[1])*min(hx,hz)/(right[0]-left[0])
            for k in range(m+1):
                x,z,c,s=outline[k%m]
                self.vertex((r*x,y,r*z),(c,-slope,s),tile,k/m,(y+h/2)/h,center,mat)
        stride=m+1
        for j in range(3):
            for k in range(m):
                a=start+j*stride+k;bb=a+stride
                self.i.extend((a,bb,bb+1,a,bb+1,a+1))
        for top in [False,True]:
            y,r=rings[-1 if top else 0];n=1 if top else -1;color=tile if cap is None else cap
            base=self.vertex((0,y,0),(0,n,0),color,.5,.5,center,mat)
            for x,z,_,_ in outline:
                self.vertex((r*x,y,r*z),(0,n,0),color,.5+.47*x/hx,.5+.47*z/hz,center,mat)
            for k in range(m):
                a,bb=base+1+k,base+1+(k+1)%m
                self.i.extend((base,bb,a) if top else (base,a,bb))
    def normalized(self):
        p=np.array(self.v,dtype=float);lo=p[:,:3].min(0);hi=p[:,:3].max(0)
        p[:,:3]=(p[:,:3]-(lo+hi)*.5)/max(hi-lo)
        return [tuple(v[:8])+ (int(v[8]),) for v in p],self.i


def box_pair(m, colors=(IVORY,GRAPHITE)):
    for x in (-.23,.23):
        m.box(.39,.64,.57,colors[0],(x,0,0),colors[1])
        m.box(.38,.085,.55,colors[1],(x,.29,0),SILVER)


def make(key):
    m=Mesh()
    if key=="26-marco":
        m.box(.55,.72,.48,GOLD,cap=SILVER)
        m.box(.60,.09,.53,GRAPHITE,(0,.31,0),IVORY)
        for x in (-.49,.49):m.box(.43,.05,.53,TRIM,(x,.19,0),BLUE)
        m.box(.28,.055,.30,GRAPHITE,(0,.02,.25),GLASS,axis="z")
    elif key=="27-voyager-bus":
        m.cylinder(.45,.46,OCHRE,segments=10,cap=SILVER)
        m.cylinder(.46,.075,GRAPHITE,(0,.20,0),SILVER,segments=10)
        m.cylinder(.46,.065,TRIM,(0,-.20,0),GOLD,segments=10)
        for a in range(4):
            t=math.tau*a/4;x,z=.425*math.cos(t),.425*math.sin(t)
            m.box(.22,.06,.26,GRAPHITE,(x,0,z),PANEL,axis="x" if a%2==0 else "z")
    elif key=="28-friendship7":
        m.lathe([(-.49,.32),(-.46,.40),(-.38,.43),(-.25,.41),(.19,.25),(.35,.19),(.43,.15),(.49,.12)],GRAPHITE,cap=SILVER)
        m.cylinder(.41,.06,SILVER,(0,-.40,0),GRAPHITE)
        m.cylinder(.18,.05,TRIM,(0,.39,0),SILVER)
        m.box(.18,.05,.20,GLASS,(0,.04,.32),DARK,axis="z")
    elif key=="29-columbia":
        m.lathe([(-.40,.46),(-.35,.50),(-.25,.48),(-.05,.37),(.19,.23),(.32,.16),(.37,.11)],SILVER,cap=GRAPHITE)
        m.cylinder(.48,.05,GRAPHITE,(0,-.34,0),DARK)
        for x in (-.12,.12):m.box(.12,.045,.14,GLASS,(x,.06,.31),DARK,axis="z")
    elif key=="30-eagle-cabin":
        m.box(.62,.62,.59,IVORY,cap=SILVER)
        m.box(.72,.28,.66,GOLD,(0,-.17,0),OCHRE)
        m.box(.61,.14,.52,SILVER,(0,.34,0),GRAPHITE)
        for x in (-.16,.16):m.box(.19,.065,.22,GLASS,(x,.10,.30),GRAPHITE,axis="z")
        for x in (-.33,.33):m.box(.10,.40,.36,OCHRE,(x,-.07,0),GOLD)
    elif key=="31-mercury-ringsail":
        m.lathe([(-.30,.26),(-.27,.38),(-.16,.42),(.15,.42),(.26,.36),(.30,.24)],CLOTH,cap=FABRIC)
        for y in (-.14,.14):m.cylinder(.425,.06,GRAPHITE,(0,y,0),TRIM)
    elif key=="31-apollo-ringsail":
        m.cylinder(.48,.10,SILVER,(0,-.24,0),GRAPHITE)
        for i in range(3):
            t=i*math.tau/3
            c=(.245*math.cos(t),.03,.245*math.sin(t))
            m.cylinder(.21,.46,CLOTH,c,FABRIC)
            m.cylinder(.215,.045,TRIM,(c[0],-.05,c[2]),DARK)
    elif key=="32-perseverance-battery":
        box_pair(m,(IVORY,GRAPHITE))
        m.box(.88,.10,.64,SILVER,(0,-.31,0),TRIM)
    elif key=="33-sojourner-deck":
        m.box(.88,.12,.61,IVORY,cap=BLUE)
        m.box(.78,.045,.51,GRAPHITE,(0,.055,0),BLUE)
        for x in (-.41,.41):m.box(.07,.15,.64,TRIM,(x,0,0),SILVER)
    elif key=="34-hubble-sa3":
        for x in (-.42,0,.42):
            m.box(.38,.065,.82,TRIM,(x,0,0),BLUE)
        m.box(1.23,.09,.07,SILVER,(0,0,-.42),IVORY)
        m.box(1.23,.09,.07,SILVER,(0,0,.42),IVORY)
    elif key=="35-mmrtg":
        # An abstract sealed exterior casing only; no heat/fuel/internal model.
        m.cylinder(.31,.80,TRIM,cap=IVORY)
        for y in (-.24,0,.24):m.cylinder(.34,.055,SILVER,(0,y,0),TRIM)
        m.cylinder(.32,.075,GRAPHITE,(0,.35,0),SILVER)
    elif key=="36-hubble-wheels":
        m.box(.80,.10,.72,TRIM,(0,-.19,0),IVORY)
        for x in (-.22,.22):
            for z in (-.20,.20):
                m.cylinder(.19,.34,SILVER,(x,0,z),GRAPHITE)
                m.cylinder(.20,.055,TRIM,(x,.14,z),SILVER)
    elif key in ("25-dragon","25-ida2"):
        # Decorative blank circular fascia only, deliberately no mating
        # elements, guide features, interface specification or mechanism.
        m.cylinder(.49,.17,IVORY,cap=GRAPHITE)
        m.cylinder(.42,.09,SILVER,(0,.095,0),TRIM)
        m.cylinder(.33,.06,GRAPHITE,(0,.14,0),DARK)
        if key=="25-ida2":m.cylinder(.51,.075,TRIM,(0,-.09,0),SILVER)
        else:m.cylinder(.47,.055,GOLD,(0,-.08,0),IVORY)
    elif key in ("37-surveyor","38-eagle"):
        # Static decorative silhouettes, no hinge/actuation/contact model.
        wide=key=="38-eagle"
        m.box(.20 if wide else .15,.70,.17,SILVER,cap=IVORY)
        m.box(.26 if wide else .20,.15,.24,TRIM,(0,.28,0),GRAPHITE)
        if wide:m.box(.29,.24,.22,OCHRE,(0,-.08,0),GOLD)
        # Pose the closed decorative stem once for a readable silhouette;
        # this is an arbitrary art rotation, not articulated or functional.
        t=math.radians(18 if wide else 15);c,s=math.cos(t),math.sin(t)
        matrix=np.array([[c,-s,0],[s,c,0],[0,0,1]])
        m.v=[tuple(matrix@np.array(v[:3]))+tuple(matrix@np.array(v[3:6]))+v[6:] for v in m.v]
        m.cylinder(.28 if wide else .24,.10,(GOLD if wide else IVORY),(.11,-.36,0),SILVER)
    elif key in ("later-sojourner-wheel","later-perseverance-wheel"):
        wide=key=="later-perseverance-wheel"
        m.cylinder(.47,.31 if wide else .23,RUBBER,cap=TRIM,axis="x")
        for x in (-.14,.14):m.cylinder(.31,.07,SILVER,(x,0,0),GRAPHITE,axis="x")
        m.cylinder(.19,.34,TRIM,cap=IVORY,axis="x")
    elif key=="later-nstar":
        # Neutral closed outer housing; no propulsion details or open nozzle.
        m.cylinder(.38,.58,SILVER,cap=GRAPHITE)
        m.cylinder(.40,.08,GOLD,(0,-.25,0),TRIM)
        m.cylinder(.39,.07,IVORY,(0,.24,0),SILVER)
    elif key=="later-columbus":
        m.cylinder(.37,.92,IVORY,cap=SILVER)
        for y in (-.38,.38):m.cylinder(.39,.09,TRIM,(0,y,0),IVORY)
        m.box(.18,.06,.45,PANEL,(0,.0,.37),SILVER,axis="z")
    elif key=="later-iss-oru":
        m.box(.76,.57,.53,IVORY,cap=TRIM)
        m.box(.65,.08,.44,SILVER,(0,.28,0),GRAPHITE)
        for x in (-.32,.32):m.box(.09,.60,.55,GRAPHITE,(x,0,0),SILVER)
    elif key=="later-mastcam-z":
        for x in (-.24,.24):
            m.box(.40,.38,.43,SILVER,(x,0,0),GOLD)
            m.cylinder(.15,.09,GRAPHITE,(x,0,.24),GLASS,axis="z")
        m.box(.91,.13,.45,OCHRE,(0,-.22,0),TRIM)
    elif key=="later-voyager-hga":
        # Abstract decorative saucer silhouette, no antenna internals or RF design.
        m.lathe([(-.29,.14),(-.19,.18),(-.08,.30),(.06,.46),(.11,.49),(.14,.47),(.17,.40)],IVORY,cap=WHITE)
        m.cylinder(.18,.13,SILVER,(0,-.29,0),TRIM)
    elif key=="later-canadarm2":
        # Closed, static decorative segment silhouette. No joint model.
        m.cylinder(.12,.55,IVORY,(0,-.32,0),SILVER)
        for y in (-.54,-.04):m.cylinder(.18,.16,TRIM,(0,y,0),GRAPHITE)
        # A single fixed-angle artistic pose; no articulation or motion data.
        start=len(m.v)
        m.cylinder(.12,.55,IVORY,(0,.27,0),SILVER)
        m.cylinder(.18,.16,TRIM,(0,.51,0),GRAPHITE)
        m.box(.31,.13,.25,IVORY,(0,.58,0),SILVER)
        t=math.radians(-47);c,s=math.cos(t),math.sin(t)
        matrix=np.array([[c,-s,0],[s,c,0],[0,0,1]])
        m.v[start:]=[tuple(matrix@np.array(v[:3])+np.array([0,-.04,0]))+tuple(matrix@np.array(v[3:6]))+v[6:] for v in m.v[start:]]
    else:raise KeyError(key)
    return m.normalized()


def validate(v,i,tex):
    p=np.array(v);t=p[np.array(i).reshape(-1,3)]
    assert 0<len(v)<=3000 and 0<len(i)//3<=5000
    assert len(i)%3==0 and min(i)==0 and max(i)<len(v)
    assert np.all(np.isfinite(p)) and np.allclose(np.linalg.norm(p[:,3:6],axis=1),1,atol=1e-6)
    assert np.all(p[:,6:8]>=0) and np.all(p[:,6:8]<=1) and np.all(p[:,8]==1)
    assert np.all(np.abs(p[:,:3])<=.500001) and np.isclose(np.ptp(p[:,:3],axis=0).max(),1)
    cross=np.cross(t[:,1,:3]-t[:,0,:3],t[:,2,:3]-t[:,0,:3]);assert np.all(np.linalg.norm(cross,axis=1)>1e-10)
    assert np.all(np.sum(cross*t[:,:,3:6].mean(1),axis=1)>0),"triangle winding"
    assert tex.shape==(512,512,4) and np.all(tex[...,3]==255)


def export(key):
    folder=OUT/key;folder.mkdir(parents=True,exist_ok=True)
    tex=texture(key);v,i=make(key);validate(v,i,tex)
    blob=struct.pack("<4sIII",b"AEM1",len(v),len(i),1)+b"".join(struct.pack("<8fI",*p) for p in v)+struct.pack(f"<{len(i)}I",*i)+struct.pack("<I",1)
    (folder/"model.aem").write_bytes(blob);(folder/"1.rgba").write_bytes(tex.tobytes())
    (folder/".gitattributes").write_text("*.rgba binary\n")
    raw=(folder/"model.aem").read_bytes();magic,n,ni,l=struct.unpack_from("<4sIII",raw)
    assert magic==b"AEM1" and n==len(v) and ni==len(i) and l==1 and len(raw)==16+36*n+4*ni+4
    decoded=list(struct.iter_unpack("<8fI",raw[16:16+36*n]));idx=list(struct.unpack_from(f"<{ni}I",raw,16+36*n))
    assert idx==i and struct.unpack_from("<I",raw,len(raw)-4)==(1,)
    validate(decoded,idx,tex);assert (folder/"1.rgba").stat().st_size==512*512*4
    image=render_panel(decoded,idx,tex,34,22).resize((330,330),Image.Resampling.LANCZOS)
    image.save(folder/"preview.png")
    return n,ni//3,image


def names():
    catalogue=ROOT/"research/hardware/catalogue"
    return {r["id"]:(r["name"],group) for group in ("payloads","fittings","reserve") for r in tomllib.loads((catalogue/f"{group}.toml").read_text())["part"]}


def sheet(batch, rows, catalogue):
    img=Image.new("RGB",(1110,780),(27,34,44));d=ImageDraw.Draw(img)
    font=ImageFont.load_default(size=16);small=ImageFont.load_default(size=13)
    d.text((18,14),f"CIVILIAN CATALOGUE EXTERIORS  /  BATCH {batch}",fill=(232,234,229),font=font)
    for j,(key,n,t,pic) in enumerate(rows):
        x,y=(j%3)*370+20,(j//3)*365+43
        img.paste(pic,(x,y));label=catalogue[key][0]
        d.text((x,y+326),label,fill=(232,234,229),font=small)
        d.text((x,y+344),f"{key}  |  {n} verts / {t} tris",fill=(164,174,187),font=small)
    img.save(OUT/f"payload-fittings-reserve-batch-{batch}.png")


def coverage(catalogue):
    lines=["# Civilian payload, fitting and reserve exterior art coverage", "", "Original decorative meshes only, normalized fictional visual ratios. No actual dimensions, internal mechanisms, active hardware functions or runtime/manifest changes. Reserve entries are optional/nonpicker; uncertain/function-specific details are intentionally omitted. Docking faces are abstract fascia, landing-leg silhouettes static, MMRTG/NSTAR sealed generic outer housings. No seam metadata is inferred for these non-stock assets.", "", "| ID | Catalogue name | Scope | Vertices | Triangles |", "|---|---|---|---:|---:|"]
    ids=sum(BATCHES,[])
    assert len(ids)==len(set(ids))==24
    notes={"35-mmrtg":"sealed abstract exterior only", "later-nstar":"generic sealed housing; propulsion details omitted",
           "25-dragon":"blank decorative fascia; no mating design", "25-ida2":"blank decorative fascia; no mating design",
           "37-surveyor":"static exterior silhouette", "38-eagle":"static exterior silhouette",
           "later-canadarm2":"static posed art; no articulation"}
    for key in ids:
        p=OUT/key/"model.aem";name,group=catalogue[key]
        if p.exists():
            _,n,ni,_=struct.unpack_from("<4sIII",p.read_bytes());a,b=str(n),str(ni//3)
        else:a=b="pending"
        scope='optional/nonpicker' if group=='reserve' else group
        if key in notes:scope+='; '+notes[key]
        lines.append(f"| {key} | {name} | {scope} | {a} | {b} |")
    lines += ["", "Reproduce one batch: `python3 tools/art_payloads.py --batch N` (Python 3.11+, Pillow, NumPy). Each output directory contains one centered Y-up AEM1 mesh, one opaque 512² texture, and a neutral rendered preview. Atlas and shapes are original; not exact reproductions of real hardware. The model validator reads exported bytes and checks bounds, winding, indices, material and normals. Shared runtime activation and native in-game capture are separate."]
    (OUT/"payload-fittings-reserve-coverage.md").write_text("\n".join(lines)+"\n")


def main():
    p=argparse.ArgumentParser();p.add_argument("--batch",type=int,choices=range(1,5),required=True);a=p.parse_args()
    catalogue=names();rows=[]
    for key in BATCHES[a.batch-1]:
        n,t,img=export(key);rows.append((key,n,t,img));print(key,n,t)
    sheet(a.batch,rows,catalogue);coverage(catalogue)

if __name__=="__main__":main()
