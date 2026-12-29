"""Reconstruct stock, both caches or the additional tile candidate in a clean source tree."""
from pathlib import Path
import argparse
import subprocess
import sys
import zipfile

here = Path(__file__).resolve().parent
parser = argparse.ArgumentParser()
parser.add_argument("destination", type=Path)
parser.add_argument("arm", choices=("stock", "both", "stencil"))
parser.add_argument("mode", choices=("saturn", "small", "profile", "observe"))
args = parser.parse_args()
root = args.destination.resolve()
if (args.mode == "observe" and args.arm != "stencil") or (args.mode == "profile" and args.arm != "both"):
    parser.error("Use both profile or stencil observe")
subprocess.run([sys.executable, "-B", here.parent / "work/export.py", root,
                "stock" if args.arm == "stock" else "both",
                "small" if args.mode in ("small", "observe") else "saturn"], check=True)


def apply(patch):
    subprocess.run(["patch", "-s", "-p1"], cwd=root, input=patch, check=True)


if args.arm == "stencil":
    with zipfile.ZipFile(here / "raw.zip") as z:
        apply(z.read("stencil.patch"))
if args.mode == "profile":
    with zipfile.ZipFile(here / "raw.zip") as z:
        apply(z.read("profile.patch"))
if args.mode == "observe":
    subprocess.run([sys.executable, "-B", here / "observe.py", root], check=True)
