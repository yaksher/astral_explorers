"""Build a two-scale Earth surface material from July BMNG, NASA and GEBCO."""

import numpy as np
from PIL import Image

import gebco
from grid import source_path


WIDTH = 4096
BASE = (
    "https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/"
    "bmng-base/july/world.200407.3x21600x10800_geo.tif",
    "d62169a964372651791dc7e8d447a2ed8d9dafff703f326faca9ec501ac21a8c",
)
MASK = (
    "https://assets.science.nasa.gov/content/dam/science/cds/svs/"
    "a000000/a003400/a003487/landmask4K.png",
    "45b93a021d564266882052b612d83a0b913ad1cc6c14abc01f420bb7b8f5d3e8",
)


def weights(n, count, latitude=False):
    """Sparse cell overlap, integrating latitude against the area of a sphere."""
    from scipy.sparse import csr_matrix

    edges = np.union1d(np.arange(n+1)*count, np.arange(count+1)*n)
    i = edges[:-1]
    row, col = i // n, i // count
    fractions = edges / (n*count)
    lengths = np.diff(-np.cos(np.pi*fractions) if latitude else fractions)
    result = lengths / np.bincount(row, lengths)[row]
    return csr_matrix((result.astype(np.float32), (row, col)), shape=(count, n))


def reduce_channels(values, width):
    rows, columns = values.shape[:2]
    x = weights(columns, width)
    y = weights(rows, width//2, latitude=True)
    out = np.empty((width//2, width) + values.shape[2:], dtype=np.float32)
    for start in range(0, len(out), 64):
        strip = y[start:start+64]
        lo, hi = strip.indices.min(), strip.indices.max()+1
        strip = strip[:, lo:hi]

        def apply(a):
            return (x @ (strip @ a.astype(np.float32)).T).T

        region = values[lo:hi]
        dest = out[start:start+64]
        if values.ndim == 2:
            dest[:] = apply(region)
        else:
            for k in range(values.shape[2]):
                dest[:, :, k] = apply(region[:, :, k])
    return out


def load_inputs(cache, fetch):
    path = source_path(cache, *BASE, fetch)
    limit = Image.MAX_IMAGE_PIXELS
    try:
        Image.MAX_IMAGE_PIXELS = 21600 * 10800
        with Image.open(path) as src:
            if (src.size != (21600, 10800) or src.mode != "RGB"
                    or not np.allclose(src.tag_v2[33550], [1/60, 1/60, 0])
                    or not np.allclose(src.tag_v2[33922], [0, 0, 0, -180, 90, 0])):
                raise ValueError("Unexpected Blue Marble grid")
            rgb = reduce_channels(np.asarray(src), WIDTH) / 255
    finally:
        Image.MAX_IMAGE_PIXELS = limit
    with Image.open(source_path(cache, *MASK, fetch)) as src:
        if src.size != (WIDTH, WIDTH//2) or src.mode != "L":
            raise ValueError("Unexpected land mask")
        land = np.asarray(src).astype(np.float32)/255
    bed = reduce_channels(gebco.read(cache, fetch), WIDTH)
    return rgb, land, bed


def finish(rgb, land, bed):
    """Color the ocean by depth and use the mosaic for coastal and inland variation."""
    from scipy.ndimage import gaussian_filter

    def blur(z, sigma):
        return gaussian_filter(z, sigma, mode=("nearest", "wrap"))

    def local(z, area, sigma):
        return blur(z*area, sigma) / blur(area, sigma).clip(.001)

    # The land mask includes lakes. Estimate dry colour before mixing in
    # the water once. A dark, mixed shoreline tap borrows inland colour.
    a = land[:, :, None]
    dry = np.empty_like(rgb)
    interior = np.maximum(0, 5*land-4)
    for k, band in enumerate(rgb.transpose(2, 0, 1)):
        nearby = local(band, interior, 1.2)
        normalized = (band - (1-land)*(.007, .02, .067)[k]) / land.clip(.32)
        dry[:, :, k] = (land*normalized + (1-land)*nearby).clip(0, 1)
    # Gentle local contrast from real ridges and valleys, with no baked
    # Sun direction. Exclude the ocean floor from both neighbourhoods.
    h = np.maximum(bed, 0)
    valley = np.tanh((h-local(h, land, 1.15))/470)
    ridge = np.tanh((h-local(h, land, 3.5))/950)
    sky_view = 1 + land*(.20*valley + .085*ridge)
    dry **= .84
    dry += (1-dry)*np.array([.005, .031, .039], dtype=np.float32)
    dry *= sky_view[:, :, None]
    # Smooth depth response, including the deep sea. The colour in Blue
    # Marble adds most of the turquoise in reef lagoons and sandy shoals.
    depth = np.maximum(-bed, 0)
    shelf = np.exp(-depth/530)
    shoal = np.exp(-depth/43)
    deep = np.exp(-depth/3100)
    reef = ((rgb[:, :, 1]-.033)*4.3).clip(0, 1)*(1-land)
    sea = np.stack((.022+.043*deep+.065*reef,
                    .082+.104*deep+.052*shelf+.087*shoal+.29*reef,
                    .177+.144*deep+.054*shelf+.073*shoal+.17*reef), axis=2)
    return (dry*a + sea*(1-a)).clip(0, 1)


def planes(rgb, land):
    """Keep luminance and shorelines at full resolution, colour at half size."""
    r, g, b = rgb.transpose(2, 0, 1)
    y = (r+2*g+b)*.25
    # Predict the sharp land/water chroma transition before subsampling.
    # The remaining colour variation can use a coarser grid without
    # spreading blue inland at the coast.
    co = .5*(r-b) - (.18*land-.125)
    cg = g-y - (.04*land-.014)
    chroma = np.stack((co, cg), axis=2)
    detail = np.stack((y, land), axis=2)
    encoded = (128/255 + 1.5*reduce_channels(chroma, rgb.shape[1]//2)).clip(0, 1)
    return detail, encoded


def bake(cache, fetch):
    rgb, land, bed = load_inputs(cache, fetch)
    return planes(finish(rgb, land, bed), land)
