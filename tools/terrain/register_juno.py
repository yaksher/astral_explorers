"""Reproduce the PJ34 camera corrections and map registration on Ganymede."""

import argparse
import json
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, gaussian_filter1d, map_coordinates
from scipy.optimize import least_squares

from grid import source_path
import junocam as jc
import juno_match as jm
from outer import PHOTOS


SOLUTION = Path(__file__).with_name("juno_calibration.json")


def sites(sun, step):
    lat, lon = np.mgrid[-22.:66.:step, -44.:43.:step]
    up = jc.radial(lat.ravel(), lon.ravel())
    return up[up @ sun > .08]


def correspondences(geometry, records, p, coarse):
    """Collect same-band stereo ties and short-baseline colour constraints."""
    up = sites(geometry.sun, .4 if coarse else .45)
    stereo, colors = [], []
    margin = 20 if coarse else 11

    def prepare(views):
        frames, images = {}, {}
        for i, c in views:
            frames[i, c] = jm.select(geometry, p, up, i, c, .35, margin)
            images[i, c] = jm.prepare(records[i], c, .65)
        return frames, images

    for c in (1, 0, 2):
        frames, images = prepare((i, c) for i in range(4))
        for i, j in jm.PAIRS:
            step = 2.5 if coarse else (1.4, 1.65, 1.9)[j-1]
            pairs = jm.match(geometry, p, up, frames, images, (i, c), (j, c), step,
                             half=8, span=7 if coarse else 5, fine=False)
            stereo.append(pairs)
    if not coarse:
        for i, step in enumerate((1.05, 1.3, 1.8, 2.25)):
            frames, images = prepare((i, c) for c in jc.CHANNELS)
            for c in (0, 2):
                colors.append(jm.match(geometry, p, up, frames, images, (i, 1), (i, c),
                                       step, half=8, span=3, fine=False))
    return np.concatenate(stereo), np.concatenate(colors) if colors else None


def illuminated_limb(geometry, records):
    """Find half-intensity crossings from dark sky into the sunlit disc."""
    rows = []
    cols = np.arange(30, 1625, 6)
    for i, image in enumerate(records):
        for k, center in enumerate(geometry.center[i]):
            rot = geometry.rotation[i, k]
            for c in jc.CHANNELS:
                rays = jc.unit(jc.detector_ray(cols, np.array([[0], [127]]), c) @ rot)
                distance = -rays @ center
                closest = center + distance[..., None] * rays
                miss = np.linalg.norm(closest, axis=-1) - jc.RADIUS
                near = (distance.max(0) > 0) & (miss.min(0) < 20) & (miss.max(0) > -20)
                if not near.any():
                    continue
                values = gaussian_filter1d(image[k, c].astype(float), 1.1, axis=0)
                for j in np.flatnonzero(near):
                    step = 1 if miss[0, j] > miss[1, j] else -1
                    line = values[::step, cols[j]]
                    edge = np.argmax(line > 55)
                    if not 6 <= edge <= 115:
                        continue
                    dark, bright = line[:edge-3].mean(), line[edge+4:edge+9].mean()
                    if dark >= 35 or bright < 110:
                        continue
                    mid = .5 * (dark + bright)
                    a = np.argmax(line >= mid)
                    if not 1 <= a <= edge + 6:
                        continue
                    y = a - 1 + (mid-line[a-1]) / (line[a]-line[a-1])
                    if step < 0:
                        y = 127 - y
                    ray = jc.unit(jc.detector_ray(cols[j], y, c) @ rot)
                    point = center - (ray @ center) * ray
                    if (point @ geometry.sun > .25 * jc.RADIUS
                            and abs(np.linalg.norm(point) - jc.RADIUS) < 60):
                        rows.append((i, k, c, (cols[j], y)))
    return np.array(rows, dtype=jm.DETECTION)


def silhouette(points):
    center, sight = points
    closest = center - jc.dot(center, sight)[:, None] * sight
    return np.linalg.norm(closest, axis=1) - jc.radius(jc.unit(closest))


