"""Print the fixed order by default. Collection requires an explicit fresh grant."""
import argparse
import csv
import hashlib
import os
from statistics import median
from pathlib import Path
import subprocess
import sys
import time
from reduce import reduce, save
from verify import environment, require, verify


def plan():
    for block, phase in enumerate([1, 3, 3, 1, 1, 3]):
        cases = ["500", "250"] if block % 2 == 0 else ["250", "500"]
        arms = ["natural", "trace"] if block % 2 == 0 else ["trace", "natural"]
        if block < 2:
            cases.append("fly")
            arms.append("input")
        for case in cases:
            for arm in arms:
                yield dict(block=block, case=case, arm=arm, phase=phase)


def check_pin(pin):
    manifest = (Path(__file__).parent / "pin.sha256").read_text()
    require((pin / "SHA256SUMS").read_text() == manifest, "unapproved pin")
    subprocess.run(["shasum", "-a", "256", "-c", "SHA256SUMS"], cwd=pin, check=True)


def collect(pin, raw):
    require(os.environ.get("WRITER_WINDOW") == "granted", "exclusive window required")
    check_pin(pin)
    raw.mkdir()
    save(raw / "order.csv", list(plan()))
    require(hashlib.sha256((raw / "order.csv").read_bytes()).hexdigest() ==
            "dc8ee89409b677ac1fa3f48a4b1b0898b1f5b140d9b0a4c17773bf86f48fb673",
            "schedule changed")
    deadline = time.monotonic() + 360
    for index, run in enumerate(plan()):
        path = raw / f"{index:02}"
        path.mkdir()
        env = environment(path, 4)
        env["WRITER_WINDOW"] = "granted"
        limit = min(deadline - time.monotonic(), 60)
        require(limit > 0, "window expired")
        with (path / "digest").open("x") as out, (path / "stderr").open("x") as err:
            subprocess.run([pin / "writer", run["arm"], run["case"], str(run["phase"])],
                           env=env, cwd=path, stdout=out, stderr=err, check=True, timeout=limit)


def report(check, raw, out):
    for case in ("500", "250", "fly"):
        verify(check / f"{case}-4", case)
    out.mkdir()
    save(out / "order.csv", list(plan()))
    require((raw / "order.csv").read_bytes() == (out / "order.csv").read_bytes(), "wrong series")
    rows = []
    pairs = []
    for index, run in enumerate(plan()):
        case = run["case"]
        key = f"{index:02}"
        row = reduce(raw / key, check / f"{case}-4", out / key, case, run["arm"], run["phase"])
        rows.append(dict(index=index, block=run["block"], **row))
        if (row["arm"] != "input" and index and rows[index-1]["case"] == case
                and rows[index-1]["block"] == run["block"]):
            prior = rows[index-1]
            require({prior["arm"], row["arm"]} == {"natural", "trace"}, "wrong arm pair")
            a, b = (prior, row) if row["arm"] == "trace" else (row, prior)
            fields = ["service", "final", "drift", "gap_p95", "gap_p99", "gap_p100", "tail", "skipped_steps"]
            pairs.append(dict(block=run["block"], case=case, phase=run["phase"],
                              **{key: b[key]-a[key] for key in fields}))
    require(len(pairs) == 14, "incomplete pairs")
    save(out / "runs.csv", rows)
    save(out / "paired_trace_minus_natural.csv", pairs)
    comparison = []
    for case in ("500", "250", "fly"):
        for key in fields:
            values = [p[key] for p in pairs if p["case"] == case]
            comparison.append(dict(case=case, metric=key, pairs=len(values),
                                   low=min(values), median=median(values), high=max(values),
                                   higher=sum(v > 0 for v in values), lower=sum(v < 0 for v in values)))
    save(out / "overhead.csv", comparison)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="mode")
    for key, fields in [("collect", ["pin", "raw"]), ("report", ["check", "raw", "out"])]:
        op = commands.add_parser(key)
        for field in fields:
            op.add_argument(field, type=lambda p: Path(p).resolve())
    args = parser.parse_args()
    if args.mode == "collect":
        collect(args.pin, args.raw)
    elif args.mode == "report":
        report(args.check, args.raw, args.out)
    else:
        writer = csv.DictWriter(sys.stdout, fieldnames=list(next(plan())), lineterminator="\n")
        writer.writeheader()
        writer.writerows(plan())
