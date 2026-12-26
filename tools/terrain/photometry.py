"""Photometric stereo on a small, registered, locally flat map patch.

Use calibrated linear radiance in consistent exposure units. Lights point
toward the Sun in local east, north, up coordinates. Pixel rows run south.
See content/terrain/photos.md for the input arrays and assumptions.
"""

import argparse

import numpy as np
from scipy.fft import dctn, idctn


def recover(radiance, lights, cell_m, reference_m=None):
    """Integrate a least-squares slope field, returning heights and support."""
    images = np.asarray(radiance, dtype=np.float64)
    sun = np.asarray(lights, dtype=np.float64)
    if images.ndim != 3 or min(images.shape[1:]) < 2 or sun.shape != (len(images), 3):
        raise ValueError("Expected one ENU Sun vector per registered image")
    if not np.isfinite(cell_m) or cell_m <= 0:
        raise ValueError("Expected a positive square cell size in metres")
    if not np.isfinite(sun).all() or np.any(sun[:, 2] <= 0):
        raise ValueError("Sun directions must lie above the local horizon")
    sun = sun / np.linalg.norm(sun, axis=1, keepdims=True)
    reference = np.zeros(images.shape[1:]) if reference_m is None else np.asarray(reference_m, dtype=np.float64)
    if reference.shape != images.shape[1:] or not np.isfinite(reference).all():
        raise ValueError("A reference terrain must cover the patch in finite metres")

    # I = L (albedo * normal). Group common shadow masks so the linear
    # system only needs to be factored once per distinct set of images.
    pixels = images.reshape(len(images), -1)
    masks, groups = np.unique((np.isfinite(pixels) & (pixels > 0)).T,
                              axis=0, return_inverse=True)
    normals = np.zeros((3, pixels.shape[1]))
    for i, mask in enumerate(masks):
        if mask.sum() < 3:
            continue
        sources = sun[mask]
        if np.linalg.cond(sources) > 50:
            continue
        use = np.flatnonzero(groups == i)
        normals[:, use] = np.linalg.pinv(sources) @ pixels[np.ix_(mask, use)]
    east, north, up = normals.reshape((3, *images.shape[1:]))
    # The third component cancels albedo. Near-vertical slopes are poorly
    # constrained by sunlit views and cannot be integrated reliably here.
    support = up > 0.2 * np.sqrt(east**2 + north**2 + up**2)
    if not support.any():
        raise ValueError("No usable pixels with three independent illuminations")
    denominator = np.where(support, up, 1.0)
    dx = -east * cell_m / denominator
    dy = north * cell_m / denominator

    # Integrate differences at the midpoints of the edges. In unobserved
    # regions retain the gradient of the prior. Solve the normal equations
    # DᵀD h = Dᵀ g on the rectangle with free edges (no periodic seam).
    gx = np.where(support[:, 1:] & support[:, :-1],
                  (dx[:, 1:] + dx[:, :-1]) * 0.5, np.diff(reference, axis=1))
    gy = np.where(support[1:] & support[:-1],
                  (dy[1:] + dy[:-1]) * 0.5, np.diff(reference, axis=0))
    rhs = np.zeros_like(up)
    rhs[:, 1:] += gx
    rhs[:, :-1] -= gx
    rhs[1:] += gy
    rhs[:-1] -= gy

    def eigenvalues(n):
        return 4 * np.sin(np.pi * np.arange(n) / (2 * n)) ** 2

    eigen = eigenvalues(rhs.shape[0])[:, None] + eigenvalues(rhs.shape[1])
    # Slopes cannot determine a vertical datum. Fix the mean to the prior.
    eigen[0, 0] = 1
    spectrum = dctn(rhs, norm="ortho") / eigen
    spectrum[0, 0] = 0
    return idctn(spectrum, norm="ortho") + reference.mean(), support


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", help="NumPy archive with radiance, lights, cell_m and optional reference_m")
    parser.add_argument("output", help="Output patch (.npz)")
    args = parser.parse_args()
    with np.load(args.input, allow_pickle=False) as source:
        heights, support = recover(source["radiance"], source["lights"],
                                   source["cell_m"].item(), source.get("reference_m"))
    np.savez_compressed(args.output, heights_m=heights, coverage=support)


if __name__ == "__main__":
    main()
