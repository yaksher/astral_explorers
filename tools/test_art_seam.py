"""Neutral art seam checks and rendered comparison. No gameplay or geometry
for picking/attachment. Uses the actual shared Rust morph through art_seam.py.
"""
from __future__ import annotations

import argparse
import importlib.util
import tomllib
from pathlib import Path
import struct

import numpy as np
from PIL import Image, ImageDraw, ImageFont

from art_seam import morph_aem

ROOT = Path(__file__).resolve().parents[1]
ART = ROOT / "content/art/DockingRing"
spec = importlib.util.spec_from_file_location("ring_art", ART / "generate.py")
assert spec and spec.loader
ring = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ring)


def aem(verts, indices):
    out = bytearray(struct.pack("<4sIII", b"AEM1", len(verts), len(indices), 1))
    for row in verts:
        out.extend(struct.pack("<8fI", *row, 1))
    out.extend(np.asarray(indices, dtype="<u4").tobytes())
    out.extend(struct.pack("<I", 1))
    return bytes(out)


def unpack(blob):
    magic, n, m, layers = struct.unpack_from("<4sIII", blob, 0)
    assert magic == b"AEM1" and layers == 1
    assert len(blob) == 16+36*n+4*m+4
    data = np.frombuffer(blob, dtype=np.dtype([("f", "<f4", 8), ("layer", "<u4")]), count=n, offset=16)
    indices = np.frombuffer(blob, dtype="<u4", count=m, offset=16+36*n).reshape(-1,3)
    assert (data["layer"] == 1).all()
    return data["f"].copy(), indices.copy()


def ring_metadata(radius):
    step = ring.SEGMENTS+1
    return {"version":1,
            "lower":{"radius":float(radius), "runs":[
                {"first":0, "count":4*step, "weight":1.0, "normal":"radial"},
                # The duplicate profile seam is the matching cap perimeter.
                {"first":len(ring.PROFILE)*step,"count":step,"weight":1.0,"normal":"cap"}]},
            "upper":{"radius":float(radius), "runs":[
                {"first":4*step, "count":4*step,"weight":1.0,"normal":"radial"}]}}


def verify(blob, meta, binary=None):
    base, indices = unpack(blob)
    wanted = {end: np.concatenate([np.arange(r["first"], r["first"]+r["count"]) for r in meta[end]["runs"]])
              for end in ("lower","upper")}
    views = {}
    for low, high in [(False,False),(True,False),(False,True),(True,True)]:
        morphed=morph_aem(blob,meta,low,high,binary=binary)
        repeat=morph_aem(blob,meta,low,high,binary=binary)
        assert repeat == morphed
        changed, idx=unpack(morphed)
        assert np.array_equal(idx,indices)
        # Compare exact bytes not float equality for immutable attributes.
        assert morphed[:16] == blob[:16] and morphed[-(4*indices.size+4):] == blob[-(4*indices.size+4):]
        for i in range(len(base)):
            at=16+36*i
            assert morphed[at+4:at+8] == blob[at+4:at+8]
            assert morphed[at+24:at+36] == blob[at+24:at+36]
        included = np.zeros(len(base),bool)
        for end, flag, sign in [("lower",low,-1),("upper",high,1)]:
            if flag:
                included[wanted[end]]=True
                for run in meta[end]["runs"]:
                    ix=np.arange(run["first"],run["first"]+run["count"])
                    points=changed[ix,:3]
                    radius=np.linalg.norm(points[:,[0,2]],axis=1)
                    assert np.max(np.abs(radius-meta[end]["radius"])) < 3e-6
                    n=changed[ix,3:6]
                    assert np.max(np.abs(np.linalg.norm(n,axis=1)-1)) < 2e-6
                    if run["normal"]=="radial":
                        expected=points.copy(); expected[:,1]=0
                        expected/=np.linalg.norm(expected,axis=1)[:,None]
                        assert np.max(np.abs(expected-n))<2e-6
                    elif run["normal"]=="cap":
                        assert np.array_equal(n,np.tile([0.,sign,0.],(len(ix),1)))
        for i in np.flatnonzero(~included):
            at=16+36*i
            assert morphed[at:at+36] == blob[at:at+36]
        tri=changed[idx,:3]
        # Full-strength morph may collapse a bevel's two different radial
        # rings at identical y (cap shoulder triangles), but never changes
        # topology. No new nonzero flipped faces.
        nx=np.cross(tri[:,1]-tri[:,0],tri[:,2]-tri[:,0])
        alive=np.linalg.norm(nx,axis=1)>1e-8
        assert np.isfinite(nx).all()
        ns=changed[idx,3:6].mean(axis=1)
        assert np.all(np.sum(nx[alive]*ns[alive],axis=1) >= -1e-7)
        views[low,high]=morphed
    assert views[False,False]==blob
    # Gap/mismatch flags are external decisions and leave authored bytes.
    assert morph_aem(blob,meta,False,False,binary=binary)==blob
    return views


