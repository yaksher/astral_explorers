#!/usr/bin/env python3
"""Exercise the production capture, KFR replay and swapchain entry points.

No game/imported assets are required for the independent tiny depth/HUD
oracle. This script uses stock parts for the other captures.
"""
import argparse
import os
from pathlib import Path
import re
import struct
import subprocess
from tempfile import TemporaryDirectory
import zlib

from check_gallery_png import validate_png


def fixture(path):
    s=[0.0]*92
    s[0:2]=[64.,64.]
    s[23:26]=[0.,0.,1.]
    s[26:29]=[1.,0.,0.]
    s[29:32]=[0.,1.,0.]
    s[32:35]=[32.,32.,32.]
    s[39:42]=[0.,0.,-1.]
    s[59:68]=[1.,0.,0.,0.,1.,0.,0.,0.,1.]
    s[11]=s[69]=s[70]=-1.
    header=b"KFR\x19"+struct.pack("<IIffQII92f",64,64,64.,64.,1,6,0,*s)
    # A near red triangle is submitted first, then a farther blue one.
    # Both occupy the same central region. The far triangle also extends
    # further to the left. A green HUD quad must cover both at the center.
    def tri(coords,z,color):
        return b"".join(struct.pack("<6f4I",(x-32)*z/32,(32-y)*z/32,z,0.,0.,-1.,color,0,0,0)
                        for x,y in coords)
    near=tri([(20,16),(44,16),(32,48)],2.,0xff0000ff)
    far=tri([(10,10),(54,10),(32,60)],4.,0x0000ffff)
    hud=b"".join(struct.pack("<ffI",x,y,0x00ff00ff) for x,y in
                 [(28,29),(36,29),(36,36),(28,29),(36,36),(28,36)])
    # Asymmetric diagnostic quad, away from the central HUD and both
    # triangles. Test its center and the two singly mirrored centers.
    hud+=b"".join(struct.pack("<ffI",x,y,0xd80ab4ff) for x,y in
                  [(6,46),(13,46),(13,53),(6,46),(13,53),(6,53)])
    def batch(n,data=b""):return struct.pack("<I",n)+data
    record=header+batch(12,hud)+batch(0)+batch(6,near+far)+batch(6,struct.pack("<6I",0,1,2,3,4,5))
    record+=batch(0)*11
    path.write_bytes(record+struct.pack("<I",zlib.crc32(record)))

MARK = (180, 10, 216, 255)  # BGRA includes 0x0a to catch Windows text output.
MARK_X, MARK_Y = 9, 49
SIZE = 64


def check_depth_hud(raw, samples):
    """Reject horizontal and vertical flips even with python -O."""
    if len(raw) != SIZE * SIZE * 4:
        raise AssertionError(f"MSAA {samples}: incorrect BGRA size {len(raw)}")

    def pixel(x, y):
        offset = 4 * (y * SIZE + x)
        return tuple(raw[offset:offset + 4])

    center = pixel(MARK_X, MARK_Y)
    if center != MARK:
        raise AssertionError(f"MSAA {samples}: asymmetric HUD mark at {(MARK_X, MARK_Y)}: expected {MARK}, got {center}")
    for x, y in ((SIZE - 1 - MARK_X, MARK_Y), (MARK_X, SIZE - 1 - MARK_Y)):
        if pixel(x, y) == MARK:
            raise AssertionError(f"MSAA {samples}: unexpected mirrored HUD mark at {(x, y)}")
    b,g,r,a = pixel(32,20)
    if not (r > b + 80 and r > g + 80):
        raise AssertionError(f"MSAA {samples}: near depth color {pixel(32,20)}")
    b,g,r,a = pixel(14,14)
    if not (b > r + 80 and b > g + 80):
        raise AssertionError(f"MSAA {samples}: far depth color {pixel(14,14)}")
    if pixel(32,32) != (0,255,0,255):
        raise AssertionError(f"MSAA {samples}: HUD center {pixel(32,32)}")


def check_window_timings(err, frames):
    rows = [line for line in err.splitlines() if line.startswith("window_ns")]
    if len(rows) != frames:
        raise ValueError(f"expected {frames} window timings, got {len(rows)}")
    sizes = []
    for i, line in enumerate(rows):
        fields = line.split(",")
        if len(fields) != 10 or fields[0] != "window_ns" or any(
                not field.isascii() or not field.isdecimal() for field in fields[1:]):
            raise ValueError(f"invalid window timing: {line}")
        frame, w, h, scene, total, acquire, cb, enc, sub = map(int, fields[1:])
        if frame != i or min(w, h) == 0 or scene > 3:
            raise ValueError(f"invalid window frame or dimensions: {line}")
        if total <= 0 or total < acquire + cb + enc + sub:
            raise ValueError(f"invalid window timing totals: {line}")
        sizes.append((w, h))
    return sizes


