"""Collect and compare assembly, weld, joint, motor, gear, cut, feed, solar, water and exposure timings."""
import argparse
import csv
import filecmp
import gzip
import math
import os
from pathlib import Path
from random import Random
from statistics import median
import subprocess


HEADER = ("pair", "first", "build", "case", "metric", "parts", "hash", "batch", "samples_ns")
FEED = ("zero", "pulse", "forecast")
METHODS = (
    (("rows", "check"), ("kestrel", "saturn", "single", "eight", "stock_columns", "custom_columns", "many_rings")),
    (("weld",), ("kestrel", "yard", "mixed", "pair_16", "pair_32", "pair_128", "pair_256")),
    (FEED, ("lander", "kestrel", "saturn", "jet", "shared", "private")),
)
EXPECTED = {(case, metric) for metrics, cases in METHODS for case in cases for metric in metrics}
CUTS = {(case, metric) for case in ("kestrel", "saturn", "shared", "private", "isolated")
        for metric in ("craft_cut", "fragment_cut")}
SOLAR = {(case, "bus") for case in ("umbra", "earth", "moon", "io", "titan", "charon")}
SOLAR.add(("earth", "coast"))
PRESSURE = CUTS | {(case, metric) for case, metric in EXPECTED if metric in FEED} | {
    (case, "pressure") for case in ("lander", "kestrel", "saturn", "jet", "shared", "private", "linked", "restored")
}
WATER = {(case, metric) for case in ("tank", "box", "taper", "cone")
         for metric in ("shore", "tilted")}
WATER.update(("tank", metric) for metric in ("dry", "deep", "ocean", "grazing"))
WATER.add(("landing", "mixed"))
JOINTS = {(case, "joint") for case in ("elbow_1", "inspection_1", "inspection_2", "inspection_3")}
SCALED = JOINTS | {(case, "joint") for case in
                   ("slew_32", "ram_128", "blocked_256", "slew_500", "elbow_500", "radial_35")}
JOINT_SCALE = SCALED | {(case, "joint_cpu") for case, _ in SCALED}
MOTORS = {(case, "motor") for case in
          ("arm", "obstruction", "slew_32", "ram_128", "elbow_128", "slew_500")}
GEAR = {(case, "gear") for case in ("extend", "retract", "clear", "long", "wheels")}
PRESCRIBED = {(case, metric) for case in ("arm", "kestrel", "wings", "columns")
              for metric in ("held", "sparse", "half", "dense")}
EXPOSURE = PRESCRIBED | {("arm", "drive"), ("arm", "braked"), ("kestrel", "launch")}
SUITES = {"assembly": EXPECTED, "cuts": CUTS, "solar": SOLAR,
          "pressure": PRESSURE, "water": WATER, "exposure": EXPOSURE,
          "prescribed": PRESCRIBED, "joints": JOINTS, "joint-scale": JOINT_SCALE,
          "motors": MOTORS, "gear": GEAR}
WORKLOADS = set().union(*SUITES.values())
PERCENTILES = (50, 95, 99)


TEST_ARGS = ("--ignored", "--nocapture", "--test-threads=1")
# Each paired suite selects the same driver arguments on both builds.
DRIVERS = {
    "cuts": ("routing_cut_timing", *TEST_ARGS),
    "solar": (),
    "pressure": ("craft::routing::performance::", *TEST_ARGS),
    "water": (),
    "exposure": ("flight_exposure_refresh_timing", *TEST_ARGS),
    "joints": ("--joints",),
    "joint-scale": ("--joint-scale",),
    "motors": ("flight_motor_timing", *TEST_ARGS),
    "gear": ("gear_drive_timing", *TEST_ARGS),
}


