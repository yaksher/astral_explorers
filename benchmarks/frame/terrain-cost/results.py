"""Keep the shore-time definitions. Add a calling-thread diagnostic and frame 32."""
import csv
from pathlib import Path
import sys

if not __debug__:
    raise RuntimeError("Assertions required")

# The reference reducer reads its data root from argv[1].
here = Path(__file__).resolve().parent
sys.path.insert(0, str(here.parent / "shore-time"))
import reduce as study

study.fixed["250"].append(32)
study.fixed["lune"].append(32)
original = study.series
native = study.metrics
study.metrics = [*native, "post_cpu_ms"]


def with_post_cpu(path, case):
    # The inherited reader and summary loop share one span list. Only
    # request native columns from the CSV, then summarize all nine.
    spans = study.metrics
    study.metrics = native
    try:
        run = original(path, case)
    finally:
        study.metrics = spans
    run["post_cpu_ms"] = [c - s for c, s in
                          zip(run["callback_cpu_ms"], run["step_cpu_ns"], strict=True)]
    assert min(run["post_cpu_ms"]) > 0
    return run


def save_summary():
    summaries = study.rows(study.dest / "summary.csv")
    pools = {(r["case"], r["span"], r["arm"]): r for r in study.rows(study.dest / "pooled.csv")
             if r["first"] == "overall"}
    with (study.dest / "screen.csv").open("x") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(["case", "span", "metric", "base_ms", "trial_ms", "gain_pct",
                         "lo_pct", "hi_pct", "base_first_pct", "trial_first_pct"])
        for r in summaries:
            if r["first"] != "overall" or r["metric"].startswith("over"):
                continue
            if r["span"] not in ("end_to_end_ms", "callback_ms", "post_cpu_ms") and r["metric"] not in ("p95", "p99"):
                continue
            key = [r[k] for k in ("case", "span", "metric")]
            split = {s["first"]: s["gain"] for s in summaries
                     if [s[k] for k in ("case", "span", "metric")] == key}
            vals = [r[k] for k in ("base", "trial", "gain", "lo", "hi")] + [split["base"], split["trial"]]
            writer.writerow(key + [f"{float(v):.4f}" for v in vals])
    with (study.dest / "stalls.csv").open("x") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(["case", "arm", "frames", "over16.67", "over33.33", "max_ms",
                         "peak_block", "peak_frame", "frame32_over33.33"])
        for (case, span, arm), row in pools.items():
            if span == "end_to_end_ms":
                trials = [r for r in study.rows(study.dest / "process.csv")
                          if r["case"] == case and r["span"] == span and r["arm"] == arm]
                writer.writerow([case, arm, row["calls"], row["over16.67"], row["over33.33"],
                                 row["worst"], row["peak_block"], row["peak_frame"],
                                 sum(float(r["at32"]) > 33.33 for r in trials)])


study.series = with_post_cpu
study.keys = study.stats([1] * 181, sorted(set().union(*study.fixed.values())))
study.dest = Path(sys.argv[2])
study.main()
save_summary()
