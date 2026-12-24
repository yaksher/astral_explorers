"""Report missing paced presentation observations and serial frame debt."""
import argparse
from pathlib import Path

from frames import PERIOD, validate


def gaps(rows):
    """Inclusive missing-frame runs; next observed index and interval, or None."""
    start = None
    result = []
    for i, row in enumerate(rows):
        if float(row["presented_ms"]) == 0:
            if start is None:
                start = i
        elif start is not None:
            result.append((start, i - 1, i, float(row["interval_ms"])))
            start = None
    if start is not None:
        result.append((start, len(rows) - 1, None, None))
    return result


def recovery(costs):
    """Peak debt, first peak frame, subsequent frames until clear, final debt."""
    peak, current, peak_frame, clear = 0., 0., None, None
    for i, cost in enumerate(costs):
        current = max(0., current + cost - PERIOD)
        if current > peak:
            peak, peak_frame, clear = current, i, None
        elif current == 0 and peak_frame is not None and clear is None:
            clear = i - peak_frame
    return peak, peak_frame, clear, current


def report(path):
    series = validate(path)
    for case in dict.fromkeys(case for case, _ in series):
        print(case)
        missing = gaps(series[case, "paced"])
        if not missing:
            print("  paced: no missing presentation observations")
        for first, last, next_frame, interval in missing:
            line = f"  paced: missing frames {first}..{last} ({last-first+1})"
            if next_frame is None:
                print(line + "; no subsequent observation in window")
            else:
                print(line + f"; next observed frame {next_frame}, recorded interval {interval:.6f} ms")
        peak, frame, clear, final = recovery(float(row["end_to_end_ms"]) for row in series[case, "serial"])
        if frame is None:
            print("  serial: zero debt")
        else:
            when = f"cleared after {clear} subsequent frames" if clear is not None else "did not clear within window"
            print(f"  serial: peak debt {peak:.6f} ms at frame {frame}; {when}; final debt {final:.6f} ms")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("archive", type=Path)
    report(p.parse_args().archive)
