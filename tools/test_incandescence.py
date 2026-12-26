"""Check incandescent hull colors with a Metal or Vulkan frame replay."""
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zlib


SAMPLES = [(800, False), (1000, False), (1400, False), (1800, False),
           (2600, False), (6400, False), (10000, False), (800, True), (1800, True)]
WIDTH, HEIGHT = 16 * len(SAMPLES), 128


def fixture(ablation, field=None, quarter_turn=False):
    # Downward view, with ten pixels per metre and the sun on the horizon.
    axes = [1, 0, 0, 0, 1, 0, 0, 0, 1]
    scene = [0.] * 92
    scene[:7] = [WIDTH, HEIGHT, 1, 0, 0, WIDTH, HEIGHT]
    scene[9:13] = [1737400, 1, 1, 10]
    scene[20:35] = [0, 10, 0, 0, -1, 0, 1, 0, 0, 0, 0, -1, WIDTH / 2, HEIGHT / 2, 100]
    scene[39:42] = [1, 0, 0]
    scene[43:52] = scene[59:68] = axes
    scene[53] = scene[55] = 1
    scene[57] = scene[72] = -10

    vertices, indices = [], []
    poses = [struct.pack("<8f", 0, 0, 0, 0, *ablation, len(SAMPLES))]
    for slot, (kelvin, burned) in enumerate(SAMPLES):
        x = (16 * slot + 8 - WIDTH / 2) / 10
        first = len(vertices)
        for dx, z in [(-.5, -.5), (.5, -.5), (.5, .5), (-.5, .5)]:
            vertices.append(struct.pack("<6f4I", x + dx, 0, z, 0, 1, 0,
                                        0x4c4c4cff, 0, 0, slot))
        indices.extend(first + i for i in [0, 1, 2, 0, 2, 3])
        heat = min(max(kelvin - 800, 0), 11800) / 32768 + .5 * burned
        if field is not None and slot == 0:
            heat = 2.  # First sparse field. Gear remains stowed.
        poses.append(struct.pack("<8f", 0, 0, 0, 1, 0, 0, 0, heat))
    if field is not None:
        # A one-metre cube. Rotate the nose (+Y) toward screen right
        # without touching the mesh to test the installed material axes.
        center = (8 - WIDTH / 2) / 10
        x, y = ((0, -1, 0), (1, 0, 0)) if quarter_turn else ((1, 0, 0), (0, 1, 0))
        poses.extend([struct.pack("<8f", center, 0, 0, 0, *x, 1),
                      struct.pack("<8f", *y, 0, 0, 0, 1, 0),
                      struct.pack("<8f", *field)])

    def batch(count, data=b""):
        return struct.pack("<I", count) + data

    header = b"KFR\x19" + struct.pack("<IIffQII92f", WIDTH, HEIGHT, WIDTH, HEIGHT,
                                      1, len(indices), len(poses), *scene)
    record = (header + batch(0) * 2 + batch(len(vertices), b"".join(vertices))
              + batch(len(indices), struct.pack(f"<{len(indices)}I", *indices))
              + batch(0) + batch(len(poses), b"".join(poses)) + batch(0) * 9)
    return record + struct.pack("<I", zlib.crc32(record))