def paired(low_blob, high_blob, width_scale=1.0, gap=0.0):
    low, idx0=unpack(low_blob)
    high, idx1=unpack(high_blob)
    high[:,[0,2]] *= width_scale
    high[:,[3,5]] /= width_scale
    high[:,3:6] /= np.linalg.norm(high[:,3:6],axis=1)[:,None]
    high[:,1] += low[:,1].max()+gap-high[:,1].min()
    return np.concatenate((low,high)),np.concatenate((idx0,idx1+len(low)))


def fixture_matches(radius_low, radius_high, visual_gap):
    # This neutral art gallery has aligned circular axes by construction.
    # Production is intentionally not queried: the view would have to supply
    # its own purely graphical decision as a Boolean.
    return abs(radius_low-radius_high) < 1e-7 and abs(visual_gap) < 1e-7


def preview(views, out):
    # Four visual-only arrangements of **one** authored decorative mesh,
    # drawn from transient states. The first is a control to show the seam.
    setups=[("Rounded control","Matching, morph disabled",1.0,0.0,False),
            ("Flush contact","Matching, two facing ends",1.0,0.0,True),
            ("Different diameter","Rounded ends retained",.74,0.0,True),
            ("No contact","Rounded ends retained",1.0,.19,True)]
    tex=ring.texture()
    canvas=Image.new("RGBA",(1200,510),(233,237,239,255))
    draw=ImageDraw.Draw(canvas)
    title=ImageFont.load_default(size=25)
    subtitle=ImageFont.load_default(size=17)
    small=ImageFont.load_default(size=14)
    draw.text((22,16),"DECORATIVE ART SEAM",font=title,fill=(44,54,63))
    draw.text((22,48),"One authored mesh · explicit visual states · no functional geometry",font=subtitle,fill=(73,82,89))
    for i,(label,detail,s,gap,enabled) in enumerate(setups):
        match = enabled and fixture_matches(.5,.5*s,gap)
        a,b=views[False,match],views[match,False]
        mesh,ids=paired(a,b,s,gap)
        # Keep the image square; center it rather than stretching art.
        view=ring.render(mesh,ids,tex,10,28,640).resize((295,295),Image.Resampling.LANCZOS)
        x=i*300
        canvas.alpha_composite(view,(x+2,92))
        draw.text((x+15,407),label,font=subtitle,fill=(44,54,63))
        draw.text((x+15,435),detail,font=small,fill=(73,82,89))
    canvas.convert("RGB").save(out,optimize=True)


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--preview",type=Path)
    parser.add_argument("--binary",type=Path)
    args=parser.parse_args()
    # Unit artistic proportions, not dimensions from a real structure.
    verts,idx=ring.mesh(np.ones(3))
    authored=aem(verts,idx)
    meta=ring_metadata(.5)
    views=verify(authored,meta,args.binary)
    # Both facing rims coincide in the actual transient bytes, within
    # floating-point tolerance, for this aligned common topology.
    below, _=unpack(views[False,True]); above, _=unpack(views[True,False])
    step=ring.SEGMENTS+1
    assert np.max(np.abs(below[7*step:8*step,:][:,[0,2]]-above[:step,:][:,[0,2]]))<2e-7
    assert below[7*step:8*step,1].min()==1 and above[:step,1].max()==0
    assert fixture_matches(.5,.5,0.)
    assert not fixture_matches(.5,.37,0.)
    assert not fixture_matches(.5,.5,.19)
    print("Synthetic neutral cylinder: four flags exact, same-diameter aligned end rims coincide; mismatch/gap untouched")
    # Also test the actual first-batch original art, using only its own
    # visual mesh and sparse morph metadata. No new saved mesh variants.
    source=(ART/"model.aem").read_bytes()
    actual=tomllib.loads((ART/"seams.toml").read_text())
    results=verify(source,actual,args.binary)
    assert morph_aem(source, ART/"seams.toml", True, True, binary=args.binary) == results[True,True]
    print("Original decorative DockingRing: four states through the same Rust transform; immutable asset untouched")
    if args.preview:
        args.preview.parent.mkdir(parents=True,exist_ok=True)
        preview(views,args.preview)


if __name__=="__main__":
    main()
