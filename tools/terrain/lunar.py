"""Bake nested equatorial lunar height tiles. See content/terrain/landing.md."""

import argparse
from dataclasses import dataclass
import math
from pathlib import Path
import struct
import zlib

import numpy as np
from PIL import Image, TiffImagePlugin
from scipy import ndimage

from grid import source_path
import surveys


ROOT = Path(__file__).resolve().parents[2]
RADIUS = 1_737_400.
SIDE = 1024
HEADER = struct.Struct("<4sHH4d")
SLDEM = surveys.MIT + "SLDEM2015/TILES/FLOAT_IMG/"
ROWS, COLS = 15360, 23040
STRIPS = (
    ("00N_30N", ROWS - 512, "c701ef2694c6284e99e9e7d195d9b6a367dd38e8278024d07f8fc11b1c21f625"),
    ("30S_00S", 0, "4b6cb1a76a40f6e24072ad2461b4aa741661bd5500190db05634434e1649116f"),
)
STEREO = (
    "524ceaf622c63694dfd0e507a094fb438d497c23391cd3c5d69ebd98c15af95a",
    "0ea706a32cee59c2478c0ddee2635c0e7e5395a7f2447d3ea7058ef6eca9e958",
    "fe94cd2473075f067c40dbe32be0c305e772c6046e5b8106f5fd5c87beb2899a",
)
RAY_ERROR = "0fed894e0ec753555426f16693b30fd99b1e6ac70ed48f0424799a9cf819cbea"


@dataclass(frozen=True)
class Tile:
    """Cell registration on a sphere. Center angles are in radians."""
    height: np.ndarray
    east: float
    north: float
    step: float  # metres

    def crop(self, row, col, width):
        rows, cols = self.height.shape
        left, top = col - width // 2, row - width // 2
        if left < 0 or top < 0 or top + width > rows or left + width > cols or width % 2:
            raise ValueError("Crop must lie inside the input grid")
        return Tile(self.height[top:top + width, left:left + width],
                    self.east + (col - cols / 2) * self.step / RADIUS,
                    self.north - (row - rows / 2) * self.step / RADIUS, self.step)

    def write(self, path):
        height = np.asarray(self.height, dtype=np.float64)
        w = height.shape[0]
        if (height.shape != (w, w) or not 16 <= w <= 4096 or w & (w - 1)
                or not np.isfinite(height).all() or np.max(np.abs(height)) > 13000
                or not 0 < self.step <= 1000 or not abs(self.north) < math.pi / 2
                or not abs(self.east) <= math.pi):
            raise ValueError("Invalid tile geometry or elevation")
        scale = 2. ** math.ceil(math.log2(max(np.max(np.abs(height)) / 32767, 1 / 1024)))
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("wb") as out:
            out.write(HEADER.pack(b"TIL\x01", w, 16, scale, self.east, self.north, self.step))
            # No periodic wrap or pole on a local tile. Average the original
            # samples in each 2x2 footprint before rounding to storage units.
            weights = np.cos(self.north - (np.arange(w) + .5 - w / 2) * self.step / RADIUS)
            while True:
                out.write(np.rint(height / scale).astype("<i2").tobytes())
                if w == 16:
                    return
                horizontal = (height[:, ::2] + height[:, 1::2]) * (.5 * weights[:, None])
                weights = weights[::2] + weights[1::2]
                height = (horizontal[::2] + horizontal[1::2]) / weights[:, None]
                w //= 2


def repair(heights, missing):
    """Interpolate small interior holes, preserving every accepted sample."""
    values = np.asarray(heights, dtype=np.float64).copy()
    if values.ndim != 2 or missing.shape != values.shape or not np.isfinite(values[~missing]).all():
        raise ValueError("Invalid height or gap mask")
    if not np.any(missing):
        return values
    y, x = np.nonzero(missing)
    if (np.any((y == 0) | (y == values.shape[0] - 1) | (x == 0) | (x == values.shape[1] - 1))
            or ndimage.distance_transform_edt(missing).max() > 3):
        raise ValueError("Survey gap too large or open at edge")
    values[y, x] = np.nan
    # Grow inward from the valid perimeter, then solve the discrete
    # Laplace equation on just the repaired posts.
    for _ in range(1024):
        adjacent = np.array([values[y - 1, x], values[y + 1, x],
                             values[y, x - 1], values[y, x + 1]])
        n = np.isfinite(adjacent).sum(axis=0)
        previous = values[y, x]
        updated = np.divide(np.nansum(adjacent, axis=0), n, out=previous.copy(), where=n > 0)
        values[y, x] = updated
        if np.max(np.abs(updated - previous)) < 1.e-9:
            return values
    raise ValueError("Survey gap interpolation did not converge")


def sldem_url(zone):
    return SLDEM + f"SLDEM2015_512_{zone}_225_270_FLOAT.IMG"


def sldem(cache, fetch):
    # Just 512 rows on either side of the equator, 260.75–262.75° E.
    halves = []
    for zone, start, digest in STRIPS:
        bounds = (4 * COLS * start, 4 * COLS * (start + 512) - 1)
        path = source_path(cache, sldem_url(zone), digest, fetch, byte_range=bounds)
        data = np.memmap(path, dtype="<f4", mode="r", shape=(512, COLS))
        halves.append(data[:, 18304:19328])
    values = np.concatenate(halves).astype(np.float64) * 1000
    step = math.radians(1 / 512) * RADIUS
    # Three isolated posts differ from their neighbourhood by more than
    # a horizontal grid interval. One jumps over 300 m in a single cell.
    spikes = np.abs(values - ndimage.median_filter(values, size=3)) > step
    print(f"SLDEM2015: {spikes.sum()} isolated posts")
    return Tile(repair(values, spikes), math.radians(-98.25), 0., step)


