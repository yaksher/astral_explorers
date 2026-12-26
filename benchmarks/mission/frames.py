"""Replay the same controls through serial and paced full-panel Metal frames."""
import argparse
import csv
import gzip
import math
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from checkpoint_images import case_settings, recording_ticks


def lunar_window(event):
    _, tick, _ = case_settings("lune-" + event)
    return "lune", tick - 180, 360


# The starting tick is the last completed step before measured frame 0.
# Each measured frame advances once, including during long time warp.
WINDOWS = {
    "launch": ("lune", 0, 360),
    "ascent": ("lune", 2670, 360),
    "atmosphere": ("lune", 6000, 360),
    "stage1": lunar_window("stage1"),
    "stage2": lunar_window("stage2"),
    "stage3": lunar_window("stage3"),
    "entry": lunar_window("map"),
    "descent": lunar_window("descent"),
    "landing": ("lune", case_settings("lune-end")[1] - 360, 360),
    "map": lunar_window("map"),
    **{name: (name, 0, recording_ticks(Path(__file__).with_name(name + ".kmr")))
       for name in ("formation", "closing", "impact", "avoid")},
}
# Published timing and occlusion archives used different lunar recordings.
# Choose one schedule for the entire input, including both display modes.
ARCHIVE_STARTS = {
    "atmosphere": 17670,
    "stage1": 21322, "stage2": 65538, "entry": 994124,
    "descent": 1287352, "landing": 1288876, "map": 994124,
}
ARCHIVE_COUNTS = {"formation": 145, "closing": 92, "impact": 68, "avoid": 234}
OCCLUSION_STARTS = {"descent": 86794, "landing": 126587, "map": 64512}
PERIOD = 1000 / 60
CLOCK = ["tick", "seconds", "body", "status", "stages", "parts", "debris",
         "revision", "contacts", "starts", "patches"]


def check_event(case, rows):
    # Frame zero advances the first tick, so frame 179 reaches the event.
    i = len(rows) // 2 - 1
    if case in ("stage1", "stage2", "stage3"):
        found = int(rows[i - 1]["stages"]) == int(rows[i]["stages"]) + 1
    elif case in ("entry", "map"):
        found = rows[i - 1]["body"] == "Earth" and rows[i]["body"] == "Moon"
    elif case == "descent":
        found = rows[i - 1]["thrust"] == "false" and rows[i]["thrust"] == "true"
    else:
        return
    if not found:
        raise ValueError(f"{case}: expected event at tick {rows[i]['tick']}")


def collect(binary, folder, case, mode, cover=False):
    name, start, count = WINDOWS[case]
    tape = Path(__file__).with_name(name + ".kmr")
    output = folder / (mode + ".png")
    record = folder / (mode + ".kfr")
    steps = folder / (mode + ".csv")
    env = {k: v for k, v in os.environ.items() if not k.startswith("ASTRAL_EXPLORERS_")}
    env.update(ASTRAL_EXPLORERS_PROFILE=str(count), ASTRAL_EXPLORERS_PROFILE_CPU="1",
               ASTRAL_EXPLORERS_RECORD_FRAME=str(record))
    if mode == "paced":
        env["ASTRAL_EXPLORERS_PRESENT"] = "1"
        if cover:
            env["ASTRAL_EXPLORERS_PROFILE_COVER"] = "1"
    command = [binary, "--capture", output, "timeline", tape, str(start), steps]
    if case == "map":
        command.append("--map")
    result = subprocess.run(command, env=env, check=True, text=True, stdout=subprocess.PIPE)
    frames = list(csv.DictReader(result.stdout.splitlines()))
    with steps.open() as f:
        clock = list(csv.DictReader(f))
    if len(clock) != count + 30 or len(frames) != count:
        raise RuntimeError(f"Incomplete profile for {case} {mode}")
    rows = []
    for index, (t, f) in enumerate(zip(clock[30:], frames, strict=True)):
        if int(t["frame"]) != index or t["frame"] != f["frame"] or int(t["tick"]) != start + index + 1:
            raise ValueError("Frame and control clocks diverged")
        if not 0 <= float(t["step_ns"]) * 1e-6 <= float(f["callback_ms"]) + 1e-6:
            raise ValueError("Control work must be included in the callback")
        rows.append(dict(case=case, mode=mode, **t) | f)
    check_event(case, rows)
    return rows, record.read_bytes()


