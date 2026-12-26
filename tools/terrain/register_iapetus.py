"""Verify the Cassini pointing corrections from the 13 original exposures."""

import argparse
from collections import defaultdict
from itertools import combinations
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter, map_coordinates, uniform_filter
from scipy.optimize import least_squares
from scipy.signal import correlate

from iapetus import AXES_M, EPOCHS, FOCAL_PX, frames, radial, reference


# One row per pair of matched pixels. The first map coordinate groups all
# pairs that share a patch in the first image into a single feature track.
TIE = np.dtype([("i", int), ("j", int), ("uv1", float, 2), ("uv2", float, 2),
                ("lon", float), ("lat", float), ("score", float)])


def correlate_patch(template, search):
    """Subpixel peak in the normalized correlation of two map patches."""
    if not np.isfinite(template).all() or template.std() < .00027:
        return None
    valid = np.isfinite(search)
    b = np.where(valid, search, 0.)
    k = len(template)
    r = k // 2
    s = (len(search) - k) // 2
    var = uniform_filter(b ** 2, k) - uniform_filter(b, k) ** 2
    std = np.sqrt(var[r:-r, r:-r].clip(1e-15))
    scores = correlate(b, template - template.mean(), mode="valid", method="fft")
    scores /= std * (template.size * template.std())
    if not valid.all():
        scores[uniform_filter(valid.astype(float), k)[r:-r, r:-r] < .99999] = -1
    y, x = np.unravel_index(np.argmax(scores), scores.shape)
    peak = scores[y, x]
    if not (0 < x < 2*s and 0 < y < 2*s) or peak < .82:
        return None

    def offset(lo, mid, hi):
        return .5 * (hi - lo) / (2 * mid - lo - hi + 1e-14)

    dx = x - s + offset(*scores[y, x-1:x+2])
    dy = y - s + offset(*scores[y-1:y+2, x])
    scores[max(y-3, 0):y+4, max(x-3, 0):x+4] = -1
    return None if scores.max() > peak - .09 else (dx, dy, peak)


def observations(views, images, shifts, step, stride):
    """Match sparse reference patches. Return the original camera pixels."""
    x, y = np.arange(-173, 12, step), np.arange(75, -46, -step)
    up = radial(x, y[:, None])
    xyz = reference(up)
    maps = []
    for view, image, shift in zip(views, images, shifts):
        uv = view.project(xyz, shift)
        z = map_coordinates(image, [uv[..., 1], uv[..., 0]], order=1, cval=np.nan)
        z[(up @ view.direction <= .20) | (z < .0008)] = np.nan
        maps.append(z)

    r, margin = 9, 22  # 19-pixel template, ±13-pixel search
    cols, rows = np.meshgrid(np.arange(margin, len(x) - margin, stride),
                             np.arange(margin, len(y) - margin, stride))
    pairs = []
    for i, j in combinations(range(len(views)), 2):
        if views[i].hour == views[j].hour:
            continue
        left, right = maps[i], maps[j]
        good = np.isfinite(left[rows, cols]) & np.isfinite(right[rows, cols])
        links = []
        for v, u in zip(rows[good], cols[good]):
            a = left[v-r:v+r+1, u-r:u+r+1]
            b = right[v-margin:v+margin+1, u-margin:u+margin+1]
            match = correlate_patch(a, b)
            if match:
                dx, dy, score = match
                links.append((x[u], y[v], x[u] + dx * step, y[v] - dy * step, score))
        if len(links) < 2:
            continue
        lon, lat, lon2, lat2, score = np.asarray(links).T
        data = np.empty(len(links), dtype=TIE)
        data["i"], data["j"] = i, j
        data["lon"], data["lat"], data["score"] = lon, lat, score
        data["uv1"] = views[i].project(reference(radial(lon, lat)), shifts[i])
        data["uv2"] = views[j].project(reference(radial(lon2, lat2)), shifts[j])
        pairs.append(data)
    return np.concatenate(pairs)


