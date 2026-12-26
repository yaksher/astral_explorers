#!/usr/bin/env python3
"""Pair matched replays or live loopback stress runs and summarize the raw blocks."""
import argparse
import csv
import filecmp
import os
from pathlib import Path
import random
from statistics import median
import subprocess
import sys

HEADER = "pair,first,build,players,ms,direct,forecast_crc,n,steps,cpu_ns,p50_ns,p95_ns,p99_ns,cpu95_ns,cpu99_ns"
HEALTH_FIELDS = ("sent", "accepted", "rejected", "max_view_age", "max_verified_age")
STRESS = ("pair,first,build,players,ms,jitter,join_polls,end_crc,up,down,udp,backwards,behind,"
          "lag95,max_m,comparisons,repairs,host_n,host_steps,host_cpu,host_p50,host_p95,host_p99,"
          "guest_n,guest_steps,guest_cpu,guest_p50,guest_p95,guest_p99,"
          + ",".join(HEALTH_FIELDS))
CAPACITY = ("pair,first,build,players,ms,limit,up,down,age95,other_age95,recovery,accepted,repairs,"
            "host_n,host_steps,host_cpu,host_p50,host_p95,host_p99,"
            "guest_n,guest_steps,guest_cpu,guest_p50,guest_p95,guest_p99")
DEADLINES = "pair,first,build,players,ms,jitter,sent,missed,delay50,delay95"
CHECKPOINT = ("pair,first,build,players,parts,recipients,checkpoint_crc,bytes,n,steps,"
              "cpu_ns,p50_ns,p95_ns,p99_ns,cpu95_ns,cpu99_ns")
RELAY = ("pair,first,build,players,parts,samples,accepted,previews,writes,end_crc,n,steps,"
         "cpu_ns,p50_ns,p95_ns,p99_ns,cpu95_ns,cpu99_ns")
RELAY_CASES = {("2", "3", "1"), ("3", "3", "1"), ("4", "3", "1"), ("4", "3", "3")}
BULK = ("pair,first,build,players,parts,bytes_per_poll,accepted,repairs,"
        "join_bytes,join_polls,patch_bytes,patch_polls,full_bytes,full_polls")
BULK_CASES = {("2", "3", "2048"), ("4", "21", "2048"), ("4", "19", "2048")}
BULK_METRICS = ("join_bytes", "join_polls", "patch_bytes", "patch_polls", "full_bytes", "full_polls")
CHECKPOINT_CASES = {("4", "21", str(n)) for n in (0, 1, 3)}
CASES = {(str(p), str(t), d) for p, d in [(2, "false"), (4, "false"), (4, "true")]
         for t in (20, 80, 180, 500)}
LIMITS = {("4", "80", limit) for limit in ("0", "256")}
EXTENDED_LIMITS = LIMITS | {("4", "80", "204")}
STICK_LIMITS = EXTENDED_LIMITS | {("4", "80", "160")}
FRAME_LIMITS = STICK_LIMITS | {("4", "80", "136")}
PATHS = {("2", str(ms), jitter) for ms in (20, 80, 180, 500) for jitter in ("false", "true")}
SEED = 5073


def capacity_cases(keys):
    cases = set(keys)
    if cases not in (LIMITS, EXTENDED_LIMITS, STICK_LIMITS, FRAME_LIMITS):
        raise ValueError(f"Invalid capacity routes: {sorted(cases)}")
    return cases