def write_series(args, path):
    with gzip.open(path, "xt", newline="") as out:
        writer = None
        for case in args.case or WINDOWS:
            with TemporaryDirectory() as name:
                folder = Path(name)
                # The distinct mode keeps a missing paced half detectable.
                mode = "offscreen" if args.offscreen else "serial"
                serial, record = collect(args.run, folder, case, mode)
                if writer is None:
                    writer = csv.DictWriter(out, list(serial[0]))
                    writer.writeheader()
                writer.writerows(serial)
                if args.offscreen:
                    continue
                paced, presented = collect(args.run, folder, case, "paced", args.cover)
                for a, b in zip(serial, paced, strict=True):
                    for field in (*CLOCK, "thrust"):
                        if a[field] != b[field]:
                            raise ValueError(f"{case} {a['frame']} {field} differs")
                if record != presented:
                    raise ValueError(f"{case} final render record differs")
                writer.writerows(paced)


def run(args):
    if args.series.exists():
        raise FileExistsError(args.series)
    # A closed window can interrupt a multi-case run after several valid
    # pairs. Only publish a file once all requested cases have finished.
    with TemporaryDirectory(dir=args.series.parent) as folder:
        path = Path(folder) / args.series.name
        write_series(args, path)
        validate(path)
        os.link(path, args.series)


def percentile(values, p):
    if not values:
        return math.nan
    return sorted(values)[math.ceil(p * len(values)) - 1]


def debt(costs):
    current = peak = 0.
    for cost in costs:
        current = max(0., current + cost - PERIOD)
        peak = max(peak, current)
    return peak, current


TIMING = ("step_ns", "step_cpu_ns", "callback_ms", "submit_ms", "gpu_ms",
          "ready_ms", "end_to_end_ms", "gpu_end_ms", "presented_ms", "interval_ms",
          "callback_cpu_ms", "submit_cpu_ms")
HOST = ("frame_ms", "acquire_ms", "idle_ms", "queue_ms")
DELAYS = ("target_ms", "drawable_ms", "slot_wait_ms", "completion_ms")
DISCRETE = ("stages", "parts", "debris", "revision", "contacts", "starts",
            "patches", "in_flight", "hitch")


def validate(path):
    """Validate a current or archived series before reporting any statistics."""
    scenes = {}
    archived = None
    offscreen = None
    with gzip.open(path, "rt", newline="") as f:
        reader = csv.DictReader(f)
        required = {"case", "mode", "frame", *CLOCK, *TIMING, *DISCRETE}
        if not required <= set(reader.fieldnames or ()):
            raise ValueError(f"Missing frame fields: {required - set(reader.fieldnames or ())}")
        # The published archives predate the host and presentation measurements.
        # Accept an older complete schema, never a partial set of clocks.
        columns = set(reader.fieldnames)
        starts = OCCLUSION_STARTS if "visible" in columns else ARCHIVE_STARTS
        counts = {} if "visible" in columns else ARCHIVE_COUNTS
        timing = TIMING
        if columns.intersection((*DELAYS, "visible")):
            missing = {*HOST, *DELAYS, "visible"} - columns
            if missing:
                raise ValueError(f"Missing delay fields: {sorted(missing)}")
            timing += DELAYS
        if columns.intersection(HOST):
            if not set(HOST) <= columns:
                raise ValueError(f"Missing host fields: {sorted(set(HOST) - columns)}")
            timing += HOST
        for row in reader:
            case, mode = row["case"], row["mode"]
            if case not in WINDOWS or mode not in ("serial", "paced", "offscreen"):
                raise ValueError(f"{case} {mode} frame {row['frame']}: invalid case or mode")
            if offscreen is None:
                offscreen = mode == "offscreen"
            if offscreen != (mode == "offscreen"):
                raise ValueError("Cannot mix offscreen and paired frame series")
            if offscreen and "visible" not in columns:
                raise ValueError("Missing offscreen visibility field")
            rows = scenes.setdefault((case, mode), [])
            index = len(rows)
            def bad(field, reason):
                raise ValueError(f"{case} {mode} frame {index} {field}: {reason}")
            _, start, count = WINDOWS[case]
            if not offscreen and case in starts and start != starts[case]:
                if archived is None:
                    archived = row["tick"] == str(starts[case] + 1)
                if archived:
                    start = starts[case]
            if row["frame"] != str(index) or index >= max(count, counts.get(case, 0)):
                bad("frame", f"expected contiguous frame {index}, got {row['frame']}")
            if row["tick"] != str(start + index + 1):
                bad("tick", f"expected {start + index + 1}, got {row['tick']}")
            for field in (*timing, "seconds"):
                try:
                    value = float(row[field])
                except (TypeError, ValueError):
                    bad(field, "invalid number")
                if not math.isfinite(value) or value < 0:
                    bad(field, "expected finite nonnegative value")
            if "visible" in columns:
                if row["visible"] not in ("0", "1"):
                    bad("visible", "expected a visibility bit")
                for part, whole in (("drawable_ms", "acquire_ms"), ("slot_wait_ms", "submit_ms")):
                    if float(row[part]) > float(row[whole]) + 1e-6:
                        bad(part, f"exceeds {whole}")
                if mode != "paced":
                    for field in ("visible", "target_ms", "presented_ms", "interval_ms"):
                        if float(row[field]):
                            bad(field, "unexpected offscreen presentation")
            for field in DISCRETE:
                try:
                    value = int(row[field])
                except (TypeError, ValueError):
                    bad(field, "invalid integer")
                if value < 0:
                    bad(field, "negative count")
            for field in ("body", "status"):
                if not row[field]:
                    bad(field, "missing value")
            if None in row:
                bad("row", "unexpected column")
            rows.append(row)
    if not scenes:
        raise ValueError("Empty frame archive")
    for case in dict.fromkeys(c for c, _ in scenes):
        _, _, count = WINDOWS[case]
        if archived:
            count = counts.get(case, count)
        for mode in (("offscreen",) if offscreen else ("serial", "paced")):
            if len(scenes.get((case, mode), [])) != count:
                n = len(scenes.get((case, mode), []))
                raise ValueError(f"{case} {mode} frame {n} frame: incomplete series (expected {count})")
        if offscreen:
            continue
        for serial, paced in zip(scenes[case, "serial"], scenes[case, "paced"]):
            for field in CLOCK:
                if serial[field] != paced[field]:
                    raise ValueError(f"{case} paced frame {paced['frame']} {field}: differs from serial")
    return scenes


