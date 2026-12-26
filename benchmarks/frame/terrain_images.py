"""Check globe and flight terrain capture and replay, optionally across backends."""
import argparse
import csv
import math
import os
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory
import zlib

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
BRIGHT = {body.lower() + "-lit": ["map", "0", "152", "70", "1.55", "--focus-body", body]
          for body in ("Io", "Europa", "Ganymede", "Callisto")}
BRIGHT.update({body.lower() + "-lit": ["map", "0", "-55", "88", "1.65", "--focus-body", body]
               for body in ("Miranda", "Titania", "Pluto", "Charon", "Venus")})
BRIGHT["triton-lit"] = ["map", "0", "-115", "100", "1.55", "--focus-body", "Triton"]
BRIGHT["titan-lit"] = ["map", "0", "60", "75", "1.7", "--focus-body", "Titan"]
BRIGHT["phobos-lit"] = ["map", "0", "60", "75", "2.1", "--focus-body", "Phobos"]
BRIGHT["deimos-lit"] = ["map", "0", "-55", "88", "2.15", "--focus-body", "Deimos"]
BRIGHT["mercury-lit"] = ["map", "0", "-162.7", "120.5", "2.1", "--focus-body", "Mercury"]
CHECK_HIGHLIGHTS = ("io-lit", "europa-lit", "miranda-lit", "titania-lit",
                    "triton-lit", "pluto-lit", "charon-lit")
CASES.update(BRIGHT)
MISSION = Path(__file__).resolve().parents[1] / "mission" / "lune.kmr"
CASES["ascent"] = ["flight", "53"]
CASES["approach"] = ["recording", MISSION, "--tick", "83577", "--camera", "orbital", "1.8"]
CASES["braking"] = ["recording", MISSION, "--tick", "110300", "--camera", "free", "3"]
CASES["rim"] = ["recording", MISSION, "--tick", "115250", "--camera", "free", "3"]
CASES["regional"] = ["recording", MISSION, "--tick", "117630", "--camera", "free", "3"]
CASES["landed"] = ["recording", MISSION, "--camera", "free", "3"]
with Path(__file__).with_name("terrain_views.csv").open(encoding="utf-8", newline="") as stream:
    GLOBES = {row["body"].lower() + "-globe":
              ["terrain", row["body"], row["latitude"], row["east"], row["light"]]
              for row in csv.DictReader(stream)}
if {v[1] for v in GLOBES.values()} != set(BODIES) - {"Jupiter"}:
    raise ValueError("The isolated views must cover every solid body")


def pixels(path, size):
    with Image.open(path) as image:
        if image.size != size:
            raise ValueError(f"{path}: expected {size}, got {image.size}")
        return np.array(image.convert("RGB"), dtype=np.int16)


def globe_sampler(image, name, radius, ceiling):
    """Sample the isolated globe near a latitude and east longitude."""
    h, w = image.shape[:2]
    lat, east = (math.radians(float(angle)) for angle in GLOBES[name][2:4])
    # Match the radius bound and perspective in src/terrain_capture.rs.
    focal = h * .455 * math.sqrt(4.5**2 - 1)
    distance = 4.5 * (1 + ceiling / radius)

    def sample(degrees, longitude):
        phi, lam = math.radians(degrees), math.radians(longitude) - east
        r = math.cos(phi) * math.cos(lam)
        facing = math.sin(phi) * math.sin(lat) + r * math.cos(lat)
        scale = focal / (distance - facing)
        x = int(w / 2 + scale * math.cos(phi) * math.sin(lam))
        y = int(h / 2 - scale * (math.sin(phi) * math.cos(lat) - r * math.sin(lat)))
        return np.median(image[y - 2:y + 3, x - 2:x + 3], axis=(0, 1))

    return sample


def check_earth(image):
    # Sample stable interiors, including a lake well above sea level.
    # These catch swapped chroma, longitude shifts and a lost water mask.
    sample = globe_sampler(image, "earth-globe", 6371008.4, 8000)
    desert, forest = sample(23, 13), sample(0, 22)
    lake, ocean = sample(-1, 33), sample(0, -19)
    if not (desert[0] > desert[2] + 45 and forest[1] > forest[0] + 10
            and lake[2] > lake[0] + 45 and lake[1] > ocean[1] + 18
            and ocean[2] > ocean[0] + 25):
        raise ValueError(f"Earth: check coast and color registration {desert} {forest} {lake} {ocean}")


