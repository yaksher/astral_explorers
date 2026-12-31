"""Reproduce the three ordinary corrected controls without a writer clock."""
import csv
import hashlib
from pathlib import Path
import subprocess
import sys

MARKERS = {
    "500": "a065005bb3589bc307e65f11fec43c8e2a9d039aaca80367d28061f30ad5b404",
    "250": "b8f84c20cfe199d72781df94fdc4afb47c586834163f866db64d7d54f5fea035",
    "fly": "95b106401fd16e5a4ff4b3bd0de3f726804f7e4d29003294bb92b8f994633087",
}
# 565f9873 ordinary, corrected rows, including each one short request.
WORK = {
    "500": (181, 3356, 1417, 13094, 739, [20]),
    "250": (181, 1921, 338, 4828, 241, [40]),
    "fly": (1200, 4317, 802, 29564, 315, [632]),
}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def environment(folder, threads):
    home = folder / "home"
    home.mkdir()
    return dict(HOME=str(home), XDG_DATA_HOME=str(home), XDG_CONFIG_HOME=str(home),
                XDG_CACHE_HOME=str(home), TMPDIR=str(home), PATH="/usr/bin:/bin",
                ASTRAL_PHYSICS_THREADS=str(threads))


def read(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def verify(path, case):
    markers = path / "markers.csv"
    example = path / "direct.csv" if case == "fly" else markers
    require(hashlib.sha256(example.read_bytes()).hexdigest() == MARKERS[case],
            f"{path}: marker bytes differ from corrected reference")
    data = read(path / "check.csv")
    reference = read(markers)
    require(len(data) == len(reference), f"{path}: wrong step count")
    if case == "fly":
        require(hashlib.sha256(markers.read_bytes()).hexdigest() ==
                "ea2f5d07e556643d020638ff11e164c8a33b3fd7908b1fe8e9df1d0e06922d60",
                f"{path}: desktop fly hash")
        yaw = read(path / "yaw.csv")
        require([(int(r["tick"]), int(r["byte"]), r["example"], r["desktop"]) for r in yaw] ==
                [(tick, 1679, "0", "128") for tick in range(120)], "neutral yaw byte")
        for tick, (a, b) in enumerate(zip(read(example), reference, strict=True)):
            diff = {k for k in a if a[k] != b[k]}
            require(diff == ({"state", "without_counts"} if tick < 120 else set()),
                    f"unexpected desktop fly difference at {tick}")
    for step, (row, marker) in enumerate(zip(data, reference), 1):
        require(int(row["steps"]) == step and row["sim_s"] == marker["end_s"],
                f"{path}: wrong epoch at step {step}")
    sums = tuple(sum(int(r[key]) for r in data) for key in ("trials", "refinements", "casts"))
    short = [i for i, row in enumerate(reference) if float(row["start_s"]) + 1/60 > float(row["end_s"])]
    actual = (len(data), *sums, int(data[-1]["hits"]), short)
    require(actual == WORK[case], f"{path}: {actual} vs {WORK[case]}")
    print(case, actual, "last", data[-1]["sim_s"], "stops", sum(int(r["stop"]) for r in data),
          "events", len(read(path / "events.csv")), "digest", reference[-1]["state"])


def check(pin, output):
    subprocess.run(["shasum", "-a", "256", "-c", "SHA256SUMS"], cwd=pin, check=True)
    output.mkdir()
    for n, variant in [(4, "natural"), (4, "trace"), (4, "input"), (1, "natural")]:
        for case in MARKERS:
            path = output / (f"{case}-{n}" if variant == "natural" else f"{case}-{variant}")
            path.mkdir()
            subprocess.run([pin / "writer", "verify", case, variant], env=environment(path, n),
                           cwd=path, check=True)
            verify(path, case)
            if n == 1 or variant != "natural":
                names = ["check.csv", "events.csv", "markers.csv"]
                if case == "fly":
                    names += ["direct.csv", "yaw.csv"]
                for name in names:
                    require((path / name).read_bytes() == (output / f"{case}-4" / name).read_bytes(),
                            f"{case} {name}: thread mismatch")


if __name__ == "__main__":
    check(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
