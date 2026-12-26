#!/usr/bin/env python3
"""Pair matched replays or live loopback stress runs and summarize the raw blocks."""
import argparse
import csv
import os
from pathlib import Path
import random
from statistics import median
import subprocess

HEADER = "pair,first,build,players,ms,direct,forecast_crc,n,steps,cpu_ns,p50_ns,p95_ns,p99_ns,cpu95_ns,cpu99_ns"
STRESS = ("pair,first,build,players,ms,jitter,join_polls,end_crc,up,down,udp,backwards,behind,"
          "lag95,max_m,comparisons,repairs,host_n,host_steps,host_cpu,host_p50,host_p95,host_p99,"
          "guest_n,guest_steps,guest_cpu,guest_p50,guest_p95,guest_p99")
CASES = {(str(p), str(t), d) for p, d in [(2, "false"), (4, "false"), (4, "true")]
         for t in (20, 80, 180, 500)}
SEED = 5073


def run(binary, ticks, stress):
    env = dict(os.environ, ASTRAL_LAN_TICKS=str(ticks))
    case, tag = "lan_replay_matrix", "REPLAY,"
    if stress:
        case, tag = "lan_latency_matrix", "LAN,"
        env.update(ASTRAL_LAN_CRAFT="trainer", ASTRAL_LAN_PERIOD="1")
    result = subprocess.run(
        [str(binary.resolve()), case, "--ignored", "--nocapture", "--test-threads=1"],
        env=env, capture_output=True, text=True,
    )
    if result.returncode:
        raise RuntimeError(result.stderr + result.stdout)
    rows = [line.split(",")[1:] for line in result.stderr.splitlines() if line.startswith(tag)]
    if stress and "21 parts per craft, one stick sample every 1 poll" not in result.stderr:
        raise ValueError("Both executables must include the trainer stress workload")
    fields = (STRESS if stress else HEADER).split(",")[3:]
    count = fields.index("host_n" if stress else "n")
    if (len(rows) != len(CASES) or {tuple(row[:3]) for row in rows} != CASES
            or any(len(row) != len(fields) or int(row[count]) != ticks for row in rows)):
        raise ValueError(f"Incomplete benchmark in {binary}: {result.stderr}")
    return rows


def collect(args):
    rng = random.Random(SEED)
    order = ["before", "after"] * (args.pairs // 2)
    if args.pairs % 2:
        order.append(rng.choice(["before", "after"]))
    rng.shuffle(order)
    expected = {}
    with args.csv.open("x", newline="") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow((STRESS if args.stress else HEADER).split(","))
        for pair, first in enumerate(order, 1):
            for build in [first, "after" if first == "before" else "before"]:
                for row in run(getattr(args, build), args.ticks, args.stress):
                    key = tuple(row[:3])
                    # Socket scheduling varies across runs. The Rust test
                    # checks every guest against that run's own host.
                    if not args.stress and expected.setdefault(key, row[3]) != row[3]:
                        raise ValueError(f"Forecasts differed at pair {pair}, {key}")
                    writer.writerow([pair, first, build, *row])
            out.flush()
            print(f"Completed pair {pair}/{args.pairs}", flush=True)


def summarize(path):
    with path.open(newline="") as source:
        rows = list(csv.DictReader(source))
    n = len(rows) // (2 * len(CASES))
    if n < 2 or len(rows) != n * 2 * len(CASES):
        raise ValueError("Need at least two complete process pairs")
    rng = random.Random(SEED)
    draws = [rng.choices(range(n), k=n) for _ in range(10_000)]
    stress = "jitter" in rows[0]
    mode = "jitter" if stress else "direct"
    identity = ("host_n", "guest_n") if stress else ("forecast_crc", "n")
    metrics = (("lag95", "guest_steps", "guest_cpu", "guest_p95", "guest_p99") if stress else
               ("cpu_ns", "cpu95_ns", "cpu99_ns", "p50_ns", "p95_ns", "p99_ns"))
    print(f"players,ms,{mode},metric,before,after,gain_pct,low95,high95")
    for key in sorted(CASES, key=lambda k: (k[0], k[2], int(k[1]))):
        group = [r for r in rows if (r["players"], r["ms"], r[mode]) == key]
        if len(group) != 2 * n or len({tuple(r[k] for k in identity) for r in group}) != 1:
            raise ValueError(f"Unmatched workload for {key}")
        index = {(int(r["pair"]), r["build"]): r for r in group}
        for metric in metrics:
            old, new = [[int(index[i, b][metric]) for i in range(1, n + 1)]
                        for b in ("before", "after")]
            gains = [100 * (1 - b / a) for a, b in zip(old, new)]
            samples = sorted(median(gains[i] for i in block) for block in draws)
            print(*key, metric, median(old), median(new), f"{median(gains):.1f}",
                  f"{samples[249]:.1f}", f"{samples[9749]:.1f}", sep=",")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", type=Path)
    parser.add_argument("--before", type=Path)
    parser.add_argument("--after", type=Path)
    parser.add_argument("--stress", action="store_true", help="collect 60 Hz trainer runs over sockets")
    parser.add_argument("--ticks", type=int, default=360)
    parser.add_argument("--pairs", type=int, default=30)
    args = parser.parse_args()
    if args.before or args.after:
        if not (args.before and args.after and args.ticks > 0 and args.pairs >= 2):
            parser.error("Supply both builds, at least one tick and at least two pairs")
        collect(args)
    summarize(args.csv)
