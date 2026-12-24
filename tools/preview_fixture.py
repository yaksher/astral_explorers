"""Write synthetic, unprotected AEM1 previews for local catalogue smoke tests."""
import argparse
from pathlib import Path
import struct

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("output", type=Path)
args = parser.parse_args()
out = args.output
out.mkdir(parents=True, exist_ok=True)
models = out / "models"
models.mkdir(exist_ok=True)

# A textured rectangular parcel, with deliberately unequal side lengths so
# yaw changes its silhouette. Faces use the same AEM1 format as local imports.
vertices = []
indices = []
for axis in range(3):
    u, v = (axis + 1) % 3, (axis + 2) % 3
    for sign in (-1, 1):
        base = len(vertices)
        for a, b in [(-1, -1), (1, -1), (1, 1), (-1, 1)]:
            pos = [0.0] * 3
            pos[axis], pos[u], pos[v] = sign, a, b
            pos = [x * h for x, h in zip(pos, (0.65, 1.0, 0.3))]
            normal = [0.0] * 3
            normal[axis] = float(sign)
            vertices.append(struct.pack("<8fI", *pos, *normal, (a + 1)/2, (b + 1)/2, 1))
        indices.extend(base + j for j in (0, 1, 2, 0, 2, 3))
(models / "parcel.aem").write_bytes(
    b"AEM1" + struct.pack("<3I", len(vertices), len(indices), 1)
    + b"".join(vertices) + struct.pack(f"<{len(indices)}I", *indices)
    + struct.pack("<I", 42)
)
(models / "42.rgba").write_bytes(b"".join(
    bytes((255, 136, 25, 255) if (x//64+y//128)%2 else (24, 120, 207, 255))
    for y in range(512) for x in range(512)
))
# Missing/invalid geometry has deliberate user-local static art as fallback.
(models / "missing.aem").write_bytes(b"not a mesh")
(models / "missing.thumb").write_bytes(b"".join(
    bytes((86, 220, 121, 255)) if 20 <= x < 108 and 30 <= y < 98 else b"\0"*4
    for y in range(128) for x in range(128)
))
manifest = []
for code, name, model, extra in [
    (321, "PreviewParcel", "parcel.aem", ""),
    (322, "PreviewFallback", "missing.aem", 'thumbnail = "models/missing.thumb"'),
]:
    manifest.append(f"""[[parts]]
name = "{name}"
code = {code}
profile = {{ shape = "tank" }}
height = 2.0
width = 1.3
dry = 200.0
fuel = 100.0
impact = 10000.0
label = "{name}"
title = "{name}"
kind = "Synthetic preview test"
model = "models/{model}"
{extra}
""")
(out / "parts.toml").write_text("\n".join(manifest))
