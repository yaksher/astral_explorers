"""Replay measured writer costs against nominal grants and nonblocking reads."""
from bisect import bisect_right
import csv
from pathlib import Path
import sys
from io import StringIO
from verify import CASES, rows

# Times are integer units of 1/120 nanosecond, so 60 and 120 Hz are exact.
MS = 120_000_000
FRAME = 2_000_000_000


def ceil_div(n, d):
    return (n + d - 1) // d


def read(stream, epochs, stock):
    ticks, current = [], []
    data = csv.DictReader(stream)
    assert data.fieldnames == ["tick", "slice", "elapsed_ns", "committed", "epoch_s"]
    for r in data:
        i = len(ticks)
        assert i + 1 < len(epochs) and int(r["tick"]) == i, (stream, r)
        assert int(r["slice"]) == len(current) and not (stock and current), r
        assert r["committed"] in ("true", "false")
        final = r["committed"] == "true"
        assert float(r["epoch_s"]) == epochs[i + final], r
        elapsed = int(r["elapsed_ns"])
        assert elapsed > 0
        current.append(elapsed * 120)
        if final:
            ticks.append(current)
            current = []
    assert not current and len(ticks) + 1 == len(epochs), stream
    return ticks


def cost(ticks):
    def tails(prefix, values):
        ordered = sorted(values)
        return {prefix + str(p): round(ordered[ceil_div(len(ordered) * p, 100) - 1] / MS, 4)
                for p in (50, 95, 99, 100)}
    full = list(map(sum, ticks))
    parts = [p for tick in ticks for p in tick]
    longest = max(parts)
    return dict(work_ms=round(sum(full) / MS, 4), polls=len(parts),
                tick_over_60=sum(t > FRAME for t in full),
                poll_over_8=sum(t > 8 * MS for t in parts),
                poll_over_60=sum(t > FRAME for t in parts),
                worst_tick=full.index(max(full)),
                worst_poll_tick=next(i for i, t in enumerate(ticks) if longest in t),
                **tails("tick_p", full), **tails("poll_p", parts))


def model(ticks, hz):
    # Nominal release for tick i is i/60. No grant starts early or in
    # parallel. Unused slots and slots occupied by overruns are lost.
    step = FRAME * 60 // hz if hz else 0
    finish, blocked, wait, ready = [], [], [], 0
    for i, tick in enumerate(ticks):
        ready = max(i * FRAME, ready)
        for j, elapsed in enumerate(tick):
            if step:
                ready = ceil_div(ready, step) * step
            if j == 0:
                started = ready
                wait.append(ready - i * FRAME)
            ready += elapsed
        blocked.append(ready - started)
        finish.append(ready)
    end = ceil_div(finish[-1], FRAME)
    last = 0
    distinct, debt, skipped = [0], [0], 0
    # At a tie, the commit is visible. Requests released exactly at
    # the read aren't overdue. A slow renderer can skip whole snapshots.
    for k in range(1, end + 1):
        complete = bisect_right(finish, k * FRAME)
        debt.append(min(k, len(ticks)) - complete)
        if complete != last:
            distinct.append(k)
            skipped += complete - last - 1
            last = complete
    assert last == len(ticks) and debt[-1] == 0
    peak = debt.index(max(debt))
    recovered = debt.index(0, peak)
    caught = [i for i, d in enumerate(debt) if d == 0]
    longest = max(b - a - 1 for a, b in zip(caught, caught[1:]))
    gap = max(b - a for a, b in zip(distinct, distinct[1:]))
    publish = max(b - a for a, b in zip([0] + finish, finish))
    return dict(repeats=end + 1 - len(distinct), skipped=skipped,
                gap_ms=round(gap * FRAME / MS, 4), publish_gap_ms=round(publish / MS, 4),
                input_block_ms=round(max(blocked) / MS, 4),
                start_lag_ms=round(max(wait) / MS, 4), longest_debt_reads=longest,
                peak_debt=max(debt), peak_read=peak, clear_read=recovered,
                recovery_ms=round((recovered - peak) * FRAME / MS, 4),
                drain_ms=round((end - len(ticks)) * FRAME / MS, 4))


def self_test():
    header = "tick,slice,elapsed_ns,committed,epoch_s\n"
    pair = "0,0,3,false,0\n0,1,4,true,1\n"
    assert read(StringIO(header + pair), [0, 1], False) == [[360, 480]]
    for bad in [pair.replace("false,0", "false,0.5"), pair.splitlines()[0],
                pair.replace("0,1,4", "0,2,4"), pair.replace("3,false", "0,false")]:
        try:
            read(StringIO(header + bad), [0, 1], False)
        except AssertionError:
            continue
        raise ValueError("accepted an invalid publication stream")
    clean = model([[MS]] * 4, 120)
    assert clean["repeats"] == clean["peak_debt"] == clean["drain_ms"] == 0
    # Finishes on read 2. With a backlog, commits 2 and 3 both precede read 3.
    tie = model([[FRAME, FRAME], [MS], [MS]], 120)
    assert (tie["repeats"], tie["skipped"], tie["peak_debt"], tie["clear_read"]) == (1, 1, 1, 3)
    # A poll over 8.333 ms misses one grant. The second can only start at 16.667.
    late = model([[9 * MS, MS]], 120)
    assert late["repeats"] == 1 and late["input_block_ms"] == 17.6667
    # At 60 grants/s even a single extra poll leaves the writer behind
    # until arrivals stop. Repeated views are not equivalent to lost ticks.
    slow = model([[MS, MS], [MS], [MS]], 60)
    assert slow["clear_read"] == 4 and slow["drain_ms"] == 16.6667


def slots(proof):
    # One synthetic nanosecond keeps every completion strictly after its
    # grant. Use only the clock-free 32-unit proof, no measured durations.
    output = None
    for case, n in CASES.items():
        ticks = [[120] * (1 + int(r["yields"])) for r in rows(proof / f"4-proof-{case}.csv", n)]
        for hz in (120, 60):
            result = dict(case=case, grant_hz=hz, **model(ticks, hz))
            if output is None:
                output = csv.DictWriter(sys.stdout, result, lineterminator="\n")
                output.writeheader()
            output.writerow(result)


def reduce(root, proof):
    output = None
    for case, n in CASES.items():
        epochs = [1 / 60 if case != "fly" else 0]
        epochs += [float(r["epoch"]) for r in rows(proof / f"4-stock-{case}.csv", n)]
        for block in sorted(p for p in root.iterdir() if p.is_dir() and p.name.isdigit()):
            for arm in ("stock", "sliced"):
                with (block / f"{arm}-{case}.csv").open() as stream:
                    work = read(stream, epochs, arm == "stock")
                charges = cost(work)
                for hz in ([0] if arm == "stock" else [0, 120, 60]):
                    result = dict(case=case, block=block.name, arm=arm, grant_hz=hz,
                                  **charges, **model(work, hz))
                    if output is None:
                        output = csv.DictWriter(sys.stdout, result, lineterminator="\n")
                        output.writeheader()
                    output.writerow(result)
    assert output is not None


if __name__ == "__main__":
    self_test()
    if sys.argv[1:2] == ["--slots"]:
        slots(Path(sys.argv[2]))
    elif len(sys.argv) > 1:
        reduce(*map(Path, sys.argv[1:]))
