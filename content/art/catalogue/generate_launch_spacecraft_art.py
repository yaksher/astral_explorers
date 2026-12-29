#!/usr/bin/env python3
"""Original abstract exterior props for the launch/spacecraft art catalogue.

All geometry is invented in dimensionless visual coordinates. Only the
catalogue record IDs are used to name the display props; no technical
reference geometry, dimensions, internal components, layouts or properties
are read. Every prop is a closed decorative shell, not an operative device.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import struct
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from art_seam import encode_seams

HERE = Path(__file__).resolve().parent
SIDE = 512
N = 48

# Artist-authored silhouette profiles (height, radius). No real measurements:
# all heights are one arbitrary visual unit, all radii at most half a unit.
# Each closed cap presents a simple uninterrupted exterior surface.
PROFILES = {
    "lantern": [(0,.31),(.035,.38),(.11,.45),(.22,.47),(.37,.45),(.50,.40),(.67,.39),(.81,.35),(.94,.34),(1,.29)],
    "mantle": [(0,.44),(.03,.48),(.10,.49),(.28,.48),(.43,.44),(.59,.40),(.73,.36),(.83,.34),(.94,.34),(1,.29)],
    "tulip": [(0,.40),(.045,.46),(.13,.48),(.29,.44),(.43,.38),(.59,.30),(.74,.28),(.87,.30),(.95,.28),(1,.23)],
    "column": [(0,.40),(.035,.46),(.10,.48),(.18,.48),(.36,.46),(.62,.46),(.82,.48),(.90,.48),(.965,.46),(1,.40)],
    "cushion": [(0,.34),(.04,.40),(.13,.45),(.25,.47),(.43,.48),(.62,.48),(.78,.45),(.90,.40),(.96,.35),(1,.30)],
    "ribbon": [(0,.33),(.04,.39),(.12,.43),(.23,.42),(.36,.38),(.50,.37),(.66,.43),(.82,.44),(.95,.40),(1,.33)],
    "plinth": [(0,.43),(.035,.47),(.08,.48),(.24,.47),(.35,.39),(.47,.33),(.68,.33),(.81,.36),(.94,.35),(1,.29)],
    "capsule": [(0,.27),(.04,.33),(.12,.41),(.23,.46),(.39,.47),(.62,.47),(.79,.45),(.90,.40),(.97,.32),(1,.27)],
    "cowl": [(0,.34),(.035,.41),(.12,.46),(.28,.47),(.45,.46),(.60,.42),(.74,.35),(.85,.33),(.96,.31),(1,.24)],
    "vase": [(0,.38),(.04,.43),(.14,.44),(.31,.37),(.49,.34),(.65,.36),(.80,.40),(.89,.43),(.96,.39),(1,.32)],
}
# Theme and radius scales are invented appearance choices. No real hardware
# specs are encoded, and no art geometry is coupled to simulation.
# id, original art title, profile, radius scale, palette, decorative rhythm
LAUNCH = [
    ("01-rutherford","Slate lantern","lantern",.79,"silver",7),
    ("02-merlin","Graphite mantle","mantle",.95,"graphite",8),
    ("03-rs25","Ivory tulip","tulip",1.00,"ivory",6),
    ("04-f1","Wide ash plinth","plinth",1.00,"graphite",10),
    ("05-rutherford-vac","Pale horizon","cowl",.92,"ivory",9),
    ("06-rl10","Silver ribbon","ribbon",.86,"silver",8),
    ("07-merlin-vac","Ochre mantle","mantle",.96,"ochre",7),
    ("08-j2","Graphite vase","vase",.94,"graphite",11),
    ("09-psom-xl","Pearl column","column",.74,"ivory",12),
    ("10-p120c","Slate column","column",.87,"silver",9),
]
SPACE = [
    ("11-gr1","Pearl capsule","capsule",.65,"ivory",5),
    ("12-sm-quad","Silver cushion","cushion",.79,"silver",6),
    ("13-surveyor","Small graphite ribbon","ribbon",.62,"graphite",7),
    ("14-mle","Ochre lantern","lantern",.83,"ochre",9),
    ("15-aps","Ivory plinth","plinth",.76,"ivory",7),
    ("16-dps","Broad graphite cowl","cowl",1.00,"graphite",10),
    ("17-sps","Silver vase","vase",.92,"silver",8),
]
# These display references are deliberately single motifs shown in
# multiple galleries, not mounted arrays or real cluster configurations.
PACKS = [
    ("electron-nine","Slate study","01-rutherford",20,145),
    ("falcon-nine","Graphite study","02-merlin",45,185),
    ("centaur-twin","Silver study","06-rl10",30,220),
    ("sic-five","Ash study","04-f1",60,210),
    ("sii-five","Vase study","08-j2",10,175),
    ("sivb-single","Ivory study","03-rs25",35,195),
]
BATCHES = {
    "launch-1":[r[0] for r in LAUNCH[:5]],
    "launch-2":[r[0] for r in LAUNCH[5:]],
    "packs":[r[0] for r in PACKS],
    "spacecraft-1":[r[0] for r in SPACE[:4]],
    "spacecraft-2":[r[0] for r in SPACE[4:]],
}
ART = {r[0]:r for r in LAUNCH+SPACE}
PACK = {r[0]:r for r in PACKS}
PALETTES = {
    "silver": ((148,160,166),(65,74,80),(211,213,204),(182,159,111)),
    "graphite": ((69,77,83),(37,45,51),(204,208,199),(176,149,105)),
    "ivory": ((214,216,207),(75,85,90),(233,230,215),(190,167,114)),
    "ochre": ((112,122,123),(57,67,70),(207,208,194),(184,146,89)),
}
# Generic software art renderer from the first batch; no application or
# simulation import. The renderer has no catalogue access.
imp=importlib.util.spec_from_file_location("neutral_ring_renderer",HERE.parent/"DockingRing/generate.py")
assert imp and imp.loader
renderer=importlib.util.module_from_spec(imp)
imp.loader.exec_module(renderer)


def unit(x):
    return x/np.linalg.norm(x,axis=-1,keepdims=True)


def model(profile,scale):
    points=np.array([(r*scale,y) for y,r in PROFILES[profile]],dtype=float)
    verts=[]; inds=[]
    step=N+1
    for j,(r,y) in enumerate(points):
        before=unit(points[j]-points[j-1]) if j else np.array([1.,0.])
        after=unit(points[j+1]-points[j]) if j+1<len(points) else np.array([-1.,0.])
        dr,dy=unit(before+after)
        for i in range(step):
            t=math.tau*(i%N)/N; c,s=math.cos(t),math.sin(t)
            verts.append((r*c,y,r*s,dy*c,-dr,dy*s,i/N,.12+.76*y))
    for j in range(len(points)-1):
        for i in range(N):
            a=j*step+i;b=a+1;c=a+step;d=c+1
            inds.extend((a,c,b,b,c,d))
    for upper in (False,True):
        r,y=points[-1 if upper else 0]
        v=.95 if upper else .05
        first=len(verts); sign=1 if upper else -1
        for i in range(step):
            t=math.tau*(i%N)/N;c,s=math.cos(t),math.sin(t)
            verts.append((r*c,y,r*s,0.,float(sign),0.,i/N,v))
        center=len(verts)
        verts.append((0.,y,0.,0.,float(sign),0.,.5,v))
        for i in range(N):
            inds.extend((center,first+i+1,first+i) if upper else (center,first+i,first+i+1))
    return np.asarray(verts,dtype=np.float32),np.asarray(inds,dtype=np.uint32).reshape(-1,3)


def rgba(theme,rhythm,seed):
    middle,dark,light,accent=PALETTES[theme]
    stops=[(.00,dark),(.075,dark),(.105,light),(.145,light),(.162,accent),(.178,accent),
           (.194,middle),(.30,middle),(.325,dark),(.355,dark),(.37,middle),(.61,middle),
           (.63,light),(.68,light),(.70,middle),(.81,middle),(.827,accent),(.844,accent),
           (.865,light),(.91,light),(.94,dark),(1.,dark)]
    y,x=np.mgrid[:SIDE,:SIDE];u=(x+.5)/SIDE;v=(y+.5)/SIDE
    rgb=np.stack([np.interp(v,[a for a,_ in stops],[c[k] for _,c in stops]) for k in range(3)],axis=-1)
    # Fine, invented painted rhythms; not functional seams or hardware.
    phase=(u*rhythm+seed*.137)%1
    sector=np.cos(math.tau*(u*rhythm+seed*.137))
    active=(v>.19)&(v<.82)
    rgb += (2.8*sector*active+1.1*np.sin(math.tau*(73*u+17*v+seed*.13))
            +.8*np.sin(math.tau*(133*u-19*v)))[...,None]
    thin=((phase<.012)|(phase>.988))&(v>.395)&(v<.60)
    rgb[thin]*=.79
    # Offset lozenges are flat decorative paint, never connection marks.
    motif=(abs(phase-.5)+abs(v-.49)*7<.12)&(v>.43)&(v<.55)
    rgb[motif]=np.asarray(accent)*.77+np.asarray(middle)*.23
    # Subtle broken stencil strip above each motif.
    motif2=(phase>.19)&(phase<.31)&(v>.715)&(v<.735)
    rgb[motif2]=np.asarray(light)*.7+np.asarray(middle)*.3
    out=np.empty((SIDE,SIDE,4),np.uint8)
    out[...,:3]=np.rint(np.clip(rgb,0,255)).astype(np.uint8);out[...,3]=255
    return out


def pack(verts,indices):
    b=bytearray(struct.pack("<4sIII",b"AEM1",len(verts),indices.size,1))
    for v in verts:b.extend(struct.pack("<8fI",*v,1))
    b.extend(indices.astype("<u4").tobytes());b.extend(struct.pack("<I",1))
    return bytes(b)


def decode(blob):
    magic,n,m,l=struct.unpack_from("<4sIII",blob)
    assert magic==b"AEM1" and n>0 and m%3==0 and l==1 and len(blob)==16+36*n+4*m+4
    rec=np.frombuffer(blob,dtype=np.dtype([("f","<f4",8),("layer","<u4")]),count=n,offset=16)
    v=rec["f"].copy();i=np.frombuffer(blob,"<u4",count=m,offset=16+36*n).reshape(-1,3).copy()
    assert (rec["layer"]==1).all() and struct.unpack_from("<I",blob,len(blob)-4)==(1,)
    assert np.isfinite(v).all() and i.max()<n
    assert abs(v[:,1].min())<1e-7 and abs(v[:,1].max()-1)<1e-7
    assert np.linalg.norm(v[:,[0,2]],axis=1).max()<=.500001
    assert np.max(np.abs(np.linalg.norm(v[:,3:6],axis=1)-1))<2e-6
    assert (v[:,6:]>=0).all() and (v[:,6:]<=1).all()
    tri=v[i,:3];norm=np.cross(tri[:,1]-tri[:,0],tri[:,2]-tri[:,0])
    assert (np.linalg.norm(norm,axis=1)>1e-8).all()
    assert (np.sum(norm*v[i,3:6].mean(1),axis=1)>0).all()
    return v,i


def open_art(asset):
    v,i=decode((asset/"model.aem").read_bytes())
    raw=(asset/"1.rgba").read_bytes()
    assert len(raw)==512*512*4
    tex=np.frombuffer(raw,np.uint8).reshape(512,512,4)
    assert (tex[...,3]==255).all()
    return v,i,tex


def preview(asset,title,record,views,pack_ref=False):
    v,i,tex=views
    canvas=Image.new("RGBA",(760,530),(233,237,238,255))
    draw=ImageDraw.Draw(canvas);f=ImageFont.load_default(size=22);small=ImageFont.load_default(size=14)
    draw.text((22,15),title.upper(),font=f,fill=(46,57,64))
    draw.text((22,43),record+" · "+("single-motif art study" if pack_ref else "original exterior prop"),font=small,fill=(73,82,88))
    a,b=pack_ref if isinstance(pack_ref,tuple) else (24,155)
    # The two views are independent pictures of one source, never an installed
    # assembly or mount layout. For the packs, this is the only arrangement.
    hero=renderer.render(v,i,tex,17,a,600).resize((455,455),Image.Resampling.LANCZOS)
    inset=renderer.render(v,i,tex,45,b,460).resize((285,285),Image.Resampling.LANCZOS)
    canvas.alpha_composite(hero,(8,64));canvas.alpha_composite(inset,(466,114))
    draw.text((488,93),"SECOND VIEW",font=small,fill=(73,82,88))
    draw.text((25,505),"DECORATIVE · normalized visual proportions · not a functional model",font=small,fill=(73,82,88))
    canvas.convert("RGB").save(asset/"preview.png",optimize=True)


def art_record(row):
    ident,title,profile,scale,theme,rhythm=row
    d=HERE/ident;d.mkdir(exist_ok=True)
    (d/".gitattributes").write_text("*.rgba binary\n*.aem binary\n")
    v,i=model(profile,scale)
    (d/"model.aem").write_bytes(pack(v,i))
    tex=rgba(theme,rhythm,int(ident[:2]))
    (d/"1.rgba").write_bytes(tex.tobytes())
    actual=open_art(d)
    preview(d,title,ident,actual)
    # This is an independent research-catalogue visual only; not a stock
    # model binding or a physical dimension/metadata source.
    md={"version":1,"record":ident,"concept":title,"kind":"decorative-exterior",
        "source":"generate_launch_spacecraft_art.py","mesh":"model.aem","albedo":"1.rgba",
        "vertices":len(v),"triangles":len(i),"page":"512x512 RGBA8",
        "proportions":"invented normalized visual units","functional":False}
    # Only the symmetric abstract column silhouette has deliberately
    # compatible circular decorative ends; no functional fit is inferred.
    if profile == "column":
        step=N+1
        side=len(PROFILES[profile])*step
        radius=float(abs(v[:,0]).max())
        seams={"version":1,
               "lower":{"radius":radius,"runs":[
                   {"first":0,"count":3*step,"weight":1.,"normal":"radial"},
                   {"first":side,"count":step,"weight":1.,"normal":"cap"}]},
               "upper":{"radius":radius,"runs":[
                   {"first":7*step,"count":3*step,"weight":1.,"normal":"radial"},
                   {"first":side+step+1,"count":step,"weight":1.,"normal":"cap"}]}}
        (d/"seams.toml").write_bytes(encode_seams(seams))
        md["optional_visual_seams"]="seams.toml"
    (d/"art.json").write_text(json.dumps(md,indent=2)+"\n")
    print(f"{ident}: {len(v)} vertices, {len(i)} triangles; original 512² page, checked AEM")


def pack_record(row):
    ident,title,source,a,b=row
    d=HERE/ident;d.mkdir(exist_ok=True)
    source_path=HERE/source
    actual=open_art(source_path)
    preview(d,title,ident,actual,pack_ref=(a,b))
    md={"version":1,"record":ident,"concept":title,"kind":"decorative-reference",
        "source":"generate_launch_spacecraft_art.py","reference":f"../{source}/art.json",
        "display":"two separate views of one source prop, not a physical assembly",
        "azimuths":[a,b],"functional":False}
    (d/"art.json").write_text(json.dumps(md,indent=2)+"\n")
    print(f"{ident}: art-only reference to {source}; no copied mesh or actual layout")


def contact(batch,ids):
    cols=3; rows=math.ceil(len(ids)/cols)
    canvas=Image.new("RGB",(cols*410,rows*300+56),(224,230,232))
    draw=ImageDraw.Draw(canvas);f=ImageFont.load_default(size=23)
    draw.text((18,12),f"DECORATIVE EXTERIOR STUDIES  /  {batch.upper()}",font=f,fill=(45,57,64))
    for j,id in enumerate(ids):
        p=Image.open(HERE/id/"preview.png").resize((400,279),Image.Resampling.LANCZOS)
        canvas.paste(p,(j%cols*410+5,j//cols*300+56))
    canvas.save(HERE/f"launch_spacecraft_{batch}.png",optimize=True)


def index():
    all_ids=[r[0] for r in LAUNCH+SPACE]+[r[0] for r in PACKS]
    entries=[]
    for ident in all_ids:
        d=HERE/ident
        if not (d/"art.json").is_file():
            continue
        data=json.loads((d/"art.json").read_text())
        files={p:hashlib.sha256((d/p).read_bytes()).hexdigest() for p in ("art.json","preview.png")}
        if ident in ART:
            for p in ("model.aem","1.rgba"):
                files[p]=hashlib.sha256((d/p).read_bytes()).hexdigest()
            if (d/"seams.toml").is_file():
                files["seams.toml"]=hashlib.sha256((d/"seams.toml").read_bytes()).hexdigest()
        entries.append({"record":ident,"kind":data["kind"],"folder":ident,"sha256":files})
    out={"source":"research/hardware/catalogue/{launch,spacecraft}.toml (IDs only)",
         "expected":len(all_ids),"completed":len(entries),"entries":entries,
         "pending":[ident for ident in all_ids if ident not in {e["record"] for e in entries}],
         "note":"Decorative artwork only; no engineering dimensions or operational layout. Packs are display references."}
    (HERE/"launch_spacecraft_coverage.json").write_text(json.dumps(out,indent=2)+"\n")
    print(f"Coverage {len(entries)}/{len(all_ids)}")


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("batch",choices=[*BATCHES,"all"])
    args=parser.parse_args()
    for batch in BATCHES if args.batch=="all" else [args.batch]:
        ids=BATCHES[batch]
        for ident in ids:
            art_record(ART[ident]) if ident in ART else pack_record(PACK[ident])
        contact(batch,ids)
    index()


if __name__=="__main__":
    main()
