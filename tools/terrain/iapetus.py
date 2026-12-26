"""Reconstruct a partial Iapetus height field from Cassini ISS NAC parallax.

See content/terrain/iapetus.md for the pointing solution, data and gaps.
"""

import argparse
from dataclasses import dataclass
from datetime import datetime
from functools import cached_property
from itertools import combinations
import json
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter

from grid import source_path
from stereo import recover


ARCHIVE = "https://pds-rings.seti.org/holdings/calibrated/COISS_2xxx/COISS_2008/data/"
FOCAL_PX = 2003.44 / .012
AXES_M = np.array([745700., 745700., 712100.])
WIDTH = 1024
SAMPLES = 4  # per axis in each output cell
EPOCHS = (2, 8, 14)
BASELINES = list(combinations(EPOCHS, 2))


def radial(lon, lat):
    """Planetocentric degrees, east-positive, IAU_IAPETUS axes."""
    a, b = np.broadcast_arrays(np.deg2rad(lon), np.deg2rad(lat))
    return np.stack([np.cos(a) * np.cos(b), np.sin(a) * np.cos(b), np.sin(b)], axis=-1)


def reference(up):
    return up / np.linalg.norm(up / AXES_M, axis=-1, keepdims=True)


@dataclass
class Frame:
    number: int
    hour: int
    center_m: np.ndarray
    rotation: np.ndarray
    shift_px: np.ndarray
    sha256: str

    @property
    def url(self):
        folder = ("1482676284_1483152379" if self.number <= 1483152379
                  else "1483152391_1483224331")
        return f"{ARCHIVE}{folder}/N{self.number}_1_CALIB.IMG"

    def read(self, cache, fetch):
        path = source_path(cache, self.url, self.sha256, fetch)
        # VICAR label followed by one binary header record before row 0.
        with path.open("rb") as f:
            label = f.read(4096).split()
        required = (b"LBLSIZE=4096", b"RECSIZE=4096", b"NLB=1", b"FORMAT='REAL'",
                    b"REALFMT='RIEEE'", b"NL=1024", b"NS=1024")
        if not all(field in label for field in required):
            raise ValueError(f"Unexpected VICAR header for {path}")
        return np.fromfile(path, "<f4", offset=8192).reshape(1024, 1024).astype(float)

    def camera(self, shift):
        cx, cy = 511.5 + np.asarray(shift)
        # Sample and line increase along negative camera X and Y.
        p = np.array([[-FOCAL_PX, 0, cx], [0, -FOCAL_PX, cy], [0, 0, 1]]) @ self.rotation.T
        return np.c_[p, -p @ self.center_m]

    def project(self, xyz, shift):
        p = self.camera(shift)
        uvw = xyz @ p[:, :3].T + p[:, 3]
        return uvw[..., :2] / uvw[..., 2:]

    @cached_property
    def direction(self):
        return self.center_m / np.linalg.norm(self.center_m)

    def footprint(self, up, xyz, limit):
        # Coarse crop. The actual match tests both corrected projections.
        uv = self.project(xyz, (0, 0))
        return ((uv > 3) & (uv < 1020)).all(axis=-1) & (up @ self.direction > limit)


def frames():
    manifest = json.loads(Path(__file__).with_name("iapetus_cameras.json").read_text())
    return [Frame(int(key), datetime.fromisoformat(row["utc"]).hour,
                  np.array(row["center_km"]) * 1000., np.array(row["rotation"]),
                  np.array(row["shift_px"]), row["sha256"])
            for key, row in sorted(manifest.items())]


def overlaps(views):
    """Find pairs that share at least 0.075% of the sphere on a 1° grid."""
    x, y = np.arange(-169, 11), np.arange(80, -57, -1)
    up = radial(x, y[:, None])
    xyz = reference(up)
    masks = [view.footprint(up, xyz, .27) for view in views]
    area = np.cos(np.deg2rad(y))[:, None] * np.pi / (180 * 720)
    for i, j in combinations(range(len(views)), 2):
        if views[i].hour == views[j].hour:
            continue
        mask = masks[i] & masks[j]
        if (mask * area).sum() < .00075:
            continue
        rows, cols = np.where(mask)
        yield (i, j, max(x[cols.min()] - 3, -170), min(x[cols.max()] + 3, 5),
               max(y[rows.max()] - 3, -53), min(y[rows.min()] + 3, 70))


def sensor(raw):
    # Compress the bright/dark hemisphere contrast. Reject black space,
    # deep shadows and hot pixels before matching spatial texture.
    a = gaussian_filter(raw, sigma=.6)
    values = ((np.log1p(170 * a.clip(0, .16)) - .11) / 2.66).clip(0, 1)
    values[(raw <= 0) | (a < .00085) | (raw > .13)] = np.nan
    return values