def fit(geometry, stereo, limb, colors, initial):
    """Robust bundle fit with ray, radius, optical edge and band constraints."""
    left, right = (jm.rays(geometry, stereo[key]) for key in ("left", "right"))
    up = stereo["axis"]
    r = jc.radius(up)
    xyz = up * r[:, None]
    ranges = [np.linalg.norm(camera(initial)[0] - xyz, axis=1) for camera in (left, right)]
    scale = np.hypot(*ranges) / jc.FOCAL
    edge = jm.rays(geometry, limb)
    center = edge(initial)[0]
    limb_scale = np.sqrt(jc.dot(center, center) - jc.RADIUS**2) / jc.FOCAL
    if colors is not None:
        first, second = (jm.rays(geometry, colors[key]) for key in ("left", "right"))
        normal = colors["axis"]
        ground = jc.radius(normal)
        view = second(initial)[0] - normal * ground[:, None]
        color_scale = np.linalg.norm(view, axis=1) / jc.FOCAL
        view = jc.unit(view)

        def on_plane(center, ray):
            dist = (ground - jc.dot(center, normal)) / jc.dot(ray, normal)
            return center + ray * dist[:, None]

    def residual(p):
        mid, miss, _ = jc.triangulate(*left(p), *right(p))
        heights = np.linalg.norm(mid, axis=1) - r
        errors = [miss / scale, .25*heights / scale, p / jc.PRIOR,
                  .63*silhouette(edge(p)) / limb_scale]
        if colors is not None:
            delta = on_plane(*first(p)) - on_plane(*second(p))
            across = delta - jc.dot(delta, view)[:, None]*view
            errors.append(.72 * (across / color_scale[:, None]).ravel())
        return np.concatenate(errors)

    result = least_squares(residual, initial, loss="soft_l1", f_scale=.16, max_nfev=40)
    if not result.success or not np.isfinite(result.x).all():
        raise ValueError(f"Camera fit failed. {result.message}")
    return result.x


def held_out(up, *, registration=False):
    """Exclude whole blocks as well as the two independent relief checks."""
    lat, lon = jc.angles(up)
    width = 4 if registration else 3
    blocks = (np.floor(lat/width) + 2*np.floor(lon/width)) % 5
    dome = np.hypot(lat-.5, lon-1.5) < 10
    tros = np.hypot(lat-11.14, lon+27.26) < 3
    return (blocks == 0) | dome | tros


def subset(pairs, stride):
    kept = ~held_out(pairs["axis"]) & (pairs["score"] > .8)
    return pairs[kept][::stride]


def camera_solution(geometry, records):
    limb = illuminated_limb(geometry, records)
    test = np.arange(len(limb)) % 4 == 0
    p = np.zeros_like(jc.PRIOR)
    for coarse in (True, False):
        stereo, colors = correspondences(geometry, records, p, coarse)
        train = subset(stereo, 8)
        color = subset(colors, 24) if colors is not None else None
        print(f"{len(train)} stereo ties, {len(limb)-test.sum()} limb samples, "
              f"{0 if color is None else len(color)} band constraints", flush=True)
        p = fit(geometry, train, limb[~test], color, p)
    check = stereo[held_out(stereo["axis"])]
    left, right = (jm.rays(geometry, check[key]) for key in ("left", "right"))
    edge = jm.rays(geometry, limb[test])
    for name, params in (("Nominal", np.zeros_like(p)), ("Corrected", p)):
        _, miss, _ = jc.triangulate(*left(params), *right(params))
        report(f"{name} ray miss", abs(miss))
        report(f"{name} limb residual", abs(silhouette(edge(params))))
    return p


def report(label, distances):
    median, p90 = np.percentile(distances, [50, 90])
    print(f"{label} · {len(distances)} checks · median {median*1000:.1f} m · "
          f"90th percentile {p90*1000:.1f} m", flush=True)


