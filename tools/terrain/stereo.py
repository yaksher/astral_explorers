"""Estimate relief from a calibrated stereo pair over a small terrain patch.

Project candidate heights into both images. Match a neighbourhood at each
height, rejecting weak geometry, ambiguous peaks, invalid pixels and heights
outside the search interval. See content/terrain/photos.md for conventions.
"""

import argparse

import numpy as np
from scipy.ndimage import map_coordinates, uniform_filter


def _rays(camera, xyz):
    # Intersect each pixel's column and row planes. This works for affine
    # (orthographic) views as well as perspective cameras.
    uvw = xyz @ camera[:, :3].T + camera[:, 3]
    u, v = np.moveaxis(uvw[..., :2] / np.maximum(uvw[..., 2:], 1e-12), -1, 0)
    horizontal = camera[0, :3] - u[..., None] * camera[2, :3]
    vertical = camera[1, :3] - v[..., None] * camera[2, :3]
    ray = np.cross(horizontal, vertical)
    return ray / np.maximum(np.linalg.norm(ray, axis=-1, keepdims=True), 1e-12)


def _sample(image, uvw):
    depth = uvw[..., 2]
    uv = uvw[..., :2] / np.where(depth > 0, depth, 1)[..., None]
    values = map_coordinates(image, [uv[..., 1], uv[..., 0]], order=1, cval=np.nan)
    return np.where(depth > 0, values, np.nan)


def _score(left, right, window):
    """Zero-mean normalized correlation over the same valid footprint."""
    valid = np.isfinite(left) & np.isfinite(right)
    a = np.where(valid, left, 0.)
    b = np.where(valid, right, 0.)

    def mean(x):
        return uniform_filter(x, size=window, mode="constant")

    count = mean(valid.astype(float))
    x, y = mean(a), mean(b)
    xx = count * mean(a * a) - x * x
    yy = count * mean(b * b) - y * y
    xy = count * mean(a * b) - x * y
    usable = valid & (count >= .8) & (np.minimum(xx, yy) > (count * .01) ** 2)
    correlation = xy / np.sqrt(np.maximum(xx * yy, 1e-20))
    return np.where(usable, np.clip(correlation, -1., 1.), -2.)


def _peaks(scores, levels):
    index = scores.argmax(axis=0)
    row, column = np.indices(index.shape)
    best = scores[index, row, column]
    before = scores[np.maximum(index - 1, 0), row, column]
    after = scores[np.minimum(index + 1, len(levels) - 1), row, column]
    # Compare against other features, outside the immediate peak. A
    # boundary maximum has no measured bracket for sub-step refinement.
    other = np.full_like(best, -2.)
    for i, score in enumerate(scores):
        np.maximum(other, score, where=np.abs(index - i) > 2, out=other)
    curvature = 2. * best - before - after
    keep = ((index > 0) & (index < len(levels) - 1)
            & (best >= .80) & (best - other >= .05) & (other >= -1.)
            & (np.minimum(before, after) >= -1.) & (curvature > .001))
    offset = .5 * (after - before) / np.maximum(curvature, .001)
    heights = levels[index] + offset * (levels[1] - levels[0])
    return heights, keep, best


def recover(left, right, cameras, xyz_m, up, levels_m, *, window=7):
    """Return height offsets in metres, a validity mask and peak correlations."""
    images = [np.asarray(image, dtype=float) for image in (left, right)]
    cameras = np.asarray(cameras, dtype=float)
    xyz = np.asarray(xyz_m, dtype=float)
    up = np.asarray(up, dtype=float)
    levels = np.asarray(levels_m, dtype=float)
    if cameras.shape != (2, 3, 4) or not np.isfinite(cameras).all():
        raise ValueError("Expected two finite 3 × 4 projection matrices")
    if not isinstance(window, int) or window < 3 or window % 2 == 0:
        raise ValueError("Expected an odd correlation window of at least three cells")
    if (xyz.ndim != 3 or xyz.shape[-1] != 3 or min(xyz.shape[:2]) < window
            or not np.isfinite(xyz).all()):
        raise ValueError("Expected a finite rows × columns × 3 reference surface")
    if up.shape not in ((3,), xyz.shape) or not np.allclose(np.linalg.norm(up, axis=-1), 1):
        raise ValueError("Expected a unit up vector or a grid of unit up vectors")
    up = np.broadcast_to(up, xyz.shape)
    if (levels.ndim != 1 or len(levels) < 7 or not np.isfinite(levels).all()
            or levels[0] >= levels[1] or not np.allclose(np.diff(levels), levels[1] - levels[0])):
        raise ValueError("Expected seven or more uniformly increasing height offsets")
    for image in images:
        if (image.ndim != 2 or min(image.shape) < 2
                or not np.all(np.isnan(image) | ((image >= 0) & (image <= 1)))):
            raise ValueError("Expected grayscale images in [0, 1] with NaN for missing pixels")

    shape = xyz.shape[:2]
    heights = np.full(shape, np.nan)
    peak = np.full(shape, np.nan)
    # Keep each correlation volume near 32 MiB. Include a full window
    # across strip boundaries so the result is independent of strip size.
    rows = max(1, (8 << 20) // (shape[1] * len(levels)))
    margin = window // 2
    for start in range(0, shape[0], rows):
        stop = min(start + rows, shape[0])
        lo = max(start - margin, 0)
        band = slice(lo, stop + margin)
        points, vertical = xyz[band], up[band]
        a, b = (_rays(p, points) for p in cameras)
        # Nearly parallel or grazing rays do not constrain a height.
        geometry = ((np.linalg.norm(np.cross(a, b), axis=-1) > .05)
                    & (np.abs((a * vertical).sum(axis=-1)) > .10)
                    & (np.abs((b * vertical).sum(axis=-1)) > .10))
        base = [points @ p[:, :3].T + p[:, 3] for p in cameras]
        step = [vertical @ p[:, :3].T for p in cameras]
        scores = np.empty((len(levels), *points.shape[:2]), dtype=np.float32)
        for i, level in enumerate(levels):
            views = [_sample(image, origin + delta * level)
                     for image, origin, delta in zip(images, base, step)]
            scores[i] = _score(*views, window)
        h, valid, best = _peaks(scores, levels)
        core = slice(start - lo, stop - lo)
        heights[start:stop] = np.where(geometry & valid, h, np.nan)[core]
        peak[start:stop] = np.where(geometry & (best >= -1.), best, np.nan)[core]
    return heights, np.isfinite(heights), peak


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", help="NumPy archive of calibrated images, cameras and terrain grid")
    parser.add_argument("output", help="Recovered patch (.npz)")
    parser.add_argument("--window", type=int, default=7)
    args = parser.parse_args()
    with np.load(args.input, allow_pickle=False) as data:
        result = recover(data["left"], data["right"], data["cameras"], data["xyz_m"],
                         data["up"], data["levels_m"], window=args.window)
    heights, coverage, correlation = result
    np.savez_compressed(args.output, heights_m=heights, coverage=coverage, correlation=correlation)
    print(f"{coverage.sum()} of {coverage.size} cells supported")


if __name__ == "__main__":
    main()
