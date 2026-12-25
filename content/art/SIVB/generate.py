#!/usr/bin/env python3
"""Original decorative S-IVB exterior for Astral Explorers, AEM1 + RGBA8.
Only the existing game's visual envelope is used; no hardware internals.
Requires Python 3.11+, Pillow and NumPy (authoring only).
"""
from pathlib import Path
import math
import struct
import tomllib
import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SEGMENTS = 48
# Stylized, fractional exterior contour; the small raised belts and rounded
# transitions are art-only. Y increases from the bottom of the closed shell.
PROFILE = [
    (0.000, .95), (0.007, .979), (0.014, .990), (0.030, .990),
    (.037, 1.000), (.046, 1.000), (.053, .978), (.120, .978),
    (.132, .990), (.143, .990), (.154, .978), (.480, .978),
    (.500, .985), (.520, .978), (.762, .978), (.775, .996),
    (.790, .996), (.802, .982), (.912, .982), (.927, 1.000),
    (.944, 1.000), (.959, .976), (.987, .976), (1.000, .95),
]


def texture():
    """The atlas is stored with row zero at texture V=0 (AEM convention)."""
    a = np.zeros((512, 512, 4), dtype=np.uint8)
    a[..., :3] = [100, 103, 104]
    a[..., 3] = 255
    # Soft painted aluminum/ivory, with subtle deterministic panel variation.
    v, u = np.indices((384, 512))
    tone = 2.1*np.sin(u * math.tau / 128) + 1.1*np.sin(v * .16) + .65*np.sin((u+v)*.39)
    panel = np.array([2, -3, 1, 0, -2, 3, -1, 1])[(u//64)%8]
    a[:384, :, :3] = np.clip(np.array([215, 215, 203])[None,None,:] + (tone+panel)[...,None], 0, 255)
    img = Image.fromarray(a, "RGBA")
    d = ImageDraw.Draw(img)
    def belt(y0, y1, color):
        d.rectangle((0, round(y0 * 383), 511, round(y1 * 383)), fill=color)
    # Quiet graphite end trim, prominent dark instrument-ring paint, and
    # one restrained muted ochre stripe. No real mission markings.
    belt(.015, .06, (48, 53, 56, 255))
    belt(.075, .111, (160, 163, 157, 255))
    belt(.128, .151, (179, 182, 175, 255))
    belt(.478, .489, (174, 177, 171, 255))
    belt(.753, .772, (143, 145, 139, 255))
    belt(.785, .904, (47, 52, 57, 255))
    belt(.905, .919, (165, 143, 87, 255))
    belt(.931, .961, (139, 145, 141, 255))
    belt(.976, .999, (53, 57, 59, 255))
    for k in range(8):
        x = 64*k
        # Long exterior skin seams and subdued rectangular panel outlines.
        d.line((x, 62, x, 287), fill=(170, 173, 166, 255), width=1)
        d.line((x+1, 62, x+1, 287), fill=(231, 231, 219, 255), width=1)
        d.rectangle((x+9, 194, x+53, 278), outline=(192, 193, 185, 255), width=1)
        d.line((x+12, 197, x+50, 197), fill=(230, 231, 220, 255), width=1)
        # Dark belt varies between blank charcoal and muted inset panels.
        d.rectangle((x+4, 306, x+60, 344), fill=(55+5*(k%2), 60+5*(k%2), 64+5*(k%2), 255), outline=(83, 89, 90, 255), width=1)
        d.line((x+8, 310, x+56, 310), fill=(103, 108, 106, 255))
        for xx in (x+7, x+30, x+55):
            for yy in (53, 58, 183, 189, 289, 294, 351):
                d.ellipse((xx-1, yy-1, xx+1, yy+1), fill=(150, 153, 147, 255))
    # Painted, solid exterior closures only; no inset machinery or openings.
    for center, base in [((104, 448), (174, 178, 172, 255)), ((408, 448), (84, 89, 92, 255))]:
        cx, cy = center
        d.ellipse((cx-55,cy-55,cx+55,cy+55), fill=base)
        for r, color in [(53,(64,69,71,255)), (47,(198,201,193,255)), (42,(142,147,143,255))]:
            d.ellipse((cx-r,cy-r,cx+r,cy+r), outline=color, width=2)
    return np.asarray(img).copy()


def mesh():
    parts = tomllib.loads((ROOT / "content/parts.toml").read_text())["parts"]
    # Existing game render envelope, not an engineering model.
    part = next(p for p in parts if p["name"] == "SIVB")
    h, radius = part["height"], part["width"] / 2
    vertices, indices = [], []
    for j, (frac, r) in enumerate(PROFILE):
        # Blend adjacent contour slopes for smooth vertex normals.
        left = PROFILE[max(0, j-1)]
        right = PROFILE[min(len(PROFILE)-1, j+1)]
        slope = radius * (right[1]-left[1]) / (h*(right[0]-left[0]))
        norm = math.hypot(1, slope)
        for i in range(SEGMENTS+1):
            theta = math.tau * (i % SEGMENTS) / SEGMENTS
            c, s = math.cos(theta), math.sin(theta)
            vertices.append((radius*r*c, h*(frac-.5), radius*r*s, c/norm, -slope/norm, s/norm, i/SEGMENTS, (.5+frac*382)/512, 1))
    stride = SEGMENTS+1
    for j in range(len(PROFILE)-1):
        for i in range(SEGMENTS):
            a = j*stride+i
            b = a+stride
            indices.extend((a, b, b+1, a, b+1, a+1))
    for upper, center in [(False, (408,448)), (True, (104,448))]:
        frac,r = PROFILE[-1 if upper else 0]
        y = h*(frac-.5)
        n = 1 if upper else -1
        base = len(vertices)
        cx,cy = center
        vertices.append((0,y,0,0,n,0,cx/512,cy/512,1))
        for i in range(SEGMENTS):
            theta=math.tau*i/SEGMENTS
            c,s=math.cos(theta),math.sin(theta)
            vertices.append((radius*r*c,y,radius*r*s,0,n,0,(cx+52*c)/512,(cy+52*s)/512,1))
        for i in range(SEGMENTS):
            a,b=base+1+i,base+1+(i+1)%SEGMENTS
            indices.extend((base,b,a) if upper else (base,a,b))
    return vertices,indices


def validate(vertices, indices, rgba):
    p = np.asarray(vertices, dtype=float)
    assert len(vertices) < 2000 and len(indices)//3 < 2500
    assert rgba.shape == (512,512,4) and np.all(rgba[...,3] == 255)
    assert np.all(np.isfinite(p)) and np.allclose(np.linalg.norm(p[:,3:6],axis=1), 1)
    assert np.all(p[:,6:8] >= 0) and np.all(p[:,6:8] <= 1)
    assert np.all(p[:,8] == 1)
    assert min(indices) == 0 and max(indices) == len(vertices)-1 and len(indices)%3 == 0
    tri = p[np.asarray(indices).reshape(-1,3)]
    cross = np.cross(tri[:,1,:3]-tri[:,0,:3], tri[:,2,:3]-tri[:,0,:3])
    assert np.all(np.linalg.norm(cross,axis=1) > 0)
    assert np.all(np.sum(cross*tri[:,:,3:6].mean(axis=1),axis=1) > 0), "winding"
    # Match every duplicated UV seam normal and point exactly.
    for j in range(len(PROFILE)):
        a,b=vertices[j*(SEGMENTS+1)],vertices[(j+1)*(SEGMENTS+1)-1]
        assert a[:6] == b[:6]


def render_panel(vertices, indices, rgba, azimuth, elevation, framing=None):
    data=np.asarray(vertices, dtype=float)
    triangles=np.asarray(indices).reshape(-1,3)
    az,el=np.radians([azimuth,elevation])
    s,c,t,d=np.sin(az),np.cos(az),np.sin(el),np.cos(el)
    def view(p):
        x,y,z=p.T
        front=s*x+c*z
        return np.stack((c*x-s*z,t*front-d*y,d*front+t*y),axis=1)
    xyz=view(data[:,:3]); normal=view(data[:,3:6])
    n=1408; pad=130
    lo=xyz[:,:2].min(axis=0); hi=xyz[:,:2].max(axis=0)
    if framing is not None:
        lo,hi=framing
    xyz[:,:2]=(xyz[:,:2]-(lo+hi)*.5)*(n-2*pad)/max(hi-lo)+n*.5
    depth=np.full((n,n),-np.inf)
    pixels=np.broadcast_to(np.array([27,34,44],dtype=np.uint8),(n,n,3)).copy()
    light=np.clip(.67+.45*np.maximum(normal @ np.array([-.52,-.61,.60]),0),0,1.12)
    for ids in triangles:
        a,b,c=xyz[ids]
        x0,y0=np.maximum(np.floor(np.min(xyz[ids,:2],axis=0)).astype(int),0)
        x1,y1=np.minimum(np.ceil(np.max(xyz[ids,:2],axis=0)).astype(int)+1,n)
        if x1 <= x0 or y1 <= y0:continue
        yy,xx=np.mgrid[y0:y1,x0:x1]; dx=xx+.5-a[0];dy=yy+.5-a[1]
        area=(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
        if abs(area)<1e-8:continue
        wb=(dx*(c[1]-a[1])-dy*(c[0]-a[0]))/area
        wc=(dy*(b[0]-a[0])-dx*(b[1]-a[1]))/area;wa=1-wb-wc
        z=wa*a[2]+wb*b[2]+wc*c[2]
        region=depth[y0:y1,x0:x1]
        mask=(np.minimum(np.minimum(wa,wb),wc)>=-1e-7)&(z>region)
        if not mask.any():continue
        w=np.stack((wa[mask],wb[mask],wc[mask]),axis=1)
        uv=w@data[ids,6:8]; tex=np.floor(uv*512).astype(int)%512
        col=rgba[tex[:,1],tex[:,0],:3]*(w@light[ids])[:,None]
        pixels[y0:y1,x0:x1][mask]=np.clip(col,0,255).astype(np.uint8)
        region[mask]=z[mask]
    return Image.fromarray(pixels,"RGB").resize((704,704),Image.Resampling.LANCZOS)


def preview(vertices, indices, rgba):
    """Neutral exterior-only two-angle preview, from the exported mesh/atlas."""
    a,b=render_panel(vertices,indices,rgba,35,12),render_panel(vertices,indices,rgba,145,30)
    out=Image.new("RGB",(1408,760),(27,34,44));out.paste(a,(0,36));out.paste(b,(704,36))
    d=ImageDraw.Draw(out);d.text((24,18),"SATURN S-IVB & IU  /  ORIGINAL GAME EXTERIOR",fill=(228,230,225),font=ImageFont.load_default(size=18))
    out.save(HERE/"preview.png")


def main():
    rgba=texture();v,i=mesh();validate(v,i,rgba)
    with (HERE/"model.aem").open("wb") as f:
        f.write(struct.pack("<4sIII",b"AEM1",len(v),len(i),1))
        for vertex in v:f.write(struct.pack("<8fI",*vertex))
        f.write(struct.pack(f"<{len(i)}I",*i));f.write(struct.pack("<I",1))
    (HERE/"1.rgba").write_bytes(rgba.tobytes())
    # Verify the on-disk contract independently of the generated arrays.
    raw = (HERE/"model.aem").read_bytes()
    tag, count, nindex, layers = struct.unpack_from("<4sIII", raw)
    assert (tag,count,nindex,layers) == (b"AEM1",len(v),len(i),1)
    assert len(raw) == 16 + count*36 + nindex*4 + layers*4
    decoded = list(struct.iter_unpack("<8fI",raw[16:16+count*36]))
    decoded_indices = list(struct.unpack_from(f"<{nindex}I",raw,16+36*count))
    assert struct.unpack_from("<I",raw,len(raw)-4) == (1,)
    assert decoded_indices == i
    validate(decoded,decoded_indices,rgba)
    p = np.array(decoded)
    authored = np.array(v)
    assert np.allclose(p[:,:3].min(axis=0), authored[:,:3].min(axis=0))
    assert np.allclose(p[:,:3].max(axis=0), authored[:,:3].max(axis=0))
    assert (HERE/"1.rgba").stat().st_size == 512*512*4
    preview(decoded,decoded_indices,rgba)
    print(f"{len(v)} vertices, {len(i)//3} triangles, 1 opaque 512x512 RGBA page")

if __name__ == "__main__":main()
