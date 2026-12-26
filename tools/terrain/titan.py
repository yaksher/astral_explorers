"""Bake Cassini SAR shore distances and liquid coverage. See content/terrain/titan.md."""

import argparse
from pathlib import Path
import struct
from tempfile import TemporaryDirectory

import numpy as np
from scipy.spatial import cKDTree

from grid import source_path


ROOT = Path(__file__).resolve().parents[2]
TERRAIN = ROOT / "content/terrain"
BASE = ("https://data.astro.cornell.edu/titan_polar_mapping_birch/full_dataset/"
        "Various%20Mapping%20Shapefiles/Birch%20Polar%20Geomorphic%20(2017)/")
# Only the filled sea (Fm) and filled lake (Fl) units.
NORTH = (
    (BASE + "north/Fm_NORTH.shp", "a7eccfaf058b204f9ed1cd4e224b359877459c2bb2edabd64c193310fa85d316"),
    (BASE + "north/Fl_NORTH.shp", "6ad76d7b0af45de5dae967759a0d52fb699ef042a558f35df13ed41f6573d3f5"),
)
SOUTH = (
    (BASE + "south/Fl_SOUTH.shp", "907a85756b06184b03d072bd20869a119133ccf96cbefa40020245df95947c3d"),
)
# Window centre in polar stereographic metres and pixel width in the same plane.
CAPS = ((256000, -176000, 5250), (-456000, -408000, 3000))
SIDE = 512
QUANTUM = 256
HEADER = struct.Struct("<4sHH7f")


def rings(data):
    """Read ESRI Polygon records. Retain hole winding and multipart boundaries."""
    if (len(data) < 100 or struct.unpack_from(">i", data)[0] != 9994
            or 2 * struct.unpack_from(">i", data, 24)[0] != len(data)
            or struct.unpack_from("<ii", data, 28) != (1000, 5)):
        raise ValueError("Expected a complete 2-D polygon shapefile")
    pos = 100
    while pos < len(data):
        if len(data) - pos < 52:
            raise ValueError("Short polygon record")
        end = pos + 8 + 2 * struct.unpack_from(">i", data, pos + 4)[0]
        kind, parts, points = struct.unpack_from("<i32xii", data, pos + 8)
        base = pos + 52 + 4 * parts
        if (kind != 5 or parts <= 0 or points < 4 * parts
                or base + 16 * points != end or end > len(data)):
            raise ValueError("Invalid polygon record")
        starts = np.frombuffer(data, "<i4", parts, pos + 52)
        offsets = np.append(starts, points)
        xy = np.frombuffer(data, "<f8", 2 * points, base).reshape(-1, 2)
        if starts[0] or np.any(np.diff(offsets) < 4) or not np.isfinite(xy).all():
            raise ValueError("Invalid polygon parts")
        for a, b in zip(offsets, offsets[1:]):
            if not np.array_equal(xy[a], xy[b - 1]):
                raise ValueError("Unclosed shoreline")
            yield xy[a:b]
        pos = end


def samples(count):
    """Indices and zero-based offsets for a variable number of samples per edge."""
    stop = count.cumsum()
    i = np.repeat(np.arange(len(count)), count)
    return i, np.arange(len(i)) - (stop - count)[i]


def cap(polygons, geometry, side=SIDE, sub=15):
    """Signed distance at pixel centres and fractional area in each pixel."""
    parts = [np.asarray(p) for p in polygons]
    centre, step = geometry[:2], geometry[2]
    a = (np.vstack([p[:-1] for p in parts]) - centre) / step + side / 2
    b = (np.vstack([p[1:] for p in parts]) - centre) / step + side / 2
    if a.min() <= 0 or a.max() >= side or sub < 1 or sub % 2 == 0:
        raise ValueError("Expected complete shorelines in the crop and an odd sample count")

    # Intersect each edge with the subpixel scanlines. Half-open vertical
    # intervals count a shared vertex exactly once and skip horizontal edges.
    delta = b - a
    first = np.ceil(np.minimum(a[:, 1], b[:, 1]) * sub - 0.5).astype(int)
    last = np.ceil(np.maximum(a[:, 1], b[:, 1]) * sub - 0.5).astype(int)
    i, offset = samples(last - first)
    y = first[i] + offset
    t = ((y + 0.5) / sub - a[i, 1]) / delta[i, 1]
    x = np.ceil((a[i, 0] + t * delta[i, 0]) * sub - 0.5).astype(int)
    runs = np.zeros((side * sub, side * sub + 1), dtype=np.int16)
    np.add.at(runs, (y, x), np.sign(delta[i, 1]).astype(np.int16))
    np.cumsum(runs, axis=1, out=runs)
    if np.any(runs[:, -1]):
        raise ValueError("Shorelines do not close")
    wet = runs[:, :-1] != 0
    area = wet.reshape(side, sub, side, sub).mean(axis=(1, 3))
    inside = wet[sub // 2::sub, sub // 2::sub]

    # Densify the edges before nearest-neighbour lookup. In projection
    # space the closest stored point is at most 1/64 pixel from any edge
    # point. Do not measure to the centre of the nearest dry or wet pixel.
    count = np.ceil(np.linalg.norm(delta, axis=1) * 32).astype(int)
    i, offset = samples(count)
    points = a[i] + delta[i] * (offset / count[i])[:, None]
    coords = np.indices((side, side))[::-1].transpose(1, 2, 0) + 0.5
    distance = cKDTree(points).query(coords)[0] * step
    return np.where(inside, -distance, distance), area


def pyramid(distance, area):
    """Clip before filtering. Never wrap between polar windows."""
    dist = np.clip(distance / QUANTUM + 127.5, 0, 255)
    pair = np.stack((dist, 255 * area), axis=-1)
    while pair.shape[0] >= 4:
        yield np.rint(pair).astype("u1")
        n = pair.shape[0] // 2
        pair = pair.reshape(n, 2, n, 2, 2).mean(axis=(1, 3))


def write(path, cache, fetch=False):
    caps = []
    for group, geometry in zip((NORTH, SOUTH), CAPS):
        files = [source_path(cache, url, sha, fetch) for url, sha in group]
        polygons = (ring for file in files for ring in rings(file.read_bytes()))
        caps.append(pyramid(*cap(polygons, geometry)))
    path.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=path.parent) as temp:
        dest = Path(temp) / path.name
        with dest.open("wb") as out:
            out.write(HEADER.pack(b"SEA\x01", SIDE, 0, QUANTUM, *CAPS[0], *CAPS[1]))
            for north, south in zip(*caps):
                out.write(np.hstack((north, south)).tobytes())
        dest.replace(path)