def triples(views, ties):
    groups = defaultdict(list)
    for n, row in enumerate(ties):
        if views[row["i"]].hour == EPOCHS[0]:
            groups[row["i"], row["lon"], row["lat"]].append(n)
    mid, far = [], []
    for group in groups.values():
        opposite = [k for k in group if views[ties["j"][k]].hour == EPOCHS[-1]]
        if opposite:
            best = max(opposite, key=lambda n: ties["score"][n])
            for k in group:
                if views[ties["j"][k]].hour == EPOCHS[1]:
                    mid.append(k)
                    far.append(best)
    return np.array(mid, dtype=int), np.array(far, dtype=int)


def geometry(views, ties):
    """Prepare ray separation, height and third-view residuals in kilometres."""
    i, j = ties["i"], ties["j"]
    mid, far = triples(views, ties)
    middle = j[mid]
    centers = np.array([v.center_m for v in views]) / 1000
    rotations = np.array([v.rotation for v in views])
    baseline = centers[j] - centers[i]

    def rays(uv, ids):
        xy = (511.5 - uv) / FOCAL_PX
        return np.einsum("nij,nj->ni", rotations[ids], np.c_[xy, np.ones(len(xy))])

    def dot(a, b):
        return np.einsum("ij,ij->i", a, b)

    a, b = rays(ties["uv1"], i), rays(ties["uv2"], j)

    def residuals(params):
        xy = params.reshape(-1, 2)
        shift = np.einsum("nij,nj->ni", rotations[:, :, :2], xy) / FOCAL_PX
        u, v = a + shift[i], b + shift[j]
        # Closest points on two skew rays and their midpoint.
        cross = np.cross(u, v)
        denom = dot(cross, cross)
        signed = dot(cross, baseline) / np.sqrt(denom)
        t = dot(np.cross(baseline, v), cross) / denom
        p = centers[i] + t[:, None] * u + cross * (.5 * dot(cross, baseline) / denom)[:, None]
        height = np.linalg.norm(p, axis=1) * (1 - 1 / np.linalg.norm(p / (AXES_M / 1000), axis=1))
        # Triangulate on the widest baseline. Check the corresponding
        # middle ray at that point, resolving its miss into NAC X and Y.
        to_point = p[far] - centers[middle]
        coef = dot(to_point, v[mid]) / dot(v[mid], v[mid])
        miss = to_point - coef[:, None] * v[mid]
        transverse = np.einsum("nji,nj->ni", rotations[middle, :, :2], miss)
        return signed, height, transverse

    return residuals


def solve(views, images):
    x = np.zeros((len(views), 2))
    for step, stride in [(.145, 16), (.11, 18)]:
        ties = observations(views, images, x, step, stride)
        tracks = np.column_stack([ties[key] for key in ("i", "lon", "lat")])
        use = np.unique(tracks, axis=0, return_inverse=True)[1].ravel() % 5 != 0
        fit = geometry(views, ties[use])

        def two_view(params):
            e, h, _ = fit(params)
            return np.r_[e / .42, h / 6, params / 7]

        result = least_squares(two_view, x.ravel(), loss="soft_l1", x_scale="jac",
                               diff_step=1e-4, max_nfev=35)
        x = result.x.reshape(-1, 2)
        print(f"{step}° grid  {use.sum()} training pairs, {(~use).sum()} reserved", flush=True)

    def three_view(params):
        e, h, miss = fit(params)
        return np.r_[e / .4, h / 12, miss.ravel() / .5, params / 6]

    result = least_squares(three_view, x.ravel(), loss="soft_l1", diff_step=1e-4, max_nfev=20)
    check = geometry(views, ties[~use])
    for label, params in [("pair", x), ("triple", result.x)]:
        e, _, g = check(params)
        error = np.linalg.norm(g, axis=1)
        print(f"{label} fit  median |ray separation| {np.median(abs(e)) * 1000:.1f} m,"
              f" median miss across {len(g)} third views {np.median(error) * 1000:.1f} m")
    return result.x.reshape(-1, 2)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=Path("target/terrain-stereo"))
    parser.add_argument("--fetch", action="store_true")
    args = parser.parse_args()
    views = frames()
    images = [gaussian_filter(v.read(args.cache, args.fetch), .7) for v in views]
    shifts = solve(views, images)
    for view, (x, y) in zip(views, shifts):
        print(f"N{view.number}  {x:7.3f} {y:7.3f} px")
    np.testing.assert_allclose(shifts, [v.shift_px for v in views], atol=.002, rtol=0)


if __name__ == "__main__":
    main()
