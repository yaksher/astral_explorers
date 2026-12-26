"""Bake Dawn, Mars moon and New Horizons terrain. See content/terrain/shapes.md."""

import argparse
from dataclasses import dataclass
import hashlib
from itertools import chain, islice
from pathlib import Path
from zipfile import ZipFile

import numpy as np

from atlas import write_atlas
from grid import blend, reduce_grid, source_path
from relief import photo_relief


ROOT = Path(__file__).resolve().parents[2]
DAWN = "https://sbnarchive.psi.edu/pds3/dawn/fc/"
NH = "https://pds-smallbodies.astro.umd.edu/holdings/nh-p_psa-lorri_mvic-5-geophys-v1.0/data/"
SBMT = "https://sbmt.jhuapl.edu/shared-files/files/"
ISIS_NULL = np.uint32(0xFF7FFFFB).view(np.float32)
WIDTH = 1024


@dataclass(frozen=True)
class Grid:
    url: str
    sha256: str
    shape: tuple[int, int]
    center_east: int
    dtype: str
    missing: float
    leading_records: int = 0
    scale: int = 1
    bias: int = 0
    nodes: bool = False


GRIDS = {
    "vesta": Grid(
        DAWN + "DWNVSPG_2/DATA/VE_HAMO_G_00N_330E_EQU_DTM.IMG",
        "9814d8b377265f8dfc91ca9378ef71ec0899ef0091305e0cfa3b49c4cd552fc2",
        (11521, 23040), 330, ">i2", -32768, 3, 2, 255000 - 262700, nodes=True,
    ),
    "ceres": Grid(
        DAWN + "DWNCHSPG_2/DATA/CE_HAMO_G_00N_180E_EQU_DTM.IMG",
        "ea6454880fa48adce97382a0c6c735119a6f6593d03805540dd7a90fedd418b4",
        (10800, 21600), 180, ">i2", -32768, 3, 1, 470000 - 469700,
    ),
    "pluto": Grid(
        NH + "dtm/nh_pluto_dtm.img",
        "e29fb20910bcfcd80f6d346ed2b1c80c94ff4f456d9290b8b977c49aa861bb60",
        (12444, 24888), 180, "<f4", ISIS_NULL,
    ),
    "charon": Grid(
        NH + "dtm/nh_charon_dtm.img",
        "3335606726d06741b4878ef5df28d6e85fb315796ca5c68c392e487b6eaf9099",
        (6347, 12693), 0, "<f4", ISIS_NULL,
    ),
    "pluto_photo": Grid(
        NH + "mosaic/nh_pluto_mosaic.img",
        "4b4c25216f8c62e31eb5a3b4f6742c8fdb87165d348ee7423337fd91353d118e",
        (12444, 24888), 180, "u1", 0,
    ),
    "charon_photo": Grid(
        NH + "mosaic/nh_charon_mosaic.img",
        "48470d0b939a7190a866fc452f4ee0d38c1f770c8e6ef7233b73139b03cf1ff6",
        (6347, 12693), 0, "u1", 0,
    ),
}


@dataclass(frozen=True)
class Mesh:
    url: str
    sha256: str
    triangles: int
    radius_m: int
    volume_km3: float


MESHES = {
    "phobos": Mesh(
        SBMT + "phobos_g_018m_spc_obj_0000n00000_v004.obj.zip",
        "3031e9b71acd2361cdd91517f774c2643cd6fb4b7e96637460f1eaf6e8abf751",
        12582912, 11080, 5693.29464,
    ),
    "deimos": Mesh(
        SBMT + "deimos_g_020m_spc_obj_0000n00000_v002.obj.zip",
        "34dd01fab8c1bdbbd42bdc5f7d2c043bc7bf723dbc99f3f3ec7d27c856e1a3f0",
        3145728, 6200, 1033.26110,
    ),
}


def read_grid(path, grid):
    stride = grid.shape[1] * np.dtype(grid.dtype).itemsize
    data = np.memmap(path, mode="r", dtype=grid.dtype, shape=grid.shape,
                     offset=grid.leading_records * stride)
    levels, coverage = reduce_grid(data, grid.center_east, grid.missing, WIDTH, nodes=grid.nodes)
    return levels * grid.scale + grid.bias, coverage


