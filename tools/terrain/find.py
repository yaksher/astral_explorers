"""Look up playable terrain, survey downloads and shape records offline."""

import argparse
import csv
import gzip
import json
import math
from pathlib import Path
import re
import unicodedata

import catalog
import damit
import lunar_polar
import regional
import stats


ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "content/terrain"
SECTIONS = ("game", "catalog", "asteroids", "sites")
# JPL small-body mission targets and PDS context names (see archives.md).
EXTRA_NAMES = {
    "Moon": ("Lune",), "Pluto": ("134340", "134340 Pluto"),
    "1P/Halley 1": ("Halley", "1P/Halley"),
    "Didymos": ("65803", "65803 Didymos", "1996 GT"),
    "Donaldjohanson": ("52246", "52246 Donaldjohanson", "1981 EQ5"),
    "486958 Arrokoth": ("2014 MU69",), "4179 Toutatis": ("1989 AC",),
    "99942 Apophis": ("2004 MN4",), "101955 Bennu": ("1999 RQ36",),
    "162173 Ryugu": ("1999 JU3",), "2867 Steins": ("1969 VC",),
    "25143 Itokawa": ("1998 SF36",), "433 Eros": ("A898 PA",),
    "951 Gaspra": ("A916 OJ",), "Asteroid 8567": ("1996 HW1",),
}
# Describe the evidence separately from the support mask of the finished grid.
WORLDS = {
    "Mercury": ("inner", "MESSENGER MDIS global stereo"),
    "Venus": ("inner", "Magellan radar altimetry with the Sandwell height reference"),
    "Earth": ("inner", "GEBCO 2025 land, ice surface and bathymetry"),
    "Moon": ("inner", "LOLA laser altimetry with local SLDEM2015 and Kaguya landing surveys"),
    "Mars": ("inner", "MOLA laser altimetry and HRSC stereo"),
    "Phobos": ("shapes", "Radial heights from the Ernst et al. stereophotoclinometry mesh"),
    "Deimos": ("shapes", "Ernst et al. mesh with limited imaging on the far side"),
    "Ceres": ("shapes", "Dawn FC2 stereo with about 98% direct coverage"),
    "Vesta": ("shapes", "Dawn FC2 stereo with about 95% direct coverage"),
    "Io": ("outer", "Galileo and Voyager stereo with limb control and photographic fill"),
    "Europa": ("outer", "Regional stereo with estimated relief from the surface mosaic"),
    "Ganymede": ("outer", "Local terrain models, JunoCam stereo, interpolation and photographic estimates"),
    "Callisto": ("outer", "Two crater models over mostly photographic estimates"),
    "Enceladus": ("outer", "Global Cassini ISS stereo relative to the triaxial figure"),
    "Titan": ("outer", "Cassini radar measured 13.7% of the surface, interpolated elsewhere"),
    "Iapetus": ("iapetus", "Cassini stereo over 12.27%, interpolation and estimated ridge relief"),
    "Miranda": ("uranian", "Partial Voyager elevation plate, photographic and procedural fill"),
    "Titania": ("uranian", "Partial Voyager elevation plate, photographic and procedural fill"),
    "Triton": ("uranian", "Partial Voyager elevation plate, photographic and procedural fill"),
    "Pluto": ("shapes", "New Horizons stereo and limb constraints with photographic fill"),
    "Charon": ("shapes", "New Horizons stereo and limb constraints with photographic fill"),
}


def game_rows(names=None):
    radii = stats.world_radii((ROOT / "src/system.rs").read_text(encoding="utf-8"))
    for name, (guide, description) in WORLDS.items():
        if names is not None and key(name) not in names:
            continue
        stem = name.lower()
        path = DATA / (stem + ".dem")
        width, height, low, high, support = stats.atlas_stats(path.read_bytes())
        radius = radii[stem][1]
        yield dict(body=name, dataset=description, product="game grid", format="DEM",
                   download=path.relative_to(ROOT).as_posix(), source=f"content/terrain/{guide}.md",
                   width=width, height=height, radius_km=radius, min_m=low, max_m=high,
                   equatorial_spacing_m=2 * math.pi * radius * 1000 / width,
                   packed_support_percent=support)


def key(text):
    """Treat punctuation and accents as optional in designations and names."""
    return "".join(c for c in unicodedata.normalize("NFKD", text.casefold()) if c.isalnum())


def aliases(label):
    """Expand a single body label. Keep joint survey participants separate."""
    names = {label, *EXTRA_NAMES.get(label, ())}
    if " (" in label:
        base, tag = label[:-1].split(" (", 1)
        names.add(base)
        if re.fullmatch(r"\w+ [IVX]+", tag):
            names.add(tag)
        label = base
    if "/" in label:
        names.update(label.split("/", 1))
    if label.startswith("Asteroid "):
        names.add(label.split()[1])
    # Avoid parsing a provisional designation's year as an asteroid number.
    number, _, name = label.partition(" ")
    if number.isdigit() and name and not re.fullmatch(r"\d{4} [A-Z]{2}\d*", label):
        names.update((number, name))
        if name.endswith((" Alpha", " Beta")):
            names.add(name.rsplit(" ", 1)[0])
    return {key(n) for n in names}


def site_rows(body, at, max_spacing):
    if at is not None:
        rows = regional.locate(body, *at, max_spacing)
        yield from sorted(rows, key=lambda r: float(r["m_per_pixel"] or math.inf))
        return
    for name in ("regional.csv.gz", "strips.csv.gz"):
        with gzip.open(DATA / name, "rt", encoding="utf-8", newline="") as stream:
            for row in csv.DictReader(stream):
                if body is None or body == row["body"]:
                    yield row
    if body in (None, "Moon"):
        for row, _ in lunar_polar.footprints():
            yield row