def stereo(path):
    with Image.open(path) as image:
        tags = image.tag_v2
        step, dy, _ = tags[33550]
        i, j, _, left, top, _ = tags[33922]
        if (image.mode != "F" or not step == dy > 0 or i or j or float(tags[42113]) != -32767
                or tuple(tags[34736]) != (0., 180., 0., 0., 0., RADIUS, RADIUS, 0.)):
            raise ValueError("Unexpected Kaguya georeference")
        east = (left + image.width * .5 * step) / RADIUS - math.pi
        north = (top - image.height * .5 * step) / RADIUS
        return Tile(np.asarray(image), east, north, step)


def ray_block(data, width):
    # TIFF predictor 2 differences operate on interleaved 32-bit words.
    delta = np.frombuffer(zlib.decompress(data), "<u4").reshape(width, width, 3)
    xyz = np.cumsum(delta, axis=1, dtype="<u4").view("<f4")
    return np.linalg.norm(xyz, axis=2)


def ray_miss(path):
    """Length of the three-component stereo intersection vector, in metres."""
    # Pillow reads these TIFF tags but cannot open RGB float32 pixels.
    # Decode the pinned COG's level-zero, interleaved DEFLATE blocks only.
    with path.open("rb") as f:
        header = f.read(8)
        tags = TiffImagePlugin.ImageFileDirectory_v2(header)
        f.seek(struct.unpack("<I", header[4:])[0])
        tags.load(f)
        if (header[:4] != b"II*\0" or tags[258] != (32,) * 3 or tags[339] != (3,) * 3
                or (tags[259], tags[284], tags[317], tags[322], tags[323]) != (8, 1, 2, 512, 512)):
            raise ValueError("Unexpected stereo error encoding")
        rows, cols = tags[257], tags[256]
        nx, ny = (cols + 511) // 512, (rows + 511) // 512
        if len(tags[324]) != nx * ny or len(tags[325]) != nx * ny:
            raise ValueError("Incomplete stereo error tiles")
        result = np.empty((ny * 512, nx * 512))
        for k, (offset, size) in enumerate(zip(tags[324], tags[325])):
            f.seek(offset)
            y, x = divmod(k, nx)
            result[y*512:(y+1)*512, x*512:(x+1)*512] = ray_block(f.read(size), 512)
    return result[:rows, :cols]


def camera(cache, fetch, index):
    url = tuple(surveys.landing_strips())[index][-1]
    grid = stereo(source_path(cache, url, STEREO[index], fetch))
    if index:
        return grid
    error = ray_miss(source_path(cache, url.replace("-DEM.", "-IntersectionErr."), RAY_ERROR, fetch))
    if error.shape != grid.height.shape:
        raise ValueError("Kaguya error and height grids differ")
    # Offset the window 9 posts east of the approach to keep a gap in
    # the west edge of the stereo pair outside the crop.
    window = (972, 720, SIDE)
    crop = grid.crop(*window)
    error = Tile(error, grid.east, grid.north, grid.step).crop(*window).height
    invalid = (crop.height == -32767) | ~np.isfinite(error) | (error > 5)
    print(f"TC 05791: {invalid.sum()} unsupported posts, median ray miss {np.median(error[~invalid]):.3f} m")
    return Tile(repair(crop.height, invalid), crop.east, crop.north, crop.step)


def compare(base, other):
    """Compare overlapping posts without allowing nulls into bilinear interpolation."""
    rows, cols = base.height.shape
    y = (np.arange(rows) + .5 - rows / 2) * base.step + (other.north - base.north) * RADIUS
    x = (np.arange(cols) + .5 - cols / 2) * base.step + (base.east - other.east) * RADIUS
    coords = np.meshgrid(y / other.step + (other.height.shape[0] - 1) / 2,
                         x / other.step + (other.height.shape[1] - 1) / 2, indexing="ij")
    other_values = np.where(other.height == -32767, np.nan, other.height)
    samples = ndimage.map_coordinates(other_values, coords, order=1, cval=np.nan)
    delta = (base.height - samples)[np.isfinite(samples)]
    return len(delta), *np.percentile(np.abs(delta), (50, 95))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=ROOT / "target/terrain-local")
    parser.add_argument("--out", type=Path, default=ROOT / "target/terrain-local/tiles")
    parser.add_argument("--fetch", action="store_true")
    parser.add_argument("--compare", action="store_true", help="check two other Kaguya stereo pairs")
    args = parser.parse_args()
    wide = sldem(args.cache, args.fetch)
    fine = camera(args.cache, args.fetch, 0)
    if args.compare:
        for name, other in [("SLDEM", wide), ("04947", camera(args.cache, args.fetch, 1)),
                            ("02781", camera(args.cache, args.fetch, 2))]:
            n, p50, p95 = compare(fine, other)
            print(f"{name}: {n} posts, absolute differences p50 {p50:.2f} m, p95 {p95:.2f} m")
            if n < .80 * SIDE**2 or p50 > 3. or p95 > 10.:
                raise ValueError(f"Check registration against {name}")
    wide.write(args.out / "lunar-region.tile")
    fine.write(args.out / "lunar-descent.tile")


if __name__ == "__main__":
    main()
