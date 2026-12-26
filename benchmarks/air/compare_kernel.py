"""Run two release lib test binaries in alternating order on macOS or Linux."""
import argparse
import csv
import re
import subprocess
import sys
from pathlib import Path


def samples(binary):
    result = subprocess.run(
        [binary, "aerodynamic_kernel_timing", "--ignored", "--nocapture", "--test-threads=1"],
        check=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    rows = re.findall(r"(\w+) spin=(true|false) ([\d.]+) ns/sample sum=([-\d.]+)", result.stdout)
    cases = {(name, spin) for name in ("Kestrel", "Dove", "Section", "Stress")
             for spin in ("false", "true")}
    if len(rows) != len(cases) or {(name, spin) for name, spin, _, _ in rows} != cases:
        raise ValueError(f"Incomplete timing output from {binary}\n{result.stdout}")
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("pairs", type=int, nargs="?", default=12)
    parser.add_argument("--same-physics", action="store_true", help="require identical load sums")
    args = parser.parse_args()
    if args.pairs < 1:
        parser.error("at least one pair is required")
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(("pair", "name", "spin", "build", "ns", "sum"))
    builds = [("before", args.before.resolve()), ("after", args.after.resolve())]
    reference = {}
    for pair in range(args.pairs):
        for label, binary in builds:
            for name, spin, ns, total in samples(binary):
                key = (name, spin, None if args.same_physics else label)
                if reference.setdefault(key, total) != total:
                    raise ValueError(f"Load sum changed for {name} spin={spin} in pair {pair}")
                writer.writerow((pair, name, spin, label, ns, total))
        builds.reverse()


if __name__ == "__main__":
    main()
