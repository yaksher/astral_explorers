"""Check the shared Metal/Vulkan shadow pass by replaying a small known scene."""
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zlib


def fixture(radius):
    # Look down from 10 m. One metre on the ground spans ten pixels.
    axes = [1, 0, 0, 0, 1, 0, 0, 0, 1]
    s = [0.] * 92
    s[:7] = [128, 128, 1, 0, 0, 128, 128]
    s[9:13] = [1737400, 1, 1, 10]
    s[20:35] = [0, 10, 0, 0, -1, 0, 1, 0, 0, 0, 0, -1, 64, 64, 100]
    s[39:43] = [.6, .8, 0, radius]
    s[43:52] = s[59:68] = axes
    # Place the receiver on bright ground at 30° east on Lune.
    # At zero longitude the mapped surface is dark even in full sun.
    s[53:56] = [1, -.5, .75 ** .5]
    s[57] = s[72] = -10
    vertices, indices = [], []

    def plate(x, y, z, half_x, half_z, tag=0, slot=0):
        first = len(vertices)
        for dx, dz in [(-1, -1), (1, -1), (1, 1), (-1, 1)]:
            vertices.append(struct.pack("<6f4I", x + dx*half_x, y, z + dz*half_z,
                                        0, 1, 0, 0x777777ff, tag, 0, slot))
        indices.extend(first + i for i in [0, 1, 2, 0, 2, 3])

    # Half a runway over a terrain tile. Both must receive, neither may cast.
    plate(0, .02, -3.5, 7, 3.5, 0x40000003)
    plate(2, 4, 0, .8, .6)  # Member pose moves this to z=-2.
    plate(2, 4, 0, .8, .6, 0x40000003, 1)  # Another facility in the gap.
    plate(-2.5, -2, 4, .8, .6, 0, 1)  # Below the terrain.
    active = len(indices)
    plate(0, 0, 0, .8, .6)  # Separate draw moves this to (2,4,2).
    draw = struct.pack("<2I12f2I", active, 6, 2, -6, 2, *axes, 0, 0)
    poses = struct.pack("<16f", *([0]*7), 1, 0, 0, 0, 1, 0, 0, -2, 0)
    terrain = b"".join(struct.pack("<7fhH", x, -z, 10, 0, 0, -1, .4, -1, 0)
                       for z in range(-8, 9, 2) for x in range(-8, 9, 2))
    header = b"KFR\x19" + struct.pack("<IIffQII92f", 128, 128, 128, 128, 1, active, 2, *s)

    def batch(n, data=b""):
        return struct.pack("<I", n) + data

    record = (header + batch(0)*2 + batch(len(vertices), b"".join(vertices))
              + batch(len(indices), struct.pack(f"<{len(indices)}I", *indices))
              + batch(1, draw) + batch(2, poses) + batch(81, terrain) + batch(0)*8)
    return record + struct.pack("<I", zlib.crc32(record))


def check(binary, directory):
    def replay(radius):
        path = directory / f"shadow-{radius}.kfr"
        path.write_bytes(fixture(radius))
        env = dict(os.environ, ASTRAL_EXPLORERS_FIRST_FRAME="bgra", ASTRAL_EXPLORERS_VERIFY_REPLAY="2")
        raw = subprocess.check_output([binary, "--replay-frame", path, path.with_suffix(".png")], env=env)
        if len(raw) != 128 * 128 * 4:
            raise AssertionError("missing BGRA readback")
        return raw

    clear, cast = replay(0), replay(8)
    # Sun slope 3/4 places both shadows at x=2-4*3/4=-1.
    for x, z, dark in [(-1, -2, True), (-1, 2, True), (-1, 0, False),
                       (-1, 4, False), (-2, -2, False), (0, 2, False)]:
        i = 4 * ((64 + z * 10) * 128 + 64 + x * 10)
        before, after = [sum(raw[i:i+3]) for raw in (clear, cast)]
        if before < 60 or (after > .6 * before if dark else abs(after - before) > 3):
            raise AssertionError(f"ground ({x}, {z}) expected dark={dark}, got {before} -> {after}")
    print("Craft shadows passed on the runway and terrain, including flex, gaps, facilities and depth.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        check(Path(sys.argv[1]).resolve(), Path(temp))
