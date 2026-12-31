"""Collect untimed, single-process-per-fixture query diagnostics."""
import argparse
import hashlib
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "crash-records"))
import records


def run(arm, reference, workers):
    pin = arm / "tests"
    assert hashlib.sha256(pin.read_bytes()).hexdigest() == (arm / "pin.sha256").read_text().split()[0]
    stock = records.stock()
    for n in workers:
        root = arm / str(n)
        root.mkdir()
        env = {k: os.environ[k] for k in ("PATH", "LANG") if k in os.environ}
        for key in ("HOME", "TMPDIR", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_CONFIG_HOME"):
            place = arm / "private" / key
            place.mkdir(exist_ok=True)
            env[key] = str(place)
        env.update(ASTRAL_PHYSICS_THREADS=str(n), ASTRAL_STOCK_PARTS=str(Path.cwd() / "content/parts.toml"))

        def test(name, *args, **extra):
            print(n, name, flush=True)
            with (root / (name + ".log")).open("xb") as log:
                subprocess.run([pin, "--test-threads=1", *args], env=env | extra, check=True,
                               stdout=log, stderr=subprocess.STDOUT, timeout=600)
            assert "test result: ok." in (root / (name + ".log")).read_text()

        for clock in ("natural", "common"):
            for case in records.SATURN:
                name = f"{clock}-{case}"
                dest = root / name
                dest.mkdir()
                scene = "fly 120" if case == "fly" else f"parked {case}"
                test(name, "skid_cost::observe", "--ignored", "--exact", OUT=str(dest),
                     SCENE=scene + " 1800", GRID=clock)
                for f in ("windows.csv", "first.ter", "last.ter", "starts.txt"):
                    assert (dest / f).read_bytes() == (reference / name / f).read_bytes(), (name, f)
        test("ground", "flight::ground::fast_ground::fast_ground", "--exact", GROUND_OUT=str(root))
        for case in records.PAIRS:
            (root / case).mkdir()
            test(case, "flight::intercraft::fast_pair::export_fast_pair", "--ignored", "--exact",
                 FAST_PAIR=case, FAST_OUT=str(root / case))
        for case in records.PAIRS | records.GROUND:
            assert records.compare(case, stock[case], records.load(root, case))
        test("terrain", "terrain::edits::", "flight::ground_damage::", "flight::ground::tests::t07_",
             "flight::intercraft::fast_pair::t02_", "flight::splash::tests::")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arm", type=Path)
    parser.add_argument("windows", type=Path)
    parser.add_argument("workers", nargs="+", type=int)
    args = parser.parse_args()
    run(args.arm.resolve(), args.windows.resolve(), args.workers)
