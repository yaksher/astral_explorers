"""Run two release lib test binaries in alternating order on macOS or Linux."""
import argparse
import csv
import os
import re
import subprocess
import sys
from pathlib import Path


def samples(binary, flight, env):
    test = "flight_air_load_timing" if flight else "aerodynamic_kernel_timing"
    result = subprocess.run(
        [binary, test, "--ignored", "--nocapture", "--test-threads=1"], env=env,
        check=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    rows = re.findall(r"(\w+) spin=(true|false) ([\d.]+) ns/sample sum=([-\d.]+)", result.stdout)
    names = ("Kestrel", "Dove", "Section", "Stress")
    if flight:
        names = [mode + name for mode in ("Live", "Force")
                 for name in ("Kestrel", "Dove", "Spear", "Stress")]
    cases = {(name, spin) for name in names for spin in ("false", "true")}
    if len(rows) != len(cases) or {(name, spin) for name, spin, _, _ in rows} != cases:
        raise ValueError(f"Incomplete timing output from {binary}\n{result.stdout}")
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("pairs", type=int, nargs="?", default=12)
    parser.add_argument("--same-physics", action="store_true", help="require identical load sums")
    parser.add_argument("--flight", action="store_true", help="time force-only and live flight loads on the thread CPU clock")
    parser.add_argument("--vary-layout", action="store_true", help="cycle four launch layouts in pairs")
    args = parser.parse_args()
    if args.pairs < 1:
        parser.error("at least one pair is required")
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(("pair", "name", "spin", "build", "ns", "sum"))
    builds = [("before", args.before.resolve()), ("after", args.after.resolve())]
    reference = {}
    env = os.environ.copy()
    for pair in range(args.pairs):
        if args.vary_layout:
            env["PANEL_PERF_PADDING"] = "." * (16 * ((pair // 2) % 4))
        for label, binary in builds:
            for name, spin, ns, total in samples(binary, args.flight, env):
                key = (name, spin, None if args.same_physics else label)
                if reference.setdefault(key, total) != total:
                    raise ValueError(f"Load sum changed for {name} spin={spin} in pair {pair}")
                writer.writerow((pair, name, spin, label, ns, total))
        builds.reverse()


if __name__ == "__main__":
    main()