def report(path):
    scenes = validate(path)
    for (case, mode), rows in scenes.items():
        paced = mode == "paced"

        def column(key):
            return [float(r[key]) for r in rows]

        physics = [n * 1e-6 for n in column("step_ns")]
        rest = [c + s - p for c, s, p in zip(column("callback_ms"), column("submit_ms"), physics)]
        gpu = column("gpu_ms")
        ready = column("ready_ms")
        times = column("interval_ms" if paced else "end_to_end_ms")
        # A drawable with no presentation time has no cadence sample. Count it
        # separately. The next displayed frame retains the whole elapsed gap.
        observed = [t for t in times if t > 0] if paced else times
        missing = sum(t == 0 for t in column("presented_ms")) if paced else 0
        limit = 1.5 * PERIOD if paced else PERIOD
        missed = sum(t > limit for t in observed)

        def p95(values):
            return percentile(values, 0.95)

        def p99(values):
            return percentile(values, 0.99)

        print(f"{case} {mode} n={len(rows)} physics_ms={p95(physics):.3f}/{p99(physics):.3f}/{max(physics):.3f}"
              f" cpu_total_ms={sum(column('step_cpu_ns'))*1e-6:.3f} other_p95={p95(rest):.3f}"
              f" gpu={p95(gpu):.3f}/{p99(gpu):.3f} ready_p99={p99(ready):.3f}"
              f" cadence_or_elapsed={p95(observed):.3f}/{p99(observed):.3f}/{max(observed, default=math.nan):.3f}"
              f" missed={missed} missing={missing} hitches={sum(t > 33.33 for t in observed)}"
              f" in_flight={int(max(column('in_flight')))} step_debt={debt(physics)[0]:.3f}"
              + ("" if paced else f" serial_debt={debt(times)[0]:.3f}/{debt(times)[1]:.3f}"))
        for row, t in zip(rows, times):
            if t > 33.33:
                print(f"  {case} {mode} frame {row['frame']} tick {row['tick']} {t:.3f} ms")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("series", type=Path)
    parser.add_argument("--run", type=Path)
    parser.add_argument("--case", choices=WINDOWS, action="append")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--cover", action="store_true",
                      help="cover the paced benchmark window for two seconds")
    mode.add_argument("--offscreen", action="store_true",
                      help="measure serial work and debt without opening a presentation window")
    args = parser.parse_args()
    if (args.cover or args.offscreen) and not args.run:
        parser.error("--cover and --offscreen require --run")
    if args.run:
        run(args)
    report(args.series)
