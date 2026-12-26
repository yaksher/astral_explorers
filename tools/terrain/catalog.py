"""Index public terrain metadata without downloading images or models."""

import argparse
import csv
import json
from pathlib import Path
import re
import subprocess
from urllib.parse import quote, urljoin
import xml.etree.ElementTree as ET

import damit
import gebco
import harmonics
import pgda
import spacecraft
import surveys

ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / "target/terrain-archives"
PDS = "https://sbn.psi.edu/pds/"
USGS = "https://asc-astropedia.s3.us-west-2.amazonaws.com/"
CASSINI = "https://sbnarchive.psi.edu/pds4/cassini/"
NH = "https://pds-smallbodies.astro.umd.edu/holdings/nh-p_psa-lorri_mvic-5-geophys-v1.0/data/dtm/"
SBMT = "https://sbmt.jhuapl.edu/shared-files/files/"
CERES_V2 = "https://sbnarchive.psi.edu/pds4/dawn/dwarf_planet-ceres.dawn.shape-models-maps_v2.0/data/global/"
GMT = "https://oceania.generic-mapping-tools.org/server/"
FIGSHARE = "https://ndownloader.figshare.com/files/"
ECOMMONS = "https://ecommons.cornell.edu/server/api/core/bitstreams/"
MENEC = "https://planetary-data-portal.org/api/access/datafile/4288"
FIELDS = ("body", "kind", "product", "dataset", "source", "format", "download")


def primary_rows():
    """Primary numeric products used by the terrain importers."""
    for body, kind, folder, catalog, filename in (
        ("4 Vesta", "asteroid", "DWNVSPG_2", "FC2_VESTA_HAMO_DTM_SPG_DS.CAT",
         "VE_HAMO_G_00N_330E_EQU_DTM.IMG"),
        ("1 Ceres", "dwarf planet", "DWNCHSPG_2", "FC2_CERES_HAMO_DTM_SPG_DS.CAT",
         "CE_HAMO_G_00N_180E_EQU_DTM.IMG"),
    ):
        base = spacecraft.DAWN + folder + "/"
        yield (body, kind, "elevation", "Dawn FC2 HAMO SPG " + body.split(" ", 1)[1],
               base + "CATALOG/" + catalog, "IMG", base + "DATA/" + filename)
    for body in ("Pluto", "Charon"):
        stem = "nh_" + body.lower() + "_dtm"
        yield (body, "dwarf planet" if body == "Pluto" else "satellite", "elevation",
               "New Horizons LORRI/MVIC " + body + " DTM", NH + stem + ".lbl",
               "IMG", NH + stem + ".img")
    for body, stem in (("Phobos", "phobos_g_018m_spc_obj_0000n00000_v004"),
                       ("Deimos", "deimos_g_020m_spc_obj_0000n00000_v002")):
        yield (body, "satellite", "shape", "Ernst et al. global " + body + " SPC",
               SBMT + stem + ".lbl", "ZIP", SBMT + stem + ".obj.zip")
    yield ("1 Ceres", "dwarf planet", "radius", "Ceres SPC V2 global radius",
           CERES_V2 + "ceres_radius_g.xml", "TIF", CERES_V2 + "ceres_radius_g.tif")
    for body in ("Mercury", "Venus", "Earth", "Moon", "Mars"):
        world = body.lower()
        product = "earth_gebco" if world == "earth" else world + "_relief"
        base = GMT + world + "/" + product + "/"
        yield (body, "satellite" if body == "Moon" else "planet", "elevation",
               "GMT 6 arcminute " + product, base, "GRD", base + product + "_06m_p.grd")
    yield ("Io", "satellite", "elevation", "ASU Io Geodatabase 1.0v2a · IoDEM",
           "https://rgcps.asu.edu/gis_data/", "ZIP",
           "https://rgcps.asu.edu/gisdata/PDART_Io_DB_GIS_data_1.0_v2a.zip")
    yield ("Titan", "satellite", "elevation", "Cassini RADAR topo_4PPD_interp",
           "https://data.astro.cornell.edu/titan_topo_corlies/", "ZIP",
           "https://data.astro.cornell.edu/titan_topo_corlies/titan_topo_corlies.zip")
    for body, area, number in (("Europa", "Conamara", "59001580"), ("Europa", "Tyre", "59001646"),
                               ("Ganymede", "Harpagia", "59001538"), ("Ganymede", "Arbela", "59001565")):
        yield (body, "satellite", "elevation", "Parekh / Schenk stereo " + area,
               "https://doi.org/10.6084/m9.figshare.30434038.v1", "TIF", FIGSHARE + number)
    yield ("Ganymede and Callisto", "satellite", "elevation", "GalileanArcMapFiles · crater DEMs",
           "https://doi.org/10.6084/m9.figshare.25199435.v1", "ZIP", FIGSHARE + "44494754")


