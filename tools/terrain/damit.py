"""Index confirmed DAMIT asteroid shape solutions, including alternate fits."""

import argparse
from collections import Counter
import csv
import gzip
from html import unescape
import io
from pathlib import Path
import re
import subprocess
import sys
import time


ROOT = Path(__file__).resolve().parents[2]
DAMIT = "https://damit.cuni.cz/projects/damit/"
CACHE = ROOT / "target/terrain-archives/damit"
SNAPSHOT = ROOT / "content/terrain/asteroids.csv.gz"
COLUMNS = ("number", "name", "designation", "object_id", "family", "model_id",
           "scale", "shape", "version", "source")
INDEX = DAMIT + "asteroid_models/index/limit:100/sort:id/direction:asc/page:"
OBJECT_FIELDS = ("id", "number", "name", "designation")
MODEL_FIELDS = ("id", "asteroid_id", "calibrated_size", "nonconvex", "version")


def parse_page(text):
    """Extract only ID links and named fields. Keep unknown flags distinct."""
    count = re.search(r"Total rows count:\s*<strong>(\d+)</strong>", text)
    if not count:
        raise ValueError("Missing DAMIT model count")
    records = []
    for row in re.findall(r"<tr\b[^>]*>(.*?)</tr>", text, re.S):
        if "<td" not in row:
            continue

        def field(title):
            m = re.search(r'title="' + title + r'"[^>]*>\s*([^<]*?)\s*</span>', row)
            if not m:
                raise ValueError(f"Missing DAMIT field {title}")
            return unescape(m[1])

        def key(table):
            m = re.search(r'href="/projects/damit/' + table + r'/view/(\d+)"', row)
            if not m:
                raise ValueError(f"Missing DAMIT {table} link")
            return m[1]

        def flag(title):
            raw = field(title)
            if raw not in {"", "0 (No)", "1 (Yes)"}:
                raise ValueError(f"Unexpected DAMIT {title} flag {raw}")
            return raw[:1]

        records.append(dict(id=key("asteroid_models"), asteroid_id=key("asteroids"),
                            calibrated_size=flag("Calibrated Size"),
                            nonconvex=flag("Nonconvex"), version=field("Version")))
    if not records:
        raise ValueError("Empty DAMIT model index")
    return int(count[1]), records


def download(url):
    return subprocess.check_output([
        "curl", "-fsSL", "--proto", "=https", "--compressed", "--max-time", "90", "--retry", "3",
        "--max-filesize", "33554432", url,
    ])


def page_models(cache, fetch):
    """Fallback when the bulk asteroid_models.csv export is unavailable."""
    page, total, previous = 1, None, 0
    while True:
        path = cache / f"models-{page:04}.html.gz"
        if path.exists():
            data = gzip.decompress(path.read_bytes())
        elif fetch:
            # Serial requests with a delay, and cache each validated page
            # separately so an interrupted run never has to start over.
            time.sleep(2)
            data = download(INDEX + str(page))
        else:
            raise FileNotFoundError(f"{path} missing. Use --fetch to populate the cache.")
        count, items = parse_page(data.decode("utf-8"))
        if total is None:
            total = count
        last = (total + 99) // 100
        if count != total or len(items) != min(100, total - (page - 1) * 100):
            raise ValueError(f"Inconsistent pagination on page {page}")
        for item in items:
            if int(item["id"]) <= previous:
                raise ValueError(f"Out-of-order or duplicate model on page {page}")
            previous = int(item["id"])
        if not path.exists():
            cache.mkdir(parents=True, exist_ok=True)
            path.write_bytes(gzip.compress(data, compresslevel=4, mtime=0))
        if page % 10 == 0 or page in (1, last):
            print(f"DAMIT page {page}/{last} through model {previous}", flush=True)
        yield from items
        if page == last:
            return
        page += 1


def table(cache, fetch, name):
    path = cache / (name + ".csv")
    new = not path.exists()
    if new and not fetch:
        raise FileNotFoundError(f"{path} missing. Use --fetch to populate the cache.")
    data = download(DAMIT + "exports/table/" + name) if new else path.read_bytes()
    reader = csv.DictReader(io.StringIO(data.decode("utf-8-sig"), newline=""))
    fields = OBJECT_FIELDS if name == "asteroids" else MODEL_FIELDS
    if not set(fields).issubset(reader.fieldnames or ()):
        raise ValueError(f"Expected the DAMIT {name} export in {path}")
    rows = []
    for row in reader:
        if None in row or any(row[k] is None for k in fields):
            raise ValueError(f"Malformed DAMIT row at {path}:{reader.line_num}")
        rows.append({k: row[k].strip() for k in fields})
    if not rows:
        raise ValueError(f"Empty DAMIT export in {path}")
    if new:
        cache.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    return rows


