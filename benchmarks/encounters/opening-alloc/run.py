"""Isolated untimed runs of a pinned, instrumented example."""
import argparse
from hashlib import sha256
from pathlib import Path
import subprocess

CASES = ("natural-500", "common-500", "natural-250", "common-250")


def verify(arm):
    pin = arm / "pin"
    assert sha256(pin.read_bytes()).hexdigest() == (arm / "pin.sha256").read_text().split()[0]
    return pin


def environment(path,workers):
    env = dict(ASTRAL_STOCK_PARTS=str(Path("content/parts.toml").resolve()),
               ASTRAL_PHYSICS_THREADS=workers)
    for key in ("HOME","XDG_CACHE_HOME","XDG_CONFIG_HOME","XDG_DATA_HOME","TMPDIR"):
        (path / key).mkdir()
        env[key] = str(path / key)
    env["CFFIXED_USER_HOME"] = env["HOME"]
    return env


def run(arm, out, cases):
    pin = verify(arm)
    out.mkdir()
    for workers in ("1", "4"):
        for case in cases:
            path = out / workers / case
            path.mkdir(parents=True)
            mode, speed = case.split("-")
            env = environment(path,workers) | {"GRID":mode}
            args = ["fly","120","1200"] if speed == "fly" else ["parked",speed,"181"]
            print(workers,case,flush=True)
            with (path / "output.log").open("xb") as output:
                subprocess.run([pin,*args],cwd=path,env=env,stdout=output,
                               stderr=subprocess.STDOUT,check=True,timeout=300)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arm",type=Path)
    parser.add_argument("output",type=Path)
    parser.add_argument("--cases",nargs="+",default=CASES)
    args = parser.parse_args()
    run(args.arm.resolve(),args.output.resolve(),args.cases)
