#!/usr/bin/env python3
"""Assemble only static celestial scenery shaders and the test-only appendix.
No production file changes; same order as the first three pieces of
src/platform.rs's Metal source string.
"""
import argparse
import hashlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
SOURCES = ("atmosphere.metal", "clouds.metal", "sky.metal")


def assemble(root: Path) -> bytes:
    return b"\n".join(
        [(root / "native" / name).read_bytes() for name in SOURCES]
        + [(HERE / "probe_suffix.metal").read_bytes()]
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--root", type=Path, default=ROOT)
    args = parser.parse_args()
    data = assemble(args.root)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_bytes(data)
    print(f"{len(data)} bytes sha256={hashlib.sha256(data).hexdigest()}")


if __name__ == "__main__":
    main()