def check_lifecycle(err, mode):
    pixels = check_window_timings(err, 4)
    prefix = "Vulkan lifecycle: "
    rows = [line[len(prefix):] for line in err.splitlines()
            if line.startswith(prefix) and not line.startswith(prefix + "waiting for ")]
    if len(rows) != 6 or mode not in ("resize", "focus"):
        raise ValueError(f"incomplete window lifecycle: {rows}")
    sizes = []
    for i, row in enumerate((rows[0], rows[1], rows[2], rows[4]), 1):
        match = re.fullmatch(rf"submit {i} at ([0-9]+)x([0-9]+) points, ([0-9]+)x([0-9]+) pixels", row)
        if not match:
            raise ValueError(f"expected window submission {i}: {row}")
        size = tuple(map(int, match.groups()))
        if min(size) <= 0 or size[2:] != pixels[i - 1]:
            raise ValueError(f"inconsistent window size: {row}")
        sizes.append(size)
    first, changed, returned, restored = sizes
    if (changed[0] == first[0] or changed[1] != first[1] or changed[2] == first[2]
            or returned != first or restored != first):
        raise ValueError(f"expected a width change and return to original size: {sizes}")
    event = "1" if mode == "focus" else "[01]"
    result = "passed" if mode == "focus" else "not requested"
    if not (re.fullmatch(f"minimized and suspended, focus lost={event}", rows[3]) and
            re.fullmatch(f"restored and submitted, focus gained={event}, focus check={result}", rows[5])):
        raise ValueError(f"missing {mode} events during minimize and restore: {rows}")


def check_record(path, dimensions):
    data = path.read_bytes()
    if len(data) < 4 + struct.calcsize("<IIffQII92f") + 4 or data[:4] != b"KFR\x19" or (
            zlib.crc32(memoryview(data)[:-4]) != struct.unpack("<I", data[-4:])[0]):
        raise ValueError(f"invalid KFR record: {path}")
    if struct.unpack_from("<II", data, 4) != dimensions:
        raise ValueError(f"unexpected KFR dimensions: {path}")
    return data


def check_png(path, dimensions):
    with path.open("rb") as stream:
        validate_png(stream, dimensions=dimensions)


