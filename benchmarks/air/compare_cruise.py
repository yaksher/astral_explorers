"""Time the powered high cruise, throttle cycle and replay on two matching builds."""
import argparse
import csv
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile
import time


def child_cpu():
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    return usage.ru_utime + usage.ru_stime


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("pairs", type=int, nargs="?", default=8)
    parser.add_argument("--vary-layout", action="store_true", help="cycle four launch layouts in pairs")
    args = parser.parse_args()
    if args.pairs < 1:
        parser.error("at least one pair is required")
    builds = [("before", args.before.resolve()), ("after", args.after.resolve())]
    env = dict(os.environ, ASTRAL_STOCK_PARTS=str(Path("content/parts.toml").resolve()))
    env.pop("ASTRAL_KSP_PARTS", None)
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(("pair", "build", "cpu_seconds", "wall_seconds"))
    reference = None
    with tempfile.TemporaryDirectory() as directory:
        for pair in range(args.pairs):
            if args.vary_layout:
                env["PANEL_PERF_PADDING"] = "." * (16 * ((pair // 2) % 4))
            for label, binary in builds:
                tape = Path(directory) / f"flight-{pair:04}-{label[0]}.kmr"
                start = time.monotonic()
                cpu = child_cpu()
                result = subprocess.run(
                    [binary, "--high-cruise", "--cycle", tape],
                    check=True, env=env, stdout=subprocess.PIPE,
                )
                used = child_cpu() - cpu
                elapsed = time.monotonic() - start
                if b"Replay matched the live flight." not in result.stdout:
                    raise ValueError(f"Missing replay confirmation from {binary}")
                observations = (result.stdout, tape.read_bytes())
                if reference is None:
                    reference = observations
                if observations != reference:
                    raise ValueError(f"Flight report or recording changed in pair {pair} ({label})")
                writer.writerow((pair, label, round(used, 6), round(elapsed, 6)))
                sys.stdout.flush()
            builds.reverse()


if __name__ == "__main__":
    main()