def check_titan_shores(image):
    """Project three northern seas and dry terrain through the isolated lens."""
    sample = globe_sampler(image, "titan-globe", 2574760, 3000)

    def red(degrees, longitude):
        return sample(degrees, longitude)[0]

    # The old threshold flooded this site and left part of Kraken dry.
    dry = red(82, 5)
    water = max(red(68, 50), red(79, 112), red(85, 20))
    if not dry - water > 70:
        raise ValueError(f"Titan: check shoreline orientation and lighting ({dry} vs {water})")


def run(binary, args, env):
    result = subprocess.run([binary, *args], env=env, capture_output=True, text=True)
    if result.returncode:
        raise RuntimeError(f"{binary} {args[0]} failed:\n{result.stderr}")


def oblique_sun(frame):
    """Vary only the light direction in a temporary v25 flight replay."""
    data = bytearray(frame.read_bytes())
    if data[:4] != b"KFR\x19" or zlib.crc32(data[:-4]) != struct.unpack_from("<I", data, -4)[0]:
        raise ValueError("check KFR layout or checksum before moving the test light")
    elevation = math.radians(23)
    struct.pack_into("<3f", data, 36 + 4 * 39, -math.cos(elevation), math.sin(elevation), 0.)
    struct.pack_into("<I", data, len(data) - 4, zlib.crc32(data[:-4]))
    out = frame.with_suffix(".oblique.kfr")
    out.write_bytes(data)
    return out


def check_moon_focus(frame, args):
    """The nearby parent must not take the material slot during inspection."""
    if args[0] != "map":
        return
    slot = {"Phobos": 5, "Deimos": 8}.get(args[-1])
    if slot is None:
        return
    with frame.open("rb") as stream:
        if stream.read(4) != b"KFR\x19":
            raise ValueError("check KFR layout before reading the terrain focus")
        stream.seek(36)
        scene = struct.unpack("<92f", stream.read(92 * 4))
    if int(scene[46]) >> 7 != slot:
        raise ValueError(f"{frame.stem}: missing moon material")
    zoom = float(args[4]) if args[2] != "--focus-body" else 1.
    distance = math.hypot(*scene[43:46]) / scene[49]
    if not math.isclose(distance, 4.5 / zoom, rel_tol=1e-6):
        raise ValueError(f"{frame.stem}: unexpected camera range {distance} radii")


def grain_contrast(image, box):
    # Compare fine contrast at a common angular separation. The panel
    # captures have the same vertical field of view at a different aspect.
    scale = image.shape[0] / 900
    x, y, w, h = box
    left = round(image.shape[1] / 2 + (x - 720) * scale)
    top = round(y * scale)
    patch = image[top:top + round(h * scale), left:left + round(w * scale)].mean(axis=2)
    d = round(3 * scale)
    center = patch[d:-d, d:-d]
    nearby = (patch[:-2*d, d:-d] + patch[2*d:, d:-d]
              + patch[d:-d, :-2*d] + patch[d:-d, 2*d:]) * .25
    return (center - nearby).std()


def check_grain(name, image):
    # Compare the same unobstructed ground to the right of the lander
    # as it approaches and brakes. Catch blur and excessive sharpening.
    if name in ("approach", "braking"):
        value = grain_contrast(image, (1092, 517, 205, 129))
        low, high = (6, 16) if name == "approach" else (2, 9)
        if not low < value < high:
            raise ValueError(f"{name}: lunar ground contrast {value:.2f}, expected {low}–{high}")
        return
    # Two patches straddling the observation limit, outside the HUD.
    # Neither a blank fill nor a sudden burst of noise should pass.
    if name == "deimos-lit":
        boxes = (365, 205, 140, 150), (617, 205, 140, 150)
    elif name in ("pluto-lit", "charon-lit"):
        boxes = (607, 466, 230, 61), (607, 551, 230, 58)
    else:
        return
    measured, fill = (grain_contrast(image, box) for box in boxes)
    if measured < .3 or not .45 * measured < fill < 1.8 * measured:
        raise ValueError(f"{name}: contrast across survey edge {measured:.2f} to {fill:.2f}")


def compare_sample(other, frame, reference, sample, env):
    cross = frame.with_suffix(".other.png")
    run(other, ["--replay-frame", frame, cross], env)
    height, width = reference.shape[:2]
    errors = np.abs(reference[sample] - pixels(cross, (width, height))[sample]).max(axis=-1)
    delta = errors.max()
    outliers = np.count_nonzero(errors > 2)
    if outliers:
        raise ValueError(f"{frame.stem}: {outliers} pixels above 2, maximum {delta}")
    return delta


