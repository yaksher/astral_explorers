"""Turn an indexed spherical harmonic model into an offline terrain pyramid."""

import argparse
import csv
from dataclasses import dataclass
import gzip
from itertools import islice
import math
from pathlib import Path
import re
import struct
from zipfile import BadZipFile, ZipFile

import numpy as np

import atlas


CATALOG = Path(__file__).resolve().parents[2] / "content/terrain/catalog.csv"
ENCODINGS = {"SH.GZ": "binary", "BSHC.GZ": "binary", "BSHC": "binary",
             "SHAPE.GZ": "text", "ZIP": "text", "SH": "text", "TAB": "shadr"}


@dataclass(frozen=True)
class Model:
    body: str
    name: str
    degree: int
    radius: bool
    encoding: str

    @property
    def limit(self):
        # The MESSENGER label warns of aliasing in the last two degrees.
        return 148 if self.encoding == "shadr" else self.degree


def models():
    """Resolve original filenames only. The extension alone is ambiguous."""
    with CATALOG.open(encoding="utf-8", newline="") as stream:
        for row in csv.DictReader(stream):
            if row["product"] not in ("radius coefficients", "elevation coefficients"):
                continue
            name = row["download"].rsplit("/", 1)[-1]
            match = re.search(r"\bdegree (\d+)\b", row["dataset"])
            if match is None or row["format"] not in ENCODINGS:
                raise ValueError(f"Unknown harmonic model in catalog: {name}")
            kind = "dov" if row["body"] == "Titan" else ENCODINGS[row["format"]]
            yield Model(row["body"], name, int(match[1]), row["product"] == "radius coefficients", kind)


def read_binary(stream, maximum, degree):
    """BSHC. Consume both full triangles, retaining low degrees only."""
    if stream.read(16) != struct.pack("<dd", 0, maximum):
        raise ValueError("Invalid BSHC degree range or byte order")
    count = (degree + 1) * (degree + 2) // 2
    total = (maximum + 1) * (maximum + 2) // 2
    result = np.zeros((2, degree + 1, degree + 1))
    for field in result:
        data = np.frombuffer(stream.read(8 * count), dtype="<f8")
        if len(data) != count:
            raise ValueError("Truncated BSHC coefficients")
        for n in range(degree + 1):
            start = n * (n + 1) // 2
            field[n, :n+1] = data[start:start+n+1]
        rest = 8 * (total - count)
        while rest:
            block = stream.read(min(1 << 20, rest))
            if not block:
                raise ValueError("Truncated BSHC coefficients")
            rest -= len(block)
    if stream.read(1):
        raise ValueError("Extra data after BSHC coefficients")
    return result


def read_titan(stream, maximum, degree):
    """Signed orders, unnormalized with Condon–Shortley phase. Last field is error."""
    data = np.loadtxt((line.replace(b",", b" ") for line in stream), ndmin=2)
    if data.shape != ((maximum + 1)**2, 4) or not np.isfinite(data).all():
        raise ValueError("Invalid Titan coefficients")
    result = np.zeros((2, degree + 1, degree + 1))
    seen = set()
    for index, order, value, _ in data:
        n, m = int(index), abs(int(order))
        if n != index or m != abs(order) or not m <= n <= maximum or (n, order) in seen:
            raise ValueError("Invalid or repeated Titan order")
        seen.add((n, order))
        if n <= degree:
            scale = math.sqrt((2*n + 1) * (2 if m else 1)
                              * math.factorial(n - m) / math.factorial(n + m))
            result[int(order < 0), n, m] = (-1)**m * value / scale
    return result


def read_text(stream, maximum, degree, shadr=False):
    """Validate dense degree/order tables in bands to bound peak memory."""
    if shadr:
        header = np.fromstring(stream.readline().decode("ascii"), sep=",")
        if (len(header) != 8 or header[0] != 2439.4
                or tuple(header[3:6]) != (maximum, maximum, 2)):
            raise ValueError("Unexpected GTMES150 header")
    result = np.zeros((2, degree + 1, degree + 1))
    orders = np.arange(maximum + 1)
    for low in range(0, maximum + 1, 64):
        high = min(low + 64, maximum + 1)
        count = (high - low) * (low + high + 1) // 2
        lines = (line.replace(b",", b" ") for line in islice(stream, count))
        values = np.loadtxt(lines, ndmin=2)
        if values.shape != (count, 6 if shadr else 4) or not np.isfinite(values).all():
            raise ValueError("Invalid coefficient table")
        start = 0
        for n in range(low, high):
            block = values[start:start+n+1]
            if not np.all(block[:, 0] == n) or not np.array_equal(block[:, 1], orders[:n+1]):
                raise ValueError("Missing or out-of-order spherical harmonic")
            if n <= degree:
                result[:, n, :n+1] = block[:, 2:4].T
            start += n + 1
    if any(line.strip() for line in stream):
        raise ValueError("Extra data after coefficients")
    if shadr:
        result *= 1000
    return result


def coefficients(path, model, degree):
    if not 0 <= degree <= model.limit:
        raise ValueError(f"Degree must be in [0, {model.limit}]")
    if path.suffix == ".zip":
        with ZipFile(path) as archive:
            if archive.namelist() != [path.with_suffix(".dat").name]:
                raise ValueError("Unexpected Earth2012 archive")
            with archive.open(archive.namelist()[0]) as stream:
                result = read_text(stream, model.degree, degree)
    else:
        with (gzip.open if path.suffix == ".gz" else open)(path, "rb") as stream:
            if model.encoding == "binary":
                result = read_binary(stream, model.degree, degree)
            elif model.encoding == "dov":
                result = read_titan(stream, model.degree, degree)
            else:
                result = read_text(stream, model.degree, degree, shadr=model.encoding == "shadr")
    if not np.isfinite(result).all() or np.any(result[1, :, 0] != 0):
        raise ValueError("Invalid spherical harmonic coefficients")
    return result


