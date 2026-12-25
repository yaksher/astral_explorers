"""Check a replayed exhaust gallery on Metal or Vulkan.

Usage: python3 tools/test_exhaust.py ASTRAL_EXPLORERS [GALLERY.png] [MUZZLE.png] [CELLS.png]

Rows show F-1, Merlin, Merlin Vacuum, hydrolox, methalox, solid, dry turbine
and xenon. The left column uses sea-level confinement and the right depicts
vacuum. The fixture holds the nozzle diameter constant across all rows.
The muzzle gallery shows one shot at 14, 33, 60, 100 and 155 ms. Columns
run from sea level through thin air to vacuum. The third image shows a
methane bell at successively lower ambient pressures, including a matched
jet in the second row and free expansion in the last.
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


def effect_frame(streams):
    scene = [0.] * 92
    scene[:7] = [WIDTH, HEIGHT, 1, 0, 0, WIDTH, HEIGHT]
    scene[9:13] = [1737400, 1, 1, 10]
    scene[20:35] = [0, 10, 0, 0, 1, 0, 1, 0, 0, 0, 0, 1, WIDTH / 2, HEIGHT / 2, 2000]
    scene[39:42] = [.5, -.86, 0]
    scene[43:52] = scene[59:68] = [1, 0, 0, 0, 1, 0, 0, 0, 1]
    scene[53] = scene[55] = 1
    header = b"KFR\x14" + struct.pack("<IIffQII92f", WIDTH, HEIGHT, WIDTH, HEIGHT, 1, 0, 0, *scene)
    record = header + bytes(9 * 4) + struct.pack("<I", len(streams)) + b"".join(streams) + bytes(5 * 4)
    return record + struct.pack("<I", zlib.crc32(record))


# Same representative exit pressures in atmospheres as Flame::profile.
EXIT_ATM = {1: .65, 2: .78, 3: .06, 4: .16, 5: .55, 6: .8}


def fixture():
    streams = []
    for y, family, span in ROWS:
        for x, in_air in zip(EXITS, (True, False)):
            if not in_air and family == DRY_JET[1]:
                continue
            length = span if in_air or family == XENON[1] else .66 * span
            air = float(in_air and family != XENON[1])
            pressure = EXIT_ATM.get(family, 1.)
            mismatch = (pressure - 1) / (pressure + 1) if in_air else 0.
            streams.append(struct.pack("<12fII", (x - WIDTH / 2) / PIXELS_PER_METRE,
                                       2000 / PIXELS_PER_METRE, (HEIGHT / 2 - y) / PIXELS_PER_METRE,
                                       4.8, 1, 0, mismatch, 1, length, 0, 0, air, 12, 0xb0a61400 | family))
    return effect_frame(streams)


def region(raw, x, y, width, height):
    rows = [raw[4 * (yy * WIDTH + x):4 * (yy * WIDTH + x + width)]
            for yy in range(y, y + height)]
    return tuple(round(sum(sum(row[channel::4]) for row in rows) / (width * height))
                 for channel in (2, 1, 0))


def replay(binary, directory, gallery, frame):
    path = directory / "exhaust.kfr"
    path.write_bytes(frame)
    env = dict(os.environ, ASTRAL_EXPLORERS_FIRST_FRAME="bgra", ASTRAL_EXPLORERS_VERIFY_REPLAY="2")
    raw = subprocess.check_output([binary, "--replay-frame", path, gallery], env=env)
    if len(raw) != WIDTH * HEIGHT * 4:
        raise AssertionError("missing BGRA readback")
    return raw


def check(binary, directory, gallery):
    raw = replay(binary, directory, gallery, fixture())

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


def check_cells(binary, directory, gallery):
    # One methane bell at 22 pixels per exit radius. The second replay
    # disables only pressure mismatch, leaving all noise and camera data
    # the same. Include the low-pressure limit with mismatch near one.
    y_rows = [96, 278, 464, 738, 1132]
    pressure = (1., .55, .22, .001, 0.)
    exit_atm = EXIT_ATM[METHALOX[1]]
    pixels, x = 22, 48

    def cells(enabled):
        streams = []
        for y, ambient in zip(y_rows, pressure):
            mismatch = (exit_atm - ambient) / (exit_atm + ambient) if enabled and ambient else 0.
            air = min(1., ambient / exit_atm) ** .25
            length = METHALOX[2] * (.66 + .34 * air)
            streams.append(struct.pack("<12fII", (x - WIDTH / 2) / pixels,
                                       2000 / pixels, (HEIGHT / 2 - y) / pixels,
                                       4.8, 1, 0, mismatch, 1, length, 0, 0, air,
                                       12, 0xb0a61400 | METHALOX[1]))
        return effect_frame(streams)

    on = replay(binary, directory, gallery, cells(True))
    off = replay(binary, directory, directory / "control.png", cells(False))

    def lift(i, dx, dy=0):
        # Red is the least saturated channel of this blue flame.
        return (region(on, x + dx - 3, y_rows[i] + dy - 2, 6, 4)[0]
                - region(off, x + dx - 3, y_rows[i] + dy - 2, 6, 4)[0])

    # The front should move from the axis to the edge and back, rather
    # than flashing the whole cross section at once. As ambient pressure
    # drops, the first compression moves downstream and spacing grows.
    for i, axis, edge, next_axis in [(0, 40, 100, 150), (2, 140, 200, 280)]:
        for dx in (axis, next_axis):
            if lift(i, dx) < 35 or lift(i, dx, 19) >= 0:
                raise AssertionError(f"missing axial compression in row {i} at {dx}")
        if lift(i, edge, 19) < 28 or lift(i, edge) >= 15:
            raise AssertionError(f"missing oblique shock in row {i} at {edge}")
    if lift(2, 40) > 0 or lift(0, 60, 19) >= 0:
        raise AssertionError("pressure change did not move the first focus")
    for i in (1, 3, 4):
        a, b = ((y_rows[i] + dy) * WIDTH * 4 for dy in (-70, 70))
        if on[a:b] != off[a:b]:
            raise AssertionError(f"shock cells in matched or unconfined row {i}")
    if any(lift(0, dx) != 0 for dx in range(600, 800, 5)):
        raise AssertionError("shock pattern continues into the turbulent tail")
    print("Shock cell geometry, pressure response and downstream fade passed.")


def check_muzzle(binary, directory, gallery):
    # Same shot at 1 atm, 1/16 atm and in vacuum. Hold the seed and camera fixed.
    pixels = 165
    exits = (50, 370, 690)
    streams = []
    for y, age in [(128, .014), (390, .033), (660, .060), (920, .100), (1180, .155)]:
        for x, confinement in zip(exits, (1., .5, 0.)):
            streams.append(struct.pack("<12fII", (x - WIDTH / 2) / pixels, 2000 / pixels,
                                       (HEIGHT / 2 - y) / pixels, age, 0, 1, 0, .18,
                                       1, 0, 0, confinement, 0, 0x85ebca6b))
    raw = replay(binary, directory, gallery, effect_frame(streams))

    def red(y, dx, dy, w, h):
        return [region(raw, x + dx, y + dy, w, h)[0] for x in exits]

    flash = red(128, 6, -4, 18, 8)
    axis = red(390, 105, -4, 20, 8)
    edge = red(390, 60, 23, 20, 10)
    fading = red(660, 10, -4, 24, 8)
    smoke = red(1180, 60, -17, 60, 34)
    readings = dict(flash=flash, axis=axis, edge=edge, fading=fading, smoke=smoke)
    checks = [
        ("initial flash at all pressures", min(flash) > 190),
        ("shorter jet as pressure drops", axis[0] > axis[1] + 25 and axis[1] > axis[2] + 25),
        ("wider gas fan in thin air and vacuum", min(edge[1:]) > edge[0] + 15),
        ("earlier fade in vacuum", fading[0] > fading[2] + 35),
        ("smoke only in air", smoke[0] > smoke[1] > smoke[2] and smoke[0] > 40 and smoke[2] < 20),
    ]
    failures = [label for label, passed in checks if not passed]
    if failures:
        raise AssertionError(f"{', '.join(failures)}\nMuzzle red samples: {readings}")
    print(f"Muzzle passed. Red samples: {readings}")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        directory = Path(temp)
        gallery = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else directory / "exhaust.png"
        muzzle = Path(sys.argv[3]).resolve() if len(sys.argv) > 3 else directory / "muzzle.png"
        binary = Path(sys.argv[1]).resolve()
        check(binary, directory, gallery)
        check_muzzle(binary, directory, muzzle)
        cells = Path(sys.argv[4]).resolve() if len(sys.argv) > 4 else directory / "cells.png"
        check_cells(binary, directory, cells)
