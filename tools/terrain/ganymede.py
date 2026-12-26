"""Recover Ganymede relief from JunoCam PJ34. See content/terrain/ganymede.md."""

import argparse
from itertools import combinations
from pathlib import Path

import numpy as np

import junocam as jc
import juno_match as jm
import register_juno as reg


WIDTH = 1024
SUBDIVISIONS = 3


def sites(sun):
    """Three posts per axis in each candidate cell, before registration."""
    width = WIDTH*SUBDIVISIONS
    step = 360/width
    lat = 90 - (np.arange(width//2) + .5)*step
    lon = (np.arange(width) + .5)*step - 180
    la = lat[(lat > -26) & (lat < 67)]
    lo = lon[(lon > -48) & (lon < 50)]
    up = jc.radial(la[:, None], lo).reshape(-1, 3)
    return up[up @ sun > .09]


def correspondences(geometry, records, p):
    """Work on one filter at a time, discarding image buffers between bands."""
    up = sites(geometry.sun)
    for c in jc.CHANNELS:
        frames = {(i, c): jm.select(geometry, p, up, i, c) for i in range(len(records))}
        images = {(i, c): jm.prepare(record, c) for i, record in enumerate(records)}
        for i, j in jm.PAIRS:
            step = (1.18, 1.46, 1.93)[j - 1]
            ties = jm.match(geometry, p, up, frames, images, (i, c), (j, c), step,
                            half=7 if j < 3 else 8)
            yield i, j, c, ties
        del frames, images


def detrend(detections, location, score, height):
    """Remove smooth residual camera drift, retaining local relief in km."""
    u, v = detections["xy"].T
    x = (u - jc.CX) / 800
    k = (detections["frame"] - 10 + (v - 63.5)/115) / 10
    basis = np.stack((np.ones_like(x), x, k, x*x, x*k, k*k), axis=1)
    # The broad dome in particular must not become part of the correction.
    fit = ~reg.held_out(location)
    trend = np.zeros_like(height)
    for _ in range(7):
        weight = (score - .69)*fit / (1 + ((height-trend)/.75)**2)
        normal = basis.T @ (basis * weight[:, None])
        coef = np.linalg.solve(normal + .1*np.eye(6), basis.T @ (weight*height))
        trend = basis @ coef
    return height - trend


def triangulate(geometry, camera, shift, ties):
    """Measure a single same-band scan pair and its geometric sensitivity."""
    a, u = jm.rays(geometry, ties["left"])(camera)
    b, v = jm.rays(geometry, ties["right"])(camera)
    xyz, miss, sine = jc.triangulate(a, u, b, v)
    axis = jc.unit(xyz)
    km = np.linalg.norm(xyz, axis=1) - jc.radius(axis)
    scale = np.sqrt(jc.dot(a-xyz, a-xyz) + jc.dot(b-xyz, b-xyz)) / jc.FOCAL
    keep = ((sine > .22) & (abs(km) < 4.5) & (ties["score"] > .795)
            & (abs(miss) < .18*scale))
    kept = ties[keep]
    location = reg.registered(axis[keep], shift)
    height = detrend(kept["left"], location, kept["score"], km[keep])
    return kept["site"], height, scale[keep]/sine[keep], location


def band_consensus(h):
    """Combine a pair's colour channels. Do not count them as different baselines."""
    valid = np.isfinite(h).sum(axis=1) >= 2
    z = np.full(len(h), np.nan)
    values = h[valid]
    spread = np.nanmax(values, axis=1) - np.nanmin(values, axis=1)
    z[valid] = np.where(spread <= .5, np.nanmedian(values, axis=1), np.nan)
    return z


def combine_bands(bands):
    """Collect the accepted heights, parallax sensitivities and directions."""
    index, z, scale, axis = (np.concatenate(data) for data in zip(*bands))
    site, row = np.unique(index, return_inverse=True)
    band = np.repeat(jc.CHANNELS, [len(data[0]) for data in bands])
    grid = np.full((len(site), len(jc.CHANNELS)), np.nan)
    grid[row, band] = z
    height = band_consensus(grid)
    ok = np.isfinite(height)
    sensitivity = np.bincount(row, scale) / np.bincount(row)
    locations = np.stack([np.bincount(row, a) for a in axis.T], axis=1)
    return site[ok], height[ok], sensitivity[ok], jc.unit(locations[ok])


def combine_pairs(pairs, size):
    """Resolve conflicting baselines and weight consistent results by parallax."""
    # For the last two scans a pixel moves the estimated height by ~13 km.
    # Reserve that pair as a cross-check, since its heights are very noisy.
    active = [result for pair, result in pairs.items() if pair != (2, 3)]
    z = np.full((len(active), size), np.nan)
    weight = np.zeros_like(z)
    for i, (site, h, sensitivity, _) in enumerate(active):
        z[i, site] = h
        weight[i, site] = 1 / sensitivity**2
    multi = np.isfinite(z).sum(axis=0) >= 2
    agree = np.zeros_like(z, dtype=bool)
    for i, j in combinations(range(len(active)), 2):
        match = abs(z[i] - z[j]) <= .6
        agree[i] |= match
        agree[j] |= match
    weight[:, multi] *= agree[:, multi]
    axis = np.zeros((size, 3))
    for w, (site, _, _, location) in zip(weight, active):
        axis[site] += w[site, None] * location
    total = weight.sum(axis=0)
    used = total > 0
    lat, lon = jc.angles(jc.unit(axis[used]))
    height = np.nansum(weight*z, axis=0)[used] / total[used]
    return lat, lon, height


def rasterize(lat, lon, z, width=WIDTH):
    """Median of corroborated sites. Require nearby support and reject spikes."""
    row = np.floor((90-lat)*(width/360)).astype(int)
    col = np.floor((lon+180)*(width/360)).astype(int)
    cells, ix, n = np.unique(row*width+col, return_inverse=True, return_counts=True)
    # Registration can move a site across a cell boundary.
    slot = np.empty_like(ix)
    slot[np.argsort(ix, kind="stable")] = np.arange(len(ix)) - np.repeat(np.cumsum(n)-n, n)
    values = np.full((len(cells), n.max(initial=1)), np.nan)
    values[ix, slot] = z
    median = np.nanmedian(values, axis=1)
    deviation = np.nanmedian(abs(values - median[:, None]), axis=1)
    good = (n >= 4) & (deviation <= .35)
    count = np.zeros((width//2, width), np.uint8)
    count.flat[cells[good]] = n[good]
    h = np.full(count.shape, np.nan)
    h.flat[cells[good]] = median[good]
    neighborhood = np.lib.stride_tricks.sliding_window_view(
        np.pad(h, 1, constant_values=np.nan), (3, 3))[count > 0]
    near = np.nanmedian(neighborhood, axis=(1, 2))
    keep = ((np.isfinite(neighborhood).sum((1, 2)) >= 4)
            & (abs(h[count > 0] - near) < .95))
    count[count > 0] *= keep
    return np.rint(np.where(count, h*1000, 0)).astype("<i2"), count


def reconstruct(geometry, records, camera, shift):
    size = len(sites(geometry.sun))
    groups = {pair: [] for pair in jm.PAIRS}
    for i, j, c, ties in correspondences(geometry, records, camera):
        result = triangulate(geometry, camera, shift, ties)
        groups[i, j].append(result)
        print(f"Scans {i+1}+{j+1}, band {c}: {len(result[0])}/{len(ties)} ties", flush=True)
    pairs = {key: combine_bands(group) for key, group in groups.items()}
    for (i, j), (index, _, scale, _) in pairs.items():
        print(f"{i+1}+{j+1}  {len(index)} sites, median sensitivity {np.median(scale):.2f} km/px")
    for a, b in combinations(pairs, 2):
        ids, i, j = np.intersect1d(pairs[a][0], pairs[b][0], return_indices=True)
        if len(ids):
            diff = abs(pairs[a][1][i] - pairs[b][1][j])*1000
            p50, p90 = np.percentile(diff, [50, 90])
            print(f"{a[0]+1}+{a[1]+1} vs {b[0]+1}+{b[1]+1}  {len(ids)} sites  "
                  f"|Δ| median {p50:.0f} m, p90 {p90:.0f} m")
    lat, lon, h = combine_pairs(pairs, size)
    print(f"Combined {len(h)} sites")
    return rasterize(lat, lon, h)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=jc.CACHE)
    parser.add_argument("--fetch", action="store_true")
    parser.add_argument("--out", type=Path, default=jc.ROOT / "content/terrain/ganymede-stereo.npz")
    args = parser.parse_args()
    heights, support = reconstruct(*jc.load(args.cache, args.fetch), *reg.read_solution())
    weights = np.sin(np.pi * (np.arange(len(heights)) + .5) / len(heights))
    fraction = np.average((support > 0).mean(axis=1), weights=weights)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    np.savez_compressed(args.out, heights_m=heights, support=support)
    print(f"{args.out}  {np.count_nonzero(support)} cells  {fraction:.3%} of surface")


if __name__ == "__main__":
    main()
