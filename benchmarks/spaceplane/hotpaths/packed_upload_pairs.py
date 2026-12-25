"""Compare actual Vulkan buffer copy passes for identical stock KFR packets."""
import argparse
import csv
import math
import os
from pathlib import Path
import subprocess

SCENES = {"pad": ["pad"], "coast": ["orbit", "Earth", "1"],
          "ascent": ["flight", "1"], "map": ["map", "1500"], "bay": ["bay"]}


def run(binary, args, env):
    r = subprocess.run([binary, *map(str, args)], env=env,
                       capture_output=True, text=True, check=True)
    if any(x in r.stdout + r.stderr for x in
           ("Validation Error", "Assertion failure", "[mvk-error]")):
        raise ValueError(r.stderr)
    if "SDL GPU driver: vulkan" not in r.stderr or "Vulkan MSAA: 1" not in r.stderr:
        raise ValueError("Expected one-sample Vulkan")
    return r.stderr


def rows(log, tag):
    return [tuple(map(int, x[1:])) for x in csv.reader(log.splitlines())
            if x[:1] == [tag]]


def capture_pair(bins, original, out, env, cases):
    for c in cases:
        for v, exe in bins.items():
            if v == "A":
                continue  # Already recorded by the exact baseline.
            kfr = out / f"{c}-{v}.kfr"
            png = out / f"{c}-{v}.png"
            log = run(exe, ["--capture", png, *SCENES[c]],
                      env | {"ASTRAL_EXPLORERS_RECORD_FRAME": str(kfr),
                             "ASTRAL_EXPLORERS_VULKAN_DEBUG": "1"})
            (out / f"{c}-capture.log").write_text(log)
        for ext in ("png", "kfr"):
            if (original / f"{c}.{ext}").read_bytes() != (out / f"{c}-B.{ext}").read_bytes():
                raise ValueError(f"{c}: changed {ext}")
        print("capture exact", c, flush=True)


def paired(a, b, original, out, profile, count, cases, orders, frames):
    if frames < 4:
        raise ValueError("At least two warmed frames required")
    out.mkdir(parents=True, exist_ok=False)
    env = {k: v for k, v in os.environ.items()
           if not k.startswith("ASTRAL_EXPLORERS_") and k != "LD_PRELOAD"}
    env.update(LP_NUM_THREADS="1", ASTRAL_EXPLORERS_VULKAN_MSAA="1")
    bins = {"A": a, "B": b}
    capture_pair(bins, original, out, env, cases)
    result, expected = [], {}
    for block, order in enumerate(orders):
        for c in cases:
            for v in order:
                pre = out / f"{c}-{block}-{v}"
                png = pre.with_suffix(".png")
                log = run(bins[v], ["--replay-frame", original / f"{c}.kfr", png],
                          env | {"ASTRAL_EXPLORERS_VERIFY_REPLAY": str(frames),
                                 "ASTRAL_EXPLORERS_REPLAY_TIMINGS": "1",
                                 "LD_PRELOAD": str(profile)})
                pre.with_suffix(".log").write_text(log)
                r = rows(log, "copy_pass")
                native = rows(log, "replay_ns")
                if (f"{frames} identical Vulkan replay frames" not in log or
                        len(r) != frames or len(native) != frames or
                        [x[0] for x in r] != list(range(frames)) or
                        [x[0] for x in native] != list(range(frames)) or
                        png.read_bytes() != (original / f"{c}.png").read_bytes()):
                    raise ValueError(f"{c}: incomplete or changed replay")
                metadata = [x[:3] for x in r]
                if metadata != expected.setdefault(c, metadata):
                    raise ValueError(f"{c}: changed upload call count or bytes")
                for x, n in zip(r[2:], native[2:]):
                    if min(x[3:]) < 0 or x[3] > x[5] or n[1] + n[2] > n[3]:
                        raise ValueError(f"{c}: invalid timings")
                    result.append((block, v, c, *x, *n[1:]))
                print("timed", block, v, c, flush=True)
    with (out / "rows.csv").open("w") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(("block", "variant", "case", "frame", "uploads", "bytes",
                    "copy_cpu_ns", "copy_wall_ns", "submit_cpu_ns", "submit_wall_ns",
                    "replay_submit_ns", "replay_fence_ns", "replay_total_ns"))
        w.writerows(result)
    if count:
        counts = []
        for c in cases:
            for v, exe in bins.items():
                png = out / f"{c}-count-{v}.png"
                log = run(exe, ["--replay-frame", original / f"{c}.kfr", png],
                          env | {"ASTRAL_EXPLORERS_VERIFY_REPLAY": str(frames),
                                 "LD_PRELOAD": str(count)})
                r = rows(log, "transfers")
                if len(r) != 1 or png.read_bytes() != (original / f"{c}.png").read_bytes():
                    raise ValueError(f"{c}: transfer-count run failed")
                counts.append((c, v, *r[0]))
                print("counts", c, v, *r[0], flush=True)
        with (out / "counts.csv").open("w") as f:
            w = csv.writer(f, lineterminator="\n")
            w.writerow(("case", "variant", "create_count", "create_cpu_ns", "map_count",
                        "map_cpu_ns", "release_count", "release_cpu_ns"))
            w.writerows(counts)
    for c in cases:
        for v in bins:
            r = [x for x in result if x[1:3] == (v, c)]
            print(c, v, len(r), *(round(sorted(x[j] for x in r)[math.ceil(len(r)*q)-1]/1e3, 2)
                                  for j in (6, 8, 12) for q in (.5, .95)), flush=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ("before", "after", "original", "out", "profile"):
        p.add_argument(arg, type=Path)
    p.add_argument("--count", type=Path)
    p.add_argument("--case", action="append", choices=SCENES)
    p.add_argument("--order", action="append", choices=("AB", "BA"))
    p.add_argument("--frames", type=int, default=6)
    a = p.parse_args()
    paired(a.before.resolve(), a.after.resolve(), a.original.resolve(), a.out.resolve(),
           a.profile.resolve(), a.count.resolve() if a.count else None,
           a.case or list(SCENES), a.order or ["AB", "BA", "AB"], a.frames)
