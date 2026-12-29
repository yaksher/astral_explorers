"""Make a new private export for a single scenario driver and configuration."""
from pathlib import Path
import argparse
import subprocess
import sys
import zipfile

BASE = "745014cfc0dc218d7e23eb528278aedfe56a8138"
HERE = Path(__file__).resolve().parent
WORK = HERE.parents[1] / 'high-speed' / 'work'

parser = argparse.ArgumentParser()
parser.add_argument("root", type=Path)
parser.add_argument("arm", choices=("stock", "batch"))
parser.add_argument("driver", choices=("saturn", "small", "observe"))
parser.add_argument("--revision", default=None)
args = parser.parse_args()
root = args.root.resolve()
root.mkdir(parents=True)
with subprocess.Popen(["git", "archive", args.revision or BASE, "Cargo.toml", "Cargo.lock",
                       "build.rs", "src", "examples", "tests", "content"], stdout=subprocess.PIPE) as p:
    subprocess.run(["tar", "-x", "-C", root], stdin=p.stdout, check=True)
    if p.wait():
        sys.exit("git archive failed")
if args.arm == "batch" and args.revision is None:
    with zipfile.ZipFile(HERE / "records.zip") as z:
        subprocess.run(["patch", "-s", "-p1"], input=z.read("batch.patch"), cwd=root, check=True)
if args.driver != "saturn":
    subprocess.run([sys.executable, "-B", WORK / "fixture.py", root,
                    root / "src/intercraft/fast_pair.rs", root / "src/ground/fast_ground.rs"], check=True)
if args.driver == "observe":
    subprocess.run([sys.executable, "-B", HERE / "observe.py", root], check=True)
