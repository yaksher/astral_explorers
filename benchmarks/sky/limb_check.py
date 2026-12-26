"""Measure atmospheric stair-stepping in real map captures. Requires NumPy and Pillow."""
import argparse
import math
import os
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image


# Camera and sunlit side of the upper arc, away from rings and map annotations.
VIEWS = {
    "Saturn": ("59 75 1.65", -1),
    "Jupiter": ("30 65 1.3", -1),
    "Uranus": ("30 65 1.3", 1),
    "Neptune": ("-100 70 1.3", 1),
    "Earth": ("45 60 0.9", -1),
    "Venus": ("0 90 0.95", 1),
    "Mars": ("-45 80 1.6", -1),
    "Titan": ("60 75 1.7", -1),
}


def projection(image, frame):
    # A focused chart body is on the optical axis. Project its tangent circle.
    with frame.open("rb") as stream:
        if stream.read(4) != b"KFR\x19":
            raise ValueError("check KFR layout before reading the map lens")
        stream.seek(36)
        s = struct.unpack("<39f", stream.read(39 * 4))
    cx, cy = s[16] * image.width / s[0], s[17] * image.height / s[1]
    radius = s[18] * image.height / s[1] * s[38] / math.sqrt(s[37]**2 - s[38]**2)
    return cx, cy, radius


def dusk_step(rgb, cx, cy, radius):
    # The main ring shadows cross the terminator here in the Saturn view.
    # Check both bright seams and abrupt dark steps along each scanline.
    y = slice(round(cy - .50 * radius), round(cy - .18 * radius))
    x = slice(round(cx + .40 * radius), round(cx + .53 * radius))
    light = rgb[y, x] @ [.23, .70, .07]
    return np.percentile(np.abs(np.diff(light, axis=1)).max(axis=1), 90)


def measure(rgb, cx, cy, radius, side, threshold):
    x = np.arange(int(cx + side * .06 * radius), int(cx + side * .56 * radius), side)
    y = cy - np.sqrt(radius**2 - (x + .5 - cx)**2)
    rows = y.astype(int) + np.arange(-int(6 + .04 * radius), 6)[:, None]
    if rows.min() < 0 or rows.max() >= rgb.shape[0] or x.min() < 0 or x.max() >= rgb.shape[1]:
        raise ValueError("limb outside capture")
    light = rgb[rows, x] @ [.23, .70, .07]
    # Interpolate the first bright crossing from space. Exclude stars and UI.
    good = (light[:3].mean(0) < .5 * threshold) & (light[-4:].mean(0) > threshold + 15)
    j = (light > threshold).argmax(0)
    pairs = good[1:] & good[:-1] & (j[1:] > 0) & (j[:-1] > 0)
    if pairs.sum() < len(x) // 2:
        raise ValueError("too few unobstructed columns")
    i = np.arange(len(x))
    low = light[j - 1, i]
    fraction = (threshold - low) / (light[j, i] - low).clip(1.)
    # Remove the true slope. A uniform halo shifts the crossing but adds no jitter.
    offset = rows[j - 1, i] + .5 + fraction - y
    return np.percentile(np.abs(np.diff(offset))[pairs], 90)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    args = parser.parse_args()
    failed = []
    with TemporaryDirectory() as folder:
        for body, (camera, side) in VIEWS.items():
            png, frame = (Path(folder) / (body + ext) for ext in (".png", ".kfr"))
            subprocess.run([args.binary.resolve(), "--capture", png, "map", "0", *camera.split(),
                            "--focus-body", body], check=True,
                           env={**os.environ, "ASTRAL_EXPLORERS_RECORD_FRAME": str(frame)})
            with Image.open(png) as image:
                lens = projection(image, frame)
                rgb = np.asarray(image.convert("RGB"))
                if body == "Saturn":
                    step = dusk_step(rgb, *lens)
                    print(f"Saturn p90 largest dusk step {step:.2f} / 255")
                    if not step < 4.5:
                        failed.append("Saturn dusk")
                jitter = measure(rgb, *lens, side, 55 if body == "Neptune" else 85)
                print(f"{body} {image.size} p90 adjacent edge error {jitter:.3f} px")
            if not jitter < .18:
                failed.append(body)
    if failed:
        raise SystemExit("Excess edge discontinuity on " + ", ".join(failed))


if __name__ == "__main__":
    main()