def gebco_rows():
    """Separate 30° tiles of the finer, pixel-registered Earth grid."""
    for name in gebco.tiles():
        yield ("Earth", "planet", "elevation", "GMT GEBCO 2025 1 arcminute " + name[:7],
               "https://www.generic-mapping-tools.org/remote-datasets/earth-gebco.html",
               "JP2", gebco.BASE_URL + name)


def alternate_rows():
    """Supplementary numerical releases, separate from the atlas inputs."""
    for moon, article, file_id in (("Nix", "12779948", "24176543"), ("Hydra", "12779975", "24176603")):
        yield (moon, "satellite", "shape", "Porter New Horizons " + moon,
               f"https://doi.org/10.6084/m9.figshare.{article}.v1", "STL.GZ", FIGSHARE + file_id)
    titan = "https://ecommons.cornell.edu/entities/publication/88de3ac0-b77b-46fa-bb30-ba02f17cf12c"
    for layer, stream in (
        ("topo_4PPD", "9da08126-0616-4415-9271-233ef4f9e447"),
        ("topo_4PPD_interp", "bebcb917-2790-4fed-ae3c-c47491d3c5c1"),
        ("alt_32PPD", "f2c36a6b-ef02-4d83-8f1e-505c4068af23"),
        ("sar_32PPD", "2c0793d9-b887-4029-a5b6-d5846574a23e"),
        ("dtm_32PPD", "86027fa6-2366-465c-bd4e-bdf8580b13f0"),
    ):
        yield ("Titan", "satellite", "elevation", "Corlies Cassini RADAR " + layer, titan,
               "CUB", ECOMMONS + stream + "/content")
    yield ("Titan", "satellite", "elevation", "Cassini RADAR GTDR T077 surface fits",
           "https://astrogeology.usgs.gov/search/map/titan_cassini_gtdr_data",
           "ZIP", USGS + "Titan/Cassini/GTDR/gtdr-data.zip")
    yield ("Enceladus", "satellite", "radius", "Bland Cassini ISS control points",
           "https://astrogeology.usgs.gov/search/map/enceladus_cassini_iss_global_point_cloud",
           "CSV", "https://planetarymaps.usgs.gov/mosaic/Enceladus/"
           "enceladus_cassini_iss_shapemodel_bland_2019/enceladus_2019pm_point_cloud.csv")
    # Despite the filenames, each sample has the 251,500 m mean radius removed.
    page = surveys.ASTRO + "enceladus_cassini_iss_gridded_radius_2_2km"
    ckan = "https://astrogeology.usgs.gov/ckan/dataset/435746d3-8c87-4717-a25e-01efeef81765/resource/"
    for region, location in (
        ("global", surveys.USGS + "Enceladus/enceladus_cassini_iss_shapemodel_bland_2019/"
         "enceladus_2019pm_radius.tif"),
        ("north", ckan + "e28d5d61-327b-46c7-b7aa-6d57c937b842/download/enceladus_2019pm_nps_radius.tif"),
        ("south", ckan + "6166f2a8-6796-4d59-bcbd-2cccba528653/download/enceladus_2019pm_sps_radius.tif"),
    ):
        yield ("Enceladus", "satellite", "elevation", "Bland Cassini ISS 2.2 km " + region,
               page, "TIF", location)
    yield ("Europa", "satellite", "elevation", "Matteoni Ménec Fossae shape from shading",
           "https://doi.org/10.35003/8CU23S", "TIF", MENEC)
    # The published band contains negative samples, so it cannot be used
    # directly as a radial distance. Keep it out of elevation/radius queries.
    yield ("Ganymede", "satellite", "synthetic relief", "Tosi Nippur Sulcus radar simulation",
           "https://zenodo.org/records/7341462", "DAT", "https://zenodo.org/records/7341462/"
           "files/2400i_DEM_radius_equi_prep_sh_rad_coord.dat?download=1")
    jaxa = "https://data.darts.isas.jaxa.jp/pub/hayabusa2/paper/Watanabe_2019/"
    for size, ext in (("800k", "obj"), ("200k", "obj"), ("49k", "obj"), ("49k", "dat"), ("3M", "csv")):
        product = "radius" if ext == "csv" else "derived shape"
        yield ("162173 Ryugu", "asteroid", product, "Hayabusa2 SfM " + size,
               jaxa, ext.upper(), f"{jaxa}SHAPE_SFM_{size}_v20180804.{ext}")


