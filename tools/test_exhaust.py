"""Check a replayed exhaust gallery on Metal or Vulkan.

Usage: python3 tools/test_exhaust.py ASTRAL_EXPLORERS [GALLERY.png]

Rows show F-1, Merlin, Merlin Vacuum, hydrolox, methalox, solid, dry turbine
and xenon. The left column uses sea-level confinement and the right depicts
vacuum. The fixture holds the nozzle diameter constant across all rows.
"""
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zlib


WIDTH, HEIGHT = 960, 1362
EXITS = (36, 516)
PIXELS_PER_METRE = 7
# Center row, exhaust family, and sea-level length in exit radii.
F1 = (128, 1, 52)
MERLIN = (378, 2, 62)
VAC_BELL = (589, 3, 32)
HYDROLOX = (731, 4, 29)
METHALOX = (878, 5, 38)
SOLID = (1082, 6, 62)
DRY_JET = (1264, 8, 12)
XENON = (1325, 9, 12)
ROWS = (F1, MERLIN, VAC_BELL, HYDROLOX, METHALOX, SOLID, DRY_JET, XENON)


def fixture():
    scene = [0.] * 92
    scene[:7] = [WIDTH, HEIGHT, 1, 0, 0, WIDTH, HEIGHT]
    scene[9:13] = [1737400, 1, 1, 10]
    scene[20:35] = [0, 10, 0, 0, 1, 0, 1, 0, 0, 0, 0, 1, WIDTH / 2, HEIGHT / 2, 2000]
    scene[39:42] = [.5, -.86, 0]
    scene[43:52] = scene[59:68] = [1, 0, 0, 0, 1, 0, 0, 0, 1]
    scene[53] = scene[55] = 1
    header = b"KFR\x11" + struct.pack("<IIffQII92f", WIDTH, HEIGHT, WIDTH, HEIGHT, 1, 0, 0, *scene)
    streams = []
    for y, family, span in ROWS:
        for x, in_air in zip(EXITS, (True, False)):
            if not in_air and family == DRY_JET[1]:
                continue
            length = span if in_air or family == XENON[1] else .66 * span
            air = float(in_air and family != XENON[1])
            streams.append(struct.pack("<12fII", (x - WIDTH / 2) / PIXELS_PER_METRE,
                                       2000 / PIXELS_PER_METRE, (HEIGHT / 2 - y) / PIXELS_PER_METRE,
                                       4.8, 1, 0, 0, 1, length, 0, 0, air, 12, 0xb0a61400 | family))
    record = header + bytes(9 * 4) + struct.pack("<I", len(streams)) + b"".join(streams) + bytes(5 * 4)
    return record + struct.pack("<I", zlib.crc32(record))


def region(raw, x, y, width, height):
    rows = [raw[4 * (yy * WIDTH + x):4 * (yy * WIDTH + x + width)]
            for yy in range(y, y + height)]
    return tuple(round(sum(sum(row[channel::4]) for row in rows) / (width * height))
                 for channel in (2, 1, 0))


def check(binary, directory, gallery):
    path = directory / "exhaust.kfr"
    path.write_bytes(fixture())
    env = dict(os.environ, ASTRAL_EXPLORERS_FIRST_FRAME="bgra", ASTRAL_EXPLORERS_VERIFY_REPLAY="2")
    raw = subprocess.check_output([binary, "--replay-frame", path, gallery], env=env)
    if len(raw) != WIDTH * HEIGHT * 4:
        raise AssertionError("missing BGRA readback")

    def sample(row, dx, dy, width, height, vacuum=False):
        return region(raw, EXITS[vacuum] + dx, row[0] + dy, width, height)

    # Use interior strips to tolerate subpixel differences and turbulent detail.
    f1_core = [sample(F1, dx, -2, 6, 4) for dx in range(8, 220, 6)]
    core_red = min(r for r, _, _ in f1_core)
    core_warmth = min(r - b for r, _, b in f1_core)
    f1 = sample(F1, 14, -2, 48, 4)
    merlin = sample(MERLIN, 14, -2, 48, 4)
    vacuum_bell = sample(VAC_BELL, 14, -2, 48, 4, vacuum=True)
    solid = sample(SOLID, 14, -2, 48, 4)
    methane = sample(METHALOX, 14, -2, 34, 4)
    sea_axis = sample(MERLIN, 134, -2, 23, 4)
    vac_axis = sample(MERLIN, 134, -2, 23, 4, vacuum=True)
    air_edge = sample(F1, 112, 7, 34, 7)
    vac_near = sample(F1, 112, 7, 34, 7, vacuum=True)
    air_far = sample(F1, 112, 32, 34, 14)
    vac_edge = sample(F1, 112, 32, 34, 14, vacuum=True)
    dry_exit = sample(DRY_JET, 2, -2, 7, 4)
    dry_wake = sample(DRY_JET, 25, -2, 24, 4)
    hydrolox = sample(HYDROLOX, 14, -2, 34, 4)
    xenon = sample(XENON, 14, -2, 26, 4, vacuum=True)
    readings = dict(core_red=core_red, core_red_minus_blue=core_warmth,
                    f1=f1, merlin=merlin, vacuum_bell=vacuum_bell, solid=solid, methane=methane,
                    sea_axis=sea_axis, vac_axis=vac_axis, air_edge=air_edge, vac_near=vac_near,
                    air_far=air_far, vac_edge=vac_edge, dry_exit=dry_exit, dry_wake=dry_wake,
                    hydrolox=hydrolox, xenon=xenon)
    checks = [
        ("continuous warm F-1 core", core_red > 100 and core_warmth > 55),
        ("brighter, whiter Merlin core", sum(merlin) > sum(f1) + 40 and merlin[2] > f1[2] + 28),
        ("warm vacuum bell", vacuum_bell[0] > vacuum_bell[2] + 25 and vacuum_bell[1] > 120),
        ("bright solid", min(solid) > 170),
        ("stronger blue methane flame", methane[2] > hydrolox[2] + 25 and methane[2] > methane[0] + 35),
        ("vacuum core fades downstream", sum(vac_axis) < .56 * sum(sea_axis)),
        ("wider, dimmer vacuum shock", sum(vac_edge) > sum(air_far) + 30
         and max(sum(vac_near), sum(vac_edge)) < sum(air_edge) - 15),
        ("dry jet has a faint warm exit and a dim wake", 22 < dry_exit[0] < 130
         and dry_exit[0] > dry_exit[2] + 10 and max(dry_wake) < 65),
        ("blue hydrolox and xenon", all(b > 75 and b > r + 25 for r, _, b in (hydrolox, xenon))),
    ]
    failures = [label for label, passed in checks if not passed]
    if failures:
        raise AssertionError(f"{', '.join(failures)}\nRGB samples: {readings}")
    print(f"Exhaust passed. RGB samples: {readings}")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        directory = Path(temp)
        gallery = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else directory / "exhaust.png"
        check(Path(sys.argv[1]).resolve(), directory, gallery)
