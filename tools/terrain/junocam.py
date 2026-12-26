"""JunoCam PJ34 observation geometry. Distances here are in kilometres.

See content/terrain/ganymede.md for the calibration, sources and checks.
The SPICE dependency is needed only to reconstruct the geometry from PDS.
"""

from dataclasses import dataclass
from pathlib import Path
import re

import numpy as np
from scipy.spatial.transform import Rotation

from juno_products import FRAMES, KERNELS, products


ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / "target/terrain-juno"
FRAME_COUNT = 28
HEIGHT, WIDTH = 128, 1648
CHANNELS = (0, 1, 2)  # Blue, green, red in the archived RDRs.
# NAIF juno_junocam_v03.ti, full-width detector, origin at top left.
FOCAL = 10.95637 / .0074
CX = 814.21
CY = np.array([158.48, 3.48, -151.52])
K1, K2 = -5.9624209455667325e-8, 2.7381910042256151e-14
RADIUS = 2631.2  # Stock game and NAIF pck00010.tpc reference sphere.
AXES = np.array([2633.40, 2632.04, 2631.59])  # GALA equilibrium figure.
# Standard deviations in equivalent detector pixels. These penalize large
# corrections in a weakly constrained camera fit. They are modelling choices.
PRIOR = np.array([
    12., 12., 12., *([6.] * 4),      # camera alignment, per-scan timing
    8., 6., 4., 4., 4.,               # scale, radial terms, B/R magnification
    1., 1., 1., 1., .4,                # B/R offsets, timing drift
    *([3.] * 8), *([.05] * 4),        # scan yaw, roll, relative timing drift
    2., 2., 2., 1., 1., 1.,           # decentring and detector geometry
    *([1.] * 4), *([2.] * 16), *([1.] * 4),  # scale and slow pointing drift
    .45, .45,                         # residual strip scale across rows
])


def dot(a, b):
    return np.einsum("...i,...i->...", a, b)


def unit(vector):
    return vector / np.sqrt(dot(vector, vector))[..., None]


def radial(lat, lon):
    lat, lon = np.broadcast_arrays(np.deg2rad(lat), np.deg2rad(lon))
    return np.stack((np.cos(lat) * np.cos(lon), np.cos(lat) * np.sin(lon), np.sin(lat)), -1)


def angles(up):
    return np.rad2deg(np.arcsin(up[..., 2].clip(-1, 1))), np.rad2deg(np.arctan2(up[..., 1], up[..., 0]))


def tangent(up):
    """Local east and north on the observed, non-polar part of Ganymede."""
    east = unit(np.stack((-up[..., 1], up[..., 0], np.zeros(up.shape[:-1])), -1))
    return east, np.cross(up, east)


def move(up, dx, dy):
    """Move along the tangent plane, then normalize. One or more samples per point."""
    east, north = tangent(up)
    return unit(up[:, None] * RADIUS + east[:, None] * dx[..., None] + north[:, None] * dy[..., None])


def radius(up):
    return 1 / np.linalg.norm(up / AXES, axis=-1)


@dataclass
class Geometry:
    center: np.ndarray      # [observation, frame, 3] in IAU_GANYMEDE
    rotation: np.ndarray    # [observation, frame, 3, 3] body to camera
    sun: np.ndarray         # direction for the illumination cutoff


def load(cache=CACHE, fetch=False):
    """Form the 112 camera poses and open the four big-endian PDS records."""
    import spiceypy as spice

    paths = products(cache, fetch)
    centers = np.empty((len(FRAMES), FRAME_COUNT, 3))
    rotations = np.empty((*centers.shape, 3))
    records = []
    with spice.KernelPool([str(paths[Path(k).name]) for k in KERNELS]):
        for i, stem in enumerate(FRAMES):
            label = paths[stem + ".LBL"].read_text(encoding="ascii")
            fields = dict(re.findall(r'(?m)^\s*(\w+)\s*=\s*"?([^"\s]+)', label))
            start = spice.scs2e(-61, fields["SPACECRAFT_CLOCK_START_COUNT"])
            step = float(fields["INTERFRAME_DELAY"]) + .001
            mid = .06188 + float(fields["EXPOSURE_DURATION"]) / 2000
            if i == 0:
                sun = spice.spkpos("Sun", start, "IAU_GANYMEDE", "LT+S", "GANYMEDE")[0]
            for k in range(FRAME_COUNT):
                et = start + (mid + k * step)
                pos, delay = spice.spkpos("GANYMEDE", et, "J2000", "LT+S", "JUNO")
                # Camera sees Ganymede at light departure, with the spacecraft
                # attitude at reception. Use the same apparent direction for both.
                ref = spice.pxform("J2000", "IAU_GANYMEDE", et - delay)
                view = spice.pxform("J2000", "JUNO_JUNOCAM", et)
                centers[i, k] = -ref @ pos
                rotations[i, k] = view @ ref.T
            data = np.memmap(paths[stem + ".IMG"], dtype=">u2", mode="r")
            records.append(data.reshape(FRAME_COUNT, len(CHANNELS), HEIGHT, WIDTH))
    return Geometry(centers, rotations, unit(sun)), records


