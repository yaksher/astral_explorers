"""Run release airfoil search test binaries in alternating order on macOS or Linux."""
import argparse
import csv
import os
import re
import subprocess
import sys
from pathlib import Path


def samples(binary, env):
    result = subprocess.run(
        [binary, "--ignored", "--test-threads=1", "--nocapture",
         "airfoil_search_timing", "airfoil_aircraft_search_timing"],
        env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    aircraft = re.findall(r"(Spear|Cambered|Stress) M([\d.]+–[\d.]+) median ([\d.]+) ms", result.stdout)
    panels = [("Section", span, ms) for span, ms in re.findall(
        r"Mach ([\d.]+–[\d.]+), 4°: median ([\d.]+) ms", result.stdout)]
    rows = panels + aircraft
    expected = {("Section", span) for span in ("0.20–0.50", "0.60–0.90", "1.20–2.00", "0.05–5.00")}
    expected.update((name, span) for name in ("Spear", "Cambered", "Stress")
                    for span in ("0.30–0.80", "0.05–5.00"))
    if (len(rows) != len(expected) or {(name, span) for name, span, _ in rows} != expected
            or any(float(ms) <= 0 for _, _, ms in rows)):
        raise ValueError(f"Incomplete timing output from {binary}\n{result.stdout}")
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("pairs", type=int, nargs="?", default=12)
    parser.add_argument("--vary-layout", action="store_true", help="cycle four launch layouts in pairs")
    args = parser.parse_args()
    if args.pairs < 1:
        parser.error("at least one pair is required")
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(("pair", "craft", "range", "build", "ms"))
    builds = [("before", args.before.resolve()), ("after", args.after.resolve())]
    env = os.environ.copy()
    env["ASTRAL_STOCK_PARTS"] = str(Path("content/parts.toml").resolve())
    env.pop("ASTRAL_KSP_PARTS", None)
    for pair in range(args.pairs):
        if args.vary_layout:
            env["PANEL_PERF_PADDING"] = "." * (16 * ((pair // 2) % 4))
        for label, binary in builds:
            for name, span, ms in samples(binary, env):
                writer.writerow((pair, name, span, label, ms))
        builds.reverse()


if __name__ == "__main__":
    main()
