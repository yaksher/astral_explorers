"""Local JunoCam correspondences on the Ganymede reference figure."""

import numpy as np
from scipy.fft import irfft2, next_fast_len, rfft2
from scipy.ndimage import gaussian_filter, map_coordinates, spline_filter, spline_filter1d

import junocam as jc


# The first and fourth scans have no useful overlap.
PAIRS = ((0, 1), (0, 2), (1, 2), (1, 3), (2, 3))
DETECTION = np.dtype([("scan", "i4"), ("frame", "i4"), ("band", "i4"), ("xy", "f8", 2)])
MATCH = np.dtype([("left", DETECTION), ("right", DETECTION), ("site", "u4"),
                  ("axis", "f8", 3), ("score", "f8"), ("contrast", "f8")])


def select(geometry, p, up, scan, band, min_cos=.36, margin=8):
    """Choose the most central visible strip. Discard dark detector edges."""
    frame = np.full(len(up), -1)
    best = np.full(len(up), margin, dtype=float)
    xyz = up * jc.radius(up)[:, None]
    for k, center in enumerate(geometry.center[scan]):
        rot = geometry.rotation[scan, k]
        # Cull most of the globe before applying the lens correction.
        depth = xyz @ rot[2] - center @ rot[2]
        row = xyz @ rot[1] - center @ rot[1]
        offset = jc.FOCAL * row + (jc.CY[band] - 63.5) * depth
        idx = np.flatnonzero(np.abs(offset) < 112 * depth)
        delta = xyz[idx] - center
        good = -jc.dot(up[idx], jc.unit(delta)) > min_cos
        idx = idx[good]
        ray = delta[good] @ rot.T
        x, y = jc.to_detector(ray, scan, k, band, p).T
        quality = 63.5 - np.abs(y - 63.5)
        ok = (x > 25 + margin) & (x < 1628 - margin) & (quality > best[idx])
        frame[idx[ok]] = k
        best[idx[ok]] = quality[ok]
    return frame


def prepare(record, band, sigma=.6):
    """Cubic B-spline coefficients with a validity margin at frame boundaries."""
    clean = gaussian_filter(record[:, band].astype(np.float32), (0, sigma, sigma))
    return spline_filter(clean.reshape(-1, jc.WIDTH), order=3, output=np.float32)


def coordinates(geometry, p, up, scan, frame, band, half, step):
    """Evaluate the exact lens at nine points and interpolate a small patch."""
    offsets = np.array([[0, 0], [-1, 0], [1, 0], [0, -1], [0, 1],
                        [-1, -1], [1, -1], [-1, 1], [1, 1]]) * half * step
    grid = jc.move(up, *offsets.T)
    uv = jc.project(geometry, p, scan, frame, band, grid)
    z, west, east, south, north, sw, se, nw, ne = np.moveaxis(uv, 1, 0)
    x = (np.arange(-half, half + 1) / half)[None, None, :]
    y = x.transpose(0, 2, 1)

    def axis(j):
        def term(a):
            return a[:, j, None, None]

        return (term(z) + .5*x*(term(east-west) + x*term(east+west-2*z))
                + .5*y*(term(north-south) + y*term(north+south-2*z)) + .25*x*y*term(sw+ne-se-nw))

    return z, axis(0), axis(1)


def patches(geometry, p, up, scan, frame, band, half, step, coefficients):
    xy, u, v = coordinates(geometry, p, up, scan, frame, band, half, step)
    valid = (u > 26) & (u < 1628) & (v > 2) & (v < 125)
    y = frame[:, None, None] * jc.HEIGHT + v
    values = map_coordinates(coefficients, (y, u), order=3, mode="nearest", prefilter=False)
    return xy, values, valid


def boxsum(x, width):
    prefix = np.pad(np.cumsum(np.cumsum(x, axis=1), axis=2), ((0, 0), (1, 0), (1, 0)))
    return (prefix[:, width:, width:] - prefix[:, :-width, width:]
            - prefix[:, width:, :-width] + prefix[:, :-width, :-width])


def correlate(template, search, valid, threshold=.72, separation=.05):
    """Normalized correlation at every fully covered translation in a batch."""
    k, n = template.shape[1], search.shape[1]
    size = (next_fast_len(n),) * 2
    a, b = template.astype(float), search.astype(float)
    a -= a.mean((1, 2), keepdims=True)
    b -= b.mean((1, 2), keepdims=True)
    cross = rfft2(b, s=size) * np.conj(rfft2(a, s=size))
    # The valid region requires no zero padding beyond the search image.
    cov = irfft2(cross, s=size)[:, :n-k+1, :n-k+1]
    variance = boxsum(b*b, k) - (boxsum(b, k)/k)**2
    norm = np.sqrt((a*a).sum((1, 2), keepdims=True) * variance.clip(0))
    scores = cov / norm.clip(1e-8)
    scores[(norm < 6*k*k) | (boxsum(valid.astype(int), k) < k*k)] = -2
    row = np.arange(len(a))
    peak_index = scores.reshape(len(a), -1).argmax(1)
    y, x = np.unravel_index(peak_index, scores.shape[1:])
    peak = scores[row, y, x]
    keep = (peak >= threshold) & (x > 0) & (x < n-k) & (y > 0) & (y < n-k)
    y, x = y.clip(1, n-k-1), x.clip(1, n-k-1)

    def offset(du, dv):
        lo = scores[row, y-dv, x-du]
        hi = scores[row, y+dv, x+du]
        return .5 * (hi - lo) / (2*peak - hi - lo).clip(1.e-7)

    dx = x - (n-k)/2 + offset(1, 0)
    dy = y - (n-k)/2 + offset(0, 1)
    # A second peak with a similar score makes the location ambiguous.
    ii, jj = np.indices(scores.shape[1:])
    scores[(abs(ii-y[:, None, None]) <= 2) & (abs(jj-x[:, None, None]) <= 2)] = -2
    gap = peak - scores.max((1, 2))
    return dx, dy, peak, gap, keep & (gap > separation)