def synthesize(c, s, width):
    """Evaluate real 4π coefficients at north-up, east-positive pixel centers."""
    degree = len(c) - 1
    if (c.shape != (degree + 1, degree + 1) or c.shape != s.shape
            or not 0 <= degree < width // 2 or width % 4):
        raise ValueError("Expected square coefficients below the grid Nyquist frequency")
    rows = width // 2
    if degree > 1023:
        return high_degrees(c, s, width)
    # Evaluate just the northern rings. P_lm(-x) = (-1)^(l+m) P_lm(x).
    theta = (np.arange(rows // 2) + .5) * np.pi / rows
    x, u = np.cos(theta), np.sin(theta)
    shape = (degree + 1, len(theta))
    even = np.zeros(shape, complex)
    odd = np.zeros_like(even)
    two_back, previous, current = np.zeros((3, *shape))
    previous[0] = 1
    even[0] = c[0, 0]
    orders = np.arange(degree + 1)
    for n in range(1, degree + 1):
        # Fully normalized Legendre recurrence (geodesy convention).
        m2 = orders[:n, None] ** 2
        denom = n*n - m2
        a = np.sqrt((4*n*n - 1) / denom)
        b = np.sqrt((2*n + 1) * ((n-1)**2 - m2) / ((2*n - 3) * denom))
        current[:n] = a * x * previous[:n] - b * two_back[:n]
        factor = 3 if n == 1 else (2*n + 1) / (2*n)
        current[n] = math.sqrt(factor) * u * previous[n-1]
        for start, target in ((n % 2, even), (1 - n % 2, odd)):
            sl = slice(start, n + 1, 2)
            target[sl] += (c[n, sl] - 1j * s[n, sl])[:, None] * current[sl]
        two_back, previous, current = previous, current, two_back

    spectrum = np.hstack((even + odd, (even - odd)[:, ::-1])).T
    # Shift the first sample to half a pixel east of 180°W.
    phase = np.exp(1j * orders * (np.pi / width - np.pi)) * (width / 2)
    phase[0] = width
    return np.fft.irfft(spectrum * phase, n=width, axis=1)


def complex_coefficients(c, s):
    """Convert to orthonormal complex harmonics in order-major storage."""
    degree = len(c) - 1
    alm = np.empty((degree + 1) * (degree + 2) // 2, dtype=np.complex128)
    i = 0
    for m in range(degree + 1):
        size = degree + 1 - m
        # Complex orthonormal harmonics include the Condon–Shortley phase.
        factor = math.sqrt((2 if m else 4) * math.pi) * (-1)**m
        alm[i:i+size] = factor * (c[m:, m] - 1j * s[m:, m] if m else c[:, 0])
        i += size
    return alm


def high_degrees(c, s, width):
    # At high degrees some sectorial seeds underflow near the poles.
    # Use a scaled transform on the same half-step latitude grid.
    try:
        import ducc0
    except ImportError as exc:
        raise ImportError("Install ducc0 for degrees above 1023 or pass --degree 1023") from exc
    return ducc0.sht.synthesis_2d(alm=complex_coefficients(c, s)[None], spin=0, lmax=len(c)-1,
                                  geometry="F1", ntheta=width//2, nphi=width,
                                  phi0=-np.pi + np.pi/width, nthreads=2)[0]


def bake(path, out, width=1024, degree=None, radius_m=None):
    model = next((m for m in models() if m.name == path.name), None)
    if model is None:
        raise ValueError("Use an original coefficient filename from content/terrain/catalog.csv")
    if not atlas.MIN_WIDTH <= width <= 8192 or width & (width - 1):
        raise ValueError("Width must be a power of two from 8 to 8192")
    if degree is None:
        degree = min(model.limit, width // 2 - 1)
    if degree >= width // 2:
        raise ValueError("Width must exceed twice the requested degree")
    if radius_m is not None and (not model.radius or not math.isfinite(radius_m) or radius_m <= 0):
        raise ValueError("A positive reference radius in metres applies only to radius models")
    c, s = coefficients(path, model, degree)
    if model.radius:
        if radius_m is None:
            radius_m = float(c[0, 0])
        if radius_m <= 0:
            raise ValueError("Expected a positive degree-zero radius")
        c[0, 0] -= radius_m
    heights = synthesize(c, s, width)
    atlas.write_atlas(out, heights)
    return model, degree, radius_m


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path, help="Local coefficient file with its catalog name")
    parser.add_argument("--out", type=Path, required=True, help="Output .dem file")
    parser.add_argument("--width", type=int, default=1024, help="Power of two, 8 to 8192")
    parser.add_argument("--degree", type=int, help="Truncate below the model and sampling limits")
    parser.add_argument("--radius-m", type=float, help="Subtract this radius instead of C00")
    args = parser.parse_args()
    if args.out.suffix != ".dem":
        parser.error("Use a .dem output filename")
    try:
        model, degree, radius = bake(args.input, args.out, args.width, args.degree, args.radius_m)
    except (OSError, ValueError, EOFError, ImportError, BadZipFile) as error:
        parser.error(str(error))
    datum = f"radius minus {radius:.6f} m" if model.radius else "source elevation datum"
    print(f"{model.body}, degree {degree}, {datum}, {args.width} × {args.width//2} → {args.out}")


if __name__ == "__main__":
    main()