def aggregate(h, valid, quality):
    """Reduce accepted subcells, penalizing sparse or inconsistent matches."""
    n = SAMPLES

    def cells(values):
        a = np.where(valid, values, np.nan).reshape(len(h) // n, n, h.shape[1] // n, n)
        return a.transpose(0, 2, 1, 3).reshape(len(h) // n, h.shape[1] // n, n * n)

    heights = cells(h)
    fraction = np.isfinite(heights).mean(axis=2)
    good = fraction >= .5
    values = np.nanmedian(heights[good], axis=1)
    q = np.nanmedian(cells(quality)[good], axis=1)
    scatter = np.nanmedian(abs(heights[good] - values[:, None]), axis=1)
    score = q - .1 * (1 - fraction[good]) - .08 * scatter / 1000
    accepted = (q > .874) & (scatter < 800)
    z = np.full(good.shape, np.nan)
    weights = np.zeros(good.shape)
    z[good] = np.where(accepted, values, np.nan)
    weights[good] = np.where(accepted, score, 0.)
    return z, weights


def match(views, images):
    n = SAMPLES
    shape = (len(BASELINES), WIDTH // 2, WIDTH)
    heights, best = np.full(shape, np.nan), np.zeros(shape)
    x = (np.arange(WIDTH * n) + .5) * 360 / (WIDTH * n) - 180
    y = 90 - (np.arange(WIDTH * n // 2) + .5) * 360 / (WIDTH * n)
    pairs = list(overlaps(views))
    for index, (i, j, west, east, south, north) in enumerate(pairs, 1):
        a, b = views[i], views[j]
        rows, = np.where((y > south) & (y < north))
        cols, = np.where((x > west) & (x < east))
        top, bottom = rows[0] // n, rows[-1] // n + 1
        left, right = cols[0] // n, cols[-1] // n + 1
        up = radial(x[left*n:right*n], y[top*n:bottom*n, None])
        xyz = reference(up)
        inside = a.footprint(up, xyz, .3) & b.footprint(up, xyz, .3)
        if not inside.any():
            continue
        # Keep transverse displacement between adjacent trials near 400 m.
        delta = 400. / np.linalg.norm(np.cross(a.direction, b.direction))
        levels = np.arange(-np.ceil(17000 / delta), np.ceil(19000 / delta) + 1) * delta
        cameras = [v.camera(v.shift_px) for v in (a, b)]
        h, valid, q = recover(images[i], images[j], cameras, xyz, up, levels)
        z, score = aggregate(h, valid & inside, q)
        group = BASELINES.index((a.hour, b.hour))
        region = np.s_[group, top:bottom, left:right]
        take = score > best[region]
        heights[region][take], best[region][take] = z[take], score[take]
        print(f"{index}/{len(pairs)}  N{a.number} × N{b.number}  {take.sum()} cells", flush=True)
    return heights


def consensus(heights):
    """Require agreement across viewing baselines and local spatial support."""
    used = np.zeros_like(heights, dtype=bool)
    for i, j in combinations(range(len(heights)), 2):
        agree = abs(heights[i] - heights[j]) <= 1500.
        used[i] |= agree
        used[j] |= agree
    support = used.sum(axis=0, dtype=np.uint8)
    valid = support > 0
    z = np.full(valid.shape, np.nan)
    z[valid] = np.nanmedian(np.where(used, heights, np.nan)[:, valid], axis=0)
    # The survey lies well inside the cylindrical grid. Do not manufacture
    # support for holes, isolated spikes or matching failures at the limb.
    windows = np.lib.stride_tricks.sliding_window_view(
        np.pad(z, 1, constant_values=np.nan), (3, 3))[valid]
    keep = ((np.isfinite(windows).sum(axis=(1, 2)) >= 4)
            & (abs(z[valid] - np.nanmedian(windows, axis=(1, 2))) < 2000))
    support[valid] *= keep
    return np.rint(np.where(support, z, 0)).astype("<i2"), support


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=Path("target/terrain-stereo"))
    parser.add_argument("--fetch", action="store_true")
    parser.add_argument("--out", type=Path, default=Path("content/terrain/iapetus-stereo.npz"))
    args = parser.parse_args()
    views = frames()
    heights = match(views, [sensor(view.read(args.cache, args.fetch)) for view in views])
    for i, j in combinations(range(len(heights)), 2):
        diff = abs(heights[i] - heights[j])
        p50, p95 = np.nanpercentile(diff, [50, 95])
        print(f"{BASELINES[i]} vs {BASELINES[j]}  |Δ| median {p50:.0f} m, p95 {p95:.0f} m")
    z, support = consensus(heights)
    weights = np.sin(np.pi * (np.arange(len(z)) + .5) / len(z))
    fraction = np.average((support > 0).mean(axis=1), weights=weights)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    np.savez_compressed(args.out, heights_m=z, support=support)
    print(f"{args.out}  {np.count_nonzero(support)} cells  {fraction:.3%} of surface")


if __name__ == "__main__":
    main()
