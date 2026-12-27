"""Bake the ten outer moon atlases. See content/terrain/outer.md."""

import argparse
from dataclasses import dataclass
import hashlib
from pathlib import Path
import re
from zipfile import ZipFile
import zlib

import numpy as np
from PIL import Image

from atlas import write_atlas
from grid import blend, reduce_grid, source_path
from relief import photo_relief
from schenk import survey


ROOT = Path(__file__).resolve().parents[2]
USGS = "https://planetarymaps.usgs.gov/mosaic/"
JPL = "https://space.jpl.nasa.gov/tmaps/pix/"
STEREO = ("https://astrogeo-ard.s3-us-west-2.amazonaws.com/"
          "jupiter/europa/galileo_voyager/usgs_controlled_dtms/")
IO_DB = "https://rgcps.asu.edu/gisdata/PDART_Io_DB_GIS_data_1.0_v2a.zip"
IO_RANGE = (159892540, 272073816)  # Local ZIP record of DEM_White-Schenk/IoDEM.cub
IO_HASH = "9a2710fdba202fd5389ad7aae8a96bfb282f3260a2a2b880554eb1b65557a7ba"
TITAN = "https://data.astro.cornell.edu/titan_topo_corlies/titan_topo_corlies.zip"
TITAN_HASH = "b398841e75c879240d4aaeabf3156478fcc2ef1342d449b36975644380ad2659"
TITAN_MISSING = np.uint32(0xFF7FFFFC).view(np.float32)
ENCELADUS = ("https://asc-astropedia.s3.us-west-2.amazonaws.com/Enceladus/Cassini/"
             "Enceladus_Cassini_DEM_global_200m_schenk2024.tif")
ENCELADUS_HASH = "7c08c46238cde6528c9143f0c667d42cd3bc6ac60c572595a7e6cad2d6775f91"
ISIS_NULL = np.uint32(0xFF7FFFFB).view(np.float32)


@dataclass(frozen=True)
class Mosaic:
    url: str
    sha256: str
    center_east: int
    width: int
    amplitude_m: int


PHOTOS = {
    "io": Mosaic(
        USGS + "Io_GalileoSSI-Voyager_Global_Mosaic_1km.tif",
        "cf65a0323aac9c4c9eb582aa7b7ce0d36be8e445316fa6dba49ab5647b63584c",
        0, 1024, 1250,
    ),
    "europa": Mosaic(
        USGS + "Europa_Voyager_GalileoSSI_global_mosaic_500m.tif",
        "a323f0c9ccb47d5af9902ea8297fe81f9a9708795645b80801f103c3f7c9a624",
        180, 1024, 450,
    ),
    "ganymede": Mosaic(
        USGS + "Ganymede_Voyager_GalileoSSI_global_mosaic_1km.tif",
        "c2c8d9506b8cf8f7a0a90d823d9052e91c8d9885cf7267fdce8de8216f4df888",
        180, 1024, 1000,
    ),
    "callisto": Mosaic(
        USGS + "Callisto_Voyager_GalileoSSI_global_mosaic_1km.tif",
        "e1f0bd2e0e05de605d067d6b5f5ededddaf31ca6c064562a1ca770f15a7dbaa3",
        180, 1024, 1100,
    ),
    "iapetus": Mosaic(
        USGS + "Iapetus_Cassini_Voyager_mosaic_global_783m.tif",
        "eb8acdbed3af495102b6ec6d3efce1f03dc6bc39bb43323c23231ce590494d6e",
        0, 1024, 2400,
    ),
    "miranda": Mosaic(
        JPL + "ura5vuu2.tif",
        "3b0e3fdd7233511be7bb55537ce00641223a9f611ecd5b364bbac87de03ffb03",
        0, 512, 1500,
    ),
    "titania": Mosaic(
        JPL + "ura3vuu2.tif",
        "7a99a4a12ecbf765ed3dc55d07fe62b795236d2a01bbd1171b4143cc9f8f922a",
        0, 512, 1300,
    ),
    "triton": Mosaic(
        USGS + "Triton_Voyager2_ClrMosaic_GlobalFill_600m.tif",
        "f20ed332e85df469725629b81d3a73ad026897fe561ec59d6245d249a09507db",
        0, 1024, 850,
    ),
}