def birch_rows():
    """Titan polar mapping products distributed by Birch et al."""
    page = "https://data.astro.cornell.edu/titan_polar_mapping_birch/full_dataset/Topography%20Data/"
    # The Ontario mosaic alongside these uses unitless 8-bit pixels.
    for layer, filename in (
        ("DTM global", "MOSAIC_DTM_EquiCylindrical_Global_PPD_64_2.cub"),
        ("DTM north pole", "MOSAIC_DTM_NPOLA_180W180E_55N90N_064PPD_v1.cub"),
        ("DTM south pole", "MOSAIC_DTM_SPOLA_180W180E_90S55S_064PPD_v1.cub"),
        ("DEM north Ligeia", "North_DEM_LegeiaLevel_MRG_64-29_25-28_25-29_64-28.cub"),
        ("DEM north T48/T58", "North_DEM_t48_t58_1404m_FINAL.cub"),
        ("SARtopo global", "SARTOPO_MOSAIC_032PPD_180W180E_90S90N.cub"),
        ("DEM south T57/T58/T65", "SOUTH_SPOLA_t57_t58_t65_mrg_grid_05May10_flat_lake_neg702_grid.cub"),
    ):
        yield ("Titan", "satellite", "elevation", "Birch Cassini RADAR " + layer,
               page, "CUB", page + filename)


def literals(text, aliases):
    # Only the archive's return values. Rewrite its simple keys, single-quoted
    # strings and explicit dataset references into JSON. Never run the script.
    def token(match):
        string, key, alias, field, suffix = match.groups()
        if key:
            return json.dumps(key) + ":"
        if alias:
            return json.dumps(aliases[alias][field] + (suffix or ""))
        return json.dumps(string) if string is not None else ""

    converted = re.sub(
        r",(?=\s*[}\]])"  # trailing commas
        r"|'([^'\\]*)'"
        r"|(\w+)\s*:"
        r"|(\w+)\.(name|link|basepath)(?:\s*\+\s*'([^'\\]*)')?",
        token, text,
    )
    return json.loads(converted)


