"""Shared downloads, area averaging and coverage for terrain imports."""

import hashlib
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from urllib.parse import urlsplit

import numpy as np


def source_path(cache, url, sha256, fetch, *, byte_range=None):
    """Verify the cached source, optionally fetching an inclusive byte range."""
    name = Path(urlsplit(url).path).name
    options = []
    if byte_range is not None:
        start, end = byte_range
        if not 0 <= start <= end:
            raise ValueError("Expected an inclusive byte range")
        name += f".{start}-{end}"
        options = ["--range", f"{start}-{end}", "--max-filesize", str(end - start + 1)]
    path = cache / name

    def verify(source):
        with source.open("rb") as data:
            if hashlib.file_digest(data, "sha256").hexdigest() != sha256:
                raise ValueError(f"Unexpected SHA-256 for {path}. Check the product version.")

    if path.exists():
        verify(path)
    elif fetch:
        cache.mkdir(parents=True, exist_ok=True)
        # A partial download must never be mistaken for a cached source.
        with TemporaryDirectory(dir=cache) as temp:
            partial = Path(temp) / name
            subprocess.run(
                ["curl", "-fsSL", "--retry", "2", *options, "--output", partial, url],
                check=True,
            )
            verify(partial)
            partial.replace(path)
    else:
        raise FileNotFoundError(f"{path} missing. Use --fetch to populate the cache.")
    return path


def reduce_grid(data, center_east, missing, width, *, nodes=False, mask=None, pixels_per_degree=None):
    """Area-weighted averages and valid fractions on a global cylindrical grid."""
    rows, cols = data.shape
    if mask is not None and (mask.shape != data.shape or mask.dtype != np.bool_):
        raise ValueError("Expected a boolean mask on the input grid")
    # A node grid includes both poles and one copy of its first meridian.
    y = np.linspace(0, rows - int(nodes), width // 2 + 1) + 0.5 * nodes
    x = np.linspace(0, cols, width + 1) - cols * center_east / 360 + 0.5 * nodes
    span = cols
    if pixels_per_degree is not None:
        # Some ISIS exports round their bounds out to whole pixels. Clip
        # fractional outer cells before rotating the reduced globe.
        span = 360 * pixels_per_degree
        shift = center_east * width / 360
        if nodes or not 0 < span <= min(cols, 2 * rows) or shift != round(shift):
            raise ValueError("Expected a full pixel grid and an integral output rotation")
        x = cols / 2 + np.linspace(-span / 2, span / 2, width + 1)
        y = rows / 2 + np.linspace(-span / 4, span / 4, width // 2 + 1)
    cell = np.floor(x).astype(int)
    index = cell % cols

    def integrate_strip(values, weights):
        line = np.einsum("i,ij->j", weights, values, dtype=np.float64)
        prefix = np.empty(cols + 1)
        prefix[0] = 0
        np.cumsum(line, out=prefix[1:])
        integral = (cell // cols) * prefix[-1] + prefix[index] + (x - cell) * line[index]
        return np.diff(integral) * (width / span)

    levels = np.zeros((width // 2, width))
    coverage = np.empty_like(levels)
    for row, (top, bottom) in enumerate(zip(y, y[1:])):
        first, last = int(top), int(np.ceil(bottom))
        edges = np.arange(first, last + 1).clip(top, bottom)
        # Spherical strip area between the actual source and output edges.
        weights = -np.diff(np.cos(np.pi * (edges - y[0]) / (y[-1] - y[0])))
        weights /= weights.sum()
        band = data[first:last]
        valid = band != missing
        if mask is not None:
            valid &= mask[first:last]
        coverage[row] = integrate_strip(valid, weights).clip(0, 1)
        total = integrate_strip(np.where(valid, band, 0), weights)
        np.divide(total, coverage[row], where=coverage[row] > 1e-9, out=levels[row])
    coverage[coverage < 1e-9] = 0
    coverage[coverage > 1 - 1e-9] = 1
    if pixels_per_degree is not None:
        return np.roll(levels, round(shift), 1), np.roll(coverage, round(shift), 1)
    return levels, coverage


def taper(coverage):
    """Smoothly approach full weight six cells inward from each survey edge."""
    support = np.asarray(coverage, dtype=np.float64)
    # Propagate even a single missing cell. A broad blur can hide a small
    # hole, leaving a cliff at its boundary. Continue over the far meridian
    # across each pole just as in the photo filter.
    for _ in range(5):
        near = np.minimum(np.roll(support, 1, 1), np.roll(support, -1, 1))
        near[1:] = np.minimum(near[1:], support[:-1])
        near[:-1] = np.minimum(near[:-1], support[1:])
        for pole in (0, -1):
            near[pole] = np.minimum(near[pole], np.roll(support[pole], support.shape[1] // 2))
        support = np.minimum(support, near + 1 / 6)
    return np.minimum(coverage, support**2 * (3 - 2 * support))


def blend(heights, coverage, photo_heights, photo_coverage):
    """Prefer measured relief. The photo estimate already has a tapered mask."""
    measured = taper(coverage)
    estimated = photo_coverage * (1 - measured)
    support = measured + estimated
    total = np.where(measured > 0, heights, 0) * measured
    total += np.where(estimated > 0, photo_heights, 0) * estimated
    return np.divide(total, support, out=np.zeros_like(total), where=support > 0), support
