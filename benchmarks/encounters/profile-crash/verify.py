"""Recompute the pilot and validate all preserved hashes against independent controls."""
from hashlib import sha256
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from zipfile import ZipFile

here = Path(__file__).resolve().parent
strike = here.parent / "strike"
mission = here.parents[1] / "mission"


def digest(data):
    return sha256(data).hexdigest()


def manifest(data):
    result = {}
    for row in data.decode().splitlines():
        h, name = row.split("  ")
        assert name not in result
        result[name] = h
    return result


if not __debug__:
    raise SystemExit("Python assertions required")
with TemporaryDirectory() as tmp, ZipFile(here / "proof.zip") as proof, \
        ZipFile(here / "raw.zip") as clocks, ZipFile(strike / "combined/raw.zip") as frozen:
    root = Path(tmp)
    for z in proof, clocks:
        assert z.testzip() is None
    assert (proof.read("pilot/before.csv") == proof.read("pilot/after.csv") ==
            (here / "identity.csv").read_bytes() == clocks.read("identity.csv"))
    assert digest(proof.read("train/source.sha")) == "b7bba59d158893f2ac5a4d62a4cf2ab6a25b583160363052c1943e8aaec8c30a"
    hashes = manifest(proof.read("hashes.txt"))
    assert hashes["train.profdata"] == "c35995b5f78fe382f63ebbb858fe9cf5e35e9795b6d68bfb85f601ef73a630a4"
    for name, expected in hashes.items():
        assert digest(proof.read(name)) == expected
    for name in ("train/params.txt", "counts.txt", "trial/build.log", "trial/functions.txt", "base/functions.txt"):
        proof.extract(name, root)
    coverage = subprocess.check_output([sys.executable, "-B", here / "coverage.py", root])
    assert coverage == proof.read("coverage.txt")
    print(coverage.decode().strip())
    controls = manifest(proof.read("checks.sha"))
    states = manifest((strike / "combined/states.sha").read_bytes())
    assert len(states) == 147 and len(controls) == 1256
    log = proof.read("resume-base/1.log")
    contacts = b"".join(row for row in log.splitlines(keepends=True) if b" ContactGroup " in row)
    assert contacts == (mission / "contacts.txt").read_bytes()
    for n in (1, 2, 4, 5):
        checks = "check-1-4" if n in (1, 4) else "check-2-5"
        for case in ("500", "250", "fly", "small"):
            trace = clocks.read(f"ref/{case}.csv")
            assert trace == frozen.read(f"check/final-{case}-{n}.csv")
            for arm in ("base", "trial"):
                assert controls.pop(f"{checks}/{arm}-{case}-{n}.csv") == digest(trace)
        for arm in ("base", "trial"):
            p = f"resume-{arm}/{n}"
            assert controls.pop(p + ".log") == digest(log)
            for name in ("lune", "closing", "impact", "avoid", "formation"):
                assert controls.pop(f"{p}/{name}.kmr") == digest((mission / f"{name}.kmr").read_bytes())
            for name, expected in states.items():
                assert controls.pop(f"{p}/{name}") == expected
    assert not controls
    out = root / "summary"
    subprocess.run([sys.executable, "-B", strike / "spin/reduce.py", "read", here / "raw.zip", "6", out], check=True)
    for name in ("blocks", "effects", "pooled", "deadlines", "summary"):
        csv = name + ".csv"
        assert (out / csv).read_bytes() == (here / csv).read_bytes(), csv
    print("Verified 1,256 control files, 56 ordered launches, all five tables and profile identities")