def hits(polygons, x, y):
    """Test points against original edges by horizontal ray crossing."""
    order = y.argsort()
    rows = y[order]
    score = np.zeros(len(x))
    for ring in polygons:
        a = ring[:-1]
        step = np.diff(ring, axis=0)
        j = np.searchsorted(rows, ring[:, 1])
        i, offset = samples(np.abs(np.diff(j)))
        at = order[np.minimum(j[:-1], j[1:])[i] + offset]
        crossing = a[i, 0] + step[i, 0] * (y[at] - a[i, 1]) / step[i, 1]
        np.add.at(score, at, np.sign(step[i, 1]) * (x[at] < crossing))
    return score != 0


def check(path, cache):
    """Compare wet classifications at the centres of the published Titan DEM."""
    from scipy.ndimage import map_coordinates

    import atlas

    data = (TERRAIN / "titan.dem").read_bytes()
    _, n, _, scale = atlas.HEADER.unpack_from(data)
    dem = np.frombuffer(data, "<i2", n * n // 2, atlas.HEADER.size).reshape(-1, n) * scale
    tiles = np.fromfile(path, "u1", SIDE * SIDE * 4, offset=HEADER.size).reshape(SIDE, -1, 2)
    grid = (np.arange(n) + 0.5) * (2 * np.pi / n)
    lon, lat = np.meshgrid(grid - np.pi, np.pi / 2 - grid[:n // 2])
    radius = 2 * 2575000 * np.tan((np.pi / 2 - np.abs(lat)) / 2)
    reference = np.zeros_like(lat, dtype=bool)
    wet = np.zeros_like(reference)
    for pole, (group, (cx, cy, step)) in enumerate(zip((NORTH, SOUTH), CAPS)):
        sel = (radius < 2000000) & ((lat < 0) == pole)
        x = radius[sel] * np.sin(lon[sel])
        y = (-1 if pole == 0 else 1) * radius[sel] * np.cos(lon[sel])
        for url, digest in group:
            file = source_path(cache, url, digest, False)
            reference[sel] |= hits(rings(file.read_bytes()), x, y)
        coords = [(p - origin) / step + (SIDE - 1) / 2 for p, origin in ((y, cy), (x, cx))]
        cap_data = tiles[:, SIDE * pole:SIDE * (pole + 1), 0].astype(float)
        wet[sel] = map_coordinates(cap_data, coords, order=1, cval=255) < 127.5

    weight = np.cos(lat)
    weight /= weight.sum()
    for name, mask in (("Radar threshold", dem < -900), ("Polygons", reference), ("Tiles", wet)):
        both = weight[reference & mask].sum()
        total = weight[mask].sum()
        print(f"{name}: area {total:.4%}, precision {both / total:.3%}, "
              f"recall {both / weight[reference].sum():.3%}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=ROOT / "target/terrain-archives")
    parser.add_argument("--out", type=Path, default=ROOT / "target/terrain-local/titan.sea")
    parser.add_argument("--fetch", action="store_true")
    parser.add_argument("--check", action="store_true", help="compare tiles with original polygons")
    args = parser.parse_args()
    write(args.out, args.cache, args.fetch)
    print(f"{args.out} {args.out.stat().st_size:,} bytes")
    if args.check:
        check(args.out, args.cache)


if __name__ == "__main__":
    main()
