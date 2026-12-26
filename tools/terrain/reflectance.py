"""Decode pinned, north-up orbital maps to pixel-registered global grids."""

import zipfile

import numpy as np
from PIL import Image

from grid import reduce_grid, source_path


NASA = "https://assets.science.nasa.gov/content/dam/science"
# URL, SHA-256 and (rows, columns) of the source raster.
SOURCES = {
    "moon": (
        f"{NASA}/cds/svs/a000000/a004700/a004720/lroc_color_16bit_srgb_4k.tif",
        "9731fa8af425b6c2f88f277ecca82bf8c603f3743894f64ed7b25c5bfefa22ff",
        (2048, 4096),
    ),
    "mars": (
        "https://tes.mars.asu.edu/mineral_map/global_albedo_8ppd.img",
        "47ee17fc9aca6aa9fd5d49e383c1acc366d4cb31cab4635bc823bc27a33283c7",
        (1440, 2880),
    ),
    "mercury": (
        "https://planetarymaps.usgs.gov/mosaic/Mercury_MESSENGER_MDIS_Basemap_MD3Color_Mosaic_Global_665m.tif",
        "44e60ca31fbae0b6ae5b8953b38d533891243eb9a192efb034d00b22660d3a55",
        (11520, 23040),
    ),
    "enceladus": (
        "https://zenodo.org/api/records/23669861/files/vims_sr_mosaics.zip/content",
        "452e939c9ca10fe1d8cd6c54a161318cb7a97759ec3b1a495cb02adb8189826f",
        (720, 1440),
    ),
}
MERCURY_RANGE = (265697939, 531118738)
ENCELADUS_MEMBER = "vims_sr_mosaics/data_enceladus/enc_vims_sr_1_80401.img"


def read(world, width, cache, fetch):
    """Return normalized reflectance and observed area fractions at the given width.

    All inputs run from 180° W to 180° E and supply one brightness per cell.
    """
    url, digest, shape = SOURCES[world]
    byte_range = MERCURY_RANGE if world == "mercury" else None
    path = source_path(cache, url, digest, fetch, byte_range=byte_range)
    if world == "moon":
        with Image.open(path) as image:
            if image.size != shape[::-1]:
                raise ValueError(f"Unexpected grid size in {path}")
            rgb = np.asarray(image.convert("RGB"))
        srgb = np.arange(256) / 255
        linear = np.where(srgb <= 0.04045, srgb / 12.92, ((srgb + 0.055) / 1.055)**2.4)
        lunar_luminance = sum(
            weight * linear[rgb[:, :, i]] for i, weight in enumerate((0.2126, 0.7152, 0.0722))
        )
        data, missing = lunar_luminance, -1
    elif world == "mars":
        raw = np.fromfile(path, dtype="<f4").reshape(shape).astype(np.float64)
        # The TES polar floor is an unobserved value.
        data = np.where(raw > 0.060001, ((raw - 0.06) / 0.26).clip(0, 1), -1)
        missing = -1
    elif world == "mercury":
        # The requested byte range covers the contiguous 750 nm TIFF band.
        data = np.memmap(path, dtype="u1", mode="r", shape=shape)
        values, coverage = reduce_grid(data, 0, 0, width)
        return (values / 255).clip(0, 1), coverage
    else:
        with zipfile.ZipFile(path) as archive:
            raw = np.frombuffer(archive.read(ENCELADUS_MEMBER), dtype=">f4").reshape(shape)
        data = np.where(np.isfinite(raw), raw.clip(0, 1), -1)
        missing = -1
    values, coverage = reduce_grid(data, 0, missing, width)
    return values.clip(0, 1), coverage
