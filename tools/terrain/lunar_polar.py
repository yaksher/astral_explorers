"""Index and search lunar polar terrain in its native stereographic plane."""

import argparse
from collections import Counter
import csv
import math
from pathlib import Path
import re
import struct
import subprocess
from tempfile import TemporaryDirectory
import zlib


ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "content/terrain"
CACHE = ROOT / "target/terrain-archives/pgda-check"
COLUMNS = ("file", "m_per_pixel", "xmin", "ymin", "xmax", "ymax", "south", "north")
SERIES = {"LOLA site ": "LOLA_site", "LOLA south ": "LOLA_south", "LROC NAC SfS 5 m ": "NAC_SfS"}
RADIUS = 1737400


def products():
    """Use the same filenames and links as the global catalog."""
    with (DATA / "catalog.csv").open(encoding="utf-8", newline="") as stream:
        for row in csv.DictReader(stream):
            if row["body"] == "Moon":
                if "/LOLA_GDR/POLAR/IMG/" in row["download"]:
                    yield row["download"].rsplit("/", 1)[1], "LOLA_GDR", row
                for prefix, series in SERIES.items():
                    if row["dataset"].startswith(prefix):
                        yield row["download"].rsplit("/", 1)[1], series, row


def project(lat, lon):
    if not -90 <= lat <= 90 or not -180 <= lon <= 180:
        raise ValueError("Expected latitude ±90 and east longitude ±180")
    rho = 2 * RADIUS * math.tan(math.radians((90 - abs(lat)) / 2))
    angle = math.radians(lon)
    return rho * math.sin(angle), (-rho if lat > 0 else rho) * math.cos(angle)


def footprints():
    """Pair each regional search record with the native bounds of its survey."""
    with (DATA / "lunar_polar.csv").open(encoding="utf-8", newline="") as src:
        bounds = {r["file"]: r for r in csv.DictReader(src)}
    for name, series, link in products():
        row = bounds[name]
        yield {"body": "Moon", "series": series, "id": Path(name).stem,
               "m_per_pixel": row["m_per_pixel"], "record": link["source"],
               "primary": link["download"], "usgs_hirise": ""}, row


def candidates(lat, lon, max_spacing=None):
    """Test the published raster footprints. Individual pixels may be masked."""
    x, y = project(lat, lon)
    if max_spacing is not None and not 0 < max_spacing < math.inf:
        raise ValueError("Maximum spacing must be a finite positive number of metres")
    for result, row in footprints():
        if max_spacing is not None and float(row["m_per_pixel"]) > max_spacing:
            continue
        # The polar caps are advertised to a specific latitude. Do not
        # infer survey coverage in the outer corners of their square TIFFs.
        if not float(row["south"]) <= lat <= float(row["north"]):
            continue
        if (float(row["xmin"]) <= x <= float(row["xmax"]) and
                float(row["ymin"]) <= y <= float(row["ymax"])):
            yield result


def metadata(cache, fetch, url, filename, start=None, size=65536):
    """Cache a small label or an exact range. Negative offsets denote a suffix."""
    target = cache / filename
    if not target.exists():
        if not fetch:
            raise FileNotFoundError(f"{target} missing. Use --fetch to cache metadata.")
        cache.mkdir(parents=True, exist_ok=True)
        request = []
        if start is not None:
            request = ["--range", str(start) if start < 0 else f"{start}-{start+size-1}"]
        with TemporaryDirectory(dir=cache) as tmp:
            part = Path(tmp) / "partial"
            code = subprocess.check_output([
                "curl", "-fsSL", "--proto", "=https", "--max-filesize", str(size),
                "--max-time", "60", "--retry", "2", *request,
                "-o", str(part), "-w", "%{http_code}", url])
            if start is None:
                if code != b"200" or not 0 < part.stat().st_size <= size:
                    raise ValueError(f"Unexpected PDS metadata for {url}")
            elif code != b"206" or part.stat().st_size != size:
                raise ValueError(f"Unexpected byte range for {url}")
            part.replace(target)
    length = target.stat().st_size
    if not 0 < length <= size or (start is not None and length != size):
        raise ValueError(f"Unexpected metadata size in {target}")
    return target.read_bytes()


