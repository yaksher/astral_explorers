"""Bake the resolved terrain materials. See content/terrain/reflectance.md."""

import argparse
from pathlib import Path
import struct
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image

import atlas
import facets
import new_horizons
from grid import reduce_grid, source_path, taper
from outer import PHOTOS, USGS, mosaic_pixels
import reflectance


ROOT = Path(__file__).resolve().parents[2]
TERRAIN = ROOT / "content/terrain"
WIDTH = {"earth": 2048, "moon": 2048, "mars": 2048, "mercury": 1024,
         "enceladus": 1024, "iapetus": 1024, "ceres": 1024, "vesta": 1024,
         "io": 1024, "europa": 1024, "ganymede": 1024, "callisto": 1024,
         "phobos": 1024, "deimos": 1024, "pluto": 1024, "charon": 1024,
         "titan": 1024, "venus": 1024, "miranda": 512, "titania": 512, "triton": 1024}
TITAN = ("https://www.sciencebase.gov/catalog/file/get/68a5107ad4be02198e361c35?name="
         "Titan_Controlled_GlobalEqui_V6NoArcEdgesClouds_702M_WeightedAverage_ComboIncV2Ema60_Sharpen31x31.png",
         "5b17af4c230f5f2434497d77621dbe6503458ac15d54557a946c1e1ca9562cb2")
VENUS = (USGS + "Venus_Magellan_FresnelReflectivity_Global_4641m.tif",
         "eb0973cd313bafa5c7c352d62ffe49ca9162ff212f44104c0f34058dfa517318")
COLOR_MOSAICS = {
    "io": (USGS + "Io_GalileoSSI-Voyager_Global_Mosaic_ClrMerge_1km.tif",
           "135f88cb645bfdb4e045b380971ab2ba14e230590c96c9c86cfe7310fda881ac"),
    "ganymede": (USGS + "Ganymede_Voyager_GalileoSSI_Global_ClrMosaic_1435m.tif",
                 "da47087e75bc530456d8206d5100ad3c687706353700b0cb44a8400957005a33"),
    "triton": (PHOTOS["triton"].url, PHOTOS["triton"].sha256),
}
HEADER = struct.Struct("<4sHH")
CERES = ("https://sbnarchive.psi.edu/pds4/dawn/dwarf_planet-ceres.dawn.shape-models-maps_v2.0/"
         "data/global/ceres_albedo_g.tif", "83e0461249dc19088d3bb7b935f48299c74065989ecd0ca0321fa27b2abcba3e")
VESTA = ("https://sbnarchive.psi.edu/pds3/dawn/fc/DWNVFC2_2/BROWSE/HAMO_COLOR/"
         "VE_HAMO_00N_330E_CYL_FILT2.JPG", "b1d6376caaf5ea9ddcdecde2eeb5be5c0e6f89f5d223022c6dab7fd7a8e71c02")


def fill_poles(values, area):
    """Fill missing polar rows with the nearest observed latitude mean."""
    if np.all(area == 1):
        return values
    rows = np.arange(len(values))
    weight = area.sum(axis=1)
    valid = weight > 0
    if not valid.any():
        raise ValueError("No valid samples")
    means = (values * area).sum(axis=1)[valid] / weight[valid]
    zonal = np.interp(rows, rows[valid], means)[:, None]
    return zonal + (values - zonal) * taper(area)