def qualify(binary, out, window=False, fixture_only=False, lifecycle=None):
    env = dict(os.environ)
    for key in ("ASTRAL_EXPLORERS_RECORD_FRAME", "ASTRAL_EXPLORERS_VERIFY_REPLAY",
                "ASTRAL_EXPLORERS_FIRST_FRAME", "ASTRAL_EXPLORERS_PANEL",
                "ASTRAL_EXPLORERS_VERIFY_CAPTURE", "ASTRAL_EXPLORERS_REPLAY_TIMINGS",
                "ASTRAL_EXPLORERS_PROFILE", "ASTRAL_EXPLORERS_VULKAN_WINDOW_TIMINGS",
                "ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES", "ASTRAL_EXPLORERS_VULKAN_LIFECYCLE"):
        env.pop(key, None)
    env["ASTRAL_EXPLORERS_VULKAN_DEBUG"] = "1"

    def run(*argv, extra=None, rejection=None):
        result = subprocess.run([str(binary.resolve()), *map(str, argv)],
                                env={**env, **(extra or {})}, capture_output=True, timeout=180)
        err = result.stderr.decode(errors="replace")
        if b"Validation Error" in result.stdout or any(
                s in err for s in ("Validation Error", "Assertion failure", "[mvk-error]")):
            raise ValueError(f"Vulkan validation failed: {err} {result.stdout[:4096]!r}")
        if rejection is not None:
            if result.returncode != 1 or rejection not in err:
                raise ValueError(f"{argv}: expected rejection {rejection!r}, got {result.returncode}: {err}")
            print(err.strip())
            return
        if result.returncode:
            raise ValueError(f"{argv}: unexpected exit {result.returncode}: {err}")
        if "SDL GPU driver: vulkan" not in err:
            raise ValueError("Expected a Vulkan build. On macOS build with --features vulkan.")
        if extra and "ASTRAL_EXPLORERS_VULKAN_MSAA" in extra:
            requested = extra["ASTRAL_EXPLORERS_VULKAN_MSAA"]
            if f"Vulkan MSAA: {requested}" not in err.splitlines():
                raise ValueError(f"expected MSAA {requested}: {err}")
        if extra and "ASTRAL_EXPLORERS_VERIFY_REPLAY" in extra:
            repeats = extra["ASTRAL_EXPLORERS_VERIFY_REPLAY"]
            if f"{repeats} identical Vulkan replay frames" not in err.splitlines():
                raise ValueError(f"missing {repeats}-frame replay confirmation: {err}")
        if not argv:
            count = int(extra["ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES"])
            if f"Presented {count} Vulkan smoke frames" not in err.splitlines():
                raise ValueError(f"window closed before presenting {count} frames")
            if lifecycle:
                check_lifecycle(err, lifecycle)
            else:
                check_window_timings(err, count)
        print(err.strip())
        return result.stdout

    record = out / "depth.kfr"
    fixture(record)
    original = check_record(record, (SIZE, SIZE))
    for samples in ("1", "4"):
        png = out / f"depth-{samples}.png"
        raw = run("--replay-frame", record, png, extra={
            "ASTRAL_EXPLORERS_FIRST_FRAME": "bgra", "ASTRAL_EXPLORERS_VERIFY_REPLAY": "2",
            "ASTRAL_EXPLORERS_VULKAN_MSAA": samples})
        check_depth_hud(raw, samples)
        check_png(png, (SIZE, SIZE))
    if fixture_only:
        return
    alias = out / "alias.kfr"
    os.link(record, alias)
    run("--replay-frame", record, alias, rejection="Choose separate paths for the frame record and PNG")
    if not record.samefile(alias) or record.read_bytes() != original:
        raise ValueError("hard-link input was altered")
    invalid = out / "truncated.kfr"
    invalid.write_bytes(original[:-1])
    absent = out / "invalid.png"
    run("--replay-frame", invalid, absent, rejection="Could not read frame")
    if os.path.lexists(absent):
        raise ValueError("invalid record created a PNG")
    for name, scene in (("bay", ["bay"]), ("flight", ["flight", "1"]),
                        ("map", ["map", "1500"]), ("track", ["track", "8.6", "pair"])):
        png, kfr, replay = (out / f"{name}{suffix}" for suffix in (".png", ".kfr", "-replay.png"))
        run("--capture", png, *scene, extra={"ASTRAL_EXPLORERS_RECORD_FRAME": str(kfr)})
        check_png(png, (1440, 900))
        check_record(kfr, (1440, 900))
        run("--replay-frame", kfr, replay, extra={"ASTRAL_EXPLORERS_VERIFY_REPLAY": "2"})
        if replay.read_bytes() != png.read_bytes():
            raise ValueError(f"{name}: capture and replay PNGs differ")
    if lifecycle:
        for samples in ("1", "4"):
            run(extra={"ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES": "4",
                       "ASTRAL_EXPLORERS_VULKAN_WINDOW_TIMINGS": "1",
                       "ASTRAL_EXPLORERS_VULKAN_LIFECYCLE": lifecycle,
                       "ASTRAL_EXPLORERS_VULKAN_REPORT": "1",
                       "ASTRAL_EXPLORERS_VULKAN_MSAA": samples})
    elif window:
        run(extra={"ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES": "3",
                   "ASTRAL_EXPLORERS_VULKAN_WINDOW_TIMINGS": "1"})


def publish(binary, out, window=False, fixture_only=False, lifecycle=None):
    """Check fresh evidence on each run, leaving earlier results alone on failure."""
    out = out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix=".vulkan-check-", dir=out) as tmp:
        scratch = Path(tmp)
        qualify(binary, scratch, window, fixture_only, lifecycle)
        for path in scratch.iterdir():
            path.replace(out / path.name)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--out", type=Path, default=Path("target/vulkan-check"))
    options = parser.add_mutually_exclusive_group()
    options.add_argument("--window", action="store_true", help="also acquire and submit three swapchain images")
    options.add_argument("--fixture-only", action="store_true", help="only the independent depth/HUD fixture")
    options.add_argument("--lifecycle", choices=("resize", "focus"),
                         help="resize, minimize and restore at 1x and 4x, optionally requiring keyboard focus events")
    args = parser.parse_args()
    try:
        publish(args.binary, args.out, args.window, args.fixture_only, args.lifecycle)
    except (OSError, ValueError, AssertionError, subprocess.SubprocessError) as error:
        parser.exit(1, f"{error}\n")
    print("Vulkan depth/HUD and orientation fixture passed at 1x and 4x." if args.fixture_only else
          "Vulkan depth/HUD, record guards, stock capture and repeat replay checks passed.")
    if args.lifecycle:
        print(f"Vulkan window lifecycle ({args.lifecycle}) passed at 1x and 4x.")


if __name__ == "__main__":
    main()
