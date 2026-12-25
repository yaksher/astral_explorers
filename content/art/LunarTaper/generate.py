#!/usr/bin/env python3
"""Original decorative taper shell; normalized game-art coordinates only.

The art shell is closed and deliberately featureless at its ends: no internal
geometry, components, fittings, or physical model. The surface palette and
panel motifs are invented for the game. Regenerate AEM1 and raw RGBA with the
standard library; optional neutral PNG preview requires numpy and Pillow.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path
import struct
import tomllib

SIDE = 512
SEGMENTS = 48
RINGS = (0.0, 0.015, 0.035, 0.06, 0.09, 0.13, 0.21, 0.32, 0.44,
         0.56, 0.68, 0.79, 0.87, 0.91, 0.94, 0.965, 0.985, 1.0)
TAU = math.tau
HERE = Path(__file__).resolve().parent


def profile(y):
    """Invented, softly rounded visual silhouette and its derivative."""
    smooth = y * y * (3.0 - 2.0 * y)
    radius = 0.478 - 0.178 * (0.85 * y + 0.15 * smooth)
    slope = -0.178 * (0.85 + 0.15 * 6.0 * y * (1.0 - y))
    for center, width, amplitude in ((0.04, 0.032, 0.013), (0.955, 0.032, 0.012)):
        d = (y - center) / width
        bump = amplitude * math.exp(-d * d)
        radius += bump
        slope -= 2.0 * d * bump / width
    return radius, slope


def geometry():
    vertices = []
    triangles = []
    # Every ring repeats its first coordinate at u=1, so the artistic
    # texture seam does not split the smooth geometric normals.
    for y in RINGS:
        radius, slope = profile(y)
        normal_scale = 1.0 / math.sqrt(1.0 + slope * slope)
        for j in range(SEGMENTS + 1):
            angle = TAU * (j % SEGMENTS) / SEGMENTS
            c, s = math.cos(angle), math.sin(angle)
            vertices.append((radius * c, y, radius * s,
                             c * normal_scale, -slope * normal_scale, s * normal_scale,
                             j / SEGMENTS, y, 1))
    stride = SEGMENTS + 1
    for k in range(len(RINGS) - 1):
        for j in range(SEGMENTS):
            a = k * stride + j
            b = a + stride
            triangles.extend(((a, b, b + 1), (a, b + 1, a + 1)))
    # Decorative blank end faces, not interior or attachment geometry.
    # Separate vertices give the flat ends their own normal and quiet tint.
    for y, sign, v in ((0.0, -1.0, 0.05), (1.0, 1.0, 0.95)):
        radius, _ = profile(y)
        center = len(vertices)
        vertices.append((0.0, y, 0.0, 0.0, sign, 0.0, 0.375, v, 1))
        for j in range(SEGMENTS):
            angle = TAU * j / SEGMENTS
            vertices.append((radius * math.cos(angle), y, radius * math.sin(angle),
                             0.0, sign, 0.0, 0.375, v, 1))
        for j in range(SEGMENTS):
            a = center + 1 + j
            b = center + 1 + (j + 1) % SEGMENTS
            triangles.append((center, a, b) if sign < 0 else (center, b, a))
    return vertices, triangles


def clamp(x):
    return max(0.0, min(1.0, x))


def smoothstep(lo, hi, x):
    t = clamp((x - lo) / (hi - lo))
    return t * t * (3.0 - 2.0 * t)


def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def band(y, lo, hi, feather=0.003):
    return smoothstep(lo - feather, lo + feather, y) * (1.0 - smoothstep(hi - feather, hi + feather, y))


def texture():
    """Opaque ivory, satin-metal collars, graphite and muted ochre trim.

    Pixel row zero corresponds to the mesh's v=0. Every panel motif is
    periodic in u; no photographs or third-party material are used.
    """
    ivory = (225, 226, 215)
    silver = (165, 178, 185)
    graphite = (61, 70, 76)
    ochre = (173, 143, 81)
    output = bytearray()
    for row in range(SIDE):
        y = (row + 0.5) / SIDE
        collar = max(band(y, 0.0, 0.108), band(y, 0.892, 1.0))
        dark = max(band(y, 0.105, 0.117, 0.0018), band(y, 0.879, 0.891, 0.0018))
        accent = max(band(y, 0.153, 0.171, 0.0018), band(y, 0.820, 0.826, 0.0015))
        quiet = max(band(y, 0.184, 0.189, 0.0015), band(y, 0.839, 0.844, 0.0015))
        # A gentle material-plane variation, not baked directional lighting.
        brushed = 1.7 * math.sin(TAU * 111 * y) + 0.8 * math.sin(TAU * 243 * y)
        row_pixels = []
        for col in range(SIDE):
            u = (col + 0.5) / SIDE
            colr = mix(ivory, silver, collar)
            colr = mix(colr, graphite, dark)
            colr = mix(colr, ochre, accent)
            colr = mix(colr, graphite, 0.55 * quiet)
            # Eight subtle repeating decorative panel boundaries without
            # raised construction details or additional geometry.
            phase = (u * 8.0 + 0.5) % 1.0 - 0.5
            shadow = math.exp(-((phase + 0.012) / 0.011) ** 2)
            highlight = math.exp(-((phase - 0.015) / 0.010) ** 2)
            seam = (highlight * 8.0 - shadow * 15.0) * (1.0 - collar) * (1.0 - accent)
            panel = 1.8 * math.cos(TAU * 8.0 * u) * (1.0 - collar)
            grain = 1.15 * math.sin(TAU * (37.0 * u + 23.0 * y)) * math.sin(TAU * (61.0 * u - 13.0 * y))
            modifier = seam + panel + grain + collar * brushed
            row_pixels.append(bytes(max(0, min(255, round(channel + modifier))) for channel in colr) + b"\xff")
        # Match the endpoints sampled on the duplicate UV seam exactly.
        row_pixels[-1] = row_pixels[0]
        output.extend(b"".join(row_pixels))
    return output


def visual_envelope():
    # The game renderer uses the existing catalogue's visual bounding
    # width/height. Read only those two fictional render-envelope values;
    # the normalized art profile above is unrelated to actual hardware.
    catalogue = tomllib.loads((HERE.parents[1] / "parts.toml").read_text())
    part = next(part for part in catalogue["parts"] if part["name"] == "LunarTaper")
    width, height = float(part["width"]), float(part["height"])
    if not all(math.isfinite(v) and v > 0 for v in (width, height)):
        raise ValueError("invalid game visual envelope")
    return width, height


def seam_metadata(envelope):
    """Visual-only optional flush circles for the shared end morph.

    The lower and upper nominal art circles differ. The unchanged AEM is
    the only stored mesh; only the rounded collar rows and duplicate cap
    perimeter may be affected when the renderer supplies a visual match.
    """
    width, _ = envelope
    stride = SEGMENTS + 1
    body_count = len(RINGS) * stride
    def collar_rows(rows):
        return [
            {"first": RINGS.index(y)*stride, "count": stride,
             "weight": weight, "normal": "radial"}
            for y, weight in rows
        ]

    lower = collar_rows(((0.0, 1.0), (0.015, 1.0),
                         (0.035, 0.65), (0.06, 0.25)))
    upper = collar_rows(((0.94, 0.25), (0.965, 0.65),
                         (0.985, 1.0), (1.0, 1.0)))
    # Cap centers and non-collar body vertices are deliberately untouched.
    # The separate end perimeters must follow their matching shell rim.
    lower.append({"first": body_count + 1, "count": SEGMENTS,
                  "weight": 1.0, "normal": "cap"})
    upper.append({"first": body_count + stride + 1, "count": SEGMENTS,
                  "weight": 1.0, "normal": "cap"})
    return {
        "version": 1,
        "lower": {"radius": 0.5 * width, "runs": lower},
        "upper": {"radius": 0.32 * width, "runs": upper},
    }


def fit_visual(vertices, envelope):
    width, height = envelope
    fitted = []
    for x, y, z, nx, ny, nz, u, v, material in vertices:
        if not (0 <= y <= 1 and x*x+z*z <= 0.5**2):
            raise ValueError("normalized art outside visual envelope")
        # Inverse transpose of the display-only scale, followed by
        # normalization, preserves the smooth visible normal field.
        nx, ny, nz = nx / width, ny / height, nz / width
        norm = math.sqrt(nx*nx+ny*ny+nz*nz)
        fitted.append((x*width, y*height, z*width, nx/norm, ny/norm, nz/norm, u, v, material))
    return fitted


def encode(vertices, triangles):
    indices = [i for t in triangles for i in t]
    data = bytearray(struct.pack("<4sIII", b"AEM1", len(vertices), len(indices), 1))
    for vertex in vertices:
        data.extend(struct.pack("<8fI", *vertex))
    data.extend(struct.pack(f"<{len(indices)}I", *indices))
    data.extend(struct.pack("<I", 1))
    return data


def validate(data, rgba, envelope):
    width, height = envelope
    magic, v_count, i_count, layers = struct.unpack_from("<4sIII", data)
    if magic != b"AEM1" or layers != 1 or i_count % 3 or len(data) != 16 + 36*v_count + 4*i_count + 4:
        raise ValueError("bad AEM1 framing")
    if len(rgba) != SIDE*SIDE*4 or any(a != 255 for a in rgba[3::4]):
        raise ValueError("bad RGBA map")
    vertices = [struct.unpack_from("<8fI", data, 16 + j*36) for j in range(v_count)]
    offset = 16 + 36*v_count
    indices = struct.unpack_from(f"<{i_count}I", data, offset)
    if any(j >= v_count for j in indices) or struct.unpack_from("<I", data, offset + 4*i_count) != (1,):
        raise ValueError("bad AEM1 indexing")
    for x, y, z, nx, ny, nz, u, v, material in vertices:
        if not all(math.isfinite(k) for k in (x,y,z,nx,ny,nz,u,v)):
            raise ValueError("nonfinite vertex")
        if not (0 <= y <= height * 1.000001 and x*x+z*z <= (width*0.500001)**2 and 0 <= u <= 1 and 0 <= v <= 1 and material == 1):
            raise ValueError("vertex outside the existing game visual envelope")
        if abs(nx*nx+ny*ny+nz*nz-1.0) > 2e-6:
            raise ValueError("nonunit normal")
    for k in range(len(RINGS)):
        a = vertices[k*(SEGMENTS+1)]
        b = vertices[k*(SEGMENTS+1)+SEGMENTS]
        if a[:6] != b[:6] or a[6] != 0.0 or b[6] != 1.0 or a[7:] != b[7:]:
            raise ValueError("discontinuous UV seam normals or position")
    for row in range(SIDE):
        first = row*SIDE*4
        last = first+(SIDE-1)*4
        if rgba[first:first+4] != rgba[last:last+4]:
            raise ValueError("discontinuous texture seam")
    for a,b,c in zip(indices[::3], indices[1::3], indices[2::3]):
        p,q,r = vertices[a],vertices[b],vertices[c]
        ab = [q[j]-p[j] for j in range(3)]
        ac = [r[j]-p[j] for j in range(3)]
        cross = (ab[1]*ac[2]-ab[2]*ac[1], ab[2]*ac[0]-ab[0]*ac[2], ab[0]*ac[1]-ab[1]*ac[0])
        if sum(k*k for k in cross) < 1e-14 or sum(cross[j]*(p[j+3]+q[j+3]+r[j+3]) for j in range(3)) <= 0:
            raise ValueError("degenerate or reversed triangle")
    return vertices, indices


def preview(vertices, indices, rgba, envelope, output):
    """Neutral orthographic art preview from the exact exported data."""
    import numpy as np
    from PIL import Image

    # Static display view and simple soft lighting, no scene or physical model.
    side = 1152  # supersampled, then reduced to the neutral 768 px still
    verts = np.asarray(vertices, dtype=np.float64)
    tex = np.frombuffer(rgba, dtype=np.uint8).reshape(SIDE, SIDE, 4)[..., :3].astype(np.float64) / 255.
    toward = np.array([1.5, 0.84, 2.6]); toward /= np.linalg.norm(toward)
    right = np.cross([0., 1., 0.], toward); right /= np.linalg.norm(right)
    up = np.cross(toward, right)
    width, height = envelope
    local = verts[:, :3] - [0., height * 0.5, 0.]
    scale = side * 0.66 / max(width, height)
    screen = np.column_stack((side * .5 + scale * (local @ right),
                              side * .5 - scale * (local @ up),
                              local @ toward))
    yy, xx = np.mgrid[:side, :side]
    vignette = np.clip(1. - ((xx-side*.5)**2+(yy-side*.44)**2)/(side*.90)**2, 0., 1.)
    backdrop = np.stack([27+28*vignette, 36+30*vignette, 48+31*vignette], axis=-1)
    image = backdrop.copy()
    depth = np.full((side,side), -np.inf)
    key = np.array([-0.66, 0.88, 0.82]); key /= np.linalg.norm(key)
    fill = np.array([0.95, 0.27, -0.22]); fill /= np.linalg.norm(fill)
    half = key + toward; half /= np.linalg.norm(half)
    for tri in np.asarray(indices).reshape(-1,3):
        p = screen[tri]
        lo = np.maximum(0, np.floor(p[:,:2].min(axis=0)).astype(int))
        hi = np.minimum(side-1, np.ceil(p[:,:2].max(axis=0)).astype(int))
        if np.any(lo > hi):
            continue
        X,Y = np.meshgrid(np.arange(lo[0],hi[0]+1)+.5,np.arange(lo[1],hi[1]+1)+.5)
        a,b,c = p
        denominator = (b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
        if abs(denominator) < 1e-10:
            continue
        w0 = ((b[1]-c[1])*(X-c[0])+(c[0]-b[0])*(Y-c[1]))/denominator
        w1 = ((c[1]-a[1])*(X-c[0])+(a[0]-c[0])*(Y-c[1]))/denominator
        w2 = 1.-w0-w1
        z = w0*a[2]+w1*b[2]+w2*c[2]
        region = depth[lo[1]:hi[1]+1,lo[0]:hi[0]+1]
        mask = (w0>=-1e-9)&(w1>=-1e-9)&(w2>=-1e-9)&(z>region)
        if not np.any(mask):
            continue
        weights = np.stack([w0[mask],w1[mask],w2[mask]],axis=-1)
        n = weights @ verts[tri,3:6]
        n /= np.linalg.norm(n,axis=1,keepdims=True)
        uv = weights @ verts[tri,6:8]
        uv = np.clip(uv,0.,1.)*(SIDE-1)
        tx,ty = uv[:,0],uv[:,1]
        x0,y0 = tx.astype(int),ty.astype(int)
        x1,y1 = np.minimum(x0+1,SIDE-1),np.minimum(y0+1,SIDE-1)
        a0,b0 = (tx-x0)[:,None],(ty-y0)[:,None]
        color = (tex[y0,x0]*(1-a0)+tex[y0,x1]*a0)*(1-b0)+(tex[y1,x0]*(1-a0)+tex[y1,x1]*a0)*b0
        diffuse = .32+.74*np.maximum(0.,n@key)+.18*np.maximum(0.,n@fill)
        specular = .16*np.maximum(0.,n@half)**26
        rim = .10*(1.-np.maximum(0.,n@toward))**3
        rgb = np.clip((color**2.2*diffuse[:,None]+specular[:,None]+rim[:,None])**(1/2.2),0.,1.)
        image[lo[1]:hi[1]+1,lo[0]:hi[0]+1][mask] = rgb*255.
        region[mask] = z[mask]
    Image.fromarray(np.clip(np.round(image),0,255).astype(np.uint8), "RGB").resize((768,768), Image.Resampling.LANCZOS).save(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--preview", action="store_true")
    parser.add_argument("--out", type=Path, default=HERE)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    vertices, triangles = geometry()
    envelope = visual_envelope()
    data, rgba = encode(fit_visual(vertices, envelope), triangles), texture()
    exported_vertices, indices = validate(data, rgba, envelope)
    (args.out / "model.aem").write_bytes(data)
    (args.out / "1.rgba").write_bytes(rgba)
    (args.out / "seams.json").write_text(json.dumps(seam_metadata(envelope), indent=2) + "\n")
    if args.preview:
        preview(exported_vertices, indices, rgba, envelope, args.out / "preview.png")
    print(f"{len(vertices)} vertices, {len(triangles)} triangles, {len(indices)} indices, one opaque {SIDE}x{SIDE} layer")
    for name in ("model.aem", "1.rgba", "seams.json") + (("preview.png",) if args.preview else ()):
        p = args.out / name
        print(f"{name}: {p.stat().st_size} bytes, sha256={hashlib.sha256(p.read_bytes()).hexdigest()}")


if __name__ == "__main__":
    main()