def distortion(r2):
    return 1 + r2 * (K1 + K2 * r2)


def detector_ray(x, y, band):
    """Nominal pinhole ray with z = 1 after removing the IK radial distortion."""
    a, b = np.broadcast_arrays(x - CX, y - CY[band])
    p, q = a, b
    for _ in range(6):
        scale = distortion(p * p + q * q)
        p, q = a / scale, b / scale
    return np.stack((p / FOCAL, q / FOCAL, np.ones_like(p)), axis=-1)


def adjust(ray, scan, frame, band, p):
    """Fit residual optical and smooth scan errors in the nominal camera frame.

    Optical corrections share parameters across scans. Fit smooth drift in
    frame number instead of freely steering each strip to match the ground.
    The final two terms account for a repeatable trend within each
    128-row filter strip. These use the original distorted detector row.
    """
    x, y = ray[..., 0], ray[..., 1]
    u, v = x * FOCAL / 800, y * FOCAL / 800
    r2 = u * u + v * v
    blue, red = band == 0, band == 2
    row = (y * FOCAL * distortion((x*x + y*y) * FOCAL**2) + CY[band] - 63.5) / 64
    scale = ((p[35 + scan] + p[7] + p[10] * blue + p[11] * red) / FOCAL
             + (p[8] + p[9] * r2) * r2 / 800)
    dx = (p[12] * blue + p[13] * red + p[29] * (r2 + 2*u*u) + 2*p[30]*u*v
          + p[31]*v + p[32]*v*v + p[59]*u*row)
    dy = (p[14] * blue + p[15] * red + p[30] * (r2 + 2*v*v) + 2*p[29]*u*v
          + p[33]*u + p[34]*v + p[60]*row)
    x, y = x + x * scale + dx / FOCAL, y + y * scale + dy / FOCAL
    t = (frame - 10) / 8
    pitch = (p[39 + scan]*t*t + p[3 + scan] + (frame - 10)*(p[16] + p[25 + scan])) / FOCAL
    yaw = (p[43 + scan]*t + p[47 + scan]*t*t + p[17 + scan]) / FOCAL
    roll = (p[51 + scan]*t + p[55 + scan]*t*t + p[21 + scan]) / FOCAL
    aligned = np.stack((x + yaw - roll*y, y + roll*x - pitch, 1 + pitch*y - yaw*x), -1)
    return aligned @ Rotation.from_rotvec(p[:3] / FOCAL).as_matrix().T


def to_detector(direction, scan, frame, band, p):
    """Invert the small angular correction and apply the original distortion."""
    ideal = direction[..., :2] / direction[..., 2, None]
    estimate = np.ones_like(direction, dtype=float)
    estimate[..., :2] = ideal
    for _ in range(4):
        ray = adjust(estimate, scan, frame, band, p)
        estimate[..., :2] += ideal - ray[..., :2] / ray[..., 2, None]
    x, y = estimate[..., 0] * FOCAL, estimate[..., 1] * FOCAL
    ratio = distortion(x*x + y*y)
    return np.stack((x * ratio + CX, y * ratio + CY[band]), axis=-1)


def project(geometry, p, scan, frame, band, directions):
    """Local map coordinates [patch, point, 3] to detector columns and rows."""
    xyz = directions * radius(directions)[..., None]
    delta = xyz - geometry.center[scan, frame, None]
    ray = np.einsum("nij,naj->nai", geometry.rotation[scan, frame], delta)
    return to_detector(ray, scan, frame[:, None], band, p)


def triangulate(a, u, b, v):
    """Closest point midpoint, signed ray miss and sine of convergence angle."""
    # Only distinct passes provide sufficient parallax. A same-scan band
    # correspondence constrains the camera, never the elevation.
    direction = np.cross(u, v)
    sine = np.linalg.norm(direction, axis=-1)
    if np.any(sine < 1.e-5):
        raise ValueError("Inadequate stereo convergence")
    delta = b - a
    uv = dot(u, v)
    t = (dot(delta, u) - uv * dot(delta, v)) / (sine * sine)
    s = uv * t - dot(delta, v)
    mid = .5 * (a + u * t[..., None] + b + v * s[..., None])
    return mid, dot(direction, delta) / sine, sine
