"""Index regional lunar and Martian terrain from consolidated metadata only."""

import argparse
import csv
from collections import Counter
import gzip
from hashlib import sha256
import io
import json
import math
from pathlib import Path
import re
import subprocess
import xml.etree.ElementTree as ET
from tempfile import TemporaryDirectory
from urllib.parse import quote

import lunar_polar

ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / "target/terrain-regional"
LROC = ("https://pds.mcp.nasa.gov/data/store/img/lunar_reconnaissance_orbiter/"
        "pds4/lroc/lro-l-lroc-5-rdr/LROLRC_2001/")
ODE = ("https://oderest.rsl.wustl.edu/live2/?query=product&target=mars&ihid=MRO&iid=HIRISE"
       "&pt=DTM&results=mc&limit=5000&output=json")
HRSC = "https://pds-geosciences.wustl.edu/mex/mex-m-hrsc-5-refdr-dtm-v1/mexhrs_2001/"
HRSC_ODE = ("https://oderest.rsl.wustl.edu/live2/?query=product&target=mars&ihid=MEX&iid=HRSC"
            "&pt=DTMRDR&results=mc&pdsid=*{code}4.IMG&limit=5000&output=json")
STAC = "https://stac.astrogeology.usgs.gov/api/"
ARD = "https://astrogeo-ard.s3-us-west-2.amazonaws.com/"
HIRISE = "mro_hirise_socet_dtms"
CTX = "mro_ctx_controlled_usgs_dtms"
KAGUYA = ["kaguya_terrain_camera_usgs_dtms_v2_" + region
          for region in ("equi", "northpolar", "southpolar")]


def metadata(cache, fetch, name, url, max_bytes):
    path = cache / name
    if not path.exists():
        if not fetch:
            raise FileNotFoundError(f"{path} missing. Use --fetch to cache metadata.")
        cache.mkdir(parents=True, exist_ok=True)
        with TemporaryDirectory(dir=cache) as tmp:
            part = Path(tmp) / name
            subprocess.run(["curl", "-fsSL", "--proto", "=https", "--max-time", "120",
                            "--max-filesize", str(max_bytes), "--output", part, url], check=True)
            part.replace(path)
    return path


def stac_items(cache, fetch, collection):
    # Sort by unique ID. Some CTX pages have no timestamp in the default cursor.
    base = collection == HIRISE
    fields = "-geometry,-links,-properties,-assets" if base else "-geometry,-links,-assets,properties.gsd"
    tag = "sorted" if base else "spacing"
    query = STAC + f"search?collections={collection}&fields={fields}&limit=10000&sortby=id"
    last = ""
    count = 0
    for page in range(32):
        url = query + ("&next=" + quote(last) if last else "")
        path = metadata(cache, fetch, f"{collection}-{tag}-{page}.json", url, 6000000)
        data = json.loads(path.read_bytes())
        if not data["features"]:
            break
        for item in data["features"]:
            if item["collection"] != collection or item["id"] <= last:
                raise ValueError(f"Unordered or mismatched STAC page in {path}")
            last = item["id"]
            count += 1
            yield item
        if count == data["numberMatched"]:
            return
    raise ValueError(f"Incomplete STAC results for {collection}")


def bounds(west, south, east, north):
    """East-positive degrees. West > east crosses 180°. Preserve full circles."""
    if not -90 <= south <= north <= 90:
        raise ValueError("Invalid latitude range")
    if east - west >= 360:
        west, east = -180, 180
    else:
        west = (west + 180) % 360 - 180
        east = (east + 180) % 360 - 180
    return tuple(round(value, 7) for value in (west, south, east, north))


def lunar_rows(records):
    # PDS LROLRC_2001/INDEX/CUMINDEX.LBL, columns 3, 18, 22–27 (one-based).
    for record in records:
        path = record[2].strip().split("/LROLRC_2001/")[-1]
        if not path.startswith("DATA/SDP/"):
            continue
        instrument = path.split("/")[2]
        if instrument == "NAC_DTM":
            # Both the PDS IMG and the detached GeoTIFF have these descriptions.
            if not re.search("high-resolution (NAC|floating-point) digital terrain model", record[26]):
                continue
        elif instrument == "NAC_IFPASP":
            if not path.endswith("_DEM.LBL"):
                continue
        elif instrument == "WAC_GLD100":
            if not path.endswith(".IMG"):
                continue
        else:
            continue
        if record[17].strip() != "EAST" or not path.endswith((".LBL", ".IMG")):
            raise ValueError(f"Unexpected LROC metadata for {path}")
        scale, north, south, east, west = map(float, record[21:26])
        source = LROC + quote(path)
        download = source.removesuffix(".LBL") + ".TIF" if path.endswith(".LBL") else source
        yield ("Moon", instrument, Path(path).stem, *bounds(west, south, east, north),
               scale, source, download, "")


