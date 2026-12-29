"""Prepare a new immutable-source export with its own target directory."""
import argparse
from pathlib import Path
import subprocess
import sys
from zipfile import ZipFile

d = Path(__file__).resolve().parent
parser = argparse.ArgumentParser()
parser.add_argument("destination", type=Path)
parser.add_argument("arm", choices=("stock", "cache", "patch", "both"))
parser.add_argument("mode", choices=("saturn", "small", "observer", "counts"))
args = parser.parse_args()
root = args.destination.resolve()
root.mkdir(parents=True)
baseline = "4d371a116782c2a6d87f27c48b97ba2ba857f063"
source = ["src", "examples", "tests", "build.rs", "Cargo.toml", "Cargo.lock", "content"]
with subprocess.Popen(["git", "archive", baseline, *source], stdout=subprocess.PIPE) as git:
    subprocess.run(["tar", "-x", "-C", root], stdin=git.stdout, check=True)
    if git.wait():
        raise RuntimeError("git archive failed")

with ZipFile(d / "work.zip") as z:
    def apply(name):
        subprocess.run(["patch", "-s", "-p1"], input=z.read(name + ".patch"), cwd=root, check=True)

    if args.arm in ("cache", "both"):
        apply("depth")
    if args.arm in ("patch", "both"):
        apply("plane")
    if args.mode == "observer":
        if args.arm != "stock":
            raise ValueError("the trial observer is for stock only")
        apply("observer")
    if args.mode in ("small", "counts"):
        for source in ("ground.rs", "pair.rs"):
            (root / source).write_bytes(z.read(source))
        subprocess.run([sys.executable, d / "fixture.py", root, root / "pair.rs",
                        root / "ground.rs"], check=True)
    if args.mode == "counts":
        subprocess.run([sys.executable, d / "counts.py", root], check=True)