def earth_land(path, width):
    """Use the same GEBCO grid as the renderer for the orbital coastline."""
    data = path.read_bytes()
    magic, w, flags, _ = atlas.HEADER.unpack_from(data)
    if (magic, w, flags) != (b"DEM\x01", width, 0):
        raise ValueError("Expected a matching, global Earth DEM")
    bed = np.frombuffer(data, dtype="<i2", count=w * w // 2, offset=atlas.HEADER.size)
    return (bed.reshape(w // 2, w) >= 0).astype(np.float64)


def reduce_color(rgb, center, width):
    """Orient a merged USGS mosaic and premultiply RGB by common support."""
    # One zero band is a real color. Only the all-black border is missing.
    missing = ~np.any(rgb, axis=2)
    bands = []
    for channel in range(3):
        data = rgb[:, :, channel].astype(np.int16)
        data[missing] = -1
        values, area = reduce_grid(data, center, -1, width)
        bands.append((values / 255).clip(0, 1))
    support = taper(area)
    return np.dstack([band * support for band in bands] + [support])


def reduce_fresnel(data, width):
    """Read the padded Magellan grid as a relative radar brightness proxy."""
    # The tie point is 4097 samples west and 2049 samples north of (0, 0).
    if data.shape[1] != 2 * data.shape[0] - 1 or np.any(data[0]) or np.any(data[:, 0]):
        raise ValueError("Expected the null north and west margin")
    dn, area = reduce_grid(data[1:, 1:], 0, 0, width)
    # GREDR DN = 200 * Fresnel power coefficient + 1. Average power
    # before applying a display stretch from 0.055 to about 0.29.
    tone = np.log2(np.maximum(dn - 1, 11) / 11) / 2.4
    return tone.clip(0, 1), area


def bake(world, cache, fetch):
    width = WIDTH[world]
    if world in facets.SOURCES:
        return facets.read(world, width, cache, fetch)
    if world in new_horizons.SOURCES:
        return new_horizons.read(world, width, cache, fetch)
    if world in COLOR_MOSAICS:
        path = source_path(cache, *COLOR_MOSAICS[world], fetch)
        return reduce_color(mosaic_pixels(path, color=True), PHOTOS[world].center_east, width)
    if world == "venus":
        values, area = reduce_fresnel(mosaic_pixels(source_path(cache, *VENUS, fetch)), width)
    elif world == "titan":
        data = mosaic_pixels(source_path(cache, *TITAN, fetch))
        # The preview has a single southern gap (0). Preserve clipped dark
        # terrain (1), including the interior of Ontario Lacus.
        values, area = reduce_grid(data, 180, 0, width, pixels_per_degree=64.020268146515647)
        values = (values / 255).clip(0, 1)
    elif world in ("iapetus", "europa", "callisto", "miranda", "titania"):
        spec = PHOTOS[world]
        path = source_path(cache, spec.url, spec.sha256, fetch)
        values, area = reduce_grid(mosaic_pixels(path), spec.center_east, 0, width)
        values = (values / 255).clip(0, 1)
    elif world == "ceres":
        with Image.open(source_path(cache, *CERES, fetch)) as image:
            values, area = reduce_grid(np.asarray(image), 180, -1, width)
        # Preserve the bright faculae above unit relative brightness.
        values = (values / 1.5).clip(0, 1)
    elif world == "vesta":
        with Image.open(source_path(cache, *VESTA, fetch)) as image:
            data = np.array(image)
        # Exclude clipped pixels, the border and heavily shadowed polar strips.
        lat = 90 - np.arange(len(data)) * (180 / len(data))
        data[(lat > 60) | (lat < -80)] = 0
        data[:, 0] = 0
        data[(data <= 8) | (data >= 250)] = 0
        nodes = np.pad(data, ((0, 1), (0, 0)))
        values, area = reduce_grid(nodes, 330, 0, width, nodes=True)
        values = (values / 255).clip(0, 1)
    else:
        values, area = reflectance.read(world, width, cache, fetch)
    if world == "earth":
        # Filter land color times coverage. Ocean pixels cannot stain
        # the coast and each level also carries its fractional land area.
        mask = earth_land(TERRAIN / "earth.dem", width)
        return np.dstack((values * mask[:, :, None], mask))
    if world in ("venus", "miranda", "titania"):
        support = taper(area)
        return np.dstack((values * support, support))
    return fill_poles(values, area)


def write(path, values):
    """R8, RG8 or RGBA8, one north-up 2:1 pyramid per material."""
    values = np.asarray(values, dtype=np.float64)
    if values.ndim == 2:
        values = values[:, :, None]
    if values.ndim != 3:
        raise ValueError("Expected scalar, RG or RGBA data")
    rows, width, channels = values.shape
    if (rows * 2 != width or channels not in (1, 2, 4) or width & (width - 1)
            or not atlas.MIN_WIDTH <= width <= 8192):
        raise ValueError("Expected a 2:1, power-of-two R8, RG8 or RGBA8 globe")
    if not np.all((values >= 0) & (values <= 1)):
        raise ValueError("Material outside [0, 1]")
    path.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=path.parent) as tmp:
        dest = Path(tmp) / path.name
        with dest.open("wb") as out:
            out.write(HEADER.pack(b"ALB\x01", width, channels))
            chains = [atlas.mips(values[:, :, c]) for c in range(channels)]
            for level in zip(*chains):
                # Remove integration roundoff at half-integer ties so an
                # exactly flat tone cannot acquire a one-count gradient.
                codes = np.round(np.dstack(level) * 255, 8)
                out.write(np.rint(codes).clip(0, 255).astype("u1").tobytes())
        dest.replace(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=ROOT / "target/terrain-albedo")
    parser.add_argument("--out", type=Path, default=ROOT / "target/terrain-materials")
    parser.add_argument("--world", choices=WIDTH, action="append")
    parser.add_argument("--fetch", action="store_true", help="download missing pinned sources")
    args = parser.parse_args()
    for world in args.world or WIDTH:
        path = args.out / (world + ".alb")
        write(path, bake(world, args.cache, args.fetch))
        print(f"{path} {path.stat().st_size:,} bytes")


if __name__ == "__main__":
    main()
