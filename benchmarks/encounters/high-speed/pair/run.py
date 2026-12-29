"""Bound each flight externally. Keep the last published step on timeout."""
import argparse
import os
from pathlib import Path
import subprocess

CASES = ("pair-head pair-glance pair-mirror pair-clear pair-slow pair-opposed "
         "pair-bulk pair-preset pair-warp tank-head tank-glance tank-clear "
         "tank-slow tank-opposed").split()


def run(binary, out, cases, timeout, timed=False):
    env = dict(os.environ, ASTRAL_PHYSICS_THREADS="1")
    env.pop("FAST_TIME", None)
    if timed:
        env["FAST_TIME"] = "1"
    for case in cases:
        assert case in CASES
        capture = out / case
        capture.mkdir(parents=True)
        print(case, flush=True)
        with (capture / "run.log").open("w") as log:
            subprocess.run([binary.resolve(), "flight::intercraft::fast_pair::export_fast_pair",
                            "--exact", "--ignored", "--nocapture", "--test-threads=1"],
                           stdout=log, stderr=subprocess.STDOUT, timeout=timeout, check=True,
                           env=dict(env, FAST_PAIR=case, FAST_OUT=str(capture.resolve())))
        if not (capture / "steps.csv").exists():
            raise RuntimeError(f"no test ran for {case}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("cases", nargs="*")
    parser.add_argument("--timeout", type=float, default=30.)
    parser.add_argument("--timed", action="store_true", help="plain executable in an agreed slot only")
    args = parser.parse_args()
    run(args.binary, args.out, args.cases or CASES, args.timeout, args.timed)
