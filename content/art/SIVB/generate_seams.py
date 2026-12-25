#!/usr/bin/env python3
"""Author the sparse visual-end metadata and compare shared morph output.
The only stored geometry remains model.aem. No joining logic is inferred.
"""
import argparse
import importlib.util
import json
import struct
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

from generate import HERE, ROOT, PROFILE, SEGMENTS, render_panel, validate


def decode(blob):
    magic, count, nindex, layers = struct.unpack_from("<4sIII", blob)
    assert magic == b"AEM1" and layers == 1
    assert len(blob) == 16 + count*36 + nindex*4 + 4
    vertices = list(struct.iter_unpack("<8fI", blob[16:16+count*36]))
    indices = list(struct.unpack_from(f"<{nindex}I", blob,16+count*36))
    assert struct.unpack_from("<I",blob,len(blob)-4) == (1,)
    return vertices, indices


def metadata(vertices):
    stride = SEGMENTS + 1
    side_count = len(PROFILE) * stride
    lower_rim = side_count + 1
    upper_rim = side_count + stride + 1
    assert upper_rim + SEGMENTS == len(vertices)
    # The existing exposed full-radius decorative collars define the visual
    # target. Do not infer anything from mechanical part state or dimensions.
    radius = vertices[4 * stride][0]
    assert radius == vertices[20 * stride][0] > 0
    def run(first,count,normal):
        return {"first": first, "count": count, "weight": 1.0, "normal": normal}
    return {
        "version": 1,
        "lower": {"radius": radius, "runs": [run(0, 5*stride, "radial"), run(lower_rim, SEGMENTS, "cap")]},
        "upper": {"radius": radius, "runs": [run(20*stride, 4*stride, "radial"), run(upper_rim, SEGMENTS, "cap")]},
    }


def addressed(md, end):
    return {i: r["normal"] for r in md[end]["runs"] for i in range(r["first"], r["first"]+r["count"])}


def check(original, result, indices, expected_indices, md, ends, rgba):
    assert indices == expected_indices
    flags = {}
    for end in ends:
        flags.update(addressed(md,end))
    validate(result, indices, rgba)
    for i, (a,b) in enumerate(zip(original,result,strict=True)):
        if i not in flags:
            assert a == b, ("untouched vertex",i)
            continue
        assert a[1] == b[1] and a[6:] == b[6:], ("Y/UV/material changed",i)
        assert np.isclose(np.hypot(b[0],b[2]),md["lower"]["radius"],rtol=1e-6)
        if flags[i] == "radial":
            assert np.allclose(b[3:6], [b[0]/md["lower"]["radius"],0,b[2]/md["lower"]["radius"]],atol=1e-6)
        else:
            assert b[3:6] == a[3:6]
    # The cap rim and side-end duplicate positions must coincide in any mode.
    stride=SEGMENTS+1; side_count=len(PROFILE)*stride
    for side,cap in [(0,side_count+1),((len(PROFILE)-1)*stride,side_count+stride+1)]:
        for j in range(SEGMENTS):
            assert np.allclose(result[side+j][:3],result[cap+j][:3],atol=1e-6)


def paired_preview(original, lower_only, upper_only, idx, rgba, md):
    """Two transient visual copies are placed end-to-end for a neutral view.
    No copy is saved as another mesh; flags are supplied only for the preview.
    """
    h=max(v[1] for v in original)-min(v[1] for v in original)
    r=md["lower"]["radius"]
    def join(lower,upper):
        a,b=np.array(lower),np.array(upper)
        a[:,1]-=h/2; b[:,1]+=h/2
        return np.vstack((a,b)),np.concatenate((idx,np.array(idx)+len(a)))
    # A crop centered on the visual seam; both panels use identical framing.
    framing=(np.array([-1.2*r,-1.2*r]),np.array([1.2*r,1.2*r]))
    before=render_panel(*join(original,original),rgba,35,8,framing)
    after=render_panel(*join(upper_only,lower_only),rgba,35,8,framing)
    out=Image.new("RGB",(1408,760),(27,34,44));out.paste(before,(0,36));out.paste(after,(704,36))
    d=ImageDraw.Draw(out);font=ImageFont.load_default(size=18)
    d.text((24,18),"DECORATIVE ENDS  /  ORIGINAL BEVELS",fill=(228,230,225),font=font)
    d.text((728,18),"DECORATIVE ENDS  /  FLUSH VISUAL FLAGS",fill=(228,230,225),font=font)
    out.save(HERE/"seam_preview.png")


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--helper",type=Path,default=ROOT/"tools/art_seam.py")
    parser.add_argument("--metadata-only",action="store_true")
    args=parser.parse_args()
    raw=(HERE/"model.aem").read_bytes()
    rgba=np.frombuffer((HERE/"1.rgba").read_bytes(),dtype=np.uint8).reshape(512,512,4)
    original,idx=decode(raw)
    md=metadata(original)
    (HERE/"seams.json").write_text(json.dumps(md,indent=2)+"\n")
    if args.metadata_only:return
    spec=importlib.util.spec_from_file_location("art_seam",args.helper)
    helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
    none=helper.morph_aem(raw,md)
    assert none == raw, "standalone must preserve all AEM bytes"
    outputs={}
    for low,high,ends in [(True,False,["lower"]),(False,True,["upper"]),(True,True,["lower","upper"])]:
        blob=helper.morph_aem(raw,md,lower_flush=low,upper_flush=high)
        vertices,indices=decode(blob)
        check(original, vertices,idx,indices,md,ends,rgba)
        outputs[low,high]=vertices
    assert (HERE/"model.aem").read_bytes() == raw
    paired_preview(original,outputs[True,False],outputs[False,True],idx,rgba,md)
    print("standalone byte-exact; lower, upper, both visual modes validated; one stored mesh")

if __name__ == "__main__":main()