def globe_rays(width):
    angle = (np.arange(width) + 0.5) * 2 * np.pi / width
    lon, colat = angle - np.pi, angle[:width // 2]
    return np.stack((np.outer(np.sin(colat), np.cos(lon)),
                     np.outer(np.sin(colat), np.sin(lon)),
                     np.broadcast_to(np.cos(colat)[:, None], (width // 2, width))), axis=-1)


def dot(a, b):
    return np.einsum("ij,ij->i", a, b)


def rasterize(triangles, rays, radii):
    """Intersect body-centered rays with a batch of outward-facing triangles."""
    rows, width = radii.shape
    # A spherical cap containing the three directions also contains the
    # projected triangle. Test only rays in its latitude/longitude bounds.
    center = triangles.mean(axis=1)
    center /= np.linalg.norm(center, axis=1, keepdims=True)
    unit = triangles / np.linalg.norm(triangles, axis=2, keepdims=True)
    chord = np.linalg.norm(unit - center[:, None, :], axis=2).max(axis=1)
    cap = 2 * np.arcsin(chord / 2)
    colat = np.arccos(center[:, 2].clip(-1, 1))
    lon = np.arctan2(center[:, 1], center[:, 0]) + np.pi
    ratio = np.sin(cap) / np.maximum(np.sin(colat), 1e-15)
    half_width = np.where(ratio >= 1, np.pi, np.arcsin(ratio.clip(0, 1)))
    scale = width / (2 * np.pi)
    top = np.ceil((colat - cap) * scale - 0.5).astype(int).clip(0, rows)
    end = np.ceil((colat + cap) * scale - 0.5).astype(int).clip(0, rows)
    left = np.ceil((lon - half_width) * scale - 0.5).astype(int)
    span = np.ceil((lon + half_width) * scale - 0.5).astype(int) - left
    count = (end - top) * span
    face = np.repeat(np.arange(len(count)), count)
    offset = np.arange(len(face)) - (np.cumsum(count) - count)[face]
    row = top[face] + offset // span[face]
    col = (left[face] + offset % span[face]) % width

    # Each scalar triple product is proportional to a barycentric coordinate.
    # Keep the outermost crossing if the mesh folds over itself.
    direction = rays[row, col]
    a, b, c = triangles[face].transpose(1, 0, 2)
    bc = np.cross(b, c)
    u = dot(direction, bc)
    v = dot(direction, np.cross(c, a))
    w = dot(direction, np.cross(a, b))
    hit = (u >= 0) & (v >= 0) & (w >= 0)
    radius = dot(a, bc)[hit] / (u + v + w)[hit]
    np.maximum.at(radii, (row[hit], col[hit]), radius)


def read_mesh(path, mesh):
    # The two closed SBMT OBJ products list all vertices first (in km),
    # followed by one-based face indices. Stream faces directly from the ZIP.
    rays = globe_rays(WIDTH * 2)
    radii = np.zeros(rays.shape[:2])
    with ZipFile(path) as archive, archive.open(path.stem) as stream:
        first = next(line for line in stream if line.startswith(b"v "))
        lines = chain([first], stream)
        vertices = np.loadtxt(islice(lines, mesh.triangles // 2 + 2), usecols=(1, 2, 3))
        batch = 65536
        for i in range(0, mesh.triangles, batch):
            size = min(batch, mesh.triangles - i)
            faces = np.loadtxt(islice(lines, size), usecols=(1, 2, 3), dtype=int)
            rasterize(vertices[faces - 1], rays, radii)
    if not np.all(radii > 0):
        raise ValueError(f"Incomplete mesh coverage in {path}")
    heights, _ = reduce_grid(radii, 0, 0, WIDTH)
    # Independently compare the integral of the radial grid with the
    # polyhedral volume published in the model header.
    area = -np.diff(np.cos(np.linspace(0, np.pi, WIDTH // 2 + 1)))
    volume = np.average(heights**3, axis=0, weights=area).mean() * 4 * np.pi / 3
    if not np.isclose(volume, mesh.volume_km3, rtol=0.001):
        raise ValueError(f"Inconsistent mesh volume for {path}: {volume} km³")
    return heights * 1000 - mesh.radius_m


def bake(world, cache, fetch):
    def read(source, decoder):
        return decoder(source_path(cache, source.url, source.sha256, fetch), source)

    if world in MESHES:
        return read(MESHES[world], read_mesh), None
    heights, coverage = read(GRIDS[world], read_grid)
    if world in ("ceres", "vesta"):
        # The masked final Ceres scanline is less than 0.23% of the area
        # of the last output row. Its valid contributors represent that row.
        if coverage.min() < 0.997:
            raise ValueError(f"Incomplete Dawn coverage for {world}")
        return heights, None
    image, valid = read(GRIDS[world + "_photo"], read_grid)
    amplitude = 450 if world == "pluto" else 650
    photo = photo_relief((image / 255).clip(0, 1), valid, amplitude)
    return blend(heights, coverage, *photo)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fetch", action="store_true", help="download missing sources")
    parser.add_argument("--cache", type=Path, default=ROOT / "target/terrain-shapes")
    parser.add_argument("--out", type=Path, default=ROOT / "content/terrain")
    worlds = ["ceres", "vesta", "pluto", "charon", *MESHES]
    parser.add_argument("--world", choices=worlds, action="append")
    args = parser.parse_args()
    for world in args.world or worlds:
        path = args.out / f"{world}.dem"
        write_atlas(path, *bake(world, args.cache, args.fetch))
        print(f"{path}  {hashlib.sha256(path.read_bytes()).hexdigest()}", flush=True)


if __name__ == "__main__":
    main()