def check(binary, other, names, panel=False):
    env = {k: v for k, v in os.environ.items() if not k.startswith("ASTRAL_EXPLORERS_")}
    env["ASTRAL_EXPLORERS_CLOUDS"] = "off"
    # Stay inside the globe on the map and to the right of the cabin in
    # flight. Avoid HUD text, whose rasterization differs on AppKit and SDL.
    if panel:
        env["ASTRAL_EXPLORERS_PANEL"] = "1"
        size = (3456, 2234)
        cx, cy, radius = 1732, 962, 340
        flight = np.s_[1060:1650, 2176:3080]
    else:
        size = (1440, 900)
        cx, cy, radius = 722, 388, 140
        flight = np.s_[435:665, 900:1330]
    y, x = np.ogrid[:size[1], :size[0]]
    dist2 = (x - cx) ** 2 + (y - cy) ** 2
    center = dist2 < radius ** 2
    near = dist2 < (600 if panel else 245) ** 2
    del dist2
    with TemporaryDirectory(prefix="terrain-images-") as tmp:
        root = Path(tmp)
        env["XDG_DATA_HOME"] = str(root / "data")
        replay_env = {**env, "ASTRAL_EXPLORERS_VERIFY_REPLAY": "3"}
        for name in names:
            args = GLOBES.get(name) or CASES[name]
            sample = center if args[0] == "map" else flight
            if name in BRIGHT:
                sample = near
            if name in GLOBES:
                sample = np.s_[:, :]
            frame = root / f"{name}.kfr"
            original = root / f"{name}.png"
            replay = root / f"{name}-replay.png"
            record = {**env, "ASTRAL_EXPLORERS_RECORD_FRAME": str(frame)}
            if name in GLOBES:
                record["ASTRAL_EXPLORERS_TERRAIN"] = "0.35"
            run(binary, ["--capture", original, *args], record)
            check_moon_focus(frame, args)
            run(binary, ["--replay-frame", frame, replay], replay_env)
            a, b = pixels(original, size), pixels(replay, size)
            if not np.array_equal(a, b):
                raise ValueError(f"{name}: capture and replay RGB differ")
            if name in GLOBES:
                borders = (a[:2], a[-2:], a[:, :2], a[:, -2:])
                if any(np.any(border != a[0, 0]) for border in borders):
                    raise ValueError(f"{name}: globe clipped or background not isolated")
                if a[size[1] // 2, size[0] // 2].max() < a[0, 0].max() + 8:
                    raise ValueError(f"{name}: unlit or missing center")
            if np.ptp(a[sample].reshape(-1, 3), axis=0).max() < 8:
                raise ValueError(f"{name}: blank terrain sample")
            check_grain(name, a)
            if name == "earth-globe":
                check_earth(a)
            if name == "titan-globe":
                check_titan_shores(a)
            if name in CHECK_HIGHLIGHTS and np.mean(a[sample].max(axis=1) == 255) > .005:
                raise ValueError(f"{name}: over 0.5% of the sample clipped in at least one channel")
            if name == "titania-lit":
                # The unobserved northern hemisphere used to inherit
                # Europa's saturated blue fissures at the camera edge.
                north = a[sample & (y < cy - radius)]
                if north[:, 0].mean() < .8 * north[:, 2].mean():
                    raise ValueError("Titania inherited the Europa material")
            report = "matched capture and three replay frames"
            if other:
                delta = compare_sample(other, frame, a, sample, replay_env)
                report += f", maximum channel difference {delta} on second backend"
            if name in ("rim", "regional"):
                # The actual Sun is almost overhead. A second light angle
                # exposes missing or flipped relief between mesh vertices.
                side = oblique_sun(frame)
                image = side.with_suffix(".png")
                run(binary, ["--replay-frame", side, image], replay_env)
                shaded = pixels(image, size)
                if np.mean(np.abs(shaded[sample] - a[sample])) < 8:
                    raise ValueError(f"{name}: unresponsive terrain lighting")
                report += ", three oblique replays"
                if other:
                    delta = compare_sample(other, side, shaded, sample, replay_env)
                    report += f" (maximum difference {delta})"
            print(f"{name}: {report}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--compare", type=Path)
    which = parser.add_mutually_exclusive_group()
    which.add_argument("--case", choices=[*CASES, *GLOBES], action="append")
    which.add_argument("--globes", action="store_true", help="check all 21 isolated globes edge to edge")
    parser.add_argument("--panel", action="store_true", help="use 3456 × 2234 captures and larger samples")
    args = parser.parse_args()
    check(args.binary.resolve(), args.compare.resolve() if args.compare else None,
          list(GLOBES) if args.globes else list(dict.fromkeys(args.case or CASES)), args.panel)
