"""Sample the Mars moons' stereophotoclinometry facet albedos on a sphere."""

from zipfile import ZipFile

import numpy as np

from grid import source_path, taper
from shapes import SBMT, globe_rays


SOURCES = {
    "phobos": (SBMT + "phobos_g_073m_spc_obj_0000n00000_v004.csv.zip",
               "91f03260e4abe8feac84334c5a1daab01c0e5fcf92e997ac9b2f01473c65e055"),
    "deimos": (SBMT + "deimos_g_041m_spc_obj_0000n00000_v002.csv.zip",
               "606dbb334aa30245eafd0a814b8878e7700075bd877b62f30eb8cf631a9bd4a8"),
}


def read_facets(stream):
    columns = stream.readline().strip().split(b",")
    units = stream.readline().strip().split(b",")
    if (columns[:6] != [b"X", b"Y", b"Z", b"Latitude", b"Longitude", b"Radius"]
            or columns[-1] != b"Albedo" or units[:3] != [b"km"] * 3):
        raise ValueError("Expected SBMT facet positions and albedo")
    return np.loadtxt(stream, delimiter=",", usecols=(0, 1, 2, -1), ndmin=2)


def project(points, width):
    from scipy.spatial import cKDTree

    xyz, signal = points[:, :3], points[:, 3]
    radius = np.linalg.norm(xyz, axis=1)
    valid = np.isfinite(signal)
    if len(points) < 8 or not np.all(np.isfinite(radius) & (radius > 0)) or not valid.any():
        raise ValueError("Invalid facet positions or empty albedo field")
    # Search by chord length, so both poles and the longitude seam use
    # exactly the same kernel. Missing facets still contribute to the
    # denominator, preventing distant bright samples from filling gaps.
    tree = cKDTree(xyz / radius[:, None])
    tone = np.where(valid, ((signal - .055) / .026).clip(0, 1), 0)
    rays = globe_rays(width)
    levels = np.zeros(rays.shape[:2])
    coverage = np.zeros_like(levels)
    for row in range(0, len(rays), 32):
        band = slice(row, row + 32)
        distance, indices = tree.query(rays[band], k=8)
        cells = distance * (width / (2 * np.pi))
        weights = np.exp(-2 * cells**2) * (cells < 2)
        total = weights.sum(axis=2)
        weights *= valid[indices]
        count = weights.sum(axis=2)
        summed = (weights * tone[indices]).sum(axis=2)
        np.divide(summed, count, out=levels[band], where=count > 0)
        np.divide(count, total, out=coverage[band], where=total > 0)
    support = taper(coverage)
    return np.dstack((levels * support, support))


def read(world, width, cache, fetch):
    path = source_path(cache, *SOURCES[world], fetch)
    with ZipFile(path) as archive, archive.open(path.stem) as stream:
        points = read_facets(stream)
    if len(points) != 786432:
        raise ValueError(f"Unexpected facet count for {world}")
    surface = project(points, width)
    if world == "phobos":
        if not np.all(surface[:, :, 1] == 1):
            raise ValueError("Missing Phobos albedo")
        return surface[:, :, 0]
    return surface
