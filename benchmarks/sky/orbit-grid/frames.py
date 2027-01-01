"""Record or replay the orbit-grid camera suite. Run from the project root."""
import argparse
import hashlib
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import zlib

# Names match the stored KFRs. The scene is set before camera or UI options.
SCENES = {
    "orbit": "orbit Earth 0",
    "globe": "map 0 20 70 2.25 --focus-body Earth",
    "nadir": "map 0 0 90 212.36695",
    "regional": "map 0 0 90 42.47339",
    "free": "orbit Earth 0 --camera free 0.4",
    "high-orbit": "orbit Earth 0 --camera orbital 0.00001",
    "cruise": "orbit Earth 0 --camera orbital 0.000006",
    "far": "orbit Earth 0 --camera orbital 0.000003",
    "seam-west": "map 0 44.96 90 2.25 --focus-body Earth",
    "seam-east": "map 0 45.04 90 2.25 --focus-body Earth",
    "seam": "map 0 45 90 2.25 --focus-body Earth",
    "swirl": "map 0 31 113 1.93 --focus-body Earth",
    "globe-west": "map 0 19.96 70 2.25 --focus-body Earth",
    "globe-east": "map 0 20.04 70 2.25 --focus-body Earth",
    "orbit-move": "orbit Earth 0.03333333333333333",
    "orbit-turn": "orbit Earth 180 --camera free 0.4",
    "pad": "pad",
    "glide": "flight 100",
    "below": "flight 22",
}
QUALITIES = ("off", "fast", "balanced", "high")
REPEAT = {"orbit", "orbit-panel", "globe", "globe-panel"}


def cameras():
    for name, scene in SCENES.items():
        main = name in ("orbit", "globe")
        modes = QUALITIES if main else ("balanced",)
        if name in ("free", "high-orbit", "seam"):
            modes = ("balanced", "off")
        dual = main or name in ("orbit-move", "globe-east", "free", "nadir")
        for panel in range(2 if dual else 1):
            for mode in modes:
                if name == "free" and panel and mode != "balanced":
                    continue
                key = name + ("-panel" if panel else "")
                if mode != "balanced":
                    key += "-" + mode
                yield key, (scene, mode, panel)


CASES = dict(cameras())


def check_packet(path, key):
    raw = path.read_bytes()
    if (raw[:4] != b"KFR\x19" or len(raw) < 408 or
            zlib.crc32(raw[:-4]) != struct.unpack_from("<I", raw, len(raw)-4)[0]):
        raise ValueError(f"Damaged or unsupported KFR v25 packet {path}")
    scene, mode, panel = CASES[key]
    w, h = struct.unpack_from("<II", raw, 4)
    s = struct.unpack_from("<92f", raw, 36)
    chart = scene.startswith("map ")
    if ((w, h) != ((3456, 2234) if panel else (1440, 900)) or
            s[2] != (2 if chart else 1) or s[30 if chart else 18] != QUALITIES.index(mode)):
        raise ValueError(f"Wrong scene class, dimensions or quality in {path}")
    return s


def sha256(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--replay", type=Path, help="use existing KFRs instead of recording")
    parser.add_argument("--shader", type=Path, help="explicit dev replay source for the offline shader loader")
    parser.add_argument("--only", nargs="+", choices=CASES)
    args = parser.parse_args()
    if args.shader and not args.replay:
        parser.error("--shader requires the dev replay loader and --replay")
    out = args.output.resolve()
    exe = args.binary.resolve(strict=True)
    out.mkdir(parents=True, exist_ok=False)
    packets = args.replay.resolve(strict=True) if args.replay else out
    with tempfile.TemporaryDirectory(dir=out) as temp, (out / "sha256.txt").open("x") as log:
        # Whitelist so profiling, profile overrides, UI, saves and shaders cannot leak in.
        env = dict(PATH=os.defpath, HOME=temp, TMPDIR=temp, XDG_DATA_HOME=temp)
        print(sha256(exe), exe, file=log)
        if args.shader:
            shader = args.shader.resolve(strict=True)
            env["CLOUD_REPLAY_SOURCE"] = str(shader)
            print(sha256(shader), shader, file=log)
        for key in args.only or CASES:
            scene, mode, panel = CASES[key]
            packet, png = packets / f"{key}.kfr", out / f"{key}.png"
            if args.replay:
                check_packet(packet, key)
                subprocess.run([exe, "--replay-frame", packet, png], env=env, check=True)
            else:
                capture = dict(env, ASTRAL_EXPLORERS_CLOUDS=mode, ASTRAL_EXPLORERS_PANEL=str(panel),
                               ASTRAL_EXPLORERS_RECORD_FRAME=str(packet))
                subprocess.run([exe, "--capture", png, *scene.split()], env=capture, check=True)
                check_packet(packet, key)
            print(sha256(packet), packet.name, file=log)
            print(sha256(png), png.name, file=log, flush=True)
            if key in REPEAT:
                repeat = out / f"{key}-repeat.png"
                subprocess.run([exe, "--replay-frame", packet, repeat], env=env, check=True)
                print(sha256(repeat), repeat.name, file=log, flush=True)
                if sha256(png) != sha256(repeat):
                    raise ValueError(f"Fixed replay differs for {png}")


if __name__ == "__main__":
    main()
