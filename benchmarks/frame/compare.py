"""Pair Metal profiles or verified Vulkan frame replays from two release builds."""
import argparse
import csv
import gzip
import math
import os
from pathlib import Path
import random
import shutil
from statistics import median
import subprocess
from tempfile import TemporaryDirectory

from vulkan_timings import parse_timings

TIMES = ["callback_ms", "submit_ms", "gpu_ms", "end_to_end_ms"]
CPU = ["callback_cpu_ms", "submit_cpu_ms"]
VK_TIMES = ["replay_submit_ms", "fence_wait_ms", "readback_total_ms"]
WARMUP = 30
PAIRED_TIMES = ("callback_ms", "end_to_end_ms")
OPTIONAL_PAIRED_TIMES = ("submit_cpu_ms", "gpu_ms")
PAIRED_PERCENTILES = (95, 99)
TIMELINE = ("frame,tick,seconds,body,status,stages,thrust,parts,debris,revision,"
            "contacts,starts,step_ns,step_cpu_ns").split(",")


def timeline_clock(path, start, count):
    """Match every warm-up and measured step, excluding only the two clocks."""
    if not path.is_file():
        raise ValueError(f"missing timeline: {path}")
    steps = []
    with path.open(newline="") as stream:
        reader = csv.reader(stream)
        if next(reader, None) != TIMELINE:
            raise ValueError("unexpected timeline columns")
        # A run starting before tick 30 holds tick zero for the extra frames.
        previous_seconds = 0.0
        for frame, row in enumerate(reader, -WARMUP):
            tick = max(0, start + frame + 1)
            if (len(row) != len(TIMELINE) or row[:2] != [str(frame), str(tick)]
                    or not row[3].strip() or not row[4].strip() or row[6] not in ("true", "false")
                    or not all(t.isdecimal() for t in [row[5], *row[7:]])):
                raise ValueError(f"invalid timeline at frame {frame}, expected tick {tick}")
            seconds = float(row[2])
            if not math.isfinite(seconds) or seconds < previous_seconds:
                raise ValueError(f"invalid timeline seconds at frame {frame}")
            previous_seconds = seconds
            steps.append(row[:-2])
    if len(steps) != count + WARMUP:
        raise ValueError("incomplete timeline")
    return steps


