#!/usr/bin/env python3
"""Original, nonfunctional ring concept: generate AEM1 + RGBA8 + art preview.

Author coordinates are dimensionless; export is fitted only to the existing
fictional stock part's graphic envelope. No physical catalogue field is changed.
Python 3.11+, NumPy and Pillow; the game loads the emitted files, not this script.
"""
from __future__ import annotations

import math
from pathlib import Path
import struct
import tomllib

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
STOCK = HERE.parent.parent / "parts.toml"
SIDE = 512
SEGMENTS = 64
# Closed decorative silhouette in normalized radius, height, and texture row.
# Smooth rounded edges, a plain inner wall and a painted exterior band. No
# operative interfaces or interior construction detail.
PROFILE = [
    (0.435, 0.00, 0.00),
    (0.467, 0.03, 0.035),
    (0.490, 0.10, 0.070),
    (0.500, 0.20, 0.120),
    (0.500, 0.80, 0.440),
    (0.491, 0.90, 0.490),
    (0.468, 0.975, 0.530),
    (0.438, 1.00, 0.560),
    (0.335, 1.00, 0.650),
    (0.305, 0.975, 0.685),
    (0.290, 0.90, 0.720),
    (0.285, 0.78, 0.755),
    (0.285, 0.22, 0.880),
    (0.290, 0.10, 0.900),
    (0.305, 0.025, 0.920),
    (0.335, 0.00, 0.945),
]


def unit(v: np.ndarray) -> np.ndarray:
    return v / np.linalg.norm(v, axis=-1, keepdims=True)


def visual_scale() -> np.ndarray:
    # This is an export transform of the fictional existing game shape only.
    # The source uses no measured spacecraft geometry.
    with STOCK.open("rb") as f:
        parts = tomllib.load(f)["parts"]
    spec = next(p for p in parts if p["name"] == "DockingRing")
    return np.asarray((spec["width"], spec["height"], spec["width"]), dtype=float)


