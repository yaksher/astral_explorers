"""Spacecraft topography and three-dimensional small-body release indexes."""

import csv
import re

from surveys import names


DAWN = "https://sbnarchive.psi.edu/pds3/dawn/fc/"
PHOBOS = "https://pds-geosciences.wustl.edu/mex/mex-msa-hrsc-5-refdr-phobos-maps-v1/mexhrs_5001/data/dtm/"
ROSETTA = "https://pds-smallbodies.astro.umd.edu/holdings/ro-c-multi-5-67p-shape-v2.0/"
ROSETTA_ALIAS = ROSETTA.replace("pds-smallbodies.", "pdssbn.")


def dawn(read):
    # Each Dawn IMG carries its own map label. The catalogs also detail the
    # SPG coordinate system, which varies between releases.
    for body, kind, key, volume, folder, phase, count in (
        ("1 Ceres", "dwarf planet", "ceres-regions", "DWNCLSPG_2", "DTM/", "LAMO", 7),
        ("1 Ceres", "dwarf planet", "ceres-hamo", "DWNCHSPG_2", "", "HAMO", 3),
        ("4 Vesta", "asteroid", "vesta-stereo", "DWNVSPG_2", "", "HAMO", 3),
    ):
        base = DAWN + volume + "/"
        url = base + "DATA/" + folder
        files = names(read(key + ".html", url), url)
        grids = sorted(f for f in files if f.endswith("_DTM.IMG"))
        if len(grids) != count:
            raise ValueError(f"Check Dawn DTMs in {url}")
        target = body.split()[1].upper()
        label = base + f"CATALOG/FC2_{target}_{phase}_DTM_SPG_DS.CAT"
        for name in grids:
            yield (body, kind, "elevation", "Dawn FC2 SPG " + name[:-4], label, "IMG", url + name)


def phobos(read):
    files = names(read("phobos-dtm.html", PHOBOS), PHOBOS)
    # The IMG carries an attached label. The detached JP2 label refers
    # back to the original IMG via UNCOMPRESSED_FILE_NAME.
    stems = {f.rsplit(".", 1)[0] for f in files if f.startswith("hrsc_dtm_dt5_")}
    if len(stems) != 5:
        raise ValueError("Check Mars Express Phobos projections")
    for stem in sorted(stems):
        if not all(stem + ext in files for ext in (".lbl", ".img", ".jp2")):
            raise ValueError(f"Incomplete Phobos product {stem}")
        for ext in ("img", "jp2"):
            yield ("Phobos", "satellite", "elevation", "Mars Express " + stem,
                   PHOBOS + stem + ".lbl", ext.upper(), PHOBOS + stem + "." + ext)


def rosetta(read):
    """Join the PDS product index to the manifest by complete relative path."""
    labels = {}
    index = read("rosetta-tab", ROSETTA + "index/index.tab")
    for volume, spec, release, product, _ in csv.reader(index.splitlines()):
        label = spec.strip().lower()
        if (volume != "SBNRO_0001" or release != "RO-C-MULTI-5-67P-SHAPE-V2.0"
                or not re.fullmatch(r"data/(spice_dsk|triplate)/\w+/\w+/\w+\.lbl", label)
                or label in labels):
            raise ValueError(f"Unexpected Rosetta product {spec}")
        team, variant = label.split("/")[2:4]
        labels[label] = ("shape", f"Rosetta {team.upper()} {variant.upper()} {product.strip()}")
    if not labels:
        raise ValueError("Missing Rosetta products")

    # This additional conversion has a label but is outside the science index.
    labels["extras/cshp_dv_047_02_hires_stl.lbl"] = ("derived shape", "Rosetta SPC_ESA MTP009 STL")
    found = set()
    payloads = {}
    manifest = read("rosetta-checksum.tab", ROSETTA + "index/checksum.tab")
    for line in manifest.splitlines():
        digest, name = line.split()
        if not name.startswith(("data/", "extras/")) or name == "extras/extrinfo.txt":
            continue
        stem, ext = name.rsplit(".", 1)
        label = stem + ".lbl"
        if label not in labels or not re.fullmatch(r"[0-9a-f]{32}", digest):
            raise ValueError(f"Unrecognized Rosetta file {name}")
        if ext == "lbl" and name not in found:
            found.add(name)
        elif ext in ("bds", "wrl", "obj", "ros", "stl") and label not in payloads:
            payloads[label] = (name, "DSK" if ext == "bds" else ext.upper())
        else:
            raise ValueError(f"Unexpected Rosetta format or duplicate file {name}")
    if found != labels.keys() or payloads.keys() != labels.keys():
        raise ValueError("Incomplete Rosetta manifest")
    for label, (product, description) in labels.items():
        name, fmt = payloads[label]
        yield ("67P/Churyumov–Gerasimenko", "comet", product, description,
               ROSETTA + label, fmt, ROSETTA + name)
