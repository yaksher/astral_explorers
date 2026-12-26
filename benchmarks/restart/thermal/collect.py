"""Run from the checkout root with the local compare binary and a new CSV path."""
import csv
import gzip
import hashlib
import io
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import time

BLOCKS = 30
LENGTH = 20
LONG_RUN = 100
FIELDS = ("edit", "restart_first", "restart_build_ns", "restart_ns", "swap_build_ns",
          "swap_ns", "pause_ns", "initial_bytes", "resident_bytes", "frames", "crossings")


def check_images(build, base, count, seen):
    for edit in range(base + 1, base + count + 1):
        for name in (f"worker_{edit}_valid", f"module_{edit}_valid.dylib"):
            digest = hashlib.sha256((build / name).read_bytes()).digest()
            if digest in seen:
                raise ValueError(f"duplicate image for {name}")
            seen.add(digest)


def table(path, mode):
    return (gzip.open if path.suffix == ".gz" else open)(path, mode, newline="")


def capture(binary, destination, repeat=False):
    # Fresh identities prevent reusing a previously signed worker image
    # while the library gets a distinct absolute install name on every run.
    epoch = int(time.time()) * (BLOCKS + 1)
    seen = set()
    with table(destination, "xt") as stream:
        out = csv.writer(stream, lineterminator="\n")
        out.writerow(("process", *FIELDS))
        for block in range(BLOCKS + 1):
            count = LENGTH if block else LONG_RUN
            base = 0 if repeat else (epoch + block) * 1250
            with TemporaryDirectory(dir=binary.parent) as work:
                build = Path(work) / "build"
                run = subprocess.run([binary, "--measure", build, str(count),
                                      str(1517 + block), str(base)], text=True, stdout=subprocess.PIPE, check=True)
                if not repeat:
                    check_images(build, base, count, seen)
            rows = csv.reader(io.StringIO(run.stdout))
            if tuple(next(rows, ())) != FIELDS:
                raise ValueError(f"unexpected header in process {block}")
            data = list(rows)
            if len(data) != count:
                raise ValueError(f"incomplete process {block}")
            out.writerows((block, *row) for row in data)
            stream.flush()
            print(f"process {block} completed {count} pairs", flush=True)


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--repeat", action="store_true", help="reuse generation IDs across hosts")
    options = parser.parse_args()
    capture(options.binary.resolve(strict=True), options.destination, options.repeat)
