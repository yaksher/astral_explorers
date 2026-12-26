"""Summarize one T09 memory run after checking every phase and edit index."""
import argparse
import csv
from pathlib import Path


METRICS = ("resident", "footprint", "internal", "external", "reusable",
           "compressed", "graphics", "malloc_used", "malloc_allocated", "metal")
EDITS = range(1, 101)


def read(path):
    with path.open(newline="") as source:
        rows = csv.reader(source)
        if tuple(next(rows, ())) != ("phase", "change", *METRICS):
            raise ValueError("missing memory columns")
        samples = []
        for phase, index, *fields in rows:
            values = tuple(map(int, fields))
            if len(values) != len(METRICS) or min(values) < 0 or not values[0]:
                raise ValueError(f"invalid memory counters at {phase} {index}")
            samples.append(((phase, int(index)), values))
    keys = [key for key, _ in samples]
    expected = [("device", 0)]
    if ("initial", 0) in keys:
        expected.append(("initial", 0))
        expected.extend(("edit", i) for i in EDITS)
        expected.extend([("released", 100), ("rebuilt", 0), ("final", 0)])
    else:
        expected.extend((phase, i) for phase in ("library", "revisit") for i in EDITS)
    expected.append(("idle", 0))
    if keys != expected:
        raise ValueError("missing, repeated or out-of-order memory samples")
    return dict(samples)


def report(path):
    data = read(path)
    print(path.name, "MiB")
    print("phase change", *METRICS)
    for (phase, index), values in data.items():
        if index in (0, 1, 10, 50, 100):
            print(phase, index, *(f"{x / 2**20:.3f}" for x in values))
    for phase in ("edit", "library", "revisit"):
        if (phase, 1) in data:
            print(phase, "100-1", *(f"{(b - a) / 2**20:+.3f}"
                                  for a, b in zip(data[phase, 1], data[phase, 100])))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", nargs="+", type=Path)
    for path in parser.parse_args().csv:
        report(path)