def collect(args, work):
    rng = random.Random(args.seed)
    # Balance run order separately for each scene, then mix up the pairs.
    schedule = []
    workloads = ([(path.name, path) for path in args.replay] if args.replay else
                 [(scene, None) for scene in args.scene])
    for scene, replay in workloads:
        first = [i % 2 for i in range(args.pairs)]
        rng.shuffle(first)
        schedule.extend((scene, replay, i, order) for i, order in enumerate(first))
    rng.shuffle(schedule)
    env = {k: v for k, v in os.environ.items() if not k.startswith("ASTRAL_EXPLORERS_")}
    msaa = args.vulkan_msaa
    if msaa:
        env.update(SDL_VIDEODRIVER="offscreen", SDL_AUDIODRIVER="dummy",
                   ASTRAL_EXPLORERS_VULKAN_MSAA=str(msaa),
                   ASTRAL_EXPLORERS_VERIFY_REPLAY=str(args.frames + WARMUP),
                   ASTRAL_EXPLORERS_REPLAY_TIMINGS="1")
        fields = ["frame", *VK_TIMES, "msaa"]
    else:
        env["ASTRAL_EXPLORERS_PROFILE"] = str(args.frames)
        fields = ["frame", *TIMES, "patches"]
    if args.cpu:
        env["ASTRAL_EXPLORERS_PROFILE_CPU"] = "1"
        fields.extend(CPU)
    mismatches = []
    with gzip.open(args.series, "xt", newline="") as f:
        data = csv.writer(f)
        data.writerow(["scene", "pair", "first", "build", *fields])
        for number, (scene, replay, pair, first) in enumerate(schedule, 1):
            print(number, scene, pair, first, flush=True)
            patches = []
            capture = [] if replay else scene.split()
            timeline = capture[:1] == ["timeline"]
            if timeline:
                if (len(capture) < 3 or not capture[2].isdecimal()
                        or capture[3:] not in ([], ["--map"])):
                    raise ValueError("expected timeline FILE START_TICK [--map]")
                start = int(capture[2])
            for build in (first, 1 - first):
                png = work / f"{build}.png"
                record = work / f"{build}.kfr"
                png.unlink(missing_ok=True)
                record.unlink(missing_ok=True)
                if replay:
                    command = [args.compare[build], "--replay-frame", replay, png]
                else:
                    env["ASTRAL_EXPLORERS_RECORD_FRAME"] = str(record)
                    arguments = capture
                    if timeline:
                        trace = work / f"{build}.csv"
                        trace.unlink(missing_ok=True)
                        arguments = [*capture[:3], trace, *capture[3:]]
                    command = [args.compare[build], "--capture", png, *arguments]
                result = subprocess.run(command, stdout=subprocess.PIPE, text=True, env=env,
                                        stderr=subprocess.PIPE if msaa else None)
                if result.returncode and result.stderr:
                    raise RuntimeError(f"replay failed for {scene} build {build}: {result.stderr[-2000:]}")
                result.check_returncode()
                if timeline:
                    clock = timeline_clock(trace, start, args.frames)
                    if build == first:
                        reference = clock
                    elif clock != reference:
                        raise ValueError(f"timeline differs for {scene} pair {pair}")
                for output in ([png] if replay else [png, record]):
                    if not output.is_file() or output.stat().st_size == 0:
                        raise ValueError(f"missing or empty output: {output}")
                if msaa:
                    checked = parse_timings(result.stderr, msaa, args.frames + WARMUP)
                    for i, *times in checked[WARMUP:]:
                        data.writerow([scene, pair, first, build, i - WARMUP,
                                       *(ns / 1_000_000 for ns in times), msaa])
                    continue
                rows = list(csv.DictReader(result.stdout.splitlines()))
                if len(rows) != args.frames:
                    raise ValueError("incomplete profile")
                if args.cpu and not all(k in rows[0] for k in CPU):
                    raise ValueError("both executables must support ASTRAL_EXPLORERS_PROFILE_CPU")
                patches.append([row["patches"] for row in rows])
                for i, row in enumerate(rows):
                    if int(row["frame"]) != i or row["in_flight"] != "1":
                        raise ValueError("expected sequential offscreen frames")
                    data.writerow([scene, pair, first, build, *(row[k] for k in fields)])
            if not msaa and patches[0] != patches[1]:
                raise ValueError("patch counts differ")
            if not replay and (work / "0.kfr").read_bytes() != (work / "1.kfr").read_bytes():
                raise ValueError(f"final render records differ for {scene} pair {pair}")
            # Preserve both images for pixel inspection even if only the
            # encoder output differs. Finish the randomized schedule first.
            if (work / "0.png").read_bytes() != (work / "1.png").read_bytes():
                mismatch = args.series.with_name(f"{args.series.name}.{number}")
                mismatch.mkdir()
                for build in (0, 1):
                    shutil.copy(work / f"{build}.png", mismatch)
                shutil.copy(replay if replay else work / "0.kfr", mismatch)
                mismatches.append(str(mismatch))
            f.flush()
    return mismatches


def percentile_rank(count, p):
    return math.ceil(count * p / 100)


def percentile(ordered, p):
    return ordered[percentile_rank(len(ordered), p) - 1]