def refine(template, search, dx, dy):
    """Refine subpixel shifts with a normalized Lucas–Kanade fit."""
    count, k, _ = template.shape
    batch, y, x = np.ogrid[:count, :k, :k]
    weight = np.exp(-1.35 * (((x-k//2)/(k//2))**2 + ((y-k//2)/(k//2))**2))
    weight /= weight.sum()

    def inner(a, b):
        return (weight*a*b).sum((1, 2), keepdims=True)

    def normalize(values):
        a = values - inner(values, 1.)
        return a / np.sqrt(inner(a, a).clip(.5))

    target = normalize(template)
    gx, gy = np.gradient(target, axis=(2, 1))

    def project(g):
        return g - inner(g, 1) - target*inner(g, target)

    gx, gy = project(gx), project(gy)
    xx, xy, yy = inner(gx, gx), inner(gx, gy), inner(gy, gy)
    det = (xx*yy - xy*xy).clip(.0001)
    dx, dy = dx[:, None, None], dy[:, None, None]
    u, v = dx.copy(), dy.copy()
    width = search.shape[-1]
    margin = (width - k) // 2
    coeff = spline_filter1d(spline_filter1d(search, order=3, axis=1), order=3, axis=2)
    for _ in range(3):
        coords = np.broadcast_arrays(y + margin + v + batch*width, x + margin + u)
        sample = map_coordinates(coeff.reshape(-1, width), coords, order=3,
                                 mode="nearest", prefilter=False)
        other = normalize(sample)
        error = target - other
        rx, ry = inner(gx, error), inner(gy, error)
        u += .72 * ((rx*yy - ry*xy)/det).clip(-.23, .23)
        v += .72 * ((ry*xx - rx*xy)/det).clip(-.23, .23)
    keep = (abs(u-dx) < .51) & (abs(v-dy) < .51) & (det > .0008)
    return u.ravel(), v.ravel(), inner(target, other).ravel(), keep.ravel()


def match(geometry, p, up, frames, images, left, right, step, *,
          half=7, span=4, threshold=.72, fine=True):
    """Return same-site feature pairs in the original detector coordinates."""
    i, c = left
    j, d = right
    f, g = frames[left], frames[right]
    sites = np.flatnonzero((f >= 0) & (g >= 0))
    blocks = []
    for start in range(0, len(sites), 192):
        ix = sites[start:start + 192]
        uv, a, valid = patches(geometry, p, up[ix], i, f[ix], c, half, step, images[left])
        _, b, support = patches(geometry, p, up[ix], j, g[ix], d, half+span, step, images[right])
        dx, dy, score, _, keep = correlate(a, b, support, threshold)
        keep &= valid.all((1, 2))
        if fine and np.any(keep):
            offsets = refine(a[keep], b[keep], dx[keep], dy[keep])
            dx[keep], dy[keep], score[keep], keep[keep] = offsets
        if not np.any(keep):
            continue
        sites_kept = ix[keep]
        target = jc.move(up[sites_kept], dx[keep, None]*step, dy[keep, None]*step)
        xy = jc.project(geometry, p, j, g[sites_kept], d, target)[:, 0]
        pairs = np.empty(len(sites_kept), dtype=MATCH)
        for name, scan, band, samples in (("left", i, c, uv[keep]), ("right", j, d, xy)):
            pairs[name]["scan"] = scan
            pairs[name]["frame"] = frames[scan, band][sites_kept]
            pairs[name]["band"] = band
            pairs[name]["xy"] = samples
        pairs["site"] = sites_kept
        pairs["axis"] = up[sites_kept]
        pairs["score"] = score[keep]
        pairs["contrast"] = a[keep].std((1, 2))
        blocks.append(pairs)
    return np.concatenate(blocks) if blocks else np.empty(0, MATCH)


def rays(geometry, detections):
    """Precompute the quantities that remain fixed while fitting the camera."""
    scan, frame, band = (detections[key] for key in ("scan", "frame", "band"))
    d = jc.detector_ray(*detections["xy"].T, band)
    origin = geometry.center[scan, frame]
    matrix = geometry.rotation[scan, frame]

    def corrected(p):
        sight = jc.adjust(d, scan, frame, band, p)
        return origin, jc.unit(np.einsum("nji,nj->ni", matrix, sight))

    return corrected
