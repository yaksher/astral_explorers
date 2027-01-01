"""Project a complete double-precision star catalogue and check native KFR v25 replays."""
import argparse
import math
from pathlib import Path
import struct
import subprocess
import zlib

import numpy as np
from PIL import Image


def catalogue():
    # Enumerate the entire shell once. No shader neighbourhood, ray distance,
    # hemisphere selection or cube face selection enters the reference.
    cells = np.indices((82, 82, 82), dtype=np.int32).reshape(3, -1).T - 41
    x, y, z = cells.astype(np.uint32).T
    h = x * 0x8DA6B343 ^ y * 0xD8163841 ^ z * 0xCB1AB31F ^ 0x92E91DAB
    h = (h ^ (h >> 16)) * 0x7FEB352D
    h = (h ^ (h >> 15)) * 0x846CA68B
    h ^= h >> 16
    jitter = np.column_stack([h >> i & 1023 for i in (0, 10, 20)])
    stars = cells + (jitter + .5) / 1024
    keep = abs((stars**2).sum(axis=1) - 1600) <= 24
    h = h[keep]
    light = (h ^ (h >> 13)) * 0x9E3779B9
    power = ((light >> 16) / 65535.)**6
    tint = (light & 65535)[:, None] / 65535.
    rgb = (1 - tint) * [.74, .85, 1] + tint * [1, .84, .67] + .13 * (1 - abs(2 * tint - 1))
    return stars[keep], (.56 + .26 * power), rgb * (.09 + .97 * power[:, None])


def axes(yaw, pitch):
    a, b = map(math.radians, (yaw, pitch))
    right = [math.sin(a), -math.cos(a), 0]
    forward = [math.cos(a) * math.cos(b), math.sin(a) * math.cos(b), math.sin(b)]
    return np.array([right, np.cross(right, forward), forward])


def visits(width, height, fov):
    """Count shader loop iterations on a centred lens. No GPU timing."""
    focal = height / (2 * math.tan(math.radians(fov / 2)))
    scale = np.clip(math.sqrt(height / 900), 1., 2.)

    # Maximise .34 q + disk sqrt(1-q²), q the absolute ray component.
    # At least one q >= 1/sqrt(3). Its maximum may be at this endpoint.
    disk = 40.31 * min(.04, 3 * scale / focal)
    peak = math.hypot(.34, disk)
    major = peak if .34 / peak >= 1 / math.sqrt(3) else .34 / math.sqrt(3) + disk * math.sqrt(2/3)
    bound = (math.ceil(2 * peak) + 1)**2 * (math.ceil(2 * major) + 1)
    counts = np.zeros(bound + 1, dtype=np.int64)
    for start in range(0, height, 64):
        y, x = np.mgrid[start:min(start + 64, height), :width]
        rays = np.stack((x + .5 - width / 2, height / 2 - y - .5, np.full(x.shape, focal)), -1)
        distance = np.linalg.norm(rays, axis=-1, keepdims=True)
        direction = (rays @ axes(17, 22)) / distance
        point = direction * 40
        radius = 40.31 * np.minimum(.04, 3 * scale / distance)
        half = .34 * abs(direction) + radius * np.sqrt(np.maximum(0, 1 - direction**2))
        cells = np.floor(point + half) - np.floor(point - half) + 1
        counts += np.bincount(cells.prod(axis=-1).astype(int).ravel(), minlength=bound + 1)
    mean = counts @ np.arange(bound + 1) / counts.sum()
    p99 = np.searchsorted(counts.cumsum(), .99 * counts.sum())
    print(f'{width}x{height} {fov:3} degrees: mean {mean:.3f}, p99 {p99}, '
          f'peak {np.flatnonzero(counts)[-1]}, bound {bound}')


def packet(camera, side, focal, flight=False, shift=0):
    # Empty draw batches isolate the production background. Give the chart
    # an airless receiver and put the separate flight corona behind the lens.
    s = [0.] * 92
    s[:7] = [side, side, 1 if flight else 2, 0, 0, side, side]
    s[35:39] = [0, 0, -10, 1]
    if flight:
        s[9:13] = [1, 1, 2, 1]
        s[20:23] = [shift, -2 * shift, shift]
        s[23:32] = [0, 0, 1, 1, 0, 0, 0, -1, 0]
        s[32:35] = [side / 2, side / 2, focal]
        s[43:52] = (camera * np.array([[1], [-1], [1]])).ravel()
    else:
        s[16:19] = [side / 2, side / 2, focal]
        s[19:28] = camera.ravel()
        s[42] = 1
    body = struct.pack('<4s2I2fQ2I92f60x', b'KFR\x19', side, side, side, side, 0, 0, 0, *s)
    return body + struct.pack('<I', zlib.crc32(body))


