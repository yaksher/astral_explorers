"""Digitize the published Voyager 2 DEM plates. See content/terrain/uranian.md."""

import argparse
from io import BytesIO
from pathlib import Path

import numpy as np
from PIL import Image

from grid import blend, reduce_grid, source_path, taper


SUPPLEMENT = "https://ndownloader.figshare.com/files/24574557"
DEFAULT_CACHE = Path(__file__).resolve().parents[2] / "target/terrain-outer"
SUPPLEMENT_HASH = "432bbce3b900f754c2b430a000009ea40aea6ff311982f003f04de8da6d7d12a"
# Original JPEG streams in the verified supplement. The second panel on
# each page is a DEM. The first panel is an optical mosaic and is never read.
# Byte offset, byte count, positive end of the symmetric legend in metres.
URANIAN = {
    "miranda": (2896571, 147931, 4000),  # p. 11, Fig. 5a
    "titania": (349342, 118376, 7000),   # p. 2, Fig. 2a
}
MDPI = ("https://mdpi-res.com/remotesensing/remotesensing-13-03476/"
        "article_deploy/html/images/remotesensing-13-03476-g")
STEREO_HASH = "654d151a490a5b264dd176abc28a173be1e4cebc135937a49a3e8c500701d11b"
SHADING_HASH = "739d73f2b75c424fe2837ab365e6386cb2da7c7ee0303ba767c1c588313efefe"


def _interior(plate):
    """Reject black background, reseau holes and resampled boundary pixels."""
    valid = plate > 20
    inner = valid & np.roll(valid, 1, axis=1) & np.roll(valid, -1, axis=1)
    inner[1:] &= valid[:-1]
    inner[:-1] &= valid[1:]
    return np.where(inner, plate, 0)


def _digitize(plate, limit_m, width):
    """Convert the *elevation legend* to metres, excluding masked cells."""
    counts, area = reduce_grid(plate, 0, 0, width)
    heights = (counts / 127.5 - 1) * limit_m
    return np.where(area > 0, heights, 0), area


def _sinusoidal(path, width, center, span, bounds):
    """Sample a north-up sinusoidal DEM on a finer geographic grid."""
    with Image.open(path) as image:
        source = np.asarray(image.convert("L"))
    # Only these rectangles have DEM posts. Exclude the limb tracks,
    # labels, legend, margins and companion panels before resampling.
    left, top, right, bottom = bounds
    plate = _interior(source[top:bottom, left:right])
    cx, cy = center
    sx, sy = span
    # Four samples in each direction per output cell. The source maps
    # span about 3260 pixels at the equator, versus 1024 in the game.
    size = 4 * width
    lat = 0.25 - (np.arange(size // 2) + 0.5) / size
    lon = (np.arange(size) + 0.5) / size - 0.5
    y = np.rint(cy - 2 * sy * lat).astype(int)
    grid = np.zeros((size // 2, size), dtype=np.uint8)
    for row in np.flatnonzero((y >= top) & (y < bottom)):
        x = np.rint(cx + sx * lon * np.cos(2 * np.pi * lat[row])).astype(int)
        inside = (x >= left) & (x < right)
        grid[row, inside] = plate[y[row] - top, x[inside] - left]
    return _digitize(grid, 500, width)


def survey(world, cache, fetch, width):
    """Return unscaled metres and fractional coverage for grid.blend."""
    if world == "triton":
        # Schenk et al. (2021), Fig. 3b in g003a and Fig. 6. The centers
        # and spans are fitted to the sinusoidal globe outlines in pixels.
        stereo = _sinusoidal(
            source_path(cache, MDPI + "003a.png", STEREO_HASH, fetch),
            width, (1676.72, 2504.45), (3259.4, 1629.48), (1440, 2150, 2230, 2660),
        )
        shading = _sinusoidal(
            source_path(cache, MDPI + "006.png", SHADING_HASH, fetch),
            width, (1665.93, 864.37), (3265.19, 1631.74), (1060, 440, 2460, 1080),
        )
        return blend(*stereo, *shading)

    start, length, limit_m = URANIAN[world]
    path = source_path(cache, SUPPLEMENT, SUPPLEMENT_HASH, fetch)
    with path.open("rb") as stream:
        stream.seek(start)
        with Image.open(BytesIO(stream.read(length))) as image:
            plate = np.array(image.convert("L"))
    # Blank north contains the labels and scale bar.
    plate[:300] = 0
    return _digitize(_interior(plate), limit_m, width)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Check the Voyager 2 DEM plates without baking atlases.")
    parser.add_argument("--fetch", action="store_true", help="Download missing inputs.")
    parser.add_argument("--cache", type=Path, default=DEFAULT_CACHE)
    args = parser.parse_args()
    for name, width in (("miranda", 512), ("titania", 512), ("triton", 1024)):
        h, a = survey(name, args.cache, args.fetch, width)
        weights = np.sin(np.pi * (np.arange(len(a)) + 0.5) / len(a))
        fractions = [np.average(mask.mean(axis=1), weights=weights) for mask in (a, taper(a))]
        print(f"{name} {width}×{width // 2}  {h.min():.1f} to {h.max():.1f} m  "
              f"{fractions[0]:.2%} coverage  {fractions[1]:.2%} after taper")