def join(objects, models, tumblers):
    """Keep distinct spin solutions even when they refer to the same body."""
    bodies = {}
    for obj in objects:
        key = int(obj["id"])
        names = tuple(obj[k] for k in OBJECT_FIELDS[1:])
        if key in bodies or key <= 0 or not any(names):
            raise ValueError(f"Invalid or duplicate asteroid ID {key}")
        bodies[key] = names
    descriptors = {"": "unknown", "0": "unit volume", "1": "km"}
    shapes = {"": "unknown", "0": "convex", "1": "nonconvex"}
    result = []
    for family, path, records in (("model", "asteroid_models", models),
                                  ("tumbler", "tumblers", tumblers)):
        seen = set()
        for row in records:
            key = int(row["asteroid_id"])
            model = int(row["id"])
            if key not in bodies:
                raise ValueError(f"Unknown asteroid ID {key} for {family} {model}")
            if model in seen or model <= 0:
                raise ValueError(f"Invalid or duplicate {family} ID {model}")
            seen.add(model)
            try:
                scale = descriptors[row["calibrated_size"]]
                shape = shapes[row["nonconvex"]]
            except KeyError as error:
                raise ValueError(f"Invalid flag for {family} {model}") from error
            result.append((*bodies[key], key, family, model, scale, shape, row["version"],
                           f"{DAMIT}{path}/view/{model}"))
    return sorted(result, key=lambda r: (not r[0], int(r[0] or 0), r[2], r[3:6]))


def pack(rows):
    text = io.StringIO(newline="")
    writer = csv.writer(text, lineterminator="\n")
    writer.writerow(COLUMNS)
    writer.writerows(rows)
    blob = io.BytesIO()
    with gzip.GzipFile(filename="", fileobj=blob, mode="wb", mtime=0) as stream:
        stream.write(text.getvalue().encode("utf-8"))
    return blob.getvalue()


def search(query="", km=False, path=SNAPSHOT):
    def normalized(text):
        return "".join(c for c in text.casefold() if c.isalnum())

    query = query.strip()
    key = normalized(query)
    if query and not key:
        raise ValueError("Supply an asteroid number, name or designation")
    with gzip.open(path, "rt", encoding="utf-8", newline="") as stream:
        rows = csv.DictReader(stream)
        if tuple(rows.fieldnames or ()) != COLUMNS:
            raise ValueError(f"Expected a DAMIT snapshot at {path}")
        for row in rows:
            if km and row["scale"] != "km":
                continue
            if query.isdecimal():
                if row["number"] != query:
                    continue
            elif key and not any(key in normalized(row[k]) for k in ("name", "designation")):
                continue
            yield row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--find", metavar="QUERY", help="number, name or provisional designation")
    mode.add_argument("--tables", action="store_true", help="join the three DAMIT CSV exports")
    mode.add_argument("--pages", action="store_true", help="use the HTML model list if its CSV is down")
    parser.add_argument("--km", action="store_true", help="restrict searches to calibrated fits")
    parser.add_argument("--snapshot", type=Path, default=SNAPSHOT, help="snapshot to search")
    parser.add_argument("--cache", type=Path, default=CACHE)
    parser.add_argument("--fetch", action="store_true", help="cache missing metadata, never meshes")
    parser.add_argument("--out", type=Path, default=CACHE / SNAPSHOT.name)
    args = parser.parse_args()
    if args.find is not None:
        writer = csv.DictWriter(sys.stdout, fieldnames=COLUMNS, lineterminator="\n")
        writer.writeheader()
        writer.writerows(search(args.find, args.km, args.snapshot))
        return
    if args.km:
        parser.error("--km requires --find")
    objects = table(args.cache, args.fetch, "asteroids")
    tumblers = table(args.cache, args.fetch, "tumblers")
    models = (page_models(args.cache, args.fetch) if args.pages
              else table(args.cache, args.fetch, "asteroid_models"))
    rows = join(objects, models, tumblers)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes(pack(rows))
    print(f"Wrote {len(rows)} solutions for {len({r[3] for r in rows})} bodies to {args.out}")
    for index in (4, 6, 7):
        print(COLUMNS[index], dict(Counter(r[index] for r in rows)))


if __name__ == "__main__":
    main()