def read_pairs(series):
    scenes = {}
    with gzip.open(series, "rt", newline="") as f:
        rows = csv.DictReader(f)
        fields = rows.fieldnames or []
        if not fields:
            raise ValueError("empty frame timing data")
        vulkan = "msaa" in fields
        count_field = "msaa" if vulkan else "patches"
        clocks = VK_TIMES if vulkan else TIMES
        required = {"scene", "pair", "first", "build", "frame", count_field, *clocks}
        missing = required.difference(fields)
        if missing:
            raise ValueError(f"missing frame columns: {', '.join(sorted(missing))}")
        if len(set(fields)) != len(fields):
            raise ValueError("duplicate frame columns")
        if any(k in fields for k in CPU) and not all(k in fields for k in CPU):
            raise ValueError("incomplete thread CPU columns")
        if vulkan and set(fields) != required:
            raise ValueError("unexpected Vulkan columns")
        times = clocks + [k for k in CPU if k in fields]
        msaa = None
        current_pair = None
        for row in rows:
            scene = row["scene"]
            context = f"line {rows.line_num}, scene {scene!r}, pair {row['pair']}, frame {row['frame']}"
            if None in row or None in row.values():
                raise ValueError(f"{context}: wrong number of fields")
            if not scene.strip():
                raise ValueError(f"{context}: blank scene")
            try:
                pair, first, build, frame, count = (
                    int(row[name]) for name in ("pair", "first", "build", "frame", count_field)
                )
            except ValueError as error:
                raise ValueError(f"{context}: {error}") from error
            if pair < 0:
                raise ValueError(f"{context}: invalid pair number")
            if first not in (0, 1):
                raise ValueError(f"{context}: invalid first build {first}")
            if build not in (0, 1):
                raise ValueError(f"{context}: invalid build {build}")
            if vulkan:
                if count not in (1, 4) or msaa not in (None, count):
                    raise ValueError(f"{context}: invalid or inconsistent Vulkan MSAA")
                msaa = count
                scene = f"{scene} (Vulkan {msaa}×)"
            elif count < 0:
                raise ValueError(f"{context}: negative patch count")

            if (scene, pair) != current_pair:
                pairs = scenes.setdefault(scene, {})
                if pair in pairs:
                    raise ValueError(f"{context}: repeated pair block")
                if build != first:
                    raise ValueError(f"{context}: expected build {first} first, got build {build}")
                current_pair = (scene, pair)
                first_build = first
                runs = pairs[pair] = [[], []]
                patches = []
            if first != first_build:
                raise ValueError(f"{context}: first build changed from {first_build} to {first}")
            if build == first_build and runs[1 - first_build]:
                raise ValueError(f"{context}: build {build} resumed after the second build")

            samples = runs[build]
            if frame != len(samples):
                raise ValueError(f"{context}: expected frame {len(samples)} for build {build}")
            if build == first_build:
                patches.append(count)
            elif frame >= len(patches):
                raise ValueError(f"{context}: missing matching frame for build {first_build}")
            elif count != patches[frame]:
                raise ValueError(f"{context}: patch counts differ ({patches[frame]} vs {count})")

            values = []
            for name in times:
                try:
                    value = float(row[name])
                except ValueError as error:
                    raise ValueError(f"{context}: invalid frame time in {name}") from error
                if not math.isfinite(value) or value < 0:
                    raise ValueError(f"{context}: invalid frame time in {name}")
                values.append(value)
            if vulkan and values[0] + values[1] > values[2] + 1e-9:
                raise ValueError(f"{context}: replay intervals exceed total readback time")
            samples.append(values)

    if not scenes:
        raise ValueError("empty frame timing data")
    required_pairs = (VK_TIMES[0], VK_TIMES[2]) if vulkan else PAIRED_TIMES
    paired_columns = [(times.index(name), name) for name in required_pairs]
    lowest_p = PAIRED_PERCENTILES[0]
    for scene, pairs in scenes.items():
        frame_count = max(map(len, next(iter(pairs.values()))))
        rank = percentile_rank(frame_count, lowest_p)
        for pair in range(len(pairs)):
            if pair not in pairs:
                raise ValueError(f"scene {scene!r}: missing pair {pair}")
            before, after = pairs[pair]
            if len(before) != frame_count or len(after) != frame_count:
                raise ValueError(
                    f"scene {scene!r}, pair {pair}: expected {frame_count} frames per build, "
                    f"got {len(before)} for build 0 and {len(after)} for build 1"
                )
            for index, name in paired_columns:
                # All timings are nonnegative, so zeros precede every positive reading.
                if sum(frame[index] == 0 for frame in before) >= rank:
                    raise ValueError(f"scene {scene!r}, pair {pair}: zero baseline {name} p{lowest_p}")
    return scenes, times