def tiff_extent(data):
    """Only the first directory and four georeferencing fields are needed.

    The full images reach gigabytes. Skip strip or tile arrays that extend
    beyond the cached header. Both TIFF variants in this release are little endian.
    """
    if data[:4] == b"II*\0":
        index, length, entry = "<I", "<H", "<HHII"
    elif data[:8] == b"II+\0\x08\0\0\0":
        index, length, entry = "<Q", "<Q", "<HHQQ"
    else:
        raise ValueError("Unexpected lunar TIFF header")
    pos, = struct.unpack_from(index, data, struct.calcsize(index))
    count, = struct.unpack_from(length, data, pos)
    pos += struct.calcsize(length)
    fields = {}
    required = {33550: (12, 3), 33922: (12, 6), 34735: (3, 84), 34736: (12, 8)}
    for _ in range(count):
        key, kind, n, value = struct.unpack_from(entry, data, pos)
        pos += struct.calcsize(entry)
        if key in (256, 257) and kind in (3, 4) and n == 1:
            fields[key] = value
        if key in required and (kind, n) == required[key]:
            fields[key] = struct.unpack_from(f"<{n}" + ("d" if kind == 12 else "H"), data, value)
    if fields.keys() != {256, 257, *required}:
        raise ValueError("Missing lunar TIFF coordinates")
    keys = fields[34735]
    geo = {keys[i]: keys[i+1:i+4] for i in range(4, len(keys), 4)}
    # Require projected pixel areas, degrees, polar stereographic and metres.
    # The double table supplies the pole, longitude, scale, offsets and sphere.
    params = (3081, 3095, 3092, 3082, 3083, 2057, 2058, 2061)
    if (geo.get(1024) != (0, 1, 1) or geo.get(1025) != (0, 1, 1)
            or geo.get(2054) != (0, 1, 9102) or geo.get(3075) != (0, 1, 15)
            or geo.get(3076) != (0, 1, 9001)
            or any(geo.get(k) != (34736, 1, i) for i, k in enumerate(params))
            or fields[34736] != (-90, 0, 1, 0, 0, RADIUS, RADIUS, 0)):
        raise ValueError("Expected lunar south polar stereographic, pixel areas, metres")
    dx, dy, _ = fields[33550]
    i, j, _, left, top, _ = fields[33922]
    if i or j or dx != dy or dx <= 0 or not fields[256] or not fields[257]:
        raise ValueError("Expected square lunar pixels starting at the upper left")
    return dx, left, top - fields[257]*dy, left + fields[256]*dx, top


def artemis_extent(cache, fetch, url, name):
    """Read only a ZIP directory and its small, CRC-checked region description."""
    tail = metadata(cache, fetch, url, name + ".dir", -262144, 262144)
    member = (name[:-4] + "/README.txt").encode("ascii")
    pos = tail.index(member) - 46
    if pos < 0 or tail[pos:pos+4] != b"PK\x01\x02" or tail.count(member) != 1:
        raise ValueError(f"Check {name} directory")
    crc, size, actual = struct.unpack_from("<3I", tail, pos+16)
    offset, = struct.unpack_from("<I", tail, pos+42)
    if size > 65536 or actual > 65536 or offset == 0xffffffff:
        raise ValueError("Unexpected ZIP member range")
    raw = metadata(cache, fetch, url, name + ".readme", offset, size + 512)
    n, extra = struct.unpack_from("<HH", raw, 26)
    start = 30 + n + extra
    if (raw[:4] != b"PK\x03\x04" or raw[8:10] != b"\x08\0" or raw[30:30+n] != member
            or start + size > len(raw)):
        raise ValueError(f"Wrong ZIP member for {name}")
    data = zlib.decompressobj(-15)
    text = data.decompress(raw[start:start+size], actual+1)
    if not data.eof or len(text) != actual or zlib.crc32(text) != crc:
        raise ValueError(f"Damaged README in {name}")
    contents = text.decode("utf-8")
    number = int(name.split("_")[1])
    match = re.search(r"^POLYGON \(\(([^)]+)\)\)", contents, re.M)
    if (not match or f"A3{number:02d}_GLDELEV_005.tif" not in contents
            or f"+proj=stere +lon_0=0 +lat_0=-90 +R={RADIUS} +units=m" not in contents):
        raise ValueError("Check Artemis site, projection and elevation spacing")
    corners = [tuple(map(float, point.split())) for point in match[1].split(",")]
    xs, ys = zip(*corners)
    if (len(corners) != 5 or corners[0] != corners[-1] or len(set(xs)) != 2
            or len(set(ys)) != 2 or len(set(corners)) != 4
            or any(x != a and y != b for (x, y), (a, b) in zip(corners, corners[1:]))):
        raise ValueError("Expected a rectangular Artemis footprint")
    return 5, min(xs), min(ys), max(xs), max(ys)


