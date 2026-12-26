"""Combine New Horizons registered color and panchromatic surface mosaics."""

import numpy as np

from grid import reduce_grid, source_path, taper
from relief import blur
from shapes import GRIDS, ISIS_NULL


MVIC = "https://pds-smallbodies.astro.umd.edu/holdings/nh-p_psa-leisa_mvic-5-comp-v1.0/data/mosaic/"
# Rows, columns, SHA-256 of the three selected band-sequential float32 planes.
SOURCES = {
    "pluto": (5744, 11487, "c9bbdb4b1889b01069b69718428821fccfc6456f115c788195680937defdb599"),
    "charon": (1904, 3808, "dc380e91b087e49b957c644003492acf9ddc649f690effb69db8d02b6b73f153"),
}


def color(cube, center, width):
    # The three filters must refer to the same ground. Discard nulls,
    # negative radiances and isolated hot samples before area reduction.
    valid = np.ones(cube.shape[1:], dtype=bool)
    for plane in cube:
        valid &= plane >= 0
        valid &= plane <= 1.25
    bands, areas = zip(*(reduce_grid(p, center, ISIS_NULL, width, mask=valid) for p in cube))
    infrared, red, blue = bands
    # An illustrative stretch. There is no measured green channel.
    rgb = np.dstack((.30 * infrared + .70 * red, .50 * (red + blue), blue))
    return (1.68 * rgb).clip(0, 1)**.8, areas[0]


def estimate_color(rgb, area, gray, gray_area):
    """Retain local panchromatic detail while matching nearby MVIC color."""
    common = (area > .99) & (gray_area > .99)
    if not common.any():
        raise ValueError("No overlap between color and panchromatic maps")
    x, y = gray[common], rgb[common].mean(axis=1)
    dx = x - x.mean()
    spread = np.sum(dx * dx)
    if spread == 0:
        raise ValueError("Constant panchromatic reference")
    gain = np.sum(dx * (y - y.mean())) / spread
    if gain <= 0:
        raise ValueError("Panchromatic and color maps disagree")
    mono = (y.mean() + gain * (gray - x.mean())).clip(0, 1)[:, :, None]

    # At the color boundary the two cameras can give very different
    # brightnesses. Borrow low frequencies from the closest reliable
    # color overlap. Expand the kernel when it contains too little data.
    # Blurring weighted values and support together ignores black cutouts.
    samples = np.dstack((common, rgb * common[:, :, None], gray_area,
                         mono[:, :, 0] * gray_area))
    estimate = np.zeros_like(rgb, dtype=np.float64)
    remaining = np.ones_like(mono)
    samples = blur(samples, 1)
    step = 2
    while step <= area.shape[1] // 32:
        samples = blur(samples, step)
        support = samples[:, :, :1]
        weight = np.minimum(1, 6 * support)
        local = samples[:, :, 1:4] / np.maximum(support, 1.e-12)
        detail = mono - samples[:, :, 5:] / np.maximum(samples[:, :, 4:5], 1.e-12)
        estimate += remaining * weight * (local + .6 * detail)
        remaining *= 1 - weight
        step *= 2
    # Beyond the last neighborhood use the neutral global fit.
    return (estimate + remaining * mono).clip(0, 1)


def merge(rgb, area, gray, gray_area):
    estimate = estimate_color(rgb, area, gray, gray_area)
    chroma = taper(area)
    fallback = (1 - chroma) * taper(gray_area)
    observed = rgb * chroma[:, :, None] + estimate * fallback[:, :, None]
    return np.dstack((observed, chroma + fallback))


def read(world, width, cache, fetch):
    rows, cols, sha = SOURCES[world]
    plane = rows * cols * 4
    # Skip CH4. The remaining planes are NIR, red and blue in that order.
    path = source_path(cache, MVIC + f"nh_{world}_color_mosaic.img", sha, fetch,
                       byte_range=(plane, 4 * plane - 1))
    cube = np.memmap(path, mode="r", dtype="<f4", shape=(3, rows, cols))
    photo = GRIDS[world + "_photo"]
    rgb, area = color(cube, photo.center_east, width)
    image = source_path(cache, photo.url, photo.sha256, fetch)
    raw = np.memmap(image, mode="r", dtype=photo.dtype, shape=photo.shape)
    gray, gray_area = reduce_grid(raw, photo.center_east, photo.missing, width)
    return merge(rgb, area, gray / 255, gray_area)
