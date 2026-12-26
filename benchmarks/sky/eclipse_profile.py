"""Time map eclipses on Metal. Summarize the series with benchmarks/frame/compare.py."""
import argparse
import csv
import gzip
import io
import os
from pathlib import Path
import random
import subprocess
from tempfile import TemporaryDirectory

CASES = ("solar", "solar-clear", "partial", "partial-clear")
FRAMES = 360
FIELDS = ("frame", "callback_ms", "submit_ms", "gpu_ms", "end_to_end_ms", "patches")


def profile(binary, frame, png, reference):
    env = {k: v for k, v in os.environ.items() if not k.startswith("ASTRAL_EXPLORERS_")}
    env["ASTRAL_EXPLORERS_PROFILE"] = str(FRAMES)
    # Every process must produce its own readback, even on a clear frame.
    if png.exists():
        raise FileExistsError(png)
    result = subprocess.run([binary, "--replay-frame", frame, png], env=env,
                            text=True, stdout=subprocess.PIPE, check=True)
    rows = list(csv.DictReader(io.StringIO(result.stdout)))
    if len(rows) != FRAMES or any(int(r["frame"]) != i or r["in_flight"] != "1"
                                  for i, r in enumerate(rows)):
        raise ValueError("expected consecutive offscreen frames")
    if png.read_bytes() != reference.read_bytes():
        raise ValueError(f"resolved image differs from {reference}")
    return rows


def collect(before, after, folder, series):
    if series.exists():
        raise FileExistsError(series)
    for case in ("solar", "partial"):
        if (folder / f"{case}.png").read_bytes() == (folder / f"{case}-clear.png").read_bytes():
            raise ValueError(f"missing shadow in the {case} reference")
    # A failed draw must not leave an apparently paired, truncated run
    # that compare.py could summarize as a smaller experiment.
    with TemporaryDirectory(dir=series.parent) as work:
        scratch = Path(work) / "series.csv.gz"
        measure(before, after, folder, scratch)
        os.link(scratch, series)


def measure(before, after, folder, series):
    jobs = [(case, pair, pair % 2) for case in CASES for pair in range(30)]
    random.Random(7682).shuffle(jobs)
    with gzip.open(series, "xt", newline="") as stream:
        out = csv.writer(stream, lineterminator="\n")
        out.writerow(("scene", "pair", "first", "build", *FIELDS))
        for n, (case, pair, first) in enumerate(jobs, 1):
            print(n, case, pair, first, flush=True)
            patches = set()
            for build in (first, 1 - first):
                # The original renderer ignores the new uniforms. It must
                # match the clear control even on a frame with a shadow.
                ref = case if build else case.removesuffix("-clear") + "-clear"
                png = series.parent / f"{case}-{pair}-{build}.png"
                rows = profile((before, after)[build], folder / f"{case}.kfr", png, folder / f"{ref}.png")
                png.unlink()
                for row in rows:
                    patches.add(int(row["patches"]))
                    out.writerow((case, pair, first, build, *(row[k] for k in FIELDS)))
            if len(patches) != 1 or min(patches) <= 0:
                raise ValueError(f"unexpected patch counts {patches}")
            stream.flush()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("folder", type=Path, help="example frames and verified replay PNGs")
    parser.add_argument("series", type=Path, help="new CSV gzip path")
    args = parser.parse_args()
    collect(args.before.resolve(strict=True), args.after.resolve(strict=True), args.folder, args.series)
