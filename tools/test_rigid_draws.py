"""Compare consecutive shared ranges with the same geometry drawn one hull at a time."""
import argparse
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import zlib


SIZE = 512
RUNS = (1, 2, 13, 14, 15, 76, 77, 78, 154, 155)
AXES = (1, 0, 0, 0, 1, 0, 0, 0, 1)


def fixture(shared, *, shadows=True, flex=True, empty=False, hover=None):
    # Downward camera, low plates above a receiver. Keep enough space
    # between rows to detect a stale instance or a stale flex binding.
    scene = [0.] * 92
    scene[:7] = [SIZE, SIZE, int(hover is None), 0, 0, SIZE, SIZE]
    scene[9:13] = [1737400, 1, -1, 10]
    scene[20:35] = [0, 10, 0, 0, -1, 0, 1, 0, 0, 0, 0, -1, 256, 256, 400]
    scene[39:43] = [.6, .8, 0, 9 if shadows else 0]
    scene[43:52] = scene[59:68] = AXES
    scene[53] = scene[55] = 1
    scene[57] = scene[72] = -10
    scene[69] = scene[70] = -1
    scene[74] = int(bool(hover))
    vertices, indices = [], []

    def plate(radius, paint, part):
        first = len(vertices)
        for x, z in [(-1, -1), (1, -1), (1, 1), (-1, 1)]:
            vertices.append(struct.pack("<6f4I", x * radius, 0, z * radius, 0, 1, 0,
                                        paint, part, 0, 0))
        indices.extend(first + i for i in [0, 1, 2, 0, 2, 3])

    if hover is None:
        plate(7, 0x777777ff, 0x40000003)
    else:
        plate(2, 0x777777ff, 0)
    active = len(indices)
    for paint in (0xffb642ff, 0x298eeaff):
        plate(.105, paint, 0)
        # Alternating between two copies forces the scalar draw path.
        indices.extend(indices[-6:])
    draws = []
    header = struct.pack("<8f", *([0] * 7), 1)
    poses = header + struct.pack("<8f", 0, 0, 0, 1, 0, .05, .13, 0)
    if not empty:
        for group, run in enumerate(RUNS):
            for offset in range(run + 1):
                i = len(draws)
                x = (i % 25 - 12) * .43
                z = (i // 25 - 12) * .43
                # A private member pose between otherwise equal ranges.
                bent = flex and offset == run
                first = active + 12 * (group // 2 % 2)
                if not shared:
                    first += 6 * (i % 2)
                # The same start can also describe a different index count.
                count = 3 if group in (3, 6) else 6
                # Vary scale and orientation within each run. Tilt the
                # normal as well so lighting exercises the middle axis.
                axes = ((.64, .48, 0, -.6, .8, 0, 0, 0, 1.2)
                        if i % 2 else AXES)
                draws.append(struct.pack("<2I12f2I", first, count, x, -9, z,
                                         *axes, 0, 2 if bent else 0))

    def batch(n, data=b""):
        return struct.pack("<I", n) + data

    record = (b"KFR\x19" + struct.pack("<IIffQII92f", SIZE, SIZE, SIZE, SIZE, 1, active, 0, *scene)
              + batch(0) * 2 + batch(len(vertices), b"".join(vertices))
              + batch(len(indices), struct.pack(f"<{len(indices)}I", *indices))
              + batch(len(draws), b"".join(draws)) + batch(2, poses) + batch(0) * 9)
    return record + struct.pack("<I", zlib.crc32(record))


def check(binary, directory, reference=None):
    env = dict(os.environ, ASTRAL_EXPLORERS_FIRST_FRAME="bgra", ASTRAL_EXPLORERS_VERIFY_REPLAY="2")

    def replay(exe, shared, **options):
        path = directory / "grid.kfr"
        path.write_bytes(fixture(shared, **options))
        raw = subprocess.check_output([exe, "--replay-frame", path, path.with_suffix(".png")], env=env)
        if len(raw) != SIZE * SIZE * 4:
            raise ValueError("missing BGRA readback")
        return raw

    def compare(**options):
        raw = replay(binary, True, **options)
        if raw != replay(binary, False, **options):
            raise ValueError(f"shared and alternating ranges disagree: {options}")
        if reference and raw != replay(reference, True, **options):
            raise ValueError(f"reference readback differs: {options}")
        return raw

    image = compare()
    plain = compare(shadows=False)
    for name, a, b in [
        ("hulls", plain, replay(binary, False, empty=True, shadows=False)),
        ("shadows", image, plain),
        ("member poses", image, compare(flex=False)),
        ("stage hover", compare(hover=True), compare(hover=False)),
    ]:
        different = sum(x != y for x, y in zip(memoryview(a).cast("I"), memoryview(b).cast("I")))
        if not different:
            raise ValueError(f"scene did not exercise {name}")
        print(f"{name}: {different} changed pixels")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--reference", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        check(args.binary.resolve(), Path(temp), args.reference.resolve() if args.reference else None)
