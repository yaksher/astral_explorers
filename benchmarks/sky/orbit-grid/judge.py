"""Measure grid alignment, detail, motion and the two underlying cloud fields."""
import argparse
import csv
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops

from frames import CASES, REPEAT, check_packet, sha256

# Native pixels, exclusive right/bottom. Exclude UI, craft and trajectory markers.
CROPS = {
    "orbit": (930, 226, 1200, 526),
    "orbit-panel": (2160, 570, 2800, 1210),
    "globe": (531, 244, 1011, 638),
    "globe-panel": (1300, 550, 2270, 1540),
    "nadir": (30, 130, 484, 652),
    "nadir-panel": (65, 324, 1142, 1618),
    "regional": (350, 300, 653, 650),
    "free": (15, 481, 1204, 660),
    "free-panel": (50, 1200, 2900, 1620),
    "high-orbit": (842, 270, 1210, 650),
    "cruise": (880, 270, 1210, 650),
    "far": (880, 270, 1210, 650),
    "seam": (523, 200, 900, 420),
    "swirl": (490, 207, 927, 615),
    "glide": (110, 365, 454, 635),
    "pad": (248, 102, 461, 308),
    "below": (244, 103, 690, 169),
}
LIMB = (150, 353, 570, 455)
HORIZON = {
    "free": (420, 410, 1020, 480),
    "free-panel": (983, 1022, 2473, 1196),
    "orbit": (843, 116, 1060, 293),
    "orbit-panel": (2034, 292, 2572, 731),
}
MOTION = [("orbit", "orbit-move"), ("globe", "globe-east"), ("globe", "globe-west"),
          ("seam", "seam-west"), ("seam", "seam-east"), ("orbit-panel", "orbit-move-panel"),
          ("globe-panel", "globe-east-panel")]
BOX = {key: CROPS[key.removesuffix("-" + mode)] for key, (_, mode, _) in CASES.items()
       if key.removesuffix("-" + mode) in CROPS}
BOX.update({dst: CROPS[src] for src, dst in MOTION})
BOX["orbit-turn"] = CROPS["free"]


def peak(image, axis, order):
    """Look for a screen period even after a resolution change (2–5 pixels)."""
    power = np.mean(np.diff(image, n=order, axis=axis)**2, axis=1-axis)
    if not power.sum():
        return 0., 0., 0.
    n = 8192
    lines = np.abs(np.fft.rfft(power-power.mean(), n))/power.sum()
    first = int(np.ceil(n/5))
    index = first + int(np.argmax(lines[first:]))
    # A changing pitch can spread a line across frequencies. Also measure
    # each 64 px strip separately, weighting by energy to avoid empty sky.
    strips = np.lib.stride_tricks.sliding_window_view(power, 64)[::16]
    window = np.hanning(64)
    local = strips*window
    peaks = abs(np.fft.rfft(local, 512, axis=1))[:, 103:].max(axis=1)
    return lines[index], n/index, peaks.sum()/max(local.sum(), 1e-20)


def tilted_peak(image, axis, order):
    """Allow a line to turn within a patch, independent of the global grid."""
    # The direction of the derivative always maps to x in these patches.
    power = np.diff(image if axis == 1 else image.T, n=order, axis=1)**2
    side = 64
    window = np.outer(np.hanning(side), np.hanning(side))
    x, y = np.meshgrid(np.fft.rfftfreq(side), np.fft.fftfreq(side))
    # Include near-Nyquist sampling at a slight slant even if the radial
    # frequency exceeds .5 (a square, not circular, sampling domain).
    keep = (np.hypot(x, y) >= .2) & (abs(y) <= x)
    angle = np.degrees(np.arctan2(abs(y[keep]), x[keep]))
    patches = np.lib.stride_tricks.sliding_window_view(power, (side, side))[::32, ::32]
    total = strength = degrees = 0.
    for row in patches:
        weighted = row * window
        total += weighted.sum()
        lines = np.abs(np.fft.rfft2(weighted))[:, keep]
        i = lines.argmax(axis=1)
        best = lines[np.arange(len(row)), i]
        strength += best.sum()
        degrees += best @ angle[i]
    return strength/max(total, 1e-20), degrees/max(strength, 1e-20)


def orientation(a):
    # Complete annulus. m=2 picks up a single slope, m=4 perpendicular pairs.
    h, w = a.shape
    taper = np.outer(np.hanning(h), np.hanning(w))
    p = abs(np.fft.fft2((a-a.mean())*taper))**2
    x, y = np.meshgrid(np.fft.fftfreq(w), np.fft.fftfreq(h))
    mask = (x*x+y*y >= .08**2) & (x*x+y*y < .24**2)
    band = p[mask]
    phi = np.arctan2(y[mask], x[mask])
    energy = max(band.sum(), 1e-20)
    m2, m4 = [(band*np.exp(1j*k*phi)).sum()/energy for k in (2, 4)]
    # Power lies normal to the long axis of a ridge. Angles run clockwise
    # from the screen horizontal, modulo 180 degrees.
    ridge = (np.angle(m2, deg=True)/2) % 180 - 90 if abs(m2) else 0.
    return abs(m2), abs(m4), ridge


