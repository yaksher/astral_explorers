"""Check exhaust refraction in a Metal or Vulkan frame replay."""
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zlib


WIDTH, HEIGHT = 448, 256
FOCAL, EXIT_DEPTH = 1400, 200
EXIT_X, EXIT_Y = 36, HEIGHT // 2
FOREGROUND = (140, 130, 190, 170)


def fixture(air, enabled):
    # Look across the nozzle so +X runs right and +Z runs up the image.
    axes = [1, 0, 0, 0, 1, 0, 0, 0, 1]
    scene = [0.] * 92
    scene[:7] = [WIDTH, HEIGHT, 1, 0, 0, WIDTH, HEIGHT]
    scene[9:13] = [1737400, 1, 1, 10]
    scene[20:35] = [0, 10, 0, 0, 1, 0, 1, 0, 0, 0, 0, 1, WIDTH / 2, HEIGHT / 2, FOCAL]
    scene[39:42] = [0, -1, 0]
    scene[43:52] = scene[59:68] = axes
    scene[53] = scene[55] = 1
    scene[83] = float(enabled)

    vertices, indices = [], []

    def stripes(bounds, depth, colors):
        x0, y0, x1, y1 = bounds
        for stripe, x in enumerate(range(x0, x1, 8)):
            first = len(vertices)
            color = colors[stripe % len(colors)]
            right = min(x + 8, x1)
            for u, v in [(x, y0), (right, y0), (right, y1), (x, y1)]:
                px = (u - WIDTH / 2) * depth / FOCAL
                pz = (HEIGHT / 2 - v) * depth / FOCAL
                vertices.append(struct.pack("<6f4I", px, depth, pz, 0, -1, 0, color, 0, 0, 0))
            indices.extend(first + i for i in [0, 1, 2, 0, 2, 3])

    stripes((0, 0, WIDTH, HEIGHT), 218, (0x202020ff, 0xb8b8b8ff))
    # Keep contrast inside the opaque foreground so incorrect refraction is visible.
    stripes(FOREGROUND, 182, (0x325b83ff, 0xc0a068ff))
    scale = EXIT_DEPTH / FOCAL
    exhaust = struct.pack("<12fII", (EXIT_X - WIDTH / 2) * scale, EXIT_DEPTH, 0,
                          4.8, 1, 0, 0, 1, 52, 0, 0, air, 12, 1)

    def batch(count, data=b""):
        return struct.pack("<I", count) + data

    header = b"KFR\x17" + struct.pack("<IIffQII92f", WIDTH, HEIGHT, WIDTH, HEIGHT,
                                      1, len(indices), 0, *scene)
    record = (header + batch(0) * 2 + batch(len(vertices), b"".join(vertices))
              + batch(len(indices), struct.pack(f"<{len(indices)}I", *indices))
              + batch(0) * 5 + batch(1, exhaust) + batch(0) * 5)
    return record + struct.pack("<I", zlib.crc32(record))


def changed(off, on, bounds, tolerance=2):
    x0, y0, x1, y1 = bounds
    return sum(any(abs(off[i + c] - on[i + c]) > tolerance for c in range(3))
               for y in range(y0, y1) for x in range(x0, x1)
               for i in [4 * (y * WIDTH + x)])


def check(binary, directory):
    def replay(air, enabled):
        path = directory / f"refraction-{air}-{enabled}.kfr"
        path.write_bytes(fixture(air, enabled))
        env = dict(os.environ, ASTRAL_EXPLORERS_FIRST_FRAME="bgra", ASTRAL_EXPLORERS_VERIFY_REPLAY="2")
        raw = subprocess.check_output([binary, "--replay-frame", path, path.with_suffix(".png")], env=env)
        if len(raw) != WIDTH * HEIGHT * 4:
            raise AssertionError("missing BGRA readback")
        return raw

    air_off, air_on = replay(1, False), replay(1, True)
    vac_off, vac_on = replay(0, False), replay(0, True)
    # 10–25 exit radii downstream, 1.5–4 radii above the exhaust axis.
    nearby = changed(air_off, air_on, (106, 100, 211, 118))
    outer = (changed(air_off, air_on, (0, 0, WIDTH, 60))
             + changed(air_off, air_on, (0, 196, WIDTH, HEIGHT)))
    # The foreground covers part of the lower halo. Check both sides of
    # the depth boundary while excluding silhouette pixels and the core.
    occluded = changed(air_off, air_on, (144, 139, 186, 156))
    uncovered = changed(air_off, air_on, (106, 139, 136, 156))
    print(f"Pixels changed in air: upper halo {nearby}, lower halo {uncovered}, "
          f"foreground {occluded}, outer field {outer}")
    if nearby < 30 or uncovered < 6:
        raise AssertionError("expected refraction in exposed stripes beside the plume")
    if outer or occluded:
        raise AssertionError("refraction changed the foreground or outer field")
    if vac_off != vac_on:
        raise AssertionError("toggling refraction changed the vacuum frame")
    print("Exhaust refraction passed, including foreground depth and vacuum.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        check(Path(sys.argv[1]).resolve(), Path(temp))