def collect(path, binaries, pairs, *, suite="assembly"):
    programs = [p.resolve(strict=True) for p in binaries]
    if suite == "assembly":
        assembly, candidate, routing, revised = programs
        jobs = (
            ((assembly, candidate), ()),
            ((assembly, candidate), ("--welds",)),
            ((routing, revised), ("routing_schedule_timing", *TEST_ARGS)),
        )
    else:
        jobs = ((programs, DRIVERS[suite]),)
    if any(filecmp.cmp(a, b, shallow=False) for a, b in zip(programs[::2], programs[1::2])):
        raise ValueError("identical executables, build each revision in its own Cargo target directory")
    env = {k: v for k, v in os.environ.items() if not k.startswith("ASTRAL_")}
    env["ASTRAL_EXPLORERS_SAMPLE_SERIES"] = "1"
    rng = Random(20261226)
    order = [i % 2 for i in range(pairs)]
    rng.shuffle(order)
    with gzip.open(path, "xt", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(HEADER)
        for pair, first in enumerate(order):
            # Keep paired processes adjacent, shuffle workload order per block.
            for paths, args in rng.sample(jobs, len(jobs)):
                for build in (first, 1 - first):
                    result = subprocess.run([paths[build], *args], capture_output=True, env=env, text=True)
                    if result.returncode:
                        raise RuntimeError(result.stdout + result.stderr)
                    for line in result.stderr.splitlines():
                        if line.startswith("timing,"):
                            writer.writerow((pair, first, build, *line.split(",")[1:]))
            stream.flush()
            print(f"Completed pair {pair + 1}/{pairs}", flush=True)


def read_blocks(rows, *, expected=None, pair_count=None):
    if tuple(next(rows, ())) != HEADER:
        raise ValueError("unexpected series columns")
    blocks, identity, orders = {}, {}, {}
    workloads = WORKLOADS if expected is None else expected
    for pair, first, build, case, metric, parts, digest, batch, series in rows:
        pair, first, build = int(pair), int(first), int(build)
        key = (case, metric)
        if key not in workloads or first not in (0, 1) or build not in (0, 1):
            raise ValueError(f"invalid workload or build for {key}")
        if orders.setdefault(pair, first) != first:
            raise ValueError(f"conflicting order for pair {pair}")
        data = blocks.setdefault(pair, {}).setdefault(key, [])
        expected_build = 1 - first if data else first
        if len(data) >= 2 or build != expected_build:
            raise ValueError(f"duplicate or out-of-order build for pair {pair} {key}")
        values = sorted(int(t) for t in series.split())
        size = 101 if key in PRESSURE or key in EXPOSURE else 401
        batch = int(batch)
        if len(values) != size or values[0] < 0 or batch < 1 or int(parts) < 1:
            raise ValueError(f"invalid timing series for pair {pair} {key}")
        if key in GEAR and batch != 1:
            raise ValueError(f"invalid gear batch for pair {pair} {key}")
        if len(digest) != 16 or any(c not in "0123456789abcdef" for c in digest):
            raise ValueError(f"invalid output hash for pair {pair} {key}")
        signature = (int(parts), digest, batch)
        if identity.setdefault(key, signature) != signature:
            raise ValueError(f"output or batch mismatch for pair {pair} {key}")
        data.append([values[math.ceil(p * size / 100) - 1] for p in PERCENTILES])
        if len(data) == 2 and first:
            data.reverse()
    if not blocks or set(blocks) != set(range(len(blocks))):
        raise ValueError("missing pairs")
    if pair_count is not None and len(blocks) != pair_count:
        raise ValueError(f"expected {pair_count} pairs, found {len(blocks)}")
    if expected is None:
        expected = next((suite for suite in SUITES.values() if blocks[0].keys() == suite), None)
    for pair, block in blocks.items():
        if block.keys() != expected or any(len(v) != 2 for v in block.values()):
            raise ValueError(f"incomplete pair {pair}")
    if expected == PRESSURE and identity["linked", "pressure"] != identity["restored", "pressure"]:
        raise ValueError("linked and restored feeds must produce the same output and work")
    if expected == JOINT_SCALE:
        for case, metric in SCALED:
            if identity[case, metric] != identity[case, "joint_cpu"]:
                raise ValueError(f"different outputs for the two clocks on {case}")
    return list(blocks.values())


def report(blocks):
    rng = Random(733)
    print("case metric p before_ns after_ns paired_change_pct ci95_low ci95_high pairs")
    for case, metric in sorted(blocks[0]):
        pairs = [block[case, metric] for block in blocks]
        for i, p in enumerate(PERCENTILES):
            before, after = zip(*((a[i], b[i]) for a, b in pairs))
            if min(before) <= 0:
                raise ValueError(f"insufficient timer resolution for {case} {metric}")
            delta = [100 * (b / a - 1) for a, b in zip(before, after)]
            # Resample whole paired processes, never individual adjacent steps.
            boot = sorted(median(rng.choices(delta, k=len(pairs))) for _ in range(10_000))
            print(case, metric, p, median(before), median(after),
                  *(f"{v:+.2f}" for v in (median(delta), boot[249], boot[9749])), len(blocks))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("series", type=Path, help="gzip CSV recording")
    capture = parser.add_mutually_exclusive_group()
    capture.add_argument("--collect", dest="assembly", nargs=4, type=Path,
                         metavar=("ASSEMBLY_BEFORE", "ASSEMBLY_AFTER", "ROUTING_BEFORE", "ROUTING_AFTER"))
    for suite in DRIVERS:
        capture.add_argument(f"--collect-{suite}", dest=suite, nargs=2, type=Path, metavar=("BEFORE", "AFTER"))
    capture.add_argument("--suite", choices=SUITES, help="require this workload set when reading an archive")
    parser.add_argument("--pairs", type=int, help="pairs to collect (default 30) or expect in an archive")
    args = parser.parse_args()
    mode = next((key for key in ("assembly", *DRIVERS) if vars(args)[key]), None)
    expected = SUITES.get(mode or args.suite)
    if mode:
        if args.pairs is None:
            args.pairs = 30
        if args.pairs < 2:
            parser.error("at least two paired processes required")
        collect(args.series, vars(args)[mode], args.pairs, suite=mode)
    try:
        with gzip.open(args.series, "rt", newline="") as stream:
            report(read_blocks(csv.reader(stream), expected=expected, pair_count=args.pairs))
    except (OSError, EOFError, ValueError, csv.Error) as error:
        parser.error(str(error))