def reference(stars, camera, side, focal):
    xyz, sigma, light = stars
    x, y, z = (xyz @ camera.T).T
    scale = np.clip(math.sqrt(side / 900), 1., 2.)
    # Scatter finite footprints from analytically projected star positions.
    visible = (z > 0) & (np.maximum(abs(x), abs(y)) * focal < (side / 2 + 3 * scale) * z)
    u = side / 2 + focal * x[visible] / z[visible]
    v = side / 2 - focal * y[visible] / z[visible]
    extent = math.ceil(3 * scale)
    grid = np.arange(-extent, extent + 1)
    i = np.floor(u).astype(int)[:, None, None] + grid[None, :, None]
    j = np.floor(v).astype(int)[:, None, None] + grid[None, None, :]
    d2 = (i + .5 - u[:, None, None])**2 + (j + .5 - v[:, None, None])**2
    distance = np.sqrt((i + .5 - side / 2)**2 + (j + .5 - side / 2)**2 + focal**2)
    support = np.minimum(3 * scale, .04 * distance)
    t = np.clip((1 - d2 / support**2) / .28, 0, 1)
    core = np.exp(-.5 * d2 / (scale * sigma[visible, None, None])**2)
    value = core * t**2 * (3 - 2 * t) * np.minimum(1, distance / (360 * scale))
    rgb = value[..., None] * light[visible, None, None, :]
    expected = np.zeros((side + 4 * extent, side + 4 * extent, 3))
    np.add.at(expected, (j + 2 * extent, i + 2 * extent), rgb)
    return np.rint(255 * expected[2*extent:-2*extent, 2*extent:-2*extent].clip(0, 1))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    stars = catalogue()
    print(f'{len(stars[0])} directions')
    if not 11000 < len(stars[0]) < 13000:
        raise ValueError('unexpected star density')

    def check(name, yaw, pitch=0, side=768, focal=384., **settings):
        camera = axes(yaw, pitch)
        kfr = args.output / (name + '.kfr')
        png = kfr.with_suffix('.png')
        kfr.write_bytes(packet(camera, side, focal, **settings))
        subprocess.run([args.binary.resolve(), '--replay-frame', kfr, png], check=True)
        with Image.open(png) as image:
            actual = np.array(image.convert('RGB'), dtype=np.int16)
        diff = abs(actual - reference(stars, camera, side, focal))
        dark = np.mean(np.max(actual, axis=2) == 0)
        print(f'{name:16}  black {dark:7.3%}  max error {diff.max():g}  '
              f'RMS {np.mean(diff**2)**.5:.5f}', flush=True)
        if diff.max() > 2 or dark < .70 or np.max(actual) < 60:
            raise ValueError(f'check {name}')
        return actual

    # Six axis views cover the sphere. Interleaved views place the joins
    # inside the image, including the former z=0 split and a cube corner.
    start = check('yaw-0', 0)
    for yaw in range(45, 360, 45):
        check(f'yaw-{yaw}', yaw)
    # sin(2*pi) leaves a small nonzero component in the submitted basis.
    turn = abs(start - check('turn', 360))
    print(f'full turn: {np.count_nonzero(turn)} channels differ by at most {turn.max()}')
    if turn.max() > 1 or not np.array_equal(start, check('repeat', 0)):
        raise ValueError('full turn or repeat changed the sky')
    for pitch in (-90, 90, math.degrees(math.atan(1 / math.sqrt(2)))):
        check(f'pitch-{pitch:.2f}', 45, pitch)
    chart = check('tilted', 27, 58)
    flight = check('flight', 27, 58, flight=True)
    moved = check('moved', 27, 58, flight=True, shift=1e7)
    if not np.array_equal(flight, moved) or np.max(abs(flight - chart)) > 1:
        raise ValueError('inertial alignment or translation')
    for fov in (20, 60, 160):
        image = check(f'fov-{fov}', 17, 22, focal=384 / math.tan(math.radians(fov / 2)))
        centre = image[320:448, 320:448]
        print(f'central 128 square: {np.count_nonzero(centre.max(axis=2))} lit, '
              f'peak {centre.max()}')
        for size in ((1440, 900), (3456, 2234)):
            visits(*size, fov)
    check('small', 0, side=384, focal=192)
    check('retina', 0, side=1536, focal=768)

    # Follow a pan of one pixel at the optical axis in 1/8-pixel steps.
    # Track the flux of bright stars in fixed 11x11 windows, excluding
    # crowded stars and borders so no neighbour enters during the move.
    xyz, _, light = stars
    x, y, z = (xyz @ axes(0, 0).T).T
    pos = np.column_stack((384 * (1 + x / z), 384 * (1 - y / z)))
    targets = [p.astype(int) for p in pos[(z > 0) & (light.max(axis=1) > .45)
                                          & (abs(pos - 384).max(axis=1) < 300)]
               if (abs(pos[z > 0] - p).max(axis=1) < 11).sum() == 1]
    if len(targets) < 20:
        raise ValueError('too few isolated stars')

    def flux(image):
        return [image[y-5:y+6, x-5:x+6].sum() for x, y in targets]

    previous = start
    samples = [flux(start)]
    peak = 0
    for i in range(1, 9):
        current = check(f'pan-{i}', math.degrees(math.atan(i / (8 * 384))))
        change = np.max(abs(current - previous)[192:-192, 192:-192])
        samples.append(flux(current))
        peak = max(peak, change)
        if change > 40:
            raise ValueError(f'abrupt pan step {i}, peak channel delta {change}')
        previous = current
    spread = np.ptp(samples, axis=0) / np.mean(samples, axis=0)
    print(f'{len(targets)} isolated stars, maximum flux range {spread.max():.3%}, '
          f'peak per-step channel change {peak}')
    if not np.all(spread < .03):
        raise ValueError('unstable point brightness')


if __name__ == '__main__':
    main()
