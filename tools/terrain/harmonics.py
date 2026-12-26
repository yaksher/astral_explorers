"""Index radius and elevation coefficients, plus their companion Earth grids."""

import json
import re

from surveys import PDS


CURTIN = "https://ddfe.curtin.edu.au/models/"
GTMES = PDS + "messenger/mess-h-rss_mla-5-sdp-v1/messrs_1001/data/shadr/gtmes_150v05_sha."


def binary(prefix, degrees, suffix="bshc.gz"):
    # Mercury, Mars and LDEM128 have the same binary layout despite .sh.gz.
    return {f"{prefix}_{n}.{suffix}": f"BSHC degree {n}" for n in degrees}


COMMON = (719, 1439, 2879, 5759)
MODELS = {
    10809345: ("Mercury", "planet", "USGS SPG", binary("Mercury_shape", COMMON, "sh.gz")),
    3870926: ("Venus", "planet", "VenusTopo719", {"VenusTopo719.shape.gz": "text degree 719"}),
    10794059: ("Mars", "planet", "MOLA", binary("Mars_shape", COMMON, "sh.gz")),
    10820774: ("Moon", "satellite", "LOLA mean Earth", binary("Moon_LOLA_shape", COMMON)),
    11533784: ("Moon", "satellite", "LDEM128 principal axes",
               binary("Moon_LDEM128_shape_pa", (*COMMON, 11519), "sh.gz")),
    3870924: ("Moon", "satellite", "MoonTopo2600p principal axes (superseded)",
              {"MoonTopo2600p.shape.gz": "text degree 2600"}),
    10820608: ("1 Ceres", "dwarf planet", "DLR SPG",
               binary("Ceres_DLR_SPG_shape", (719, 1439, 2879, 5399))),
    10812848: ("1 Ceres", "dwarf planet", "JPL SPC", binary("Ceres_JPL_SPC_shape", (719, 1023))),
    10820681: ("4 Vesta", "asteroid", "DLR SPG", binary("Vesta_DLR_SPG_shape", COMMON)),
    12522382: ("16 Psyche", "asteroid", "Shepard", {
        "Psyche-Shepard2017.sh": "2017 text degree 29",
        "Psyche-Shepard2021.sh": "2021 text degree 10",
    }),
    10820812: ("433 Eros", "asteroid", "NEAR", {
        "Eros_NLR_shape_719.bshc.gz": "NLR BSHC degree 719",
        "Eros_SPC_shape_511.bshc.gz": "SPC BSHC degree 511",
    }),
    10813481: ("Enceladus", "satellite", "JPL SPC",
               binary("Enceladus_JPL_SPC_shape", (719, 1023))),
    10806604: ("Titan", "satellite", "Cassini", {
        "Titan_shape_Mitri2014_unnorm.sh": "Mitri 2014 unnormalized degree 6",
        "Titan_shape_Corlies2017_unnorm.sh": "Corlies 2017 unnormalized degree 8",
    }),
}


def planetary(read):
    for number, (body, kind, name, files) in MODELS.items():
        link = f"https://zenodo.org/records/{number}"
        meta = json.loads(read(f"zen-{number}.json", f"https://zenodo.org/api/records/{number}"))
        keys = [entry["key"] for entry in meta["files"]]
        if meta["id"] != number or sorted(keys) != sorted(files):
            raise ValueError(f"Check shape coefficient inventory at {link}")
        for filename, detail in files.items():
            ext = filename.split(".", 1)[1].upper()
            yield (body, kind, "radius coefficients", f"{name} {detail}", link,
                   ext, link + "/files/" + filename)
    yield ("Mercury", "planet", "radius coefficients", "GTMES150 SHADR degree 150 (use 148)",
           GTMES + "lbl", "TAB", GTMES + "tab")


def earth(read):
    """Exclude potentials, rock-equivalent mass, thickness, masks and plots."""
    def directory(folder, expected):
        html = read(folder.replace("/", "_") + ".html", CURTIN + folder + "/")
        links = set(re.findall(r'href="([^"]+)"', html))
        if not set(expected) <= links:
            raise ValueError(f"Missing Earth terrain files in {folder}")
        model = folder.split("/")[0]
        source = f"{CURTIN}{model}/readme_{model.lower()}.dat"
        for filename, (product, label) in expected.items():
            yield ("Earth", "planet", product, model + " " + label, source,
                   filename.rsplit(".", 1)[1].upper(), CURTIN + folder + "/" + filename)

    files = {}
    for variant, label in (("air", "surface"), ("bathy", "bathymetry"), ("bathy_bed", "bedrock")):
        for prefix, product in (("shape", "radius"), ("topo", "elevation")):
            files[f"Earth2012.{prefix}_{variant}.SHCto2160.zip"] = (
                product + " coefficients", label + " text degree 2160")
    yield from directory("Earth2012/topo_shape_to2160", files)

    for spacing, degree in (("1min", 10800), ("5min", 2160)):
        root = f"Earth2014/data_{spacing}/"
        topo, shape, gmt, spectra = {}, {}, {}, {}
        for layer in ("SUR2014", "BED2014", "TBI2014"):
            stem = f"{layer}.{spacing}.geod"
            for prefix, product, formats in (("Earth2014", "elevation", topo),
                                             ("Earth2014Shape_minus_6371000m", "radius", shape)):
                label = f"{layer} {spacing} {product}"
                formats[f"{prefix}.{stem}.bin"] = (product, label)
                gmt[f"{prefix}.{stem}.grd"] = (product, label + " GMT")
            spectra[f"Earth2014.{layer}.degree{degree}.bshc"] = (
                "elevation coefficients", f"{layer} BSHC degree {degree}")
        yield from directory(root + "topo_grids", topo)
        yield from directory(root + "shape_grids", shape)
        yield from directory(root + "GMT", gmt)
        yield from directory(root + f"shcs_to{degree}", spectra)
