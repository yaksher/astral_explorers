"""Summarize serial delays and paced presentation observations in a frame archive."""
import argparse
from collections import Counter
from itertools import groupby

from frames import PERIOD, validate


def serial_parts(row):
    """Partition serial elapsed time without counting GPU execution twice."""
    callback = float(row["callback_ms"])
    submit = float(row["submit_ms"])
    ready = float(row["ready_ms"])
    total = float(row["end_to_end_ms"])
    submitted = callback + submit
    # CSV clocks round independently to the nearest nanosecond.
    if max(submitted, ready) > total + 2e-6:
        raise ValueError("Serial submission or GPU completion exceeds elapsed time")
    gap = max(0., ready - submitted)
    remaining = max(0., total - submitted - gap)
    return callback, submit, gap, remaining


def deadline_phase(row):
    """Which phase was still in progress at the first missed serial deadline?"""
    callback, submit, gpu_gap, _ = serial_parts(row)
    if float(row["end_to_end_ms"]) <= PERIOD:
        return "on time"
    if callback > PERIOD:
        return "callback"
    if callback + submit > PERIOD:
        return "submit"
    if callback + submit + gpu_gap > PERIOD:
        return "GPU pending"
    return "after GPU"


def presentation(row):
    """Classify observed timing and visibility, retaining unknown values."""
    target = row.get("target_ms")
    target = float(target) if target not in (None, "") else 0.
    timing = ("ready" if float(row["ready_ms"]) <= target else "late") if target > 0 else "unknown"
    visibility = {"0": "occluded", "1": "visible"}.get(row.get("visible"), "unknown")
    return timing, visibility


def paced_flags(rows):
    """Missing presentations and long observed intervals are independent counts."""
    missing = [r for r in rows if float(r["presented_ms"]) == 0.]
    long = [r for r in rows if float(r["interval_ms"]) > 1.5 * PERIOD]
    return missing, long


def missing_runs(rows):
    """Keep consecutive gaps separate, even at the end of a capture."""
    for missing, group in groupby(rows, key=lambda r: float(r["presented_ms"]) == 0.):
        if missing:
            yield list(group)


def outside_work(row):
    """Lower bound on acquisition plus GPU queue time, allowing overlap with submit."""
    return max(0., float(row["ready_ms"]) - float(row["gpu_ms"])
               - float(row["callback_ms"]) - float(row["submit_ms"]))


def describe(row):
    return f"frame {row['frame']} tick {row['tick']}"


def classifications(rows):
    counts = Counter(presentation(r) for r in rows)
    return ", ".join(f"{timing}/{visibility}={n}"
                     for (timing, visibility), n in sorted(counts.items())) or "none"


def timing(row, name):
    return f"{float(row[name]):.3f} ms" if name in row else "unknown"


def report(path):
    for (case, mode), rows in validate(path).items():
        if mode == "serial":
            phases = Counter(map(deadline_phase, rows))
            slow = [r for r in rows if float(r["end_to_end_ms"]) > PERIOD]
            print(f"{case} serial over budget {len(slow)}/{len(rows)}")
            if not slow:
                continue
            print("  at deadline " + ", ".join(f"{key}={phases[key]}" for key in
                                               ("callback", "submit", "GPU pending", "after GPU")))
            row = max(slow, key=lambda r: float(r["end_to_end_ms"]))
            callback, submit, gap, remaining = serial_parts(row)
            print(f"  worst {describe(row)} total={float(row['end_to_end_ms']):.3f} ms"
                  f" callback={callback:.3f} submit={submit:.3f} GPU pending={gap:.3f} remaining={remaining:.3f}")
            print(f"  callback CPU={timing(row, 'callback_cpu_ms')} submit CPU={timing(row, 'submit_cpu_ms')}"
                  f" GPU execution={timing(row, 'gpu_ms')} slot wait={timing(row, 'slot_wait_ms')}")
            if phases["after GPU"]:
                late = max(slow, key=lambda r: serial_parts(r)[-1])
                print(f"  longest wait after GPU and submit {describe(late)} {serial_parts(late)[-1]:.3f} ms"
                      f" GPU to completion handler={timing(late, 'completion_ms')}")
        else:
            missing, long = paced_flags(rows)
            print(f"{case} paced missing {len(missing)}/{len(rows)} ({classifications(missing)})"
                  f" long intervals {len(long)} ({classifications(long)})")
            if "visible" in rows[0]:
                print(f"  all frames {classifications(rows)}")
            if missing:
                on_time = sum(float(r["ready_ms"]) <= PERIOD for r in missing)
                print(f"  {on_time} missing frames ready within one period")
                for run in missing_runs(rows):
                    row = max(run, key=lambda r: float(r["ready_ms"]))
                    print(f"  gap {run[0]['frame']}–{run[-1]['frame']} slowest {describe(row)}"
                          f" ready={timing(row, 'ready_ms')} target={timing(row, 'target_ms')}"
                          f" acquire + queue >= {outside_work(row):.3f} ms"
                          f" drawable={timing(row, 'drawable_ms')} queue={timing(row, 'queue_ms')}")
            if long:
                row = max(long, key=lambda r: float(r["interval_ms"]))
                print(f"  longest {describe(row)} interval={float(row['interval_ms']):.3f} ms"
                      f" ready={timing(row, 'ready_ms')} target={timing(row, 'target_ms')}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive")
    report(parser.parse_args().archive)