def pds_extent(data, name):
    """Read the symmetric grid and its nominal latitude limits from a PDS3 label."""
    fields = dict(re.findall(r"^ *([A-Z_]+) += +([^\r\n]+)", data.decode("ascii"), re.M))
    expected = {
        "FILE_NAME": f'"{name}"', "TARGET_NAME": "MOON",
        "COORDINATE_SYSTEM_NAME": '"MEAN EARTH/POLAR AXIS OF DE421"',
        "MAP_PROJECTION_TYPE": '"POLAR STEREOGRAPHIC"',
        "KEYWORD_LATITUDE_TYPE": '"PLANETOCENTRIC"', "POSITIVE_LONGITUDE_DIRECTION": '"EAST"',
        "CENTER_LONGITUDE": "0 <deg>", "MAP_PROJECTION_ROTATION": "0.0",
        **{k + "_AXIS_RADIUS": "1737.4 <km>" for k in "ABC"},
    }
    if any(fields.get(k) != v for k, v in expected.items()):
        raise ValueError(f"Unexpected LOLA polar label for {name}")

    def value(key, unit):
        number, units = fields[key].split()
        if units != f"<{unit}>":
            raise ValueError(f"Unexpected {key} units in {name}")
        return float(number)

    width = int(fields["LINE_SAMPLES"])
    dx = value("MAP_SCALE", "m/pix")
    pole = value("CENTER_LATITUDE", "deg")
    south, north = (value(k + "_LATITUDE", "deg") for k in ("MINIMUM", "MAXIMUM"))
    if (not 0 < dx or width <= 0 or width != int(fields["LINES"])
            or not (pole == north == 90 and 0 < south < 90
                    or pole == south == -90 and -90 < north < 0)
            or any(value(k + "_PROJECTION_OFFSET", "pix") != (width - 1) / 2
                   for k in ("LINE", "SAMPLE"))):
        raise ValueError(f"Unexpected LOLA grid in {name}")
    half = dx * width / 2
    return (dx, -half, -half, half, half), (south, north)


def build(cache, fetch):
    rows = []
    counts = Counter()
    for name, series, record in products():
        counts[series] += 1
        url = record["download"]
        limits = (-90, 0)
        if series == "LOLA_GDR":
            label = metadata(cache, fetch, record["source"], Path(name).stem + ".LBL")
            extent, limits = pds_extent(label, name)
        elif series == "NAC_SfS":
            extent = artemis_extent(cache, fetch, url, name)
        else:
            header = metadata(cache, fetch, url, name, 0, 8192)
            if series == "LOLA_site":
                header += metadata(cache, fetch, url, name + ".geo", 8192, 32768)
            else:
                limits = (-90, -int(name.split("_")[1][:-1]))
            extent = tiff_extent(header)
        if not all(math.isfinite(v) and v == int(v) for v in extent):
            raise ValueError(f"Unexpected non-integral coordinates in {name}")
        rows.append((name, *map(int, extent), *[f"{v:g}" for v in limits]))
    if counts != {"LOLA_site": 27, "LOLA_south": 8, "NAC_SfS": 13, "LOLA_GDR": 38}:
        raise ValueError("Check lunar polar file counts")
    return sorted(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=CACHE)
    parser.add_argument("--out", type=Path, default=CACHE / "lunar_polar.csv")
    parser.add_argument("--fetch", action="store_true", help="retrieve missing metadata ranges")
    args = parser.parse_args()
    rows = build(args.cache, args.fetch)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(COLUMNS)
        writer.writerows(rows)
    print(f"{len(rows)} lunar survey footprints in {args.out}")


if __name__ == "__main__":
    main()
