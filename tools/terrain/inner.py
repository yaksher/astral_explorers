"""Bake the five global GMT relief grids. See content/terrain/inner.md."""

import argparse
import hashlib
from pathlib import Path
from urllib.request import urlopen

import numpy as np

from atlas import write_atlas


ROOT = Path(__file__).resolve().parents[2]
SERVER = "https://oceania.generic-mapping-tools.org/server"
# Width and SHA-256 of the 6 arcminute, pixel-registered NetCDF input.
GRIDS = {
    "mercury": (1024, "634ad4556e482265fa7ce7e9175f6da2c517ad5d1d05adeacdcf4c82872b4084"),
    "venus": (1024, "9729d5ac34cfba5da30305ed3097ad8c2f4575546e0d3d50e74131298aa522c6"),
    "earth": (2048, "88045b5a43f8306230bfefe366c8728ee3253185d820168b1973e6af2995f4f2"),
    "moon": (2048, "b813302d4ceb5b478c2b997754d1e6c12025ba6aa6af5db38dbbbed354e5018d"),
    "mars": (2048, "d31b8f0b076fe9a73b3ea9ebf74699f444e65ddbe69779ad93d62ba9d78b2e08"),
}


def source_url(world):
    product = "earth_gebco" if world == "earth" else f"{world}_relief"
    return f"{SERVER}/{world}/{product}/{product}_06m_p.grd"


def source_path(world, cache, fetch):
    url = source_url(world)
    path = cache / url.rsplit("/", 1)[1]
    if path.exists():
        data = path.read_bytes()
    elif fetch:
        with urlopen(url, timeout=90) as source:
            data = source.read(10_000_000)
    else:
        raise FileNotFoundError(f"{path} missing. Use --fetch to populate the cache.")
    if hashlib.sha256(data).hexdigest() != GRIDS[world][1]:
        raise ValueError(f"Unexpected SHA-256 for {path}. Check the product version.")
    if not path.exists():
        cache.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    return path


def load_grid(path):
    import h5py

    with h5py.File(path) as grid:
        z = grid["z"]
        if (z.shape != (1800, 3600) or grid.attrs["node_offset"].item() != 1
                or not np.allclose(grid["lat"][:], np.arange(1800) / 10 - 89.95, rtol=0)
                or not np.allclose(grid["lon"][:], np.arange(3600) / 10 - 179.95, rtol=0)):
            raise ValueError(f"Unexpected grid registration in {path}")
        raw = z[:]
        if np.any(raw == z.attrs["_FillValue"]):
            raise ValueError(f"Incomplete global coverage in {path}")
        metres = raw[::-1] * z.attrs.get("scale_factor", 1.0) + z.attrs.get("add_offset", 0)
        if not np.array_equal([metres.min(), metres.max()], z.attrs["actual_range"]):
            raise ValueError(f"Elevation range disagrees with metadata in {path}")
        return metres


def average_rows(values, count, *, latitude):
    """Integrate over the exact angular overlap, including partial source cells."""
    rows, cols = values.shape
    edges = np.linspace(0, rows, count + 1)
    index = edges.astype(int)
    # Spherical area is linear in longitude and sine of latitude.
    source = np.arange(rows + 1)
    if latitude:
        source = -np.cos(source * np.pi / rows)
        edges = -np.cos(edges * np.pi / rows)
    integral = np.empty((rows + 1, cols))
    integral[0] = 0
    np.cumsum(values * np.diff(source)[:, None], axis=0, out=integral[1:])
    cuts = integral[index]
    remainder = edges[:-1] - source[index[:-1]]
    cuts[:-1] += values[index[:-1]] * remainder[:, None]
    return np.diff(cuts, axis=0) / np.diff(edges)[:, None]


def resample(metres, width):
    rows = average_rows(metres, width // 2, latitude=True)
    return average_rows(rows.T, width, latitude=False).T


def registered_grid(world, path):
    metres = load_grid(path)
    if world == "mercury":
        # The pinned 6' GMT grid has 0°E at the left edge despite its
        # longitude labels. Both MDIS stereo and GTMES put Rachmaninoff
        # at 57.37°E. Other grids and the separate MDIS color have 180°W.
        metres = np.roll(metres, metres.shape[1] // 2, axis=1)
    return metres


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fetch", action="store_true", help="download missing grids")
    parser.add_argument("--cache", type=Path, default=ROOT / "target/terrain-inner")
    parser.add_argument("--out", type=Path, default=ROOT / "content/terrain")
    args = parser.parse_args()
    for world, (width, _) in GRIDS.items():
        path = source_path(world, args.cache, args.fetch)
        heights = resample(registered_grid(world, path), width)
        output = args.out / f"{world}.dem"
        write_atlas(output, heights)
        print(f"{output}  {hashlib.sha256(output.read_bytes()).hexdigest()}")


if __name__ == "__main__":
    main()