def screen(a):
    out = {"mean": a.mean(), "contrast": a.std(),
           "edge": np.sqrt(sum(np.mean(np.diff(a, axis=i)**2) for i in range(2)))}
    out["m2"], out["m4"], out["ridge_deg"] = orientation(a)
    for axis, label in ((1, "x"), (0, "y")):
        for order in (1, 2):
            tag = f"{label}{order}"
            out["peak_"+tag], out["period_"+tag], out["local_"+tag] = peak(a, axis, order)
            out["patch_"+tag], out["tilt_"+tag] = tilted_peak(a, axis, order)
    return out


def camera(s, size):
    """Earth-fixed eye, camera rows (right, up, forward) and physical lens."""
    if s[2] == 2:
        basis = s[19:28].reshape(3, 3)
        axes = np.eye(3)
        lens = s[16:19]
        sn, cs = np.sin(s[28]), np.cos(s[28])
    else:
        basis = s[43:52].reshape(3, 3)
        axes = s[26:32].reshape(2, 3)
        axes = np.vstack((axes, s[23:26]))
        lens = s[32:35]
        sn, cs = s[52:54]
    frame = basis @ np.array([[cs, sn, 0], [-sn, cs, 0], [0, 0, 1]])
    w, h = size
    return -s[35:38] @ frame, axes @ frame, lens * [w/s[0], h/s[1], h/s[1]]


def reproject(src, dst, box, size):
    # Point on a fixed low-deck reference sphere, in metres. No renderer pixels
    # are consulted to estimate the expected displacement.
    eye, axes, (cx, cy, focal) = camera(src, size)
    l, t, r, b = box
    y, x = np.mgrid[t:b, l:r] + .5
    ray = np.stack([x-cx, cy-y, np.full_like(x, focal)], axis=-1) @ axes
    ray /= np.linalg.norm(ray, axis=-1, keepdims=True)
    along = ray @ eye
    disc = along**2 - (eye @ eye - (src[38]+2200)**2)
    if np.any(disc <= 0) or np.any(along >= 0):
        raise ValueError("Motion mask misses the near cloud shell")
    hit = eye + (-along-np.sqrt(disc))[..., None] * ray
    eye2, axes2, (cx, cy, focal) = camera(dst, size)
    u, v, z = np.moveaxis((hit-eye2) @ axes2.T, -1, 0)
    return x-.5, y-.5, cx+focal*u/z-.5, cy-focal*v/z-.5


def read_at(a, x, y):
    l, t = np.floor(x).astype(int), np.floor(y).astype(int)
    if l.min() < 0 or t.min() < 0 or l.max()+1 >= a.shape[1] or t.max()+1 >= a.shape[0]:
        raise ValueError("Outside the destination")
    u, v = x-l, y-t
    return ((1-v)*((1-u)*a[t,l]+u*a[t,l+1]) + v*((1-u)*a[t+1,l]+u*a[t+1,l+1]))


def motion(a, b, src, dst, box):
    x, y, u, v = reproject(src, dst, box, a.shape[::-1])
    start = read_at(a, x, y)
    residual = start - read_at(b, u, v)
    return {"shift": np.median(np.hypot(u-x, v-y)),
            "still_rms": np.sqrt(np.mean((start-read_at(b, x, y))**2)),
            "tracked_rms": np.sqrt(np.mean(residual**2)),
            "tracked_p95": np.percentile(abs(residual), 95)}


def compare(key, original, image, out):
    """Full-frame RGB error and paired native crops, stock first."""
    with Image.open(original) as ref:
        if ref.size != image.size:
            raise ValueError(f"Wrong reference size for {original}")
        diff = ImageChops.difference(ref.convert("RGB"), image.convert("RGB"))
        # Count each changed pixel once, by its largest RGB error.
        r, g, b = diff.split()
        counts = np.asarray(ImageChops.lighter(ImageChops.lighter(r, g), b).histogram())
        for where, box in (("bank", BOX[key]), ("horizon", HORIZON.get(key))):
            if not box:
                continue
            w, h = box[2]-box[0], box[3]-box[1]
            stack = w > 2*h
            pair = Image.new("RGB", (w, 2*h) if stack else (2*w, h))
            pair.paste(ref.crop(box), (0, 0))
            pair.paste(image.crop(box), (0, h) if stack else (w, 0))
            pair.save(out / f"{key}-{where}-pair.png")
    return dict(camera=key, changed=counts[1:].sum(), above_one=counts[2:].sum(),
                max_rgb=np.flatnonzero(counts)[-1], pixels=counts.sum())


