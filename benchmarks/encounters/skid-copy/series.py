"""Release controls, fixed order and a separately authorized timed pilot."""
import argparse
import csv
from hashlib import sha256
from pathlib import Path
import shutil
import subprocess
import time
from compare import STATE, equal, read

HERE = Path(__file__).resolve().parent
ROOT = Path("dist/23-skid-copy").resolve()
ARMS = ("stock-release", "paged-release")
CASES = ("natural-500", "common-250", "natural-fly", "common-500", "natural-250", "natural-slow")
READS = ("tick", "edits", "hash")
CLOCKS = ("survey_ns", "mesh_ns", "encode_ns", "decode_ns")


def order():
    slots = [0, 3, 1, 4, 2, 5]
    for block, start in enumerate(slots):
        for position in range(len(CASES)):
            case = CASES[(start + position) % len(CASES)]
            arms = ARMS if (block + CASES.index(case)) % 2 == 0 else ARMS[::-1]
            for i, arm in enumerate(arms):
                yield (block, position, case, arm, 2 * (6 * block + position) + i)


def identities():
    expected = {path: digest for digest, path in
                (line.split() for line in (HERE / "pins.sha256").read_text().splitlines())}
    assert [tuple(r.values()) for r in read(HERE / "order.csv")] == [
        tuple(map(str, row)) for row in order()]
    for arm in ARMS:
        folder = ROOT / arm
        assert (folder / "example.sha").read_text() == (ROOT / ARMS[0] / "example.sha").read_text()
        digest = sha256((folder / "pin").read_bytes()).hexdigest()
        assert digest == (folder / "pin.sha256").read_text().split()[0]
        assert digest == expected[arm + "/pin"]
        print(arm, digest, flush=True)


def launch(path, arm, workers, scenario, timed=False, limit=300):
    mode, case = scenario.split("-")
    path.mkdir(parents=True)
    env = {"ASTRAL_STOCK_PARTS": str(Path("content/parts.toml").resolve()),
           "ASTRAL_PHYSICS_THREADS": str(workers)}
    for key in ("HOME", "TMPDIR", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_CONFIG_HOME"):
        (path / key).mkdir()
        env[key] = str(path / key)
    env["CFFIXED_USER_HOME"] = env["HOME"]
    args = [ROOT / arm / "pin", "measure" if timed else "check", mode, case]
    with (path / "calls.csv").open("xb") as out, (path / "reads.csv").open("xb") as err:
        subprocess.run(args, env=env, cwd=path, stdout=out, stderr=err, timeout=limit, check=True)
    verify(path, scenario, timed)


def verify(path, scenario, timed):
    rows = read(path / "calls.csv")
    reads = read(path / "reads.csv")
    reference = ROOT / ARMS[0] / "check/4" / scenario
    assert len(rows) >= (480 if scenario == "natural-slow" else 1800)
    assert [r["tick"] for r in reads] == (["180"] if scenario == "natural-slow"
                                          else ["180", "599", "1199", "1799"])
    if not timed and scenario != "natural-slow":
        equal(rows, read(ROOT / "base1/4" / (scenario + ".csv")), STATE)
    baseline = read(reference / "calls.csv")
    snapshots = read(reference / "reads.csv")
    equal(rows, baseline, STATE[:-1] if timed else STATE)
    equal([rows[-1]], [baseline[-1]], STATE)
    equal(reads, snapshots, READS)
    for group, keys in ((rows, ("step_ns", "publish_ns")), (reads, CLOCKS)):
        for k in keys:
            values = [int(r[k]) for r in group]
            assert min(values) >= 0
            # One isolated empty-journal read may fall within a timer quantum.
            if not timed or len(values) > 1:
                assert (max(values) > 0) == timed


def controls(arm):
    for workers in (4, 1):
        for scenario in ("natural-slow", *CASES[:-1], "common-fly"):
            path = ROOT / arm / "check" / str(workers) / scenario
            print(arm, workers, scenario, flush=True)
            launch(path, arm, workers, scenario)


def pilot(seconds):
    identities()
    folder = ROOT / "series"
    assert (folder / "preflight.log").stat().st_size > 0
    (folder / "runs").mkdir()
    end = time.monotonic() + seconds
    for block, pos, scenario, arm, index in order():
        assert shutil.disk_usage(ROOT).free > 1200 * 1024**2
        left = end - time.monotonic()
        assert left > 5
        print(index, block, scenario, arm, flush=True)
        launch(folder / "runs" / str(index), arm, 4, scenario, True, left - 3)
    identities()
    assert time.monotonic() < end


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("order", "check", "reserved"))
    parser.add_argument("--arm", choices=ARMS)
    parser.add_argument("--seconds", type=int)
    args = parser.parse_args()
    if args.action == "order":
        print("block,position,scenario,arm,launch")
        for row in order():
            print(*row, sep=",")
    elif args.action == "check":
        controls(args.arm)
    else:
        pilot(args.seconds)
