"""Compare fresh-process recording and restored-flight KFR/PNG pairs."""
import argparse
import os
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory
import zlib

HERE = Path(__file__).resolve().parent
# None selects the final tick, negative values count back from it.
# Refresh the event ticks from mission_replay when recording new flights.
CASES = {
    "lune-start": ("lune", 0, []),
    "lune-stage1": ("lune", 9112, ["--camera", "chase", "1.4", "--aero"]),
    "lune-stage2": ("lune", 45299, ["--loads"]),
    "lune-stage3": ("lune", 62519, ["--loads"]),
    "lune-map": ("lune", 64692, ["--map", "77", "38", "4", "--node", "414000", "1", "2", "3", "--focus-node"]),
    "lune-descent": ("lune", 86974, []),
    "lune-before-end": ("lune", -1, ["--camera", "locked", "0.8"]),
    "lune-end": ("lune", None, []),
    "formation": ("formation", None, ["--map"]),
    "closing": ("closing", 30, []),
    "impact-start": ("impact", 7, []),
    "impact-end": ("impact", None, []),
    "avoid-map": ("avoid", 19, ["--map", "43", "39", "2", "--node", "50", "35", "-8", "4"]),
    "avoid-end": ("avoid", None, []),
}


def recording_ticks(path):
    data = path.read_bytes()
    if len(data) < 36 or data[:16] != b"KMR\x0bm |kg|s |rad":
        raise ValueError(f"{path}: expected KMR v11 with SI units")
    if zlib.crc32(data[:-4]) != struct.unpack_from("<I", data, len(data)-4)[0]:
        raise ValueError(f"{path}: checksum mismatch")
    rate, = struct.unpack_from("<I", data, 16)
    ticks, = struct.unpack_from("<I", data, 28)
    if rate != 60 or ticks > 5_184_000:
        raise ValueError(f"{path}: invalid rate/tick bound")
    return ticks


def case_settings(name):
    tape, tick, options = CASES[name]
    path = HERE / (tape + ".kmr")
    last = recording_ticks(path)
    if tick is None:
        tick = last
    elif tick < 0:
        tick = last + tick
    if not 0 <= tick <= last:
        raise ValueError(f"{name}: tick {tick} outside {path.name} (0..{last})")
    return path, tick, options


def compare(case, original, restored):
    for path in (original, restored):
        if not path.is_file():
            raise ValueError(f"{case}: missing output {path.name}")
    if original.read_bytes() != restored.read_bytes():
        raise ValueError(f"{case}: {original.name} differs from {restored.name}")


def run(binary, names):
    env = {k: v for k, v in os.environ.items() if not k.startswith("ASTRAL_EXPLORERS_")}
    # Default resolution is the portable capture size; preserve explicit
    # panel/MSAA overrides so hardware runs may choose the original target.
    for key in ("ASTRAL_EXPLORERS_PANEL", "ASTRAL_EXPLORERS_VULKAN_MSAA"):
        if key in os.environ:
            env[key] = os.environ[key]
    settings = {name: case_settings(name) for name in names}
    with TemporaryDirectory(prefix="checkpoint-images-") as tmp:
        root = Path(tmp)
        # No live user save or preference can affect a capture.
        env["XDG_DATA_HOME"] = str(root / "data")
        for name, (path, tick, options) in settings.items():
            folder = root / name
            folder.mkdir()
            checkpoint = folder / "save"
            for variant, args in (
                ("original", ["recording", path, "--tick", str(tick), *options, "--save-flight", checkpoint]),
                ("restored", ["saved-flight", checkpoint]),
            ):
                cmd = [binary, "--capture", folder / (variant + ".png"), *args]
                result = subprocess.run(cmd, env={**env, "ASTRAL_EXPLORERS_RECORD_FRAME": str(folder / (variant + ".kfr"))},
                                        capture_output=True, text=True)
                if result.returncode:
                    raise RuntimeError(f"{name}: {variant} capture failed (tick {tick})\n{result.stderr}")
            for ext in (".kfr", ".png"):
                compare(name, folder / ("original" + ext), folder / ("restored" + ext))
            print(f"{name}: {path.name} tick {tick}, KFR and PNG match", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--case", choices=CASES, action="append")
    args = parser.parse_args()
    run(args.binary.resolve(), list(dict.fromkeys(args.case or CASES)))
