"""Untimed one- and four-worker state, work and allocation captures."""
import argparse
from pathlib import Path
import os
import subprocess

PAIRS = [f"{prefix}-{event}" for prefix in ("pair", "tank")
         for event in ("head", "glance", "opposed", "clear", "slow")]
PAIRS.extend(("pair-preset", "pair-bulk", "pair-mirror", "pair-warp"))
ROOT = Path.cwd()


def run(arm, tests, extra=False):
    folder = ROOT / "dist/23-skid-copy" / arm
    pin = folder / "pin"
    env = {key: os.environ[key] for key in ("PATH", "LANG") if key in os.environ}
    for key in ("HOME", "XDG_DATA_HOME", "TMPDIR", "XDG_CONFIG_HOME", "XDG_CACHE_HOME"):
        place = folder / "private" / key
        place.mkdir(parents=True, exist_ok=True)
        env[key] = str(place)
    env["ASTRAL_STOCK_PARTS"] = str(ROOT / "content/parts.toml")
    for workers in ("4", "1"):
        out = folder / workers
        out.mkdir(exist_ok=extra)
        env["ASTRAL_PHYSICS_THREADS"] = workers

        def capture(name, *args, **extra):
            print(arm, workers, name, flush=True)
            with (out / name).open("xb") as log, (out / (name + ".err")).open("xb") as err:
                subprocess.run([pin, *args], check=True, env=env | extra,
                               stdout=log, stderr=err, timeout=600)

        if tests or extra:
            capture("edges.log", "t05_dry_debris_", "t05_floor_strike_",
                    "t02_short_free_trials_", "t02_short_trials_keep_",
                    "t05_gentle_large_frame_strike_", "t05_fin_hits_", "t05_side_strikes_",
                    "torn_shell_hits_the_edited_wall_after_restore", "--test-threads=1")
            if extra:
                continue
            capture("ground.log", "flight::ground::fast_ground::fast_ground", "--exact",
                    "--test-threads=1", GROUND_OUT=str(out))
            for case in PAIRS:
                (out / case).mkdir()
                capture(case + ".log", "flight::intercraft::fast_pair::export_fast_pair",
                        "--exact", "--ignored", "--test-threads=1",
                        FAST_PAIR=case, FAST_OUT=str(out / case))
            capture("unit.log", "terrain::edits::", "flight::ground_damage::",
                    "flight::ground::tests::t07_", "flight::intercraft::fast_pair::t02_",
                    "flight::combustion::", "flight::intercraft::tests::t07_",
                    "--test-threads=1")
        else:
            for mode in ("natural", "common", "hold"):
                for case in ("500", "250", "fly"):
                    name = f"{mode}-{case}"
                    args = ["fly", "120"] if case == "fly" else ["parked", case]
                    capture(name + ".csv", *args, "1800", SAVE=str(out / (name + ".ter")),
                            **({"HOLD": "1", "GRID": "natural"} if mode == "hold" else {"GRID": mode}))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arm")
    parser.add_argument("--tests", action="store_true")
    parser.add_argument("--extra", action="store_true")
    args = parser.parse_args()
    run(args.arm, args.tests, args.extra)