def pds_rows(data, datasets):
    definitions = literals(datasets.split("return", 1)[1].rsplit("}", 1)[0], {})
    aliases = {name: definitions[key] for name, key in re.findall(
        r"const (\w+) = Datasets\['(\w+)'\]", data)}
    arrays = re.findall(r"return\s*(\[.*?\])\s*;?\s*\}\)", data, re.S)
    # Phoebe also appears as a name-only placeholder.
    bodies = [item for array in arrays for item in literals(array, aliases) if "datasets" in item]
    if not bodies or len(bodies) != data.count("datasets:"):
        raise ValueError("Unrecognized Small Bodies Node table")
    for body in bodies:
        kind = {"1 Ceres": "dwarf planet", "486958 Arrokoth": "Kuiper belt object"}.get(
            body["name"], body["type"])
        for dataset in body["datasets"]:
            files = dataset["files"]["data"]
            for item in [files["primary"], *(files.get("derived") or [])]:
                if item:
                    role = "shape" if item is files["primary"] else "derived shape"
                    yield (body["name"], kind, role, dataset["name"],
                           dataset["link"].replace("http:", "https:"), item["fileFormat"],
                           urljoin(PDS, item["downloadLink"]))


def damit_rows(records):
    for row in records:
        body = " ".join(filter(None, (row["number"], row["name"], row["designation"])))
        kind = "dwarf planet" if row["number"] == "1" else "asteroid"
        fit = f"DAMIT {row['family']} {row['model_id']} · scale {row['scale']} · shape {row['shape']}"
        yield (body, kind, "shape solution", fit, row["source"], "", "")


def usgs_rows(listing, source):
    root = ET.fromstring(listing)
    if root.findtext("{*}IsTruncated") != "false":
        raise ValueError(f"Check USGS listing for additional pages at {source}")
    for key in root.findall("{*}Contents/{*}Key"):
        path = Path(key.text)
        if not re.search(r"(_DEMs?|_DTM|_Topography)(_|\.)", path.name, re.I):
            continue
        if re.search("shade|color|ortho|slope", path.name, re.I):
            continue
        if path.suffix.lower() not in {".tif", ".tiff", ".cub", ".img", ".zip"}:
            continue
        body = path.parts[0]
        kind = {"Moon": "satellite", "Charon": "satellite", "Enceladus": "satellite",
                "Ceres": "dwarf planet", "Pluto": "dwarf planet"}.get(body, "planet")
        yield (body, kind, "elevation", path.stem, source, path.suffix[1:].upper(),
               USGS + quote(key.text))


def kernel_rows(listing, source):
    targets = {"didymos": "Didymos", "dimorphos": "Dimorphos", "lcy_donj": "Donaldjohanson",
               "bennu": "101955 Bennu"}
    for filename in re.findall(r'href="([\w.-]+\.bds)"', listing):
        for prefix, name in targets.items():
            if filename.startswith(prefix + "_"):
                kind = "satellite" if name == "Dimorphos" else "asteroid"
                yield (name, kind, "shape", filename, source, "DSK", source + filename)


def cassini_rows(read):
    regions = ["regional" + side + zone + "/topographyplus/"
               for side in ("leading", "trailing") for zone in ("equator", "highlat")]
    for moon in ("dione", "tethys", "mimas", "rhea", "phoebe"):
        version = "_V1_0" if moon == "phoebe" else ""
        base = CASSINI + f"satellite-{moon}.cassini.shape-models-maps{version}/data/"
        folders = ["global/", *regions] if moon in ("dione", "tethys") else [""]
        for folder in folders:
            url = base + folder
            listing = read(moon + "-" + (folder.split("/")[0] or "data") + ".html", url)
            files = set(re.findall(r'href="([\w.-]+)"', listing))
            if not files:
                raise ValueError(f"Missing Cassini listing at {url}")
            for filename in files:
                if not re.fullmatch(r"\w+_(?:(?:eq|np|sp)?radius|topo)_[gc]\.(?:tif|cub)", filename):
                    continue
                stem, extension = filename.rsplit(".", 1)
                label = stem + ".xml"
                if label not in files:
                    raise ValueError(f"Missing label for {url}{filename}")
                product = "radius" if "radius" in stem else "elevation"
                yield (moon.title(), "satellite", product, "Cassini SPC " + stem,
                       url + label, extension.upper(), url + filename)


