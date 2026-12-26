"""Print Markdown statistics for the packed terrain atlases (Python stdlib only)."""

from array import array
import math
from pathlib import Path
import re
import struct
import sys

ROOT = Path(__file__).resolve().parents[2]
HEADER = struct.Struct("<4sHHf")


def world_radii(source):
    """Read the literal radius_km fields in the system! catalog."""
    match = re.search(r"(?ms)^system!\s*\{(.*?)^}", source)
    if match is None:
        raise ValueError("Missing system! catalog")
    catalog = match[1]
    worlds = re.split(r"(?m)^    (\w+) \{\s*$", catalog)
    radii = {}
    for name, fields in zip(worlds[1::2], worlds[2::2]):
        radius = re.search(r"\bradius_km:\s*([\d_]+(?:\.\d*)?)\s*,", fields)
        if radius is None:
            raise ValueError(f"Missing radius for {name}")
        radii[name.lower()] = (name, float(radius[1].replace("_", "")))
    if not radii:
        raise ValueError("No worlds found in system! catalog")
    return radii


def area_percent(mask, width):
    """Area-weighted percentage of a north-up, byte-valued global grid."""
    rows = width // 2
    # Equal longitude widths cancel. Each row spans a spherical latitude band.
    return 100 * sum(
        sum(mask[row * width:(row + 1) * width])
        * (math.cos(math.pi * row / rows) - math.cos(math.pi * (row + 1) / rows))
        for row in range(rows)
    ) / (2 * width * 255)


def atlas_stats(data):
    """Return width, height, stored height range in metres and packed support %."""
    if len(data) < HEADER.size:
        raise ValueError("Truncated DEM header")
    magic, width, flags, scale = HEADER.unpack_from(data)
    if magic != b"DEM\x01" or flags not in (0, 1):
        raise ValueError("Unsupported DEM version or flags")
    if not 8 <= width <= 8192 or width & (width - 1):
        raise ValueError("Invalid DEM width")
    if not math.isfinite(scale) or scale <= 0 or math.frexp(scale)[0] != 0.5:
        raise ValueError("Invalid DEM scale")
    count = 2 * (width * width - 16) // 3
    if len(data) != HEADER.size + count * (2 + flags):
        raise ValueError("Incorrect DEM length")
    heights = array("h")
    heights.frombytes(memoryview(data)[HEADER.size:HEADER.size + width * width])
    if sys.byteorder != "little":
        heights.byteswap()
    rows = width // 2
    coverage = 100.0
    if flags:
        mask = memoryview(data)[HEADER.size + 2 * count:]
        coverage = area_percent(mask, width)
    return width, rows, min(heights) * scale, max(heights) * scale, coverage


def main():
    radii = world_radii((ROOT / "src/system.rs").read_text())
    print("| World | Grid | Equatorial spacing (km) | Stored min (m) | Stored max (m) | Packed support (%) |")
    print("|---|---:|---:|---:|---:|---:|")
    for path in sorted((ROOT / "content/terrain").glob("*.dem")):
        name, radius = radii[path.stem]
        width, rows, low, high, coverage = atlas_stats(path.read_bytes())
        spacing = 2 * math.pi * radius / width
        print(f"| {name} | {width} × {rows} | {spacing:.3f} | {low:g} | {high:g} | {coverage:.2f} |")
    print("\nSupport is the area-weighted baked mask, including interpolated and estimated data. "
          "Use the [source notes](README.md) for survey coverage. Heights include the stored coverage factor "
          "and precede local procedural detail, edits, ellipsoids and ocean levels.")


if __name__ == "__main__":
    main()