def hirise_files(cache, fetch):
    # Several older STAC records omit the observation directory in their
    # GeoTIFF asset URL. Join against the object index by exact product ID.
    base = ARD + "?list-type=2&prefix=mars/mro/hirise/controlled/dtm/"
    url = base
    files = {}
    for page in range(64):
        path = metadata(cache, fetch, f"hirise-{page}.xml", url, 600000)
        root = ET.parse(path).getroot()
        for item in root.findall("{*}Contents/{*}Key"):
            key = Path(item.text)
            if re.fullmatch(r"DTE[A-Z]{2}_\d{6}_\d{4}_\d{6}_\d{4}_[a-zA-Z]\d{2}\.tif", key.name):
                files[key.stem] = ARD + quote(item.text)
        if root.findtext("{*}IsTruncated") == "false" and files:
            return files
        token = root.findtext("{*}NextContinuationToken")
        if not token:
            break
        url = base + "&continuation-token=" + quote(token, safe="")
    raise ValueError("Incomplete USGS HiRISE object listing")


def hirise_rows(results, items, files):
    # ODE includes newer products missing from the USGS conversion, and vice versa.
    products = results["Products"]["Product"]
    if int(results["Count"]) != len(products):
        raise ValueError("Incomplete ODE query")
    models = {}
    for p in products:
        url = p["LabelURL"]
        if not url.endswith(".IMG"):
            raise ValueError(f"Expected an embedded HiRISE label at {url}")
        identifier = Path(url).stem
        box = bounds(float(p["Westernmost_longitude"]), float(p["Minimum_latitude"]),
                     float(p["Easternmost_longitude"]), float(p["Maximum_latitude"]))
        models[identifier] = (*box, float(p["Map_scale"]), p["ProductURL"], url)
    if len(models) != len(products):
        raise ValueError("Duplicate HiRISE product IDs")
    for item in items:
        key = item["id"]
        if key not in models:
            models[key] = (*bounds(*item["bbox"]), "", item_url(item), "")
    # Object-only revisions have no indexed footprint. Do not borrow another
    # version's bounds, even when the stereo observations match.
    for key in sorted(models.keys() | files.keys()):
        yield ("Mars", "HiRISE", key, *models.get(key, ("",) * 7), files.get(key, ""))


def hrsc_bounds(product):
    # ODE may sort longitudes into a 0..360 box before unwrapping a
    # prime-meridian crossing. Include the actual polygon vertices on
    # the branch nearest its center. Keep the reported extrema as well.
    w, s, e, n, center = (float(product[k]) for k in (
        "Westernmost_longitude", "Minimum_latitude", "Easternmost_longitude",
        "Maximum_latitude", "Center_longitude"))
    geometry = product["Footprint_C0_geometry"]
    # All three forms contain only 2D polygon rings in this release.
    if not re.fullmatch(r"(?:POLYGON|MULTIPOLYGON|GEOMETRYCOLLECTION)\s*\(.*\)", geometry):
        raise ValueError("Missing HRSC polygon")
    points = list(map(float, re.findall(r"[+-]?\d+(?:\.\d+)?(?:[Ee][+-]?\d+)?", geometry)))
    if len(points) < 8 or len(points) % 2:
        raise ValueError("Malformed HRSC polygon")
    x = [(lon - center + 180) % 360 - 180 for lon in [w, e, *points[::2]]]
    y = [s, n, *points[1::2]]
    return bounds(center + min(x), min(y), center + max(x), max(y))


def hrsc_rows(records, products):
    """Match HRSC Level 4 DA (areoid) and DT (spheroid) by exact file path."""
    index = {}
    for path, name, _, volume, _, _ in records:
        if not name.endswith(("_DA4.IMG", "_DT4.IMG")):
            continue
        if (volume != "MEX-M-HRSC-5-REFDR-DTM-V1.0"
                or not re.fullmatch(r"H\d{4}_\d{4}_D[AT]4\.IMG", name)
                or path != f"DATA/{name[1:5]}/{name}" or name in index):
            raise ValueError(f"Unexpected or duplicate HRSC product {path}")
        index[name] = HRSC + path.lower()
    rows = {}
    for code, result in products.items():
        series = {"DA": "HRSC_areoid", "DT": "HRSC_spheroid"}[code]
        items = result["Products"]["Product"]
        if int(result["Count"]) != len(items):
            raise ValueError(f"Incomplete {series} response")
        for item in items:
            url = item["LabelURL"]
            name = Path(url).name.upper()
            scale = float(item["Map_scale"])
            if (not name.endswith("_" + code + "4.IMG") or index.get(name) != url
                    or name in rows or not 0 < scale <= 1000):
                raise ValueError(f"Unmatched HRSC terrain file {url}")
            rows[name] = ("Mars", series, Path(name).stem, *hrsc_bounds(item),
                          scale, item["ProductURL"], url, "")
    if not rows or rows.keys() != index.keys():
        raise ValueError("The HRSC file index and ODE terrain footprints disagree")
    for name in sorted(rows):
        yield rows[name]