def check_health(key, ticks, counts):
    if key not in CASES or len(counts) != len(HEALTH_FIELDS) or None in counts:
        raise ValueError(f"Malformed HEALTH row for {key}: {counts}")
    values = [int(value) for value in counts]
    sent, accepted, rejected, _, _ = values
    expected = (int(key[0]) - 1) * (ticks + (ticks + 59) // 60)
    if min(values) < 0 or sent != expected or accepted + rejected != sent:
        raise ValueError(f"Invalid HEALTH counts for {key}: {counts}")


def run(binary, ticks, header):
    env = dict(os.environ, ASTRAL_LAN_TICKS=str(ticks))
    case, tag = "lan_replay_matrix", "REPLAY,"
    if header == STRESS:
        case, tag = "lan_latency_matrix", "LAN,"
        env.update(ASTRAL_LAN_CRAFT="trainer", ASTRAL_LAN_PERIOD="1")
    elif header == CAPACITY:
        case, tag = "lan_control_capacity", "CAPACITY,"
    elif header == DEADLINES:
        case, tag = "lan_discrete_deadlines", "DEADLINES,"
    elif header == CHECKPOINT:
        case, tag = "lan_checkpoint_batch", "CHECKPOINT,"
    elif header == RELAY:
        case, tag = "lan_relay_batch", "RELAY,"
    elif header == BULK:
        case, tag = "lan_checkpoint_capacity", "BULK,"
    result = subprocess.run(
        [str(binary.resolve()), case, "--ignored", "--nocapture", "--test-threads=1"],
        env=env, capture_output=True, text=True,
    )
    if result.returncode:
        raise RuntimeError(result.stderr + result.stdout)
    rows = [line.split(",")[1:] for line in result.stderr.splitlines() if line.startswith(tag)]
    if header == STRESS and "21 parts per craft, one stick sample every 1 poll" not in result.stderr:
        raise ValueError("Both executables must include the trainer stress workload")
    if header == STRESS:
        health_rows = [line.split(",")[1:] for line in result.stderr.splitlines()
                       if line.startswith("HEALTH,")]
        health = {}
        for row in health_rows:
            key = tuple(row[:3])
            if key in health:
                raise ValueError(f"Duplicate HEALTH row in {binary}: {key}")
            check_health(key, ticks, row[3:])
            health[key] = row[3:]
        if set(health) != CASES:
            raise ValueError(f"Missing or unexpected HEALTH routes in {binary}")
    cases, size = CASES, "n" if header == HEADER else "host_n"
    if header == CAPACITY:
        cases = capacity_cases(("4", "80", row[0]) for row in rows if row)
        rows = [["4", "80", *row] for row in rows]
    elif header == DEADLINES:
        cases, size = PATHS, "sent"
        rows = [["2", *row] for row in rows]
    elif header == CHECKPOINT:
        cases, size = CHECKPOINT_CASES, "n"
    elif header == RELAY:
        cases, size = RELAY_CASES, "n"
    elif header == BULK:
        cases, size = BULK_CASES, "accepted"
    fields = header.split(",")[3:]
    if header == STRESS:
        fields = fields[:-len(HEALTH_FIELDS)]
    count = fields.index(size)
    if (len(rows) != len(cases) or {tuple(row[:3]) for row in rows} != cases
            or any(len(row) != len(fields) or int(row[count]) != ticks for row in rows)):
        raise ValueError(f"Incomplete benchmark in {binary}: {result.stderr}")
    if header == STRESS:
        rows = [[*row, *health[tuple(row[:3])]] for row in rows]
    if header == CHECKPOINT:
        check_checkpoint([dict(zip(fields, row)) for row in rows], ticks)
    if header == RELAY:
        check_relay([dict(zip(fields, row)) for row in rows], ticks)
    if header == BULK:
        check_bulk([dict(zip(fields, row)) for row in rows])
    return rows


def check_bulk(rows):
    for row in rows:
        if (int(row["accepted"]) != 180 or int(row["repairs"]) != 2
                or any(int(row[field]) <= 0 for field in BULK_METRICS)):
            raise ValueError("Invalid bulk workload or counters")


def check_relay(rows, ticks):
    for row in rows:
        players, samples = int(row["players"]), int(row["samples"])
        accepted = ticks * players * samples
        if (ticks <= 0 or int(row["n"]) != ticks or int(row["steps"]) != 0
                or int(row["accepted"]) != accepted
                or int(row["previews"]) != accepted * (players - 1)
                or int(row["writes"]) <= 0 or int(row["end_crc"]) < 0):
            raise ValueError("Invalid relay workload or counters")


def check_checkpoint(rows, ticks):
    fleet = {(int(r["checkpoint_crc"]), int(r["bytes"])) for r in rows}
    if len(fleet) != 1 or any(size <= 0 for _, size in fleet):
        raise ValueError("Checkpoint fleet checksum or byte count differs")
    if ticks < 1 or any(int(r["n"]) != ticks or int(r["steps"]) != 0 for r in rows):
        raise ValueError("Checkpoint workload requires matching ticks and zero steps")


def collect(args):
    if filecmp.cmp(args.before, args.after, shallow=False):
        print("Warning: both executables are identical. This measures run-to-run noise.",
              file=sys.stderr)
    header = args.header
    rng = random.Random(SEED)
    order = ["before", "after"] * (args.pairs // 2)
    if args.pairs % 2:
        order.append(rng.choice(["before", "after"]))
    rng.shuffle(order)
    expected = {}
    capacity_routes = None
    with args.csv.open("x", newline="") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(header.split(","))
        for pair, first in enumerate(order, 1):
            for build in [first, "after" if first == "before" else "before"]:
                rows = run(getattr(args, build), args.ticks, header)
                if header == CAPACITY:
                    routes = capacity_cases(tuple(row[:3]) for row in rows)
                    if capacity_routes is not None and routes != capacity_routes:
                        raise ValueError("Capacity binaries must use the same limits")
                    capacity_routes = routes
                for row in rows:
                    key = tuple(row[:3])
                    # Socket scheduling varies across runs. The Rust test
                    # checks every guest against that run's own host.
                    if header == HEADER and expected.setdefault(key, row[3]) != row[3]:
                        raise ValueError(f"Forecasts differed at pair {pair}, {key}")
                    if header == CHECKPOINT and expected.setdefault("fleet", row[3:5]) != row[3:5]:
                        raise ValueError(f"Checkpoint fleet differed at pair {pair}, {key}")
                    if header == RELAY and expected.setdefault(key, row[6]) != row[6]:
                        raise ValueError(f"Relay checksum differed at pair {pair}, {key}")
                    writer.writerow([pair, first, build, *row])
            out.flush()
            print(f"Completed pair {pair}/{args.pairs}", flush=True)


def summarize(path):
    with path.open(newline="") as source:
        rows = list(csv.DictReader(source))
    fields = rows[0] if rows else {}
    if "join_bytes" in fields:
        cases = BULK_CASES
    elif "samples" in fields:
        cases = RELAY_CASES
    elif "recipients" in fields:
        cases = CHECKPOINT_CASES
    elif "limit" in fields:
        cases = capacity_cases((r["players"], r["ms"], r["limit"]) for r in rows)
    else:
        cases = PATHS if "missed" in fields else CASES
    n = len(rows) // (2 * len(cases))
    if n < 2 or len(rows) != n * 2 * len(cases):
        raise ValueError("Need at least two complete process pairs")
    expected_builds = {(i, b) for i in range(1, n + 1) for b in ("before", "after")}
    rng = random.Random(SEED)
    draws = [rng.choices(range(n), k=n) for _ in range(10_000)]
    if "join_bytes" in fields:
        mode, identity = "bytes_per_poll", ("accepted", "repairs")
        check_bulk(rows)
        metrics = BULK_METRICS
    elif "samples" in fields:
        mode, identity = "samples", ("accepted", "previews", "end_crc", "n", "steps")
        check_relay(rows, int(rows[0]["n"]))
        metrics = ("writes", "cpu_ns", "p50_ns", "p95_ns", "p99_ns", "cpu95_ns", "cpu99_ns")
    elif "recipients" in fields:
        mode, identity = "recipients", ("checkpoint_crc", "bytes", "n", "steps")
        check_checkpoint(rows, int(rows[0]["n"]))
        metrics = ("cpu_ns", "p50_ns", "p95_ns", "p99_ns", "cpu95_ns", "cpu99_ns")
    elif "limit" in fields:
        mode = "limit"
        identity = ("host_n", "guest_n", "accepted")
        metrics = ("up", "down", "age95", "other_age95", "recovery", "guest_steps", "guest_cpu",
                   "guest_p95", "guest_p99")
        if any(r["accepted"] != "1440" or r["repairs"] != "0" for r in rows):
            raise ValueError("Capacity comparison requires all orders and no repairs")
    elif "missed" in fields:
        mode, identity = "jitter", ("sent",)
        metrics = ("missed", "delay50", "delay95")
    elif "jitter" in fields:
        mode, identity = "jitter", ("host_n", "guest_n")
        metrics = ("lag95", "guest_steps", "guest_cpu", "guest_p95", "guest_p99")
        metrics += tuple(field for field in ("max_m", "backwards", "behind", "comparisons")
                         if field in fields)
        if "backwards" in fields:
            for build in ("before", "after"):
                backwards = sum(int(r["backwards"]) for r in rows if r["build"] == build)
                if backwards:
                    print(f"{build}: backwards={backwards}", file=sys.stderr)
        if any(field in fields for field in HEALTH_FIELDS):
            if not all(field in fields for field in HEALTH_FIELDS):
                raise ValueError("Incomplete HEALTH columns")
            for r in rows:
                check_health((r["players"], r["ms"], r[mode]), int(r["host_n"]),
                             [r[field] for field in HEALTH_FIELDS])
            metrics += HEALTH_FIELDS + ("repairs",)
            # Medians alone can hide a rare rejection or repair.
            for build in ("before", "after"):
                selected = [r for r in rows if r["build"] == build]
                rejected = sum(int(r["rejected"]) for r in selected)
                repairs = sum(int(r["repairs"]) for r in selected)
                if rejected or repairs:
                    print(f"{build} ({len(selected)} runs) rejected_inputs={rejected} "
                          f"repairs={repairs}", file=sys.stderr)
    else:
        mode, identity = "direct", ("forecast_crc", "n")
        metrics = ("cpu_ns", "cpu95_ns", "cpu99_ns", "p50_ns", "p95_ns", "p99_ns", "steps")
    middle = "parts" if mode in ("recipients", "samples", "bytes_per_poll") else "ms"
    print(f"players,{middle},{mode},metric,before,after,gain_pct,low95,high95")
    for key in sorted(cases, key=lambda k: (k[0], k[2], int(k[1]))):
        group = [r for r in rows if (r["players"], r[middle], r[mode]) == key]
        if len(group) != 2 * n or len({tuple(r[k] for k in identity) for r in group}) != 1:
            raise ValueError(f"Unmatched workload for {key}")
        index = {(int(r["pair"]), r["build"]): r for r in group}
        if index.keys() != expected_builds:
            raise ValueError(f"Incomplete or duplicate pairs for {key}")
        for metric in metrics:
            if (metric == "max_m" and "comparisons" in fields
                    and any(int(r["comparisons"]) == 0 for r in group)):
                # A flight with no matching ticks reports the default zero.
                print(f"Skipping max_m for {key} due to missing observations", file=sys.stderr)
                continue
            number = float if metric == "max_m" else int
            old, new = [[number(index[i, b][metric]) for i in range(1, n + 1)]
                        for b in ("before", "after")]
            medians = (median(old), median(new))
            if metric == "max_m":
                # A median can fall halfway between two six-decimal samples.
                medians = tuple(round(value, 7) for value in medians)
            if 0 in old or metric in ("sent", "accepted", "comparisons"):
                print(*key, metric, *medians, "", "", "", sep=",")
                continue
            gains = [100 * (1 - b / a) for a, b in zip(old, new)]
            samples = sorted(median(gains[i] for i in block) for block in draws)
            print(*key, metric, *medians, f"{median(gains):.1f}",
                  f"{samples[249]:.1f}", f"{samples[9749]:.1f}", sep=",")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", type=Path)
    parser.add_argument("--before", type=Path)
    parser.add_argument("--after", type=Path)
    mode = parser.add_mutually_exclusive_group()
    parser.set_defaults(header=HEADER)
    mode.add_argument("--stress", action="store_const", dest="header", const=STRESS,
                      help="collect 60 Hz trainer runs over sockets")
    mode.add_argument("--capacity", action="store_const", dest="header", const=CAPACITY,
                      help="collect control bandwidth runs over sockets")
    mode.add_argument("--deadlines", action="store_const", dest="header", const=DEADLINES,
                      help="measure discrete input deadlines on steady and jittery paths")
    mode.add_argument("--relay", action="store_const", dest="header", const=RELAY,
                      help="measure simultaneous control relays")
    mode.add_argument("--bulk", action="store_const", dest="header", const=BULK,
                      help="measure checkpoint transfer capacity")
    mode.add_argument("--checkpoint", action="store_const", dest="header", const=CHECKPOINT,
                      help="measure simultaneous checkpoint publication")
    parser.add_argument("--ticks", type=int)
    parser.add_argument("--pairs", type=int, default=30)
    args = parser.parse_args()
    if args.before or args.after:
        fixed = {DEADLINES: 808, CAPACITY: 360, BULK: 180}.get(args.header)
        if args.ticks is None:
            args.ticks = fixed or 360
        if fixed and args.ticks != fixed:
            parser.error(f"This workload requires --ticks {fixed}")
        if not (args.before and args.after and args.ticks > 0 and args.pairs >= 2):
            parser.error("Supply both builds, at least one tick and at least two pairs")
        collect(args)
    summarize(args.csv)
