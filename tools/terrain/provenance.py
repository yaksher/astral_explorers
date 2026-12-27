"""Trace the sources of each packed terrain cell, including all coarser levels."""

import argparse
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

import stats


ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "content/terrain"
ARCHIVE = DATA / "provenance.zip"

# Stored planes followed by the remainder of mapped support. The difference
# between 255 and support always belongs to procedural gap fill. A global
# model can have unreported interpolation or gaps filled by its publishers.
SOURCES = {
    "io": ("Stereo model", "Photo estimate"),
    "europa": ("Local terrain models", "Photo estimate"),
    "ganymede": ("Local terrain models", "JunoCam stereo", "Interpolation", "Photo estimate"),
    "callisto": ("Local terrain models", "Photo estimate"),
    "titan": ("Radar retained", "Radar adjusted", "Radar interpolation"),
    "iapetus": ("Cassini stereo", "Interpolation", "Photo and ridge estimate"),
    "miranda": ("Digitized heights", "Photo estimate"),
    "titania": ("Digitized heights", "Photo estimate"),
    "triton": ("Digitized heights", "Photo estimate"),
    "pluto": ("New Horizons model", "Photo estimate"),
    "charon": ("New Horizons model", "Photo estimate"),
}


def read_weights(name, dem, archive=ARCHIVE):
    """Read a supplemental grid without the offline import dependencies."""
    if name not in SOURCES:
        return b""
    magic, width, flags, _ = stats.HEADER.unpack_from(dem)
    count = 2 * (width * width - 16) // 3
    if (magic != b"DEM\x01" or flags not in (0, 1)
            or len(dem) != stats.HEADER.size + (2 + flags) * count):
        raise ValueError(f"Bad terrain grid for {name}")
    with ZipFile(archive) as src:
        info = src.getinfo(name + ".weights")
        if (info.file_size != count * (len(SOURCES[name]) - 1)
                or info.comment != sha256(dem).hexdigest().encode("ascii")):
            raise ValueError(f"Rebuild provenance for {name} after changing the terrain grid")
        return src.read(info)


def source_planes(name, outer_cache, shape_cache, fetch):
    """Repeat the grid import on source footprints instead of elevations."""
    import numpy as np

    from grid import reduce_grid, source_path, taper
    import outer
    import shapes

    if name in ("pluto", "charon"):
        spec = shapes.GRIDS[name]
        path = source_path(shape_cache, spec.url, spec.sha256, fetch)
        return [taper(shapes.read_grid(path, spec)[1])]
    if name == "titan":
        path = source_path(outer_cache, outer.TITAN, outer.TITAN_HASH, fetch)
        raw = outer.titan_nodes(path, interpolated=False)
        same = raw == outer.titan_nodes(path, interpolated=True)
        return [reduce_grid(raw, 0, outer.TITAN_MISSING, 1024, nodes=True, mask=mask)[1]
                for mask in (same, ~same)]
    if name == "iapetus":
        with np.load(DATA / "iapetus-stereo.npz") as src:
            stereo = src["support"] > 0
        return [stereo, outer.stereo_patch(stereo, outer.STEREO_RADIUS[name]) & ~stereo]
    width = outer.PHOTOS[name].width
    if name == "io":
        path = source_path(outer_cache, outer.IO_DB, outer.IO_HASH, fetch,
                           byte_range=outer.IO_RANGE)
        return [taper(outer.io_dem(path, width)[1])]
    if name in ("miranda", "titania", "triton"):
        return [taper(outer.survey(name, outer_cache, fetch, width)[1])]
    # Start with zero photo support. Every overlapping local patch
    # contributes its weight and attenuates the previous area by 1 - w.
    local = outer.regional_weights(name, outer_cache, fetch)
    if name == "ganymede":
        with np.load(DATA / "ganymede-stereo.npz") as src:
            stereo = src["support"] > 0
        gap = outer.stereo_patch(stereo, outer.STEREO_RADIUS[name]) & ~stereo
        return [local, (1 - local) * stereo, (1 - local) * gap]
    return [local]


def pack(dem, planes):
    """Use the game's spherical filters before assigning 255ths of a cell."""
    import numpy as np

    from atlas import mips

    width, rows, *_ = stats.atlas_stats(dem)
    count = 2 * (width * width - 16) // 3
    available = np.full(count, 255, dtype=np.int16)
    if stats.HEADER.unpack_from(dem)[2]:
        available[:] = np.frombuffer(dem, dtype="u1", offset=len(dem) - count)
    payload = bytearray()
    for plane in planes:
        if plane.shape != (rows, width) or not np.all((plane >= 0) & (plane <= 1)):
            raise ValueError("Invalid source weight grid")
        filtered = np.concatenate([a.ravel() for a in mips(plane.astype(float))])
        values = np.rint(255 * filtered).astype(np.int16)
        # Independently rounded shares can exceed the rounded total by 1.
        if np.any(values < 0) or np.any(values > available + 1):
            raise ValueError("Source weights exceed stored support")
        values = np.minimum(values, available)
        payload.extend(values.astype("u1").tobytes())
        available -= values
    return payload


def bake(out, outer_cache, shape_cache, fetch):
    out.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=out.parent) as temp:
        result = Path(temp) / "weights.zip"
        with ZipFile(result, "w") as dest:
            for name in SOURCES:
                dem = (DATA / (name + ".dem")).read_bytes()
                planes = source_planes(name, outer_cache, shape_cache, fetch)
                info = ZipInfo(name + ".weights")
                info.create_system = 3
                info.comment = sha256(dem).hexdigest().encode("ascii")
                dest.writestr(info, pack(dem, planes), ZIP_DEFLATED, compresslevel=9)
        for name in SOURCES:
            read_weights(name, (DATA / (name + ".dem")).read_bytes(), result)
        result.replace(out)


def report(archive):
    """Show published model, interpolation, photo and gap weights by area."""
    for name, labels in SOURCES.items():
        dem = (DATA / (name + ".dem")).read_bytes()
        pixels = memoryview(read_weights(name, dem, archive))
        width, _, _, _, support = stats.atlas_stats(dem)
        count = 2 * (width * width - 16) // 3
        primary = stats.area_percent(pixels, width)
        label = labels[0]
        interpolation = 0.0
        if name == "iapetus":
            interpolation = stats.area_percent(pixels[count:], width)
        if name == "ganymede":
            primary += stats.area_percent(pixels[count:2*count], width)
            label = "Local models and JunoCam stereo"
            interpolation = stats.area_percent(pixels[2*count:], width)
        if name == "titan":
            primary += stats.area_percent(pixels[count:], width)
            label = "Radar footprint"
            interpolation = support - primary
        photo = max(0.0, support - primary - interpolation)
        print(f"| {name.title()} | {label} | {primary:.3f} | {interpolation:.3f} "
              f"| {photo:.3f} | {100-support:.3f} |")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ARCHIVE)
    parser.add_argument("--outer-cache", type=Path, default=ROOT / "target/terrain-outer")
    parser.add_argument("--shape-cache", type=Path, default=ROOT / "target/terrain-shapes")
    parser.add_argument("--fetch", action="store_true", help="download missing sources")
    parser.add_argument("--report", action="store_true", help="inspect existing weights offline")
    args = parser.parse_args()
    if args.report:
        report(args.out)
        return
    bake(args.out, args.outer_cache, args.shape_cache, args.fetch)
    print(args.out, sha256(args.out.read_bytes()).hexdigest())


if __name__ == "__main__":
    main()