def sites(body, at, max_spacing):
    for row in site_rows(body, at, max_spacing):
        result = dict(body=row["body"], product=row["series"], dataset=row["id"],
                      m_per_pixel=float(row["m_per_pixel"]) if row["m_per_pixel"] else None,
                      source=row["record"], download=row["usgs_hirise"] or row["primary"])
        if row["usgs_hirise"] and row["primary"]:
            result["alternate"] = row["primary"]
        yield result


def asteroid_rows(names):
    for row in damit.search():
        number, name, desig = row["number"], row["name"], row["designation"]
        if names is None or number in names:
            yield row
            continue
        name, desig = key(name), key(desig)
        if names.intersection((name, desig, number + name, number + desig, number + name + desig)):
            yield row


def search(body=None, *, text=None, only=None, at=None, max_spacing=None, limit=25):
    """Return total counts and the first matches per collection in bounded space."""
    if limit < 1 or (only is not None and only not in SECTIONS):
        raise ValueError("Use a positive limit and a known collection")
    if body is not None and not key(body):
        raise ValueError("Supply a body name, number or designation")
    if text is not None and not text.strip():
        raise ValueError("Supply a search term")
    if max_spacing is not None and at is None:
        raise ValueError("--max-spacing requires --at")
    sections = SECTIONS if only is None else (only,)
    if at is not None:
        if len(at) != 2 or body is None or "sites" not in sections:
            raise ValueError("--at requires a Moon or Mars site search")
        sections = ("sites",)
    elif body is None and text is None and only is None:
        sections = ("game",)

    with (DATA / "catalog.csv").open(encoding="utf-8", newline="") as src:
        records = list(csv.DictReader(src))
    labels = {r["body"] for r in records} | set(WORLDS)
    names = None
    if body is not None:
        term = key(body)
        names = {term}
        for part in {s for label in labels for s in label.split(" and ")}:
            tags = aliases(part)
            if term in tags:
                names.update(tags)

    def accepts(label):
        return names is None or key(label) in names or any(
            key(part) in names for part in label.split(" and "))

    selected = [row for row in records if accepts(row["body"])]

    result = {}
    needle = text.strip().casefold() if text else ""

    def collect(section, rows):
        matches = []
        total = 0
        for row in rows:
            if needle and not any(needle in row.get(k, "").casefold()
                                  for k in ("body", "dataset", "format", "product", "download",
                                            "alternate")):
                continue
            total += 1
            if len(matches) < limit:
                matches.append(row)
        if matches:
            result[section] = {"total": total, "matches": matches}

    if "game" in sections:
        collect("game", game_rows(names))
    if "catalog" in sections:
        collect("catalog", selected)
    # Io, Europa, Dione and Titania also name unrelated asteroids. A moon
    # query selects the satellite unless the user asks for DAMIT explicitly.
    non_asteroid = any(r["kind"] not in ("asteroid", "dwarf planet") for r in selected)
    non_asteroid |= any(accepts(n) for n in WORLDS if n not in ("Ceres", "Vesta"))
    if "asteroids" in sections and (names is None or only == "asteroids" or not non_asteroid):
        rows = catalog.damit_rows(asteroid_rows(names))
        collect("asteroids", (dict(zip(catalog.FIELDS, row)) for row in rows))
    if "sites" in sections:
        target = next((b for b in ("Moon", "Mars") if accepts(b)), None) if body else None
        if body and not target:
            if at is not None:
                raise ValueError("Site coordinates are available for Moon and Mars")
        else:
            collect("sites", sites(target, at, max_spacing))
    return result


def show(results):
    if not results:
        print("No matching terrain records in these snapshots.")
    for section, group in results.items():
        print(f"{section.upper()}   {len(group['matches']):,} of {group['total']:,}")
        for row in group["matches"]:
            if section == "game":
                detail = (f"{row['width']} × {row['height']} · "
                          f"{row['equatorial_spacing_m']:,.1f} m at the equator")
            elif section == "sites":
                spacing = row["m_per_pixel"]
                detail = row["product"] + (f" · {spacing:g} m" if spacing else " · spacing unknown")
            else:
                detail = " · ".join(filter(None, (row["product"], row["format"])))
            print(f"  {row['body']} · {row['dataset']} · {detail}")
            print("    " + (row["download"] or row["source"]))
            if row["download"] and row["source"] != row["download"]:
                print("    " + row["source"])
            if "alternate" in row:
                print("    " + row["alternate"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("body", nargs="?", help="exact name, number or designation")
    parser.add_argument("--only", choices=SECTIONS, help="restrict to one collection")
    parser.add_argument("--text", help="substring in body, product, format, dataset or download")
    parser.add_argument("--at", nargs=2, type=float, metavar=("LAT", "EAST"),
                        help="Moon or Mars survey footprints in degrees, east longitude ±180")
    parser.add_argument("--max-spacing", type=float, help="upper limit in metres with --at")
    parser.add_argument("--limit", type=int, default=25, help="rows per collection (default 25)")
    parser.add_argument("--json", action="store_true", help="include all fields in JSON")
    args = vars(parser.parse_args())
    report = args.pop("json")
    try:
        results = search(**args)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    if report:
        print(json.dumps(results, ensure_ascii=False, indent=2, allow_nan=False))
    else:
        show(results)


if __name__ == "__main__":
    main()
