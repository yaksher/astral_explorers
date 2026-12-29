"""Derive bevel weights for the catalogue's 48-sector lathed barrels.

Run with --write after a mesh export, or without arguments to check the
authored sidecars. Only the listed stage skins use this exporter layout.
"""
import argparse
import math
from pathlib import Path
import struct
import tomllib

from art_seam import encode_seams

ROOT = Path(__file__).resolve().parents[1] / "content/art"
BARRELS = (403, 407, *range(680, 688), 696, 697, 698)
ADAPTERS = (409, 695)
STRIDE = 49  # side rings duplicate their UV seam, caps use a fan centre


def metadata(path, adapter):
    mesh = path.read_bytes()
    magic, n = struct.unpack_from("<4sI", mesh)
    assert magic == b"AEM1" and n % STRIDE == 0 and n >= 8 * STRIDE, path
    points = [struct.unpack_from("<6f", mesh, 16 + 36 * i) for i in range(n)]
    rows = [points[i:i + STRIDE] for i in range(0, n, STRIDE)]
    side = rows[:-2]

    def radius(v):
        return math.hypot(v[0], v[2])

    radii = [radius(row[0]) for row in side]
    for row, r in zip(side, radii):
        assert all(abs(radius(v) - r) < 1e-6 and v[1] == row[0][1] for v in row)
    assert all(a[0][1] < b[0][1] for a, b in zip(side, side[1:]))
    result = {"version": 1}
    for i, name in enumerate(("lower", "upper")):
        edge = len(side) - 1 if i else 0
        cap = rows[-2 + i]
        assert radius(cap[0]) == 0
        for v in cap[1:]:
            assert v[4] == 2 * i - 1 and v[1] == side[edge][0][1]
            assert abs(radius(v) - radii[edge]) < 1e-6
        # On these cones the third side row is the end of the rolled lip.
        # On a barrel continue as far as the first full-radius row.
        ordered = radii[::-1] if i else radii
        end = 2 if adapter else next(j for j, r in enumerate(ordered) if r >= max(radii) - 1e-6)
        assert 0 < end < len(side) // 2
        first = (edge - end if i else 0) * STRIDE
        result[name] = {
            "radius": round(ordered[end], 7),
            "runs": [
                dict(first=first, count=(end + 1) * STRIDE, weight=1.0, normal="radial"),
                dict(first=(len(side) + i) * STRIDE + 1, count=STRIDE - 1,
                     weight=1.0, normal="cap"),
            ],
        }
    return result


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--write", action="store_true")
    args = cli.parse_args()
    paths = {p["code"]: ROOT / p["model"]
             for p in tomllib.loads((ROOT / "visuals.toml").read_text())["parts"]}
    for code in BARRELS + ADAPTERS:
        model = paths[code]
        seam = model.with_name("seams.toml")
        data = encode_seams(metadata(model, code in ADAPTERS))
        if args.write:
            seam.write_bytes(data)
        elif not seam.exists() or data != seam.read_bytes():
            raise SystemExit(f"stale or missing {seam}")
    print(f"Checked {len(BARRELS)} stage barrels and {len(ADAPTERS)} adapters")


if __name__ == "__main__":
    main()
