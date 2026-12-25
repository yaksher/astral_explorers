"""Check exhaust and hot-part illumination with a Metal or Vulkan replay."""
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zlib


SIZE = 192
FOCAL = 100
RECEIVERS = [
    ("hull", -1.4, .12, -3.3, -8, 0),
    ("facility", 1.4, .12, -3.3, -8, 0x40000003),
    ("terrain", 0, 0, 3.3, 8, None),
]
SOURCES = {
    # Camera-relative center, age, normal, radius, direction, air, kind, seed.
    "exhaust": (-3, -8, 0, 4.8, 1, 0, 0, .8, 40, 0, 0, 1, 12, 1),
    "hot part": (0, -8, 0, 4.8, 0, 0, 0, 1, 1.4, 0, 0, (2400 - 800) / 11800, 14, 0),
}


def fixture(source, enabled):
    # Look down from 10 m with the sun near the horizon to leave room for spill.
    axes = [1, 0, 0, 0, 1, 0, 0, 0, 1]
    scene = [0.] * 92
    scene[:7] = [SIZE, SIZE, 1, 0, 0, SIZE, SIZE]
    scene[9:13] = [1737400, 1, 1, 10]
    scene[20:35] = [0, 10, 0, 0, -1, 0, 1, 0, 0, 0, 0, -1, SIZE / 2, SIZE / 2, FOCAL]
    scene[39:42] = [.99875, .05, 0]
    scene[43:52] = scene[59:68] = axes
    scene[53] = scene[55] = 1
    scene[57] = scene[72] = -10
    scene[68] = float(enabled)

    vertices, indices = [], []
    for _, x, y, near, far, tag in RECEIVERS:
        if tag is None:
            continue
        for z in (near, far):
            first = len(vertices)
            for dx, dz in [(-.65, -.65), (.65, -.65), (.65, .65), (-.65, .65)]:
                vertices.append(struct.pack("<6f4I", x + dx, y, z + dz, 0, 1, 0,
                                            0x6c6c6cff, tag, 0, 0))
            indices.extend(first + i for i in [0, 1, 2, 0, 2, 3])

    def batch(count, data=b""):
        return struct.pack("<I", count) + data

    terrain = b"".join(struct.pack("<7fhH", x, -z, 10, 0, 0, -1, .4, -1, 0)
                       for z in range(-12, 13, 3) for x in range(-12, 13, 3))
    effects = batch(1, struct.pack("<12fII", *SOURCES[source])) if source else batch(0)
    header = b"KFR\x12" + struct.pack("<IIffQII92f", SIZE, SIZE, SIZE, SIZE, 1, len(indices), 0, *scene)
    record = (header + batch(0) * 2 + batch(len(vertices), b"".join(vertices))
              + batch(len(indices), struct.pack(f"<{len(indices)}I", *indices))
              + batch(0) * 2 + batch(81, terrain) + batch(0) * 2 + effects + batch(0) * 5)
    return record + struct.pack("<I", zlib.crc32(record))


def sample(raw, x, y, z):
    scale = FOCAL / (10 - y)
    u, v = (round(SIZE / 2 + scale * axis) for axis in (x, z))
    samples = [4 * ((v + dy) * SIZE + u + dx) for dy in (-1, 0, 1) for dx in (-1, 0, 1)]
    return tuple(round(sum(raw[i + channel] for i in samples) / len(samples)) for channel in (2, 1, 0))


def check(binary, directory):
    def replay(source, enabled):
        path = directory / f"{source or 'empty'}-{enabled}.kfr"
        path.write_bytes(fixture(source, enabled))
        env = dict(os.environ, ASTRAL_EXPLORERS_FIRST_FRAME="bgra", ASTRAL_EXPLORERS_VERIFY_REPLAY="2")
        raw = subprocess.check_output([binary, "--replay-frame", path, path.with_suffix(".png")], env=env)
        if len(raw) != SIZE * SIZE * 4:
            raise AssertionError("missing BGRA readback")
        return raw

    empty = replay(None, False)
    failures = []
    for source in SOURCES:
        off, on = replay(source, False), replay(source, True)
        for name, x, y, near, far, _ in RECEIVERS:
            n0, f0 = sample(empty, x, y, near), sample(empty, x, y, far)
            n1, f1 = sample(off, x, y, near), sample(off, x, y, far)
            n2, f2 = sample(on, x, y, near), sample(on, x, y, far)
            print(f"{source} / {name}: near {n0} -> {n1} -> {n2}, far {f0} -> {f1} -> {f2}")
            if max(abs(a - b) for a, b in zip(n0 + f0, n1 + f1)) > 2:
                failures.append(f"{source} / {name}: disabled spill differs from the empty control")
            near_gain, far_gain = sum(n2) - sum(n1), sum(f2) - sum(f1)
            if near_gain < 12 or far_gain > .6 * near_gain:
                failures.append(f"{source} / {name}: expected positive nearby spill with falloff")
    if failures:
        raise AssertionError("\n".join(failures))
    print("Exhaust and hot-part illumination passed on the hull, facility, and terrain.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        check(Path(sys.argv[1]).resolve(), Path(temp))