EUROPA = {
    "Agenor": "335c16fcb53c5e278f5660f3df5f42f58cd65d0ce78722c9a055ee2e7a053d62",
    "Cilix_Crater": "c85ea869ab415150f5280de15107d19279e6236376b38dd3a471af27cdad11d8",
    "Pwyll_Crater": "20ca7a54d9906a4edaec8f12963b55b678b4711041be61ddca450771849b537c",
    "Rhadamanthys": "846064aa32ac0323caf6245fed1f91e981f41aaa5330bb4b7d8991ca368c4251",
    "Yelland_Ridges": "608ed235e9c62abff00fec2da68d4b6c74ddb3e0dfcac039d4a9d0bb74ce8f37",
}

FIGSHARE = "https://ndownloader.figshare.com/files/"
CRATERS = FIGSHARE + "44494754"
CRATERS_HASH = "838ece96afef530fb7c526eb7f45004a6f628bdf5a1d7ebf335069de69fee346"
# The other DEMs in this version have registration or shading problems.
CRATER_CUBES = {
    "ganymede": (
        "Eshmun/eshmun_DEM", "Achelous/achelous_DEM", "Anzu/anzu-DEM",
        "Buto/buto-DEM", "Isis/isis_DEM", "Lugalmeslam/lugalmeslam_DEM",
        "Melkart/melkart-DEM", "Neith/neith-DEM", "Osiris/osiris-DEM",
        "Serapis/serapis-DEM",
    ),
    "callisto": ("Doh/doh-DEM", "Tindr&Har/har_DEM"),
}

# Schenk stereo products in Parekh's Figshare deposit. Use the full Conamara
# footprint instead of repeatedly blending its overlapping finer subsets.
ORTHOGRAPHIC = {
    "europa": {
        "59001580": "50cdcaa2fdb17f0c40eb90fa4000480370d0a61a587537f80b67a53bcbda7616",
        "59001646": "813205ff785df2b9177faeb6d8c2366776c4c3269c4666d9c89d2ca167d9815f",
    },
    "ganymede": {
        "59001538": "28b47dbbf809f7c8328e57c485fb5411e6bdb51f399105be3922523da85b840f",
        "59001565": "3320be38e177272a414c6b599aeedcd4e98d00155a6dfec8d35ce89dd83e21d8",
    },
}


def mosaic_pixels(path, *, color=False):
    # The largest checksum-verified mosaic is the USGS controlled Titan PNG.
    limit = Image.MAX_IMAGE_PIXELS
    try:
        Image.MAX_IMAGE_PIXELS = 23048 * 11524
        with Image.open(path) as image:
            if color and image.mode != "RGB":
                raise ValueError(f"Expected three color bands in {path}")
            return np.asarray(image.convert("L") if not color and image.mode == "RGB" else image)
    finally:
        Image.MAX_IMAGE_PIXELS = limit


def mosaic(path, spec):
    data = mosaic_pixels(path)
    # The map labels sometimes name *west* longitudes, e.g. 360 W on
    # the left to 0 W on the right. Columns still run toward the east.
    values, area = reduce_grid(data, spec.center_east, 0, spec.width)
    return photo_relief((values / 255).clip(0, 1), area, spec.amplitude_m)


def io_dem(path, width):
    # ASU archive v2a, one raw DEFLATE stream between the local header
    # (30 + 55 + 32 bytes) and 16-byte ZIP descriptor. SHA covers both.
    record = path.read_bytes()
    cube = zlib.decompress(record[117:-16], -15)
    # ISIS2 ^QUBE points to 1-based record 68. Values are big-endian km.
    data = np.frombuffer(cube, ">f4", count=11499 * 5751, offset=67 * 512)
    data = data.reshape(5751, 11499)
    km, area = reduce_grid(data, 180, ISIS_NULL, width)
    return km * 1000, area


def titan_nodes(path, *, interpolated):
    with ZipFile(path) as source:
        cube = source.read("topo_4PPD_interp.cub" if interpolated else "topo_4PPD.cub")
    # ISIS3 StartByte 65537, six 480x360 tiles, binary32 metres.
    tiles = np.frombuffer(cube, "<f4", count=1440 * 720, offset=65536)
    data = tiles.reshape(2, 3, 360, 480).transpose(0, 2, 1, 3).reshape(720, 1440)
    # UpperLeftCorner / PixelResolution = (-719.5, 359.5). Nodes run
    # from 179.75 W to 180 E, 89.75 N to 90 S. Complete the north pole.
    nodes = np.roll(data, 1, axis=1)
    # The unfilled companion uses a different sentinel from Io. The north
    # pole added to the full model has no independent measurement.
    north = nodes[0].mean() if interpolated else TITAN_MISSING
    nodes = np.vstack([np.full(1440, north), nodes])
    valid = np.abs(nodes) < 3000
    if not np.all(valid if interpolated else valid | (nodes == TITAN_MISSING)):
        raise ValueError("Unexpected Titan elevation or missing value")
    return nodes


