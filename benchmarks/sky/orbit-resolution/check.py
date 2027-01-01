"""Check stock-cloud replays against the original KFR images and matched controls."""
import argparse
from pathlib import Path

import numpy as np
from PIL import Image

# Use the same native windows as the grid study. Report the whole frame
# and the outer band independently because the mapping reallocates samples.
BOX = {
    "orbit": (930, 226, 1200, 526),
    "orbit-panel": (2160, 570, 2800, 1210),
    "globe": (531, 244, 1011, 638),
    "globe-panel": (1300, 550, 2270, 1540),
}


def rgb(path):
    with Image.open(path) as image:
        return np.asarray(image.convert("RGB"))


def check_disabled(base, candidate):
    keys = ["pad", "below", "glide"]
    keys += sorted(p.stem for p in base.glob("*.kfr") if p.stem.endswith(("-off", "-fast")))
    print("view,changed_pixels,over_1,over_3,peak,rgb_rms,max_channel_mean_shift")
    for key in keys:
        name = key + ".png"
        diff = rgb(candidate / name).astype(np.int16) - rgb(base / name)
        peak = np.max(np.abs(diff), axis=2)
        rms = np.sqrt(np.mean(np.square(diff, dtype=np.float32)))
        shift = abs(diff.mean(axis=(0, 1))).max()
        print(f"{key},{(peak>0).sum()},{(peak>1).sum()},{(peak>3).sum()},"
              f"{peak.max()},{rms:.6f},{shift:.6f}")
        # Regression limits for the observed stock-cloud Metal fixtures.
        if rms > .1 or shift > .01 or peak.max() > 16:
            raise ValueError(f"unexpected change in {key}")


def gray(path):
    with Image.open(path) as image:
        return np.asarray(image.convert("L"), dtype=np.float32)


def compare(base, candidate, controls):
    print("view,region,stock_rms,trial_rms,candidate_rms")
    for key in ["orbit", "orbit-panel", "globe", "globe-panel", "free", "high-orbit",
                "orbit-turn", "orbit-high", "orbit-panel-high"]:
        fixed = gray(controls / f"{key}-fixed.png")
        h, w = fixed.shape
        y, x = np.ogrid[:h, :w]
        border = np.maximum(abs(x*2/w-1), abs(y*2/h-1)) > .825
        original = gray(base / f"{key}.png")
        if not np.array_equal(original, gray(controls / f"{key}-stock.png")):
            raise ValueError(f"stock probe mismatch in {key}")
        stock = (original - fixed)**2
        trial = (gray(controls / f"{key}-trial.png") - fixed)**2
        selected = (gray(candidate / f"{key}.png") - fixed)**2
        regions = {"whole": np.s_[:, :], "border": border}
        if key in BOX:
            left, top, right, bottom = BOX[key]
            regions["crop"] = np.s_[top:bottom, left:right]
        for region, mask in regions.items():
            metrics = [np.sqrt(m[mask].mean()) for m in (stock, trial, selected)]
            print(key, region, *(f"{m:.3f}" for m in metrics), sep=",")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", type=Path, help="stock PNG and KFR directory")
    parser.add_argument("candidate", type=Path, help="Metal, original cloud shader")
    parser.add_argument("controls", type=Path, help="native probe control PNGs")
    args = parser.parse_args()
    check_disabled(args.base, args.candidate)
    compare(args.base, args.candidate, args.controls)