def hrsc(cache, fetch):
    path = metadata(cache, fetch, "hrsc-index.tab", HRSC + "index/index.tab", 3600000)
    results = {}
    for code in ("DA", "DT"):
        query = HRSC_ODE.format(code=code)
        src = metadata(cache, fetch, f"hrsc-{code}.json", query, 40000000)
        results[code] = json.loads(src.read_bytes())["ODEResults"]
    with path.open(encoding="ascii", newline="") as stream:
        yield from hrsc_rows(csv.reader(stream), results)


def item_url(item):
    return STAC + f"collections/{item['collection']}/items/{item['id']}"


def strip_row(item):
    key = item["id"]
    if item["collection"] == CTX:
        body, series = "Mars", "CTX"
    elif item["collection"] in KAGUYA:
        body, series = "Moon", "Kaguya"
    else:
        raise ValueError("Unknown STAC terrain collection")
    # CTX releases use different names for the height asset. Keep the
    # authoritative item link and resolve individual tiles only on request.
    spacing = float(item["properties"]["gsd"])
    if not 0 < spacing < 1e5:
        raise ValueError(f"Invalid stereo strip spacing at {key}")
    return (body, series, key, *bounds(*item["bbox"]), round(spacing, 5), item_url(item), "", "")


def seam_bounds(item):
    """Unwrap narrow dateline footprints. Keep pole-enclosing rings global."""
    _, south, _, north = item["bbox"]
    geo = item["geometry"]
    if geo["type"] == "MultiPolygon":
        polygons = geo["coordinates"]
    elif geo["type"] == "Polygon":
        polygons = [geo["coordinates"]]
    else:
        raise ValueError("Expected stereo footprint polygons")
    longitudes = []
    for rings in polygons:
        outer = rings[0]
        if len(outer) < 4 or outer[0] != outer[-1]:
            raise ValueError(f"Open stereo footprint {item['id']}")
        x = [point[0] for point in outer]
        winding = sum((b - a + 180) % 360 - 180 for a, b in zip(x, x[1:]))
        if abs(winding) > 180:
            return (-180, -90 if north < 0 else south, 180, 90 if south > 0 else north)
        longitudes.extend(lon % 360 for lon in x)
    lo, hi = min(longitudes), max(longitudes)
    # Some polar metadata uses a world-wide rectangle with every
    # corner at ±180. Modulo arithmetic collapses that into one line.
    if hi == lo or hi - lo > 180:
        return (-180, south, 180, north)
    return bounds(lo, south, hi, north)


def strip_rows(cache, fetch, collection):
    # Only the relatively few wide boxes need the much larger STAC polygons.
    # Emit them after the ordinary strips and verify every ID in each batch.
    pending = []
    for item in stac_items(cache, fetch, collection):
        west, _, east, _ = item["bbox"]
        if east - west > 180:
            pending.append(item)
        else:
            yield strip_row(item)
    for i in range(0, len(pending), 20):
        batch = pending[i:i + 20]
        ids = ",".join(quote(item["id"], safe="") for item in batch)
        url = (STAC + f"search?collections={collection}&fields=-links,-assets,-properties"
               f"&ids={ids}&limit={len(batch)}")
        name = "seam-" + sha256(url.encode()).hexdigest() + ".json"
        path = metadata(cache, fetch, name, url, 2000000)
        data = json.loads(path.read_bytes())
        full = {row["id"]: row for row in data["features"]}
        if (len(data["features"]) != len(batch) or int(data["numberMatched"]) != len(batch)
                or full.keys() != {item["id"] for item in batch}):
            raise ValueError(f"Incomplete STAC geometry response {path}")
        for item in batch:
            match = full[item["id"]]
            if match["collection"] != collection or match["bbox"] != item["bbox"]:
                raise ValueError(f"Changed stereo footprint {item['id']}")
            yield strip_row({**item, "bbox": seam_bounds(match)})


def resolve(cache, fetch, record):
    pattern = re.escape(STAC) + r"collections/([a-z0-9_]+)/items/([A-Za-z0-9_]+)"
    match = re.fullmatch(pattern, record)
    if not match or match[1] not in [CTX, *KAGUYA]:
        raise ValueError("Expected a CTX or Kaguya record URL")
    path = metadata(cache, fetch, match[1] + "-" + match[2] + ".json", record, 1000000)
    item = json.loads(path.read_bytes())
    if item_url(item) != record:
        raise ValueError("Wrong STAC record")
    links = {k: a["href"] for k, a in item["assets"].items()
             if k in ("dtm", "dem", "geoid_adjusted_dem")}
    if not links:
        raise ValueError("No recognized elevation asset")
    return links


