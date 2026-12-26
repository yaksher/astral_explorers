"""Check mapped globe capture and frame replay, optionally across backends."""
import argparse
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image

BODIES = ("Earth", "Moon", "Mars", "Mercury", "Vesta", "Iapetus", "Enceladus",
          "Ceres", "Callisto", "Ganymede", "Deimos", "Jupiter")
CASES = {body.lower(): ["map", "0", "--focus-body", body] for body in BODIES}
CASES["moon-limb"] = ["map", "0", "30", "65", "1.8", "--focus-body", "Moon"]
CASES["mars-seam"] = ["map", "0", "180", "90", "1.35", "--focus-body", "Mars"]
CASES["mars-pole"] = ["map", "0", "0", "5", "1.35", "--focus-body", "Mars"]
CASES["earth-west"] = ["map", "0", "90", "90", "1.5", "--focus-body", "Earth"]


def pixels(path):
    with Image.open(path) as image:
        if image.size != (1440, 900):
            raise ValueError(f"{path}: expected 1440x900, got {image.size}")
        return np.array(image.convert("RGB"), dtype=np.int16)


def run(binary, args, env):
    result = subprocess.run([binary, *args], env=env, capture_output=True, text=True)
    if result.returncode:
        raise RuntimeError(f"{binary} {args[0]} failed:\n{result.stderr}")


def check(binary, other, names):
    env = {k: v for k, v in os.environ.items() if not k.startswith("ASTRAL_EXPLORERS_")}
    env["ASTRAL_EXPLORERS_CLOUDS"] = "off"
    # Stay inside the disc and out of the UI. Text rasterization differs
    # between AppKit and SDL even with the same frame data.
    y, x = np.ogrid[:900, :1440]
    center = (x - 722) ** 2 + (y - 388) ** 2 < 140 ** 2
    with TemporaryDirectory(prefix="terrain-images-") as tmp:
        root = Path(tmp)
        env["XDG_DATA_HOME"] = str(root / "data")
        replay_env = {**env, "ASTRAL_EXPLORERS_VERIFY_REPLAY": "3"}
        for name in names:
            frame = root / f"{name}.kfr"
            original = root / f"{name}.png"
            replay = root / f"{name}-replay.png"
            run(binary, ["--capture", original, *CASES[name]],
                {**env, "ASTRAL_EXPLORERS_RECORD_FRAME": str(frame)})
            run(binary, ["--replay-frame", frame, replay], replay_env)
            a, b = pixels(original), pixels(replay)
            if not np.array_equal(a, b):
                raise ValueError(f"{name}: capture and replay RGB differ")
            if np.ptp(a[center], axis=0).max() < 8:
                raise ValueError(f"{name}: blank globe center")
            report = "matched capture and three replay frames"
            if other:
                cross = root / f"{name}-other.png"
                run(other, ["--replay-frame", frame, cross], replay_env)
                delta = np.abs(a[center] - pixels(cross)[center]).max()
                if delta > 2:
                    raise ValueError(f"{name}: center RGB difference {delta} > 2")
                report += f", maximum channel difference {delta} on second backend"
            print(f"{name}: {report}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--compare", type=Path)
    parser.add_argument("--case", choices=CASES, action="append")
    args = parser.parse_args()
    check(args.binary.resolve(), args.compare.resolve() if args.compare else None,
          list(dict.fromkeys(args.case or CASES)))