def alignment_features(geometry, records, p, base):
    """Register surface texture against the exact USGS mosaic used in the game."""
    step = 3.
    latitude_count, longitude_count = base.shape
    up = sites(geometry.sun, .75)
    data = []
    for scan, record in enumerate(records):
        frames = jm.select(geometry, p, up, scan, 1, .4, 12)
        indices = np.flatnonzero(frames >= 0)
        image = jm.prepare(record, 1, .85)
        for start in range(0, len(indices), 128):
            idx = indices[start:start+128]
            f = frames[idx]
            _, a, valid = jm.patches(geometry, p, up[idx], scan, f, 1, 10, step, image)
            ticks = np.arange(-22, 23) * step
            xx, yy = np.meshgrid(ticks, ticks)
            mapped = jc.move(up[idx], xx.ravel(), yy.ravel())
            lat, lon = jc.angles(mapped)
            x = (lon % 360) * longitude_count/360 - .5
            y = (90-lat) * latitude_count/180 - .5
            b = map_coordinates(base, (y, x), mode="grid-wrap", order=1, output=np.float32)
            b = b.reshape(len(idx), len(ticks), len(ticks))

            def detail(values):
                return (values - gaussian_filter(values, (0., 3., 3.), mode="nearest")) * 5

            dx, dy, score, _, good = jm.correlate(detail(a), detail(b), b > 0, .52, .12)
            keep = good & valid.all((1, 2))
            data.append(np.column_stack((up[idx[keep]], step*dx[keep], step*dy[keep], score[keep])))
    return np.concatenate(data)


def terms(up):
    lat, lon = jc.angles(up)
    y, x = (lat - 22)/40, lon/44
    return np.stack([y**(i-j) * x**j for i in range(4) for j in range(i+1)], axis=1)


def registered(up, offset):
    """Correct the residual horizontal shift without changing a single height."""
    dx, dy = (terms(up) @ offset).T
    return jc.move(up, dx[:, None], dy[:, None])[:, 0]


def register(data):
    test = held_out(data[:, :3], registration=True)
    train = data[~test]
    basis = terms(train[:, :3])
    offset = np.zeros((basis.shape[1], 2))
    for _ in range(10):
        diff = np.linalg.norm(train[:, 3:5] - basis @ offset, axis=1)
        weight = np.sqrt((train[:, 5]-.40) / (1 + (diff/2.)**2))[:, None]
        offset = np.linalg.lstsq(weight*basis, weight*train[:, 3:5], rcond=None)[0]
    actual = data[test, 3:5]
    predicted = terms(data[test, :3]) @ offset
    report("Initial map offset", np.linalg.norm(actual, axis=1))
    report("Registered map offset", np.linalg.norm(actual - predicted, axis=1))
    return offset


def alignment_solution(geometry, records, camera, outer, fetch):
    spec = PHOTOS["ganymede"]
    path = source_path(outer, spec.url, spec.sha256, fetch)
    limit = Image.MAX_IMAGE_PIXELS
    try:
        Image.MAX_IMAGE_PIXELS = 140_000_000
        with Image.open(path) as image:
            base = np.array(image)
    finally:
        Image.MAX_IMAGE_PIXELS = limit
    return register(alignment_features(geometry, records, camera, base))


def read_solution(path=SOLUTION):
    doc = json.loads(path.read_text(encoding="utf-8"))
    camera = np.array(doc["camera_px"], dtype=float)
    offset = np.array(doc["registration_km"], dtype=float)
    if (camera.shape != jc.PRIOR.shape or offset.shape != (10, 2)
            or not np.isfinite(camera).all() or not np.isfinite(offset).all()):
        raise ValueError("Unexpected JunoCam calibration")
    return camera, offset


def write_solution(camera, offset, path):
    data = {"camera_px": camera.tolist(), "registration_km": offset.tolist()}
    path.write_text(json.dumps(data, indent=2, allow_nan=False) + "\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=jc.CACHE)
    parser.add_argument("--outer", type=Path, default=jc.ROOT / "target/terrain-outer")
    parser.add_argument("--out", type=Path, default=SOLUTION)
    parser.add_argument("--fetch", action="store_true", help="download missing source products")
    args = parser.parse_args()
    geometry, records = jc.load(args.cache, args.fetch)
    camera = camera_solution(geometry, records)
    offset = alignment_solution(geometry, records, camera, args.outer, args.fetch)
    write_solution(camera, offset, args.out)


if __name__ == "__main__":
    main()
