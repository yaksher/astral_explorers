"""Bake a north-up, east-positive, pixel-registered globe for the CPU terrain sampler.

Inputs have edges at (-180, +90) and (+180, -90). Heights are signed metres.
The game includes the resulting file directly. It never opens a source product.
"""

from pathlib import Path
import struct

import numpy as np


HEADER = struct.Struct("<4sHHf")
MIN_WIDTH = 8


def _latitudes(rows):
    return np.sin(np.pi * (np.arange(rows) + 0.5) / rows)


def _polar_filter(data, cos_lat):
    """Average a cell's physical width east-west, wrapping the meridian.

    Give the last half-texel at either pole a single value, independent of
    longitude. Compute each mip from the original, unblurred row aggregates.
    """
    rows, width = data.shape
    result = np.empty_like(data)
    result[0] = data[0].mean()
    result[-1] = data[-1].mean()
    centers = np.arange(width) + 0.5
    for j in range(1, rows - 1):
        span = 1.0 / cos_lat[j]
        # Integrate a periodic, piecewise-constant scanline over a box.
        prefix = np.empty(width + 1)
        prefix[0] = 0
        np.cumsum(data[j], out=prefix[1:])

        def integral(x):
            cell = np.floor(x).astype(int)
            i = cell % width
            return (cell // width) * prefix[-1] + prefix[i] + (x - cell) * data[j, i]

        result[j] = (integral(centers + span / 2) - integral(centers - span / 2)) / span
    return result


def _mips(data):
    """Conserve spherical area, including coverage at a survey boundary."""
    while True:
        rows, width = data.shape
        weight = _latitudes(rows)
        yield _polar_filter(data, weight)
        if width == MIN_WIDTH:
            return
        reduced = (data[:, ::2] + data[:, 1::2]) * (0.5 * weight[:, None])
        data = (reduced[::2] + reduced[1::2]) / (weight[::2] + weight[1::2])[:, None]


def write_atlas(path, heights_m, coverage=None):
    """Store a fixed-width pyramid, optionally with fractional valid area.

    Quantize only after filtering. Missing cells do not dilute valid elevations
    or enter as a fictitious zero-metre plateau. The runtime adds the procedural
    contribution multiplied by one minus coverage.
    """
    heights = np.asarray(heights_m, dtype=np.float64)
    if heights.ndim != 2:
        raise ValueError("Expected a two-dimensional elevation grid")
    rows, width = heights.shape
    if width != 2 * rows or width & (width - 1) or not MIN_WIDTH <= width <= 8192:
        raise ValueError("Expected a 2:1 power-of-two globe of width 8 to 8192")
    if coverage is not None:
        coverage = np.asarray(coverage, dtype=np.float64)
        if coverage.shape != heights.shape or not np.all((coverage >= 0) & (coverage <= 1)):
            raise ValueError("Coverage must match the grid and lie in [0, 1]")
        if not np.any(coverage):
            raise ValueError("No valid measurements")
        heights = np.where(coverage > 0, heights, 0) * coverage
        if np.all(coverage == 1):
            coverage = None
    if not np.isfinite(heights).all() or np.max(np.abs(heights)) > 1_000_000:
        raise ValueError("Check no-data markers and elevation units")
    # Binary scale keeps the conversion from signed samples exact on every host.
    scale = 2.0 ** np.ceil(np.log2(max(np.max(np.abs(heights)) / 32767, 1 / 1024)))
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("wb") as out:
        out.write(HEADER.pack(b"DEM\x01", width, int(coverage is not None), scale))
        for level in _mips(heights):
            out.write(np.rint(level / scale).astype("<i2").tobytes())
        if coverage is not None:
            for level in _mips(coverage):
                out.write(np.rint(level * 255).clip(0, 255).astype("u1").tobytes())
