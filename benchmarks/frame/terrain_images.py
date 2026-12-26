"""Check globe and flight terrain capture and replay, optionally across backends."""
import argparse
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image

# All 21 solid bodies plus an untextured control.
BODIES = ("Earth", "Moon", "Mercury", "Venus", "Mars", "Phobos", "Deimos",
          "Ceres", "Vesta", "Io", "Europa", "Ganymede", "Callisto", "Enceladus",
          "Titan", "Iapetus", "Miranda", "Titania", "Triton", "Pluto", "Charon",
          "Jupiter")
CASES = {body.lower(): ["map", "0", "--focus-body", body] for body in BODIES}
CASES["moon-limb"] = ["map", "0", "30", "65", "1.8", "--focus-body", "Moon"]
CASES["mars-seam"] = ["map", "0", "180", "90", "1.35", "--focus-body", "Mars"]
CASES["mars-pole"] = ["map", "0", "0", "5", "1.35", "--focus-body", "Mars"]
CASES["earth-west"] = ["map", "0", "90", "90", "1.5", "--focus-body", "Earth"]
MISSION = Path(__file__).resolve().parents[1] / "mission" / "lune.kmr"
CASES["ascent"] = ["flight", "53"]
CASES["approach"] = ["recording", MISSION, "--tick", "83363", "--camera", "orbital", "1.8"]
CASES["braking"] = ["recording", MISSION, "--tick", "110300", "--camera", "free", "3"]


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
    # Keep the map sample inside the disc. The flight views leave a
    # patch of terrain free of the craft, HUD and text to the right.
    # Text rasterization differs between AppKit and SDL.
    y, x = np.ogrid[:900, :1440]
    center = (x - 722) ** 2 + (y - 388) ** 2 < 140 ** 2
    flight = np.s_[435:665, 900:1330]
    with TemporaryDirectory(prefix="terrain-images-") as tmp:
        root = Path(tmp)
        env["XDG_DATA_HOME"] = str(root / "data")
        replay_env = {**env, "ASTRAL_EXPLORERS_VERIFY_REPLAY": "3"}
        for name in names:
            sample = center if CASES[name][0] == "map" else flight
            frame = root / f"{name}.kfr"
            original = root / f"{name}.png"
            replay = root / f"{name}-replay.png"
            run(binary, ["--capture", original, *CASES[name]],
                {**env, "ASTRAL_EXPLORERS_RECORD_FRAME": str(frame)})
            run(binary, ["--replay-frame", frame, replay], replay_env)
            a, b = pixels(original), pixels(replay)
            if not np.array_equal(a, b):
                raise ValueError(f"{name}: capture and replay RGB differ")
            if np.ptp(a[sample].reshape(-1, 3), axis=0).max() < 8:
                raise ValueError(f"{name}: blank terrain sample")
            report = "matched capture and three replay frames"
            if other:
                cross = root / f"{name}-other.png"
                run(other, ["--replay-frame", frame, cross], replay_env)
                errors = np.abs(a[sample] - pixels(cross)[sample]).max(axis=-1)
                delta = errors.max()
                # Two bright Pluto pixels at the edge of the sample already
                # diverge in the unperturbed volume shader on MoltenVK.
                outliers = np.count_nonzero(errors > 2)
                if outliers and not (name == "pluto" and outliers <= 2 and delta <= 5):
                    raise ValueError(f"{name}: {outliers} pixels above 2, maximum {delta}")
                report += f", maximum channel difference {delta} on second backend"
                if outliers:
                    report += f", {outliers} pixels above 2"
            print(f"{name}: {report}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--compare", type=Path)
    parser.add_argument("--case", choices=CASES, action="append")
    args = parser.parse_args()
    check(args.binary.resolve(), args.compare.resolve() if args.compare else None,
          list(dict.fromkeys(args.case or CASES)))