def replay(binary, directory, ablation, field=None, quarter_turn=False):
    path = directory / "incandescence.kfr"
    path.write_bytes(fixture(ablation, field, quarter_turn))
    env = dict(os.environ, ASTRAL_EXPLORERS_FIRST_FRAME="bgra", ASTRAL_EXPLORERS_VERIFY_REPLAY="2")
    raw = subprocess.check_output([binary, "--replay-frame", path, path.with_suffix(".png")], env=env)
    if len(raw) != WIDTH * HEIGHT * 4:
        raise AssertionError("missing BGRA readback")

    if field is not None:
        def color(dx, dy):
            offset = 4 * ((HEIGHT // 2 + dy) * WIDTH + 8 + dx)
            return tuple(reversed(raw[offset:offset + 3]))
        return [color(dx, dy) for dy in (-4, 3) for dx in (-4, -1, 0, 3)]
    pixels = []
    for slot in range(len(SAMPLES)):
        offset = 4 * ((HEIGHT // 2) * WIDTH + 16 * slot + 8)
        b, g, r = raw[offset:offset + 3]
        pixels.append((r, g, b))
    return pixels


def check(binary, directory):
    pixels = replay(binary, directory, (0, 0, 0))
    # Every plate faces +Y. Only the part of the flow normal to the
    # surface should raise its emission above the stored temperature.
    lee = replay(binary, directory, (0, -1, 0))
    side = replay(binary, directory, (1, 0, 0))
    grazing = replay(binary, directory, (.96, .28, 0))
    nose = replay(binary, directory, (0, 1, 0))
    cold, onset, orange, hot, yellow, white, blue, ash, hot_ash = pixels
    # The same two triangles must reverse their hot and cold sides
    # without changing the mesh. A diagonal field also distinguishes
    # per-pixel interpolation from a gradient baked into four vertices.
    def plate(predicate, quarter_turn=False):
        zones = [1800 if predicate(i) else 288 for i in range(8)]
        return replay(binary, directory, (0, 0, 0), zones, quarter_turn)

    right = plate(lambda i: i & 1)
    left = plate(lambda i: not i & 1)
    rotated = plate(lambda i: i & 2, quarter_turn=True)
    diagonal = plate(lambda i: bool(i & 1) == bool(i & 4))

    def close(a, b):
        return max(abs(x - y) for x, y in zip(a, b)) <= 4

    checks = [
        ("cold and hot sides", close(right[0], cold) and close(right[3], hot)),
        ("reverse conduction field", all(close(a, b) for a, b in zip(left, reversed(right)))),
        ("rotated nose field", all(close(a, b) for a, b in zip(rotated, right))),
        ("smooth transition through onset", right[0][0] < right[2][0] < right[3][0]),
        ("independent X and Z", close(diagonal[0], diagonal[7])
         and close(diagonal[3], diagonal[4]) and abs(diagonal[0][0] - diagonal[3][0]) > 160),
        ("shielded plates retain bulk heat", lee == side == pixels),
        ("amber shoulder", grazing[0][0] > 215 and orange[1] < grazing[0][1] < nose[0][1] - 25),
        ("bright leading face", nose[0][0] > 230 and nose[0][1] > yellow[1]
         and nose[0][2] > yellow[2]),
        ("ablation never dims hotter members", nose[5:7] == pixels[5:7]),
        ("dim 800 K paint", 15 < min(cold) and max(cold) < 80),
        ("dull red onset", cold[0] + 25 < onset[0] < 150 and onset[0] > max(onset[1:]) + 25),
        ("orange at 1400 K", orange[0] > 190 and orange[0] > orange[1] + 50
         and orange[1] > orange[2] + 30),
        ("brighter orange at 1800 K", hot[0] >= orange[0] and hot[1] > orange[1] + 20
         and hot[0] > hot[1] + 40 and hot[1] > hot[2] + 50),
        ("yellower at 2600 K", yellow[0] > 230 and yellow[1] > hot[1] + 25
         and yellow[1] > yellow[2] + 40),
        ("near-white at 6400 K", min(white) > 220 and max(white) - min(white) < 25),
        ("blue-white at 10000 K", min(blue) > 155 and blue[2] > max(blue[:2]) + 25),
        ("scorch dims cold paint", 0 < sum(ash) < .4 * sum(cold)),
        # The dim blue channel here is reflected paint and can still darken.
        ("hot scorch retains red and green emission",
         max(abs(a - b) for a, b in zip(hot[:2], hot_ash[:2])) < 12),
    ]
    readings = ", ".join(f"{kelvin} K{' scorched' if burned else ''} {rgb}"
                         for (kelvin, burned), rgb in zip(SAMPLES, pixels))
    readings += f", grazing {grazing[0]}, leading {nose[0]}"
    readings += f", local field {right[:4]}, reversed {left[:4]}, diagonal {diagonal}"
    failures = [label for label, passed in checks if not passed]
    if failures:
        raise AssertionError(f"{', '.join(failures)}\nRGB samples: {readings}")
    print(f"Incandescence passed. RGB samples: {readings}")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        check(Path(sys.argv[1]).resolve(), Path(temp))