def report(series):
    scenes, times = read_pairs(series)
    for scene, pairs in sorted(scenes.items()):
        frame_count = len(next(iter(pairs.values()))[0])
        print(scene, len(pairs), "pairs of", frame_count, "frames per build")
        for i, name in enumerate(times):
            blocks = [[sorted(frame[i] for frame in run) for run in pair] for pair in pairs.values()]
            for build in (0, 1):
                pooled = sorted(t for pair in blocks for t in pair[build])
                print(name, build, "p50/p95/p99/max",
                      *(f"{percentile(pooled, p):.3f}" for p in (50, 95, 99, 100)))
            if name in PAIRED_TIMES or name in OPTIONAL_PAIRED_TIMES or name in VK_TIMES:
                for p in PAIRED_PERCENTILES:
                    # Resample whole paired processes. Adjacent frames are correlated.
                    ratios = [100 * (percentile(b, p) / percentile(a, p) - 1)
                              for a, b in blocks if percentile(a, p) > 0]
                    if not ratios:
                        print(f"  paired p{p} change unavailable (zero baseline)")
                        continue
                    if len(ratios) != len(blocks):
                        print(f"  paired p{p}: omitted {len(blocks) - len(ratios)} zero baselines")
                    rng = random.Random(733)
                    boot = sorted(median(rng.choices(ratios, k=len(ratios))) for _ in range(10_000))
                    print(f"  median paired p{p} change {median(ratios):+.2f}%"
                          f"  95% CI [{percentile(boot, 2.5):+.2f}, {percentile(boot, 97.5):+.2f}]%")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("series", type=Path, help="gzip CSV to summarize or create")
    parser.add_argument("--compare", nargs=2, type=Path, metavar=("BEFORE", "AFTER"))
    workload = parser.add_mutually_exclusive_group()
    workload.add_argument("--scene", action="append", help="quoted capture arguments, repeatable")
    workload.add_argument("--replay", type=Path, action="append", help="KFR file to replay, repeatable")
    parser.add_argument("--frames", type=int, default=360)
    parser.add_argument("--pairs", type=int, default=30)
    parser.add_argument("--seed", type=int, default=481)
    parser.add_argument("--cpu", action="store_true", help="also sample render-thread CPU time on both builds")
    parser.add_argument("--vulkan-msaa", type=int, choices=(1, 4),
                        help="use verified Vulkan replay, excluding 30 warm-up frames")
    args = parser.parse_args()
    if args.vulkan_msaa:
        if not args.compare or not args.replay or args.cpu:
            parser.error("--vulkan-msaa requires --compare and --replay and excludes --cpu")
        if args.frames + WARMUP > 36_000:
            parser.error(f"Vulkan supports at most {36_000 - WARMUP} measured frames")
    mismatches = []
    if args.compare:
        keys = [p.name for p in args.replay] if args.replay else args.scene
        if (not keys or any(not key.strip() for key in keys)
                or len(keys) != len(set(keys)) or args.pairs < 1):
            parser.error("specify distinct scenes or replay filenames and a positive number of pairs")
        if args.replay and any(not p.is_file() or p.stat().st_size == 0 for p in args.replay):
            parser.error("replay files must exist and be nonempty")
        if not 1 <= args.frames <= 36_000:
            parser.error("specify 1 to 36000 frames")
        with TemporaryDirectory(dir=args.series.parent) as directory:
            mismatches = collect(args, Path(directory))
    elif args.scene or args.replay:
        parser.error("--scene and --replay require --compare")
    report(args.series)
    if mismatches:
        raise SystemExit("Inspect differing PNGs in " + ", ".join(mismatches))