def collect(read, include_damit):
    def sbn(name):
        return read(name, PDS + "shape-models/js/" + name)

    # The browser repeats Ceres' global ICQ link under the regional Occator
    # heading. Retain its first (global) description. NAIF also repeats Bennu.
    rows = {}
    for row in pds_rows(sbn("app.Data.js"), sbn("app.Datasets.js")):
        rows.setdefault(row[-1].replace(spacecraft.ROSETTA_ALIAS, spacecraft.ROSETTA), row)
    for row in spacecraft.rosetta(read):
        rows[row[-1]] = row  # Prefer the specific PDS label over the browser link.
    for row in primary_rows():
        rows.setdefault(row[-1], row)
    for row in spacecraft.dawn(read):
        rows.setdefault(row[-1], row)
    for mission in ("dart", "lucy", "orex"):
        url = f"https://naif.jpl.nasa.gov/pub/naif/pds/pds4/{mission}/{mission}_spice/spice_kernels/dsk/"
        kernels = list(kernel_rows(read(mission + ".html", url), url))
        if not kernels:
            raise ValueError(f"No recognized kernels in {url}")
        for row in kernels:
            rows.setdefault(row[-1], row)
    yield from rows.values()
    yield from spacecraft.phobos(read)
    yield from cassini_rows(read)
    yield from surveys.planetary(read)
    yield from surveys.mercury_poles()
    yield from pgda.lunar(read)
    yield from surveys.landing_strips()
    yield from surveys.mosaics()
    yield from surveys.etopo(read)
    yield from gebco_rows()
    yield from harmonics.planetary(read)
    yield from harmonics.earth(read)
    yield from alternate_rows()
    yield from birch_rows()

    for prefix in ("Ceres", "Charon", "Enceladus", "Mercury", "Moon/Apollo", "Moon/LRO",
                   "Pluto", "Venus"):
        url = USGS + "?list-type=2&prefix=" + prefix + "/"
        listing = read(prefix.replace("/", "-") + ".xml", url)
        yield from usgs_rows(listing, url)
    stac = ("https://stac.astrogeology.usgs.gov/api/collections/"
            "galileo_usgs_photogrammetrically_controlled_dtms/items")
    items = json.loads(read("europa.json", stac))
    if len(items["features"]) != items["numberMatched"]:
        raise ValueError(f"Check for additional pages at {stac}")
    for feature in items["features"]:
        yield ("Europa", "satellite", "elevation", feature["id"], stac, "TIF",
               feature["assets"]["dtm"]["href"])
    if include_damit:
        yield from damit_rows(damit.search())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=CACHE)
    parser.add_argument("--out", type=Path, default=CACHE / "catalog.csv")
    parser.add_argument("--fetch", action="store_true", help="download missing metadata")
    parser.add_argument("--damit", action="store_true", help="include the local DAMIT shape solution index")
    args = parser.parse_args()
    pending = {}

    def read(name, url):
        path = args.cache / name
        if not path.exists():
            if not args.fetch:
                raise FileNotFoundError(f"{path} missing. Use --fetch to cache metadata.")
            pending[path] = subprocess.check_output([
                "curl", "-fsSL", "--proto", "=https", "--retry", "2",
                "--max-filesize", "8000000", "--max-time", "60", url,
            ])
            return pending[path].decode("utf-8-sig")
        return path.read_text(encoding="utf-8-sig")

    rows = sorted(collect(read, args.damit))
    # Avoid caching a server error page if an archive returns it as HTTP 200.
    if pending:
        args.cache.mkdir(parents=True, exist_ok=True)
        for path, data in pending.items():
            path.write_bytes(data)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(FIELDS)
        writer.writerows(rows)
    print(f"Wrote {len(rows)} rows to {args.out}")


if __name__ == "__main__":
    main()
