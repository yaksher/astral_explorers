"""Matched software Vulkan replay timings; no GPU timestamp or FPS claim."""
import argparse
import csv
import math
import os
from pathlib import Path
import subprocess

SCENES = {"ascent": ["flight", "1"], "coast": ["orbit", "Earth", "1"],
          "ground": ["pad"], "map": ["map", "1"]}


def run(exe, args, env):
    p = subprocess.run([exe, *map(str, args)], env=env,
                       capture_output=True, text=True, check=True)
    if any(error in p.stderr or error in p.stdout
           for error in ("Validation Error", "Assertion failure", "[mvk-error]")):
        raise ValueError(p.stderr)
    if "SDL GPU driver: vulkan" not in p.stderr or "Vulkan MSAA: 1" not in p.stderr:
        raise ValueError("Expected Vulkan at the requested one-sample setting")
    return p.stderr


def paired(a, b, out, preload):
    out.mkdir(exist_ok=False, parents=True)
    env = {k: v for k, v in os.environ.items()
           if not k.startswith("ASTRAL_EXPLORERS_")}
    env.update(LP_NUM_THREADS="1", XDG_DATA_HOME=str(out / "data"),
               ASTRAL_EXPLORERS_VULKAN_MSAA="1",
               ASTRAL_EXPLORERS_VULKAN_DEBUG="1")
    bins = {"A": a, "B": b}
    for name, scene in SCENES.items():
        for variant, exe in bins.items():
            record, png = (out / f"{name}-{variant}.{ext}" for ext in ("kfr", "png"))
            run(exe, ["--capture", png, *scene],
                dict(env, ASTRAL_EXPLORERS_RECORD_FRAME=str(record)))
        for ext in ("kfr", "png"):
            if (out / f"{name}-A.{ext}").read_bytes() != (out / f"{name}-B.{ext}").read_bytes():
                raise ValueError(f"{name}: {ext} capture differs")
        print("capture exact", name, flush=True)

    rows = []
    for block, variants in enumerate(("AB", "BA", "AB")):
        for name in SCENES:
            for variant in variants:
                png = out / f"{name}-{block}-{variant}.png"
                err = run(bins[variant], ["--replay-frame", out / f"{name}-A.kfr", png],
                          dict(env, ASTRAL_EXPLORERS_VERIFY_REPLAY="8",
                               ASTRAL_EXPLORERS_REPLAY_TIMINGS="1"))
                data = [r[1:] for r in csv.reader(err.splitlines()) if r[:1] == ["replay_ns"]]
                if "8 identical Vulkan replay frames" not in err or len(data) != 8:
                    raise ValueError(f"{name}: incomplete verified replay")
                if png.read_bytes() != (out / f"{name}-A.png").read_bytes():
                    raise ValueError(f"{name}: replay differs")
                for i, r in enumerate(data):
                    frame, submit, wait, total = map(int, r)
                    if frame != i or min(submit, wait) < 0 or total < submit + wait:
                        raise ValueError(f"{name}: invalid replay timings")
                    if i >= 2:
                        rows.append([block, variant, name, frame, submit, wait, total])
                print("timed", block, variant, name, flush=True)
    with (out / "timings.csv").open("w") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(("block", "variant", "scene", "frame", "submit_ns", "fence_ns", "total_ns"))
        w.writerows(rows)
    # Interposition is performed separately because its timer perturbs the
    # host timings. It accounts for these SDL API calls only, not all
    # Vulkan allocator calls or asynchronous device work.
    if preload:
        counts = []
        for name in SCENES:
            for variant, exe in bins.items():
                png = out / f"{name}-count-{variant}.png"
                err = run(exe, ["--replay-frame", out / f"{name}-A.kfr", png],
                          dict(env, ASTRAL_EXPLORERS_VERIFY_REPLAY="8",
                               LD_PRELOAD=str(preload)))
                record = [r[1:] for r in csv.reader(err.splitlines()) if r[:1] == ["transfers"]]
                if len(record) != 1 or png.read_bytes() != (out / f"{name}-A.png").read_bytes():
                    raise ValueError(f"{name}: transfer count run incomplete")
                counts.append([variant, name, *map(int, record[0])])
        with (out / "allocs.csv").open("w") as f:
            w = csv.writer(f, lineterminator="\n")
            w.writerow(("variant", "scene", "create_count", "create_thread_ns",
                        "map_count", "map_thread_ns", "release_count", "release_thread_ns"))
            w.writerows(counts)
    for name in SCENES:
        for variant in bins:
            r = [x for x in rows if x[1:3] == [variant, name]]
            print(name, variant, len(r), *(
                round(sorted(x[j] for x in r)[math.ceil(len(r)*q)-1] / 1e6, 4)
                for j in (4, 5, 6) for q in (.5, .95)))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("before", type=Path)
    p.add_argument("after", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--preload", type=Path, help="optional Linux transfer-count library")
    args = p.parse_args()
    paired(args.before.resolve(), args.after.resolve(), args.out.resolve(),
           args.preload.resolve() if args.preload else None)
