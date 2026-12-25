"""Check the survey handoff using only the Python standard library."""

import argparse
import csv
import json
import math
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent
PACKETS = [f"R{i}" for i in range(1, 7)]
ROCKETS = {"liquid-rocket", "solid", "monopropellant", "bipropellant-rcs", "cold-gas"}
STORAGE = ("id,material,role,phase,temperature_K,pressure_abs_Pa,density_kg_m3,"
           "storage_class,insulation,boiloff,compatibility,game_resource,source,notes").split(",")


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def number(x):
    return type(x) in (int, float) and math.isfinite(x)


def strings(obj, *keys):
    for key in keys:
        require(isinstance(obj[key], str) and obj[key].strip(), f"missing text for {key}")


def array(obj, key, optional=False):
    items = obj[key]
    require(isinstance(items, list) and (optional or items), f"invalid or empty {key}")
    return items


def curve(obj, key, axis, *values):
    previous = -1
    points = array(obj, key, optional=True)
    require(points or obj["limits"].strip(), f"explain missing {key} in limits")
    for point in points:
        x = point[axis]
        require(number(x) and x >= 0 and x > previous, f"{axis} must increase from nonnegative values")
        previous = x
        for name in values:
            y = point[name]
            require(number(y) and (y >= 0 if key == "burn" else y > 0), f"invalid {name}")


def validate(obj, packet):
    strings(obj, "id", "variant", "program", "region", "era", "role", "geometry", "limits")
    require(re.fullmatch(packet + r"-[a-z0-9]+(?:-[a-z0-9]+)*", obj["id"]), "wrong ID")
    require(obj["status"] in ("flown", "tested", "proposed"), "unknown flight status")
    require(type(obj["shortlist"]) is bool, "shortlist must be boolean")
    require(all(isinstance(x, str) and x for x in array(obj, "stock", True)), "invalid stock names")
    require(isinstance(obj["game"], dict), "game must be an object")
    refs = {}
    for ref in array(obj, "references"):
        strings(ref, "key", "url", "locator", "use")
        require(re.match(r"https?://[^/\s]+", ref["url"]), "missing source URL")
        require(ref["key"] not in refs, "duplicate source key")
        require(ref["use"] in ("ratings", "visual", "both"), "invalid source use")
        refs[ref["key"]] = ref["use"]
    require("both" in refs.values() or "visual" in refs.values(), "missing visual reference")
    evidence = {}
    for group in array(obj, "evidence"):
        strings(group, "note", "basis")
        basis = group["basis"]
        require(basis in ("published", "derived", "digitized", "estimated", "unknown"), "invalid basis")
        for key in array(group, "refs", basis == "unknown"):
            require(key in refs, f"unresolved source {key}")
        for field in array(group, "fields"):
            require(field.split(".")[0] in obj, f"unknown evidence field {field}")
            evidence[field] = basis
    for key in ("dry_kg", "height_m", "width_m"):
        val = obj[key]
        if val is None:
            require(evidence.get(key) == "unknown", f"explain unknown {key}")
        else:
            require(number(val) and val > 0, f"invalid {key}")
    role = obj["role"]
    if role in ROCKETS or role == "airbreathing":
        array(obj, "propellants")
    if role in ROCKETS:
        curve(obj, "pressure", "atm", "thrust_N", "isp_s")
    if role == "solid":
        curve(obj, "burn", "time_s", "thrust_N")
    if role == "airbreathing":
        for point in array(obj, "air", True):
            strings(point, "mode")
            require(number(point["mach"]) and point["mach"] >= 0 and number(point["altitude_m"]),
                    "invalid air conditions")
            require(any(number(point.get(k)) for k in ("thrust_N", "power_W")), "missing output")
    if role == "tank":
        for key in ("top_diameter_m", "bottom_diameter_m"):
            require(number(obj[key]) and obj[key] > 0, f"invalid {key}")
        strings(obj, "skin")
        array(obj, "contents")
    for key in ("dry_kg", "height_m", "width_m", "geometry", "pressure", "propellants",
                "burn", "air", "contents", "top_diameter_m", "bottom_diameter_m"):
        if key in obj:
            require(key in evidence, f"missing evidence for {key}")


def check_storage(path):
    with path.open(encoding="utf-8", newline="") as source:
        reader = csv.DictReader(source)
        require(reader.fieldnames == STORAGE, "wrong storage.csv header")
        seen = set()
        for row in reader:
            require(None not in row and None not in row.values(), "wrong storage.csv column count")
            strings(row, "id", "material", "role", "source")
            require(row["id"] not in seen, f"duplicate storage ID {row['id']}")
            seen.add(row["id"])
            for key in ("temperature_K", "pressure_abs_Pa", "density_kg_m3"):
                if row[key]:
                    x = float(row[key])
                    require(math.isfinite(x) and x > 0, f"invalid {key} on line {reader.line_num}")
        require(seen, "empty storage table")


def check(packet, merged, root=ROOT):
    folder = root / packet
    require((folder / "report.md").read_text(encoding="utf-8").strip(), "empty report")
    records = json.loads((folder / "parts.json").read_text(encoding="utf-8"))
    require(isinstance(records, list) and records, "expected a nonempty JSON array")
    seen = set()
    for index, record in enumerate(records, 1):
        try:
            validate(record, packet)
            require(record["id"] not in seen, "duplicate ID")
            seen.add(record["id"])
        except (ValueError, KeyError, TypeError, AttributeError, OverflowError) as exc:
            raise ValueError(f"record {index}: {exc}") from exc
    if packet == "R3":
        check_storage(folder / "storage.csv")
    if merged:
        reviewer = PACKETS[(PACKETS.index(packet) + 1) % len(PACKETS)]
        path = root / "checks" / f"{packet}-by-{reviewer}.md"
        require(path.read_text(encoding="utf-8").strip(), f"empty {path}")
    return len(seen)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("packet", choices=PACKETS, nargs="?")
    parser.add_argument("--all", action="store_true", help="require the index and six peer checks")
    args = parser.parse_args()
    if bool(args.packet) == args.all:
        parser.error("choose one packet or --all")
    failed = False
    for packet in PACKETS if args.all else [args.packet]:
        try:
            print(f"{packet}: {check(packet, args.all)} records")
        except (OSError, ValueError, csv.Error) as exc:
            print(f"{packet}: {exc}", file=sys.stderr)
            failed = True
    if args.all and not (ROOT / "INDEX.md").is_file():
        print("missing INDEX.md", file=sys.stderr)
        failed = True
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
