"""Estimate game relief from a registered photo mosaic with unknown lighting.

Use only when a surveyed height field is unavailable. This is a texture-based
prior. The supplied amplitude sets the scale. See content/terrain/photos.md
for the calibrated alternative.
"""

import argparse
from pathlib import Path

import numpy as np


def blur(field, step):
    """Dilated binomial kernel. Cross the poles on the far meridian."""
    east = (np.roll(field, step, 1) + np.roll(field, -step, 1) + 2 * field) * 0.25
    north = np.roll(east, step, 0)
    south = np.roll(east, -step, 0)
    north[:step] = np.roll(east[:step][::-1], field.shape[1] // 2, 1)
    south[-step:] = np.roll(east[-step:][::-1], field.shape[1] // 2, 1)
    return (north + 2 * east + south) * 0.25


def photo_relief(image, coverage, amplitude_m):
    """Return estimated signed metres and tapered support for a global mosaic.

    Both arrays are north-up, east-positive floats in [0,1]. Mark unmapped
    areas and painted fills explicitly. Zero-coverage samples may be NaN.
    """
    image = np.asarray(image, dtype=np.float64)
    valid = np.asarray(coverage, dtype=np.float64)
    if image.ndim != 2 or image.shape != valid.shape or image.shape[1] != image.shape[0] * 2:
        raise ValueError("Expected matching 2:1 image and coverage arrays")
    if not np.isfinite(amplitude_m) or amplitude_m <= 0:
        raise ValueError("Expected a positive relief amplitude in metres")
    if not np.all((valid >= 0) & (valid <= 1)) or not valid.any():
        raise ValueError("Expected non-empty coverage in [0, 1]")
    image = np.where(valid > 0, image, 0)
    if not np.all((image >= 0) & (image <= 1)):
        raise ValueError("Expected image samples in [0, 1]")

    # Light-on-dark and dark-on-light features get the same relief.
    # Broad albedo differences between materials carry no datum.
    mean, area = image, valid
    detail = np.zeros_like(image)
    for step in (1, 2, 4, 8):
        if step * 2 > image.shape[0]:
            break
        support = blur(area, step)
        average = blur(mean * area, step) / np.maximum(support, 1.e-12)
        # Limit the contribution of a mosaic seam or a cast shadow.
        # A textured rim gets a shoulder and an adjacent low.
        edge = np.tanh(np.abs(mean - average) * 16)
        wide = blur(area, step * 2)
        regional = blur(edge * area, step * 2) / np.maximum(wide, 1.e-12)
        detail += (edge - regional) * np.sqrt(step) * area
        mean, area = average, support
    # Leave a soft seam to procedural terrain without extending data into
    # a missing hemisphere or inferring a cliff along a black boundary.
    taper = np.clip((area - 0.45) / 0.55, 0, 1)
    coverage = valid * taper**2 * (3 - 2 * taper)
    heights = amplitude_m * np.tanh(0.7 * detail)
    return np.where(coverage > 0, heights, 0), coverage


def main():
    from PIL import Image
    from atlas import write_atlas

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path, help="north-up 2:1 global mosaic, west edge 180°W")
    parser.add_argument("output", type=Path)
    parser.add_argument("--amplitude", type=float, required=True, help="maximum displacement (m)")
    parser.add_argument("--mask", type=Path, help="8-bit coverage, white where usable")
    args = parser.parse_args()
    with Image.open(args.image) as src:
        image = np.asarray(src.convert("L")) / 255.0
        valid = np.asarray(src.convert("RGBA").getchannel("A")) / 255.0
    if args.mask:
        with Image.open(args.mask) as mask:
            if mask.size != image.shape[::-1]:
                parser.error("Mask dimensions must match the image")
            valid *= np.asarray(mask.convert("L")) / 255.0
    write_atlas(args.output, *photo_relief(image, valid, args.amplitude))


if __name__ == "__main__":
    main()