def titan_dem(path, width):
    return reduce_grid(titan_nodes(path, interpolated=True), 0, TITAN_MISSING, width, nodes=True)


def enceladus_dem(path, width):
    with Image.open(path) as source:
        data = np.asarray(source)
    # Null padding on the top and left of the published 8049 x 4025 TIFF.
    km, area = reduce_grid(data[1:, 1:], 180, ISIS_NULL, width)
    if not np.all(area == 1):
        raise ValueError("Expected global Enceladus DEM inside the padding")
    return km * 1000, area


def overlap(edges):
    """Matrix of source-pixel fractions in each intersected atlas cell."""
    start, end = int(np.floor(edges[0])), int(np.ceil(edges[-1]))
    cells = np.arange(start, end)[:, None]
    return slice(start, end), np.diff((edges - cells).clip(0, 1), axis=1)


def insert_local(region, coverage, total, weight):
    """Use a local model's relief but retain the mosaic's mean datum."""
    offset = (np.sum(region * weight) - total.sum()) / weight.sum()
    photo = coverage * (1 - weight)
    support = photo + weight
    np.divide(total + offset * weight + region * photo, support, out=region, where=support > 0)
    coverage[:] = support


def patch_europa(path, heights, coverage):
    """Insert a local relative-height DTM with its mean tied to the mosaic."""
    with Image.open(path) as image:
        data = np.asarray(image)
        dx, dy, _ = image.tag_v2[33550]
        _, _, _, x0, y0, _ = image.tag_v2[33922]
        _, center, _, _, _, radius, _, _ = image.tag_v2[34736]
    # North-up equirectangular, equatorial standard parallel. These five
    # footprints lie east of zero and do not cross the 180-degree meridian.
    width = heights.shape[1]
    scale = width / (2 * np.pi * radius)
    x = width * (180 + center) / 360 + (x0 + dx * np.arange(data.shape[1] + 1)) * scale
    y = width / 4 - (y0 - dy * np.arange(data.shape[0] + 1)) * scale
    cols, wx = overlap(x)
    rows, wy = overlap(y)
    valid = data != ISIS_NULL
    weight = (wy @ valid @ wx.T).clip(0, 1)
    total = wy @ np.where(valid, data, 0) @ wx.T
    insert_local(heights[rows, cols], coverage[rows, cols], total, weight)


def patch_orthographic(path, heights, coverage):
    """Project the small, densely sampled Schenk footprints into the globe."""
    with Image.open(path) as image:
        km = np.asarray(image)
        dx, dy, _ = image.tag_v2[33550]
        _, _, _, x0, y0, _ = image.tag_v2[33922]
        lat0, lon0, _, _, _, radius, _, _ = image.tag_v2[34736]
    patch_projected(km, heights, coverage, x0, y0, dx, dy, radius, lat0, lon0)


def patch_crater(cube, heights, coverage):
    """Read only the pinned White & Schenk single-band ISIS2 and ISIS3 cubes."""
    # Each required field here has a single-token value in the first 10 KiB.
    header = cube[:10240].decode("ascii")
    label = dict(re.findall(r"(?m)^[ \t]*(\^?\w+)[ \t]*=[ \t]*(\S+)", header))
    if "CORE_ITEMS" in label:
        cols, rows, _ = map(int, label["CORE_ITEMS"].strip("()").split(","))
        start = (int(label["^QUBE"]) - 1) * int(label["RECORD_BYTES"])
        km = np.frombuffer(cube, ">f4", rows * cols, start).reshape(rows, cols)
        # ISIS2 projection offsets refer to centers of zero-based samples.
        pixel = float(label["MAP_SCALE"])
        x0 = (float(label["SAMPLE_PROJECTION_OFFSET"]) - 0.5) * pixel
        y0 = (0.5 - float(label["LINE_PROJECTION_OFFSET"])) * pixel
        radius = float(label["A_AXIS_RADIUS"])
        lon0 = -float(label["CENTER_LONGITUDE"])  # positive west
        lat0 = (None if label["MAP_PROJECTION_TYPE"] == "SINUSOIDAL"
                else float(label["CENTER_LATITUDE"]))
        rotation = 0
    else:
        cols, rows = int(label["Samples"]), int(label["Lines"])
        w, h = int(label["TileSamples"]), int(label["TileLines"])
        nx, ny = (cols + w - 1) // w, (rows + h - 1) // h
        # StartByte 65537 in the Core object. Discard padding in edge tiles.
        tiles = np.frombuffer(cube, "<f4", nx * ny * w * h, 65536)
        km = tiles.reshape(ny, nx, h, w).transpose(0, 2, 1, 3)
        km = km.reshape(ny * h, nx * w)[:rows, :cols]
        pixel = float(label["PixelResolution"])
        x0 = float(label["UpperLeftCornerX"])
        y0 = float(label["UpperLeftCornerY"])
        radius = float(label["EquatorialRadius"])
        lon0 = float(label["CenterLongitude"])
        if label["LongitudeDirection"] == "PositiveWest":
            lon0 = -lon0
        lat0 = float(label["CenterLatitude"])
        rotation = float(label.get("Rotation", 0))
    patch_projected(km, heights, coverage, x0, y0, pixel, pixel, radius, lat0, lon0, rotation)