def build(cache, fetch, strips):
    if strips:
        for collection in [CTX, *KAGUYA]:
            yield from strip_rows(cache, fetch, collection)
        return
    path = metadata(cache, fetch, "CUMINDEX.TAB", LROC + "INDEX/CUMINDEX.TAB", 165000000)
    with path.open(encoding="latin1", newline="") as stream:
        yield from sorted(lunar_rows(csv.reader(stream)))
    ode = metadata(cache, fetch, "hirise.json", ODE, 16000000)
    yield from hirise_rows(json.loads(ode.read_bytes())["ODEResults"],
                           stac_items(cache, fetch, HIRISE), hirise_files(cache, fetch))
    yield from hrsc(cache, fetch)


def candidates(path, body, lat, lon, max_spacing=None):
    """Match archive rectangles. They may include gaps in a stereo strip."""
    if body not in ("Moon", "Mars") or not -90 <= lat <= 90 or not -180 <= lon <= 180:
        raise ValueError("Expected Moon or Mars, latitude ±90 and east longitude ±180")
    if lon == 180:
        lon = -180
    if max_spacing is not None and not 0 < max_spacing < math.inf:
        raise ValueError("Maximum spacing must be a finite positive number of metres")
    with gzip.open(path, "rt", encoding="utf-8", newline="") as src:
        for row in csv.DictReader(src):
            if row["body"] != body or not row["west"]:
                continue
            w, s, e, n = (float(row[k]) for k in ("west", "south", "east", "north"))
            inside = w <= lon <= e if w <= e else lon >= w or lon <= e
            if not (inside and s <= lat <= n):
                continue
            if max_spacing is not None and (
                    not row["m_per_pixel"] or float(row["m_per_pixel"]) > max_spacing):
                continue
            yield row


def locate(body, lat, lon, max_spacing=None, *, strips=True, path=None):
    """Search checked-in footprints or a single replacement regional index."""
    if path is not None:
        yield from candidates(path, body, lat, lon, max_spacing)
        return
    data = ROOT / "content/terrain"
    yield from candidates(data / "regional.csv.gz", body, lat, lon, max_spacing)
    if body == "Moon":
        yield from lunar_polar.candidates(lat, lon, max_spacing)
    if strips:
        yield from candidates(data / "strips.csv.gz", body, lat, lon, max_spacing)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=CACHE)
    parser.add_argument("--fetch", action="store_true", help="retrieve missing metadata")
    parser.add_argument("--strips", action="store_true",
                        help="build the CTX and Kaguya stereo index or include it when searching")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--max-spacing", type=float, metavar="METRES",
                        help="only return known sample spacings at or below this value with --at")
    query = parser.add_mutually_exclusive_group()
    query.add_argument("--resolve", help="show elevation URLs for a single CTX or Kaguya record")
    query.add_argument("--at", nargs=3, metavar=("BODY", "LAT", "EAST"),
                       help="search the offline snapshots by latitude and east longitude")
    args = parser.parse_args()
    if args.max_spacing is not None and not args.at:
        parser.error("--max-spacing requires --at")
    if args.resolve:
        print(json.dumps(resolve(args.cache, args.fetch, args.resolve), indent=2))
        return
    if args.at:
        body, lat, lon = args.at
        try:
            matches = locate(body, float(lat), float(lon), args.max_spacing,
                             strips=args.strips, path=args.out)
            for row in sorted(matches, key=lambda r: float(r["m_per_pixel"] or math.inf)):
                print(row["id"], row["series"], row["m_per_pixel"] or "?",
                      row["usgs_hirise"] or row["primary"] or row["record"], sep="\t")
        except (ValueError, OSError) as exc:
            parser.error(str(exc))
        return
    out = args.out or CACHE / ("strips.csv.gz" if args.strips else "regional.csv.gz")
    out.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=out.parent) as tmp:
        part = Path(tmp) / out.name
        with part.open("wb") as raw, gzip.GzipFile(filename="", mode="wb", fileobj=raw,
                                                   mtime=0, compresslevel=6) as gz:
            with io.TextIOWrapper(gz, encoding="utf-8", newline="") as stream:
                writer = csv.writer(stream, lineterminator="\n")
                writer.writerow(("body", "series", "id", "west", "south", "east", "north",
                                 "m_per_pixel", "record", "primary", "usgs_hirise"))
                counts = Counter()
                for row in build(args.cache, args.fetch, args.strips):
                    writer.writerow(row)
                    counts[row[1]] += 1
        part.replace(out)
    print(out, dict(counts))


if __name__ == "__main__":
    main()
