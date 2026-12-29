"""Single-worker play-profile pilot. Run only in a coordinated timing window."""
import csv
from datetime import datetime, timezone
from pathlib import Path
import statistics
import sys
from time import monotonic
from run import run, CASES


def rows(path):
    with path.open() as stream:
        return list(csv.DictReader(stream))


def measure(binary, root, baseline, blocks):
    root.mkdir(parents=True)
    deadline = monotonic() + 28
    with (root / "order.csv").open("w") as order:
        print("block,case,start_utc", file=order)
        for block in range(blocks + 1):
            for case in CASES if block % 2 == 0 else reversed(CASES):
                if monotonic() >= deadline:
                    raise TimeoutError("stop before the window ends")
                print(block, case, datetime.now(timezone.utc).isoformat(),
                      sep=",", file=order, flush=True)
                run(binary, root / str(block), [case], 3., timed=True)
                actual = rows(root / str(block) / case / "steps.csv")
                expected = rows(baseline / case / "steps.csv")
                for row in actual:
                    assert int(row["wall_ns"]) > 0
                    row["wall_ns"] = ""
                if actual != expected:
                    raise RuntimeError(case + " diverged during timing")
    print("finished", datetime.now(timezone.utc).isoformat())


def reduce(root, dest):
    by_case = {n: [] for n in CASES}
    with (dest / "clock.csv").open("w") as stream:
        print("case,block,step,wall_ns", file=stream)
        for run_row in rows(root / "order.csv"):
            case, block = run_row["case"], int(run_row["block"])
            values = []
            for row in rows(root / str(block) / case / "steps.csv"):
                t = int(row["wall_ns"])
                print(case, block, row["step"], t, sep=",", file=stream)
                values.append(t / 1e6)
            if block:
                by_case[case].append(values)
    with (dest / "cost.csv").open("w") as stream:
        print("case,blocks,calls_per_block,median_total_ms,median_peak_ms,p95_ms,p99_ms,max_ms,over16,over33", file=stream)
        for case, runs in by_case.items():
            pool = sorted(x for xs in runs for x in xs)
            assert len({len(xs) for xs in runs}) == 1
            print(case, len(runs), len(runs[0]), round(statistics.median(map(sum, runs)), 6),
                  round(statistics.median(map(max, runs)), 6), pool[-1-len(pool)//20],
                  pool[-1-len(pool)//100], max(pool), sum(x > 1000/60 for x in pool),
                  sum(x > 1000/30 for x in pool), sep=",", file=stream)


if __name__ == "__main__":
    if len(sys.argv) == 3:
        reduce(*map(Path, sys.argv[1:]))
    else:
        measure(*map(Path, sys.argv[1:4]), int(sys.argv[4]))