def patch_projected(km, heights, coverage, x0, y0, dx, dy, radius, lat0, lon0, rotation=0):
    """Bin valid posts by center, correcting for latitude and foreshortening."""
    width = heights.shape[1]
    step = 2 * np.pi / width
    weights = np.zeros(heights.size)
    total = np.zeros(heights.size)
    # Work in strips to bound memory for the 10,581-line Doh swath.
    for start in range(0, len(km), 256):
        i, j = np.nonzero(km[start:start + 256] != ISIS_NULL)
        if not len(i):
            continue
        i += start
        x = (x0 + dx * (j + 0.5)) / radius
        y = (y0 - dy * (i + 0.5)) / radius
        if rotation:  # Undo the Osiris map-plane rotation.
            s, c = np.sin(np.radians(rotation)), np.cos(np.radians(rotation))
            x, y = x * c - y * s, x * s + y * c
        if lat0 is None:  # Serapis uses an equal-area sinusoidal projection.
            lat = y
            lon = np.radians(lon0) + x / np.cos(lat)
            z = 1
        else:  # Invert the orthographic projection on a unit sphere.
            z = np.sqrt(1 - x**2 - y**2)
            s, c = np.sin(np.radians(lat0)), np.cos(np.radians(lat0))
            lat = np.arcsin(y * c + z * s)
            lon = np.radians(lon0) + np.arctan2(x, z * c - y * s)
        row = np.floor((np.pi / 2 - lat) / step).astype(int)
        col = np.floor(((lon + np.pi) % (2 * np.pi)) / step).astype(int)
        index = row * width + col
        area = dx * dy / (radius**2 * z * step**2 * np.cos(lat))
        weights += np.bincount(index, area, heights.size)
        total += np.bincount(index, area * km[i, j] * 1000, heights.size)
    # Center binning can overfill a cell slightly. Preserve its mean.
    cells = np.flatnonzero(weights)
    region, support = heights.flat[cells], coverage.flat[cells]
    weight = weights[cells]
    total = total[cells] / np.maximum(1, weight)
    weight = weight.clip(0, 1)
    if lat0 is None:
        # The polar ends of the Serapis swath extend beyond its western
        # bound and show multi-km undulations. Fade into the photo estimate.
        latitude = 90 - (cells // width + 0.5) * (360 / width)
        fade = ((50 - np.abs(latitude)) / 5).clip(0, 1)
        weight *= fade
        total *= fade
    insert_local(region, support, total, weight)
    heights.flat[cells], coverage.flat[cells] = region, support


STEREO_RADIUS = {"iapetus": 10, "ganymede": 6}


def stereo_patch(known, radius):
    # Leave the measurement mask untouched. Both surveys are confined
    # to mid-latitudes, away from the antimeridian and poles.
    patch = known.copy()
    for _ in range(radius):
        patch |= (np.roll(patch, 1, 0) | np.roll(patch, -1, 0)
                  | np.roll(patch, 1, 1) | np.roll(patch, -1, 1))
    return patch


def stereo_fill(stereo, known, background, radius):
    """Relax gaps toward the stereo constraints and a distant photo boundary."""
    patch = stereo_patch(known, radius)
    y, x = np.where(patch & ~known)
    if (np.any((y == 0) | (y == len(patch) - 1))
            or np.any((x == 0) | (x == patch.shape[1] - 1))):
        raise ValueError("Stereo patch reaches the map boundary")
    z = np.where(known, stereo, background).astype(float)
    # Jacobi relaxation. Weight the shorter east-west interval by its
    # inverse squared length. Each update reads only the previous pass.
    east = 1 / np.sin(np.pi * (y + .5) / len(z)) ** 2
    for _ in range(60):
        across = z[y, x - 1] + z[y, x + 1]
        z[y, x] = (z[y - 1, x] + z[y + 1, x] + east * across) / (2 + 2 * east)
    return z, patch


def iapetus_background(photo):
    def smooth(a, b, x):
        t = ((x - a) / (b - a)).clip(0, 1)
        return t * t * (3 - 2 * t)

    # Approximate the unsurveyed western ridge with a 70 km wide arc
    # centered on 130° W. This is part of the fallback, never an offset
    # added on top of the stereo measurements.
    rows, cols = photo.shape
    lat = np.pi * (.5 - (np.arange(rows)[:, None] + .5) / rows)
    lon = np.pi * ((np.arange(cols) + .5) * 2 / cols - 1)
    along = np.cos(lat) * np.cos(lon + np.deg2rad(130))
    arc = smooth(.5, np.cos(np.deg2rad(40)), along)
    crest = 1 - smooth(0, 35000 / 734300, abs(np.sin(lat)))
    return photo + 13000 * arc * crest


def iapetus_dem(photo, area):
    background = iapetus_background(photo)
    with np.load(ROOT / "content/terrain/iapetus-stereo.npz") as data:
        h, mask = stereo_fill(data["heights_m"], data["support"] > 0, background,
                              STEREO_RADIUS["iapetus"])
    return h, np.where(mask, 1., area)


def regional_weights(world, cache, fetch):
    """Track the share of the local models independently of the photo mask."""
    width = PHOTOS[world].width
    zero = np.zeros((width // 2, width))
    return regional_patches(world, zero.copy(), zero, cache, fetch)[1]


def ganymede_dem(photo, photo_area, cache, fetch):
    # The local models have relative heights. Anchor them to the same
    # datum as before, even where JunoCam also saw the ground.
    h, area = regional_patches("ganymede", photo.copy(), photo_area.copy(), cache, fetch)
    local = regional_weights("ganymede", cache, fetch)
    with np.load(ROOT / "content/terrain/ganymede-stereo.npz") as data:
        stereo, mask = stereo_fill(data["heights_m"], data["support"] > 0, photo,
                                   STEREO_RADIUS["ganymede"])
    # The weighted old height consists of the local model contribution
    # and (1-local)*photo*photo_area. Replace only that second term,
    # including any unsupported part now spanned by the stereo patch.
    delta = stereo[mask] - photo[mask] * photo_area[mask]
    h[mask] = h[mask] * area[mask] + (1 - local[mask]) * delta
    area[mask] = 1.
    return h, area


def bake(world, cache, fetch):
    if world == "titan":
        return titan_dem(source_path(cache, TITAN, TITAN_HASH, fetch), 1024)
    if world == "enceladus":
        return enceladus_dem(source_path(cache, ENCELADUS, ENCELADUS_HASH, fetch), 1024)
    spec = PHOTOS[world]
    heights, area = mosaic(source_path(cache, spec.url, spec.sha256, fetch), spec)
    if world == "iapetus":
        return iapetus_dem(heights, area)
    if world == "ganymede":
        return ganymede_dem(heights, area, cache, fetch)
    if world in ("miranda", "titania", "triton"):
        return blend(*survey(world, cache, fetch, spec.width), heights, area)
    if world == "io":
        path = source_path(cache, IO_DB, IO_HASH, fetch, byte_range=IO_RANGE)
        return blend(*io_dem(path, spec.width), heights, area)
    return regional_patches(world, heights, area, cache, fetch)


def regional_patches(world, heights, area, cache, fetch):
    """Apply local models in order, accumulating their blend coverage."""
    if world == "europa":
        for region, sha in EUROPA.items():
            url = f"{STEREO}{region}/{region}.tif"
            patch_europa(source_path(cache, url, sha, fetch), heights, area)
    if world in CRATER_CUBES:
        with ZipFile(source_path(cache, CRATERS, CRATERS_HASH, fetch)) as archive:
            for name in CRATER_CUBES[world]:
                patch_crater(archive.read(f"ds01/{name}.cub"), heights, area)
    for number, sha in ORTHOGRAPHIC.get(world, {}).items():
        patch_orthographic(source_path(cache, FIGSHARE + number, sha, fetch), heights, area)
    return heights, area


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=ROOT / "target/terrain-outer")
    parser.add_argument("--out", type=Path, default=ROOT / "content/terrain")
    parser.add_argument("--fetch", action="store_true", help="download missing products")
    args = parser.parse_args()
    for world in ("titan", "enceladus", *PHOTOS):
        heights, area = bake(world, args.cache, args.fetch)
        output = args.out / f"{world}.dem"
        write_atlas(output, heights, area)
        print(f"{output}  {hashlib.sha256(output.read_bytes()).hexdigest()}")


if __name__ == "__main__":
    main()