def report(path, rows):
    with path.open("x", newline="") as stream:
        out = csv.DictWriter(stream, list(rows[0]), lineterminator="\n")
        out.writeheader()
        for row in rows:
            if not all(isinstance(x, str) or np.isfinite(x) for x in row.values()):
                raise ValueError(f"Non-finite result: {row}")
            out.writerow({k: round(float(v), 6) if not isinstance(v, str) else v
                          for k, v in row.items()})


def field(path, out):
    raw = np.fromfile(path, dtype="<f4")
    wavelengths = raw[:5]
    data = raw[5:].reshape(2, 6, 8192, 20, 4).astype(float)
    if not np.all(np.isfinite(raw)) or np.any(wavelengths <= 0):
        raise ValueError("Non-finite Metal output")
    periods, knots = [], []
    for lod, group in zip((0, 3), data):
        for axis, block in zip(("x", "y", "z", "rot-x", "rot-y", "rot-z"), group):
            values = block.mean(axis=0)
            for offset, km in zip(range(0, 15, 3), wavelengths):
                lo, middle, hi = values[offset:offset+3]
                ratio = 2*middle/(lo+hi)
                periods.append(dict(lod=lod, km=round(float(km), 4), axis=axis, raw=ratio[0], density=ratio[1],
                                    fixed_climate=ratio[2], humidity=ratio[3], density_msd=middle[1]))
        face = group.mean(axis=(0, 1))
        jump = group[:, :, 19].max(axis=(0, 1))
        for i, channel in enumerate(("raw-weather", "humidity", "density", "raw-ice")):
            knots.append(dict(lod=lod, channel=channel, knot_x=face[15,i], mid_x=face[16,i],
                              knot_y=face[17,i], mid_y=face[18,i], max_edge=jump[i]))
    report(out / "periods.csv", periods)
    report(out / "knots.csv", knots)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("packets", type=Path)
    parser.add_argument("images", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--field", type=Path)
    parser.add_argument("--baseline", type=Path, help="stock PNG directory for pairs and full RGB differences")
    parser.add_argument("--only", nargs="+", choices=CASES)
    parser.add_argument("--suffix", default="")
    args = parser.parse_args()
    out = args.output
    out.mkdir(parents=True, exist_ok=False)
    rows, moves, scenes, images = [], [], {}, {}
    horizons, inputs, delta = [], [], []
    for key in args.only or CASES:
        packet = args.packets / f"{key}.kfr"
        s = check_packet(packet, key)
        path = args.images / f"{key}{args.suffix}.png"
        repeat = args.images / f"{key}-repeat{args.suffix}.png"
        digest = sha256(path)
        if key in REPEAT and (not args.only or repeat.exists()) and digest != sha256(repeat):
            raise ValueError(f"Fixed replay differs for {path}")
        inputs.append(dict(camera=key, packet=sha256(packet), png=digest))
        with Image.open(path) as im:
            if im.size != ((3456, 2234) if CASES[key][2] else (1440, 900)):
                raise ValueError(f"Wrong PNG size for {path}")
            if args.baseline:
                delta.append(compare(key, args.baseline / f"{key}.png", im, out))
            crop = im.crop(BOX[key])
            crop.save(out / f"{key}.png")
            rows.append(dict(camera=key, **screen(np.asarray(crop.convert("L"), float))))
            if any(key in pair for pair in MOTION):
                scenes[key] = np.array(s)
                images[key] = np.asarray(im.convert("L"))
            if key in ("free", "free-off"):
                im.crop(LIMB).save(out / f"{key}-limb.png")
            view = key.removesuffix("-off")
            if view in HORIZON:
                band = im.crop(HORIZON[view])
                band.save(out / f"{key}-horizon.png")
                horizons.append(dict(camera=key, **screen(np.asarray(band.convert("L"), float))))
    for src, dst in MOTION:
        if src in scenes and dst in scenes:
            stats = motion(images[src], images[dst], scenes[src], scenes[dst], BOX[src])
            moves.append(dict(camera=dst, **stats))
    report(out / "screen.csv", rows)
    report(out / "inputs.csv", inputs)
    if moves:
        report(out / "motion.csv", moves)
    if horizons:
        report(out / "horizon.csv", horizons)
    if delta:
        report(out / "differences.csv", delta)
    if args.field:
        field(args.field, out)


if __name__ == "__main__":
    main()