def mesh(scale: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    points = np.asarray(PROFILE)[:, :2]
    verts = []
    inds = []
    step = SEGMENTS + 1
    for j in range(len(points) + 1):
        k = j % len(points)
        r, y, v = PROFILE[k]
        if j == len(points):
            v = 1.0
        # Smooth normals at each ring, using adjacent unit tangent directions.
        before = unit(points[k] - points[(k - 1) % len(points)])
        after = unit(points[(k + 1) % len(points)] - points[k])
        dr, dy = unit(before + after)
        for i in range(step):
            t = math.tau * (i % SEGMENTS) / SEGMENTS
            c, s = math.cos(t), math.sin(t)
            pos = np.array([r * c, y, r * s]) * scale
            normal = unit(np.array([dy * c, -dr, dy * s]) / scale)
            verts.append((*pos, *normal, i / SEGMENTS, v))
    for j in range(len(points)):
        for i in range(SEGMENTS):
            a = j * step + i
            b, c = a + 1, a + step
            d = c + 1
            inds.extend((a, c, b, b, c, d))
    return np.asarray(verts, dtype=np.float32), np.asarray(inds, dtype=np.uint32)


def texture() -> np.ndarray:
    """Painted ivory/silver, graphite and muted ochre, with original motifs."""
    y, x = np.mgrid[0:SIDE, 0:SIDE]
    u, v = (x + 0.5) / SIDE, (y + 0.5) / SIDE
    # Circumferential stripes are albedo only, not extra components.
    stops = [
        (0.000, (169, 169, 157)), (0.035, (185, 186, 175)),
        (0.065, (219, 219, 205)), (0.085, (210, 213, 207)),
        (0.100, (95, 101, 102)), (0.112, (61, 69, 72)),
        (0.148, (65, 73, 77)), (0.155, (176, 151, 97)),
        (0.178, (177, 154, 105)), (0.185, (54, 65, 68)),
        (0.220, (58, 67, 70)), (0.260, (69, 77, 79)),
        (0.400, (64, 73, 76)), (0.422, (43, 51, 54)),
        (0.445, (216, 215, 200)), (0.485, (225, 224, 208)),
        (0.530, (201, 205, 198)), (0.560, (224, 225, 211)),
        (0.610, (221, 219, 203)), (0.623, (181, 160, 110)),
        (0.639, (180, 158, 109)), (0.654, (208, 209, 195)),
        (0.677, (169, 178, 174)), (0.714, (70, 80, 82)),
        (0.750, (43, 52, 55)), (0.880, (52, 60, 62)),
        (0.915, (91, 101, 100)), (0.945, (165, 165, 154)),
        (1.000, (169, 169, 157)),
    ]
    arr = np.stack([np.interp(v, [a for a, _ in stops],
                              [c[k] for _, c in stops]) for k in range(3)], axis=-1)
    # Subtle material rhythm, offset colour blocks and narrow painted corner
    # marks. Everything wraps around the seam; no maker logo/technical labels.
    sector = (u * 12.0) % 1.0
    panel = np.cos(math.tau * u * 12.0)
    arr += (1.8 * np.sin(math.tau * (73 * u + 17 * v))
            + 1.1 * np.sin(math.tau * (137 * u - 25 * v)))[..., None]
    arr += (3.5 * panel * ((v > .19) & (v < .42)))[..., None]
    quiet_line = ((sector < .014) | (sector > .986)) & (v > .195) & (v < .405)
    arr[quiet_line] *= .70
    # Each repeated decorative chevron is flat paint, well away from the rim.
    wedge = (sector > .14) & (sector < .28) & (v > .315) & (v < .350)
    wedge &= v < .315 + .035 * (sector - .14) / .14
    arr[wedge] = (139, 129, 102)
    top_motif = ((sector > .31) & (sector < .60)) & (v > .576) & (v < .593)
    arr[top_motif] = (151, 159, 158)
    rgba = np.empty((SIDE, SIDE, 4), dtype=np.uint8)
    rgba[..., :3] = np.rint(np.clip(arr, 0, 255)).astype(np.uint8)
    rgba[..., 3] = 255
    return rgba


def write_aem(verts: np.ndarray, indices: np.ndarray) -> None:
    out = HERE / "model.aem"
    with out.open("wb") as f:
        f.write(struct.pack("<4sIII", b"AEM1", len(verts), len(indices), 1))
        for row in verts:
            f.write(struct.pack("<8fI", *row, 1))
        f.write(indices.astype("<u4").tobytes())
        f.write(struct.pack("<I", 1))


def check(scale: np.ndarray) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Decode emitted bytes, checking the renderer's format and geometry."""
    blob = (HERE / "model.aem").read_bytes()
    magic, n, m, layers = struct.unpack_from("<4sIII", blob)
    assert magic == b"AEM1" and n > 0 and m > 0 and m % 3 == 0 and layers == 1
    assert len(blob) == 16 + 36 * n + 4 * m + 4
    records = np.frombuffer(blob, dtype=np.dtype([("f", "<f4", 8), ("layer", "<u4")]),
                            count=n, offset=16)
    verts = records["f"].copy()
    assert (records["layer"] == 1).all()
    assert np.isfinite(verts).all()
    assert np.max(np.abs(np.linalg.norm(verts[:, 3:6], axis=1) - 1)) < 2e-6
    assert (verts[:, 6:] >= 0).all() and (verts[:, 6:] <= 1).all()
    norm = verts[:, :3] / scale
    assert abs(norm[:, 1].min()) < 1e-7 and abs(norm[:, 1].max() - 1) < 1e-7
    radii = np.linalg.norm(norm[:, [0, 2]], axis=1)
    assert abs(radii.max() - .5) < 1e-7 and radii.min() > 0.0
    ids = np.frombuffer(blob, dtype="<u4", count=m, offset=16 + 36 * n).reshape(-1, 3)
    assert ids.max() < n and struct.unpack_from("<I", blob, len(blob) - 4) == (1,)
    p = verts[ids, :3]
    normal = np.cross(p[:, 1] - p[:, 0], p[:, 2] - p[:, 0])
    assert (np.linalg.norm(normal, axis=1) > 1e-8).all()
    assert (np.sum(normal * verts[ids, 3:6].mean(axis=1), axis=1) > 0).all()
    # The angular and profile UV seams duplicate exact positions and normals.
    rings = verts.reshape(len(PROFILE) + 1, SEGMENTS + 1, 8)
    assert np.array_equal(rings[:, 0, :6], rings[:, -1, :6])
    assert np.array_equal(rings[0, :, :6], rings[-1, :, :6])
    raw = (HERE / "1.rgba").read_bytes()
    assert len(raw) == SIDE * SIDE * 4
    rgba = np.frombuffer(raw, dtype=np.uint8).reshape(SIDE, SIDE, 4)
    assert (rgba[..., 3] == 255).all()
    print(f"AEM1 verified: {n} vertices; {m // 3} triangles; 1 RGBA8 page; "
          "finite smooth normals, winding, seam, visual envelope, index and texture checks pass")
    return verts, ids, rgba


def render(verts: np.ndarray, ids: np.ndarray, tex: np.ndarray,
           elevation: float, azimuth: float, size: int = 768) -> Image.Image:
    """Neutral orthographic art preview from the actual exported AEM bytes."""
    p = verts[:, :3].astype(float)
    p -= (p.min(0) + p.max(0)) * .5
    normals = verts[:, 3:6].astype(float)
    a, e = np.radians((azimuth, elevation))
    right = np.array([np.cos(a), 0., -np.sin(a)])
    forward = np.array([np.sin(a)*np.cos(e), np.sin(e), np.cos(a)*np.cos(e)])
    up = np.cross(forward, right)
    basis = np.stack((right, up, forward), axis=1)
    screen = p @ basis
    ppu = size * .82 / np.ptp(screen[:, :2], axis=0).max()
    screen[:, 0] = screen[:, 0] * ppu + size/2
    screen[:, 1] = -screen[:, 1] * ppu + size/2
    # Transparent background; elevation and illumination are illustrative.
    img = np.zeros((size, size, 4), dtype=np.uint8)
    depth = np.full((size, size), -np.inf)
    nv = normals @ basis
    light = unit(np.array([-.48, .75, .46]))
    half = unit(light + np.array([0., 0., 1.]))
    # AEM1 stores signed fixed-point UVs in the actual loader.
    uv = np.rint(verts[:, 6:].astype(float) * 1024.) / 1024.
    for tri in ids:
        xyz = screen[tri]
        x0, y0 = np.maximum(np.floor(xyz[:, :2].min(0)).astype(int), 0)
        x1, y1 = np.minimum(np.ceil(xyz[:, :2].max(0)).astype(int)+1, size)
        if x1 <= x0 or y1 <= y0:
            continue
        xx, yy = np.meshgrid(np.arange(x0, x1)+.5, np.arange(y0, y1)+.5)
        A, B, C = xyz[:, :2]
        ax, ay = B-A
        bx, by = C-A
        det = ax*by-ay*bx
        if abs(det) < 1e-10:
            continue
        dx, dy = xx-A[0], yy-A[1]
        w1 = (dx*by-dy*bx)/det
        w2 = (ax*dy-ay*dx)/det
        w0 = 1-w1-w2
        weights = np.stack((w0, w1, w2), axis=-1)
        z = weights @ xyz[:, 2]
        view_depth = depth[y0:y1, x0:x1]
        keep = (weights.min(-1) >= -1e-8) & (z > view_depth)
        if not keep.any():
            continue
        ww = weights[keep]
        normal = unit(ww @ nv[tri])
        tu, tv = ((ww @ uv[tri]) * SIDE).T
        color = tex[(np.floor(tv).astype(int) % SIDE),
                    (np.floor(tu).astype(int) % SIDE), :3].astype(float)
        diffuse = .47 + .59*np.maximum(0., normal @ light)
        spec = 12*np.maximum(0., normal @ half)**24
        rgb = np.clip(color*diffuse[:,None]+spec[:,None], 0, 255).astype(np.uint8)
        region = img[y0:y1,x0:x1]
        region[keep,:3] = rgb
        region[keep,3] = 255
        view_depth[keep] = z[keep]
    return Image.fromarray(img)


def make_preview(verts: np.ndarray, ids: np.ndarray, tex: np.ndarray) -> None:
    canvas = Image.new("RGBA", (1000, 650), (234, 238, 239, 255))
    hero = render(verts, ids, tex, 30, 25, 940).resize((610,610), Image.Resampling.LANCZOS)
    upper = render(verts, ids, tex, 70, -15, 520).resize((330,330), Image.Resampling.LANCZOS)
    side = render(verts, ids, tex, 8, 40, 520).resize((330,330), Image.Resampling.LANCZOS)
    canvas.alpha_composite(hero, (0, 30))
    canvas.alpha_composite(upper, (650, 15))
    canvas.alpha_composite(side, (650, 320))
    draw = ImageDraw.Draw(canvas)
    font = ImageFont.load_default(size=24)
    small = ImageFont.load_default(size=15)
    ink = (51, 61, 68)
    draw.text((36, 26), "ORBITAL RING", fill=ink, font=font)
    draw.text((36, 56), "Exterior appearance concept", fill=ink, font=small)
    draw.text((666, 25), "UPPER VIEW", fill=ink, font=small)
    draw.text((666, 331), "LOW VIEW", fill=ink, font=small)
    canvas.convert("RGB").save(HERE / "preview.png", optimize=True)


def main() -> None:
    scale = visual_scale()
    verts, indices = mesh(scale)
    write_aem(verts, indices)
    tex = texture()
    (HERE / "1.rgba").write_bytes(tex.tobytes())
    verts, ids, tex = check(scale)
    make_preview(verts, ids, tex)


if __name__ == "__main__":
    main()
