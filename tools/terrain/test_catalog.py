"""Offline catalogue checks with small archive fixtures and the published CSV."""

import csv
import json
from pathlib import Path
import unittest
from urllib.parse import urlsplit

import catalog
import damit
import harmonics
import pgda
import spacecraft
import surveys


DEFINITIONS = """app.factory('Datasets', function() {
    return {'Survey': {
        name: 'Optical models',
        link: 'https://example.org/optical',
        basepath: 'https://example.org/files/'
    }}
});"""
DATA = """app.factory('Satellites', function (Datasets) {
    const Ref = Datasets['Survey'];
    return [{name: 'Phoebe'}, {
        name: 'Phoebe', type: 'satellite', datasets: [{
            name: Ref.name, link: Ref.link,
            files: {
                data: {
                    primary: {downloadLink: Ref.basepath + 'moon.tab', fileFormat: 'TAB'},
                    derived: [{downloadLink: 'files/moon.obj', fileFormat: 'OBJ',}]
                },
                previews: {default: {path: 'photo.png', fileFormat: 'PNG'}}
            }
        }]
    }]
});"""


class CatalogTests(unittest.TestCase):
    def test_pds_references_and_previews(self):
        primary, derived = catalog.pds_rows(DATA, DEFINITIONS)
        self.assertEqual(primary, ("Phoebe", "satellite", "shape", "Optical models",
                                   "https://example.org/optical", "TAB",
                                   "https://example.org/files/moon.tab"))
        self.assertEqual(derived[2], "derived shape")
        self.assertEqual(derived[-2:], ("OBJ", catalog.PDS + "files/moon.obj"))

    def test_rejects_unknown_expressions_and_lost_tables(self):
        for invalid in (DATA.replace("Ref.name", "getName()"), DATA.replace("return", "missing")):
            with self.assertRaises(ValueError):
                list(catalog.pds_rows(invalid, DEFINITIONS))

    def test_damit_internal_id_and_unnumbered_body(self):
        numbered = next(catalog.damit_rows(damit.search("2")))
        provisional = next(catalog.damit_rows(damit.search("2008 TC3")))
        self.assertEqual(numbered[0], "2 Pallas")
        self.assertEqual(numbered[4:], (damit.DAMIT + "asteroid_models/view/101", "", ""))
        self.assertEqual(provisional[0], "2008 TC3")
        self.assertEqual(provisional[4:], (damit.DAMIT + "tumblers/view/1", "", ""))

    def test_elevation_only_from_complete_listing(self):
        files = ["a_DEM.tif", "a_DEM.jpg", "a_DEM_shade.tif", "a_mosaic.tif", "a_DEM.lbl"]
        contents = "".join(f"<Contents><Key>Moon/{f}</Key></Contents>" for f in files)
        listing = f'<ListBucketResult xmlns="urn:s3"><IsTruncated>false</IsTruncated>{contents}</ListBucketResult>'
        row, = catalog.usgs_rows(listing, "source")
        self.assertEqual(row[-1], catalog.USGS + "Moon/a_DEM.tif")
        with self.assertRaises(ValueError):
            list(catalog.usgs_rows(listing.replace("false", "true"), "source"))

    def test_cassini_rejects_unlabelled_height(self):
        with self.assertRaisesRegex(ValueError, "Missing label"):
            list(catalog.cassini_rows(lambda name, url: '<a href="dione_eqradius_g.tif">'))

    def test_megdr_radii_and_heights_have_distinct_paired_labels(self):
        url = surveys.MOLA + "meg004/"
        listing = "".join(f'<A HREF="{urlsplit(url).path}meg{k}90n000cb.{ext}">'
                          for k in "acrt" for ext in ("img", "xml"))
        listing += '<a href="/other/megt90n000eb.img">'

        def grids(text):
            return list(surveys.labelled(lambda *_: text, "fixture", url, "Mars",
                                         "MOLA", r"meg[tr]\w+\.img", ".xml"))
        radius, height = grids(listing)
        self.assertEqual((radius[2], height[2]), ("radius", "elevation"))
        self.assertEqual(radius[4], url + "megr90n000cb.xml")
        self.assertEqual(height[6], url + "megt90n000cb.img")
        with self.assertRaisesRegex(ValueError, "Missing label"):
            grids(listing.replace("megr90n000cb.xml", "megr90n000cb.hdr"))
        with self.assertRaisesRegex(ValueError, "Missing MOLA"):
            grids("<html>error</html>")

    def test_sldem_compressed_grids_require_labels_and_exclude_quality(self):
        url = surveys.MIT + "SLDEM2015/GLOBAL/JP2/"
        listing = ('<a href="SLDEM2015_128_60S_60N_000_360.JP2">'
                   '<a href="SLDEM2015_128_60S_60N_000_360_JP2.LBL">'
                   '<a href="SLDEM2015_DATA_QUALITY.JP2">'
                   '<a href="SLDEM2015_DATA_QUALITY_JP2.LBL">')

        def grids(text):
            return list(surveys.labelled(lambda *_: text, "fixture", url, "Moon",
                                         "LOLA/Kaguya", r"SLDEM2015_\d+_\w+\.JP2", "_JP2.LBL"))

        row, = grids(listing)
        self.assertEqual(row[4:], (url + "SLDEM2015_128_60S_60N_000_360_JP2.LBL",
                                   "JP2", url + "SLDEM2015_128_60S_60N_000_360.JP2"))
        with self.assertRaisesRegex(ValueError, "Missing label"):
            grids(listing.replace("_JP2.LBL", ".LBL"))

    def test_etopo_rejects_incomplete_directory(self):
        with self.assertRaisesRegex(ValueError, "tile count"):
            list(surveys.etopo(lambda *_: '<a href="ETOPO_2022_v1_15s_N75W045_bed.tif">'))

    def test_pgda_accepts_unquoted_links_and_ignores_quality_maps(self):
        base = surveys.PGDA + "data/LOLA_5mpp/"
        terrain = "Site20v2/Site20v2_final_adj_5mpp_surf.tif"
        links = (f"<a href={base}{terrain}>LDEM</a>"
                 f"<a HREF='/data/LOLA_5mpp/{terrain}'>same</a>"
                 f'<a href="{base}{terrain.replace("surf", "toterr")}">error</a>'
                 f"<a href=https://example.org/data/LOLA_5mpp/{terrain}>other</a>")
        with self.assertRaisesRegex(ValueError, "expected 27"):
            next(pgda.lunar(lambda *_: links))
        listing = links + "".join(
            f"<a href={base}LM{i}/LM{i}_final_adj_5mpp_surf.tif>" for i in range(26))
        rows = pgda.lunar(lambda *_: listing)
        urls = {next(rows)[-1] for _ in range(27)}
        self.assertEqual(len(urls), 27)
        self.assertIn(base + terrain, urls)
        with self.assertRaisesRegex(ValueError, "expected 8"):
            next(rows)

    def test_artemis_requires_one_zip_for_each_site(self):
        files = [{"key": f"A3CLR22_{i}_Site_number_{i}.zip"} for i in reversed(range(13))]
        record = {"id": 17954508, "files": files + [{"key": "README.md"}]}
        rows = list(pgda.artemis(record))
        self.assertEqual(len(rows), 13)
        self.assertIn("A300 Site number 0", rows[0][3])
        self.assertEqual(rows[-1][-2], "ZIP")
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            list(pgda.artemis({**record, "files": files + files[:1]}))
        with self.assertRaisesRegex(ValueError, "13 Artemis"):
            list(pgda.artemis({**record, "files": files[1:]}))

    def test_survey_products_and_footprints(self):
        with (catalog.ROOT / "content/terrain/catalog.csv").open(encoding="utf-8", newline="") as f:
            records = list(csv.DictReader(f))
        files = {r["download"] for r in records}
        self.assertTrue({row[-1] for row in surveys.mosaics()} <= files)
        lunar = [url for url in files if url.startswith(surveys.MIT)]
        self.assertEqual(sum("/LDEM_" in url for url in lunar), 62)
        self.assertEqual(sum("/SLDEM2015_" in url and url.endswith(".IMG") for url in lunar), 40)
        self.assertEqual(sum("/SLDEM2015_" in url and url.endswith(".JP2") for url in lunar), 41)
        for r in records:
            if r["download"].startswith(surveys.MIT + "SLDEM2015/"):
                stem, ext = r["download"].rsplit(".", 1)
                self.assertEqual(r["source"], stem + ("_JP2.LBL" if ext == "JP2" else ".LBL"))
        self.assertFalse(any("LDEC_" in url or "_QUALITY_" in url for url in lunar))
        pgda_files = [r for r in records if r["body"] == "Moon" and r["source"].startswith(surveys.PGDA)]
        self.assertCountEqual([r["format"] for r in pgda_files],
                              ["TIF"] * 37 + ["GRD"] * 4 + ["TAR"])
        self.assertEqual(sum("A3CLR22_" in url for url in files), 13)
        for r in pgda_files:
            self.assertNotRegex(r["download"], r"LDEC|LDSM|_ADJ_|_err|_ldec")
        for role in ("radius", "elevation"):
            mars = [r for r in records if r["download"].startswith(surveys.MOLA) and r["product"] == role]
            self.assertEqual(len(mars), 29)
            self.assertEqual(sum("/polar/" in r["download"] for r in mars), 6)
        self.assertFalse(any("/gtdr_error." in url for url in files))
        self.assertIn(surveys.MLA + "hdem_75n_250m.img", files)
        self.assertIn(surveys.STEREO + "mosaic_allstereo.img", files)
        etopo = {Path(url).stem for url in files if url.startswith(surveys.ETOPO)}
        self.assertEqual(len(etopo), 354)
        for name in etopo:
            if name.endswith("_bed"):
                self.assertIn(name.removesuffix("_bed") + "_surface", etopo)

    def test_primary_numeric_products(self):
        rows = list(catalog.primary_rows())
        self.assertEqual(len(rows), 19)
        self.assertEqual(len({row[-1] for row in rows}), len(rows))
        labels = [row[4] for row in rows if row[2] in {"radius", "shape"} or row[5] == "IMG"]
        self.assertEqual(len(labels), 7)
        for label in labels:
            self.assertTrue(label.endswith((".CAT", ".lbl", ".xml")))

    def test_rosetta_matches_format_siblings_and_rejects_incomplete_manifests(self):
        stem = "data/spice_dsk/team/shap2/cg"
        extra = "extras/cshp_dv_047_02_hires_stl"
        index = f'"SBNRO_0001","{stem.upper()}.LBL  ","RO-C-MULTI-5-67P-SHAPE-V2.0","CG_DSK ","2016"'

        def collect(paths):
            manifest = "\n".join("a" * 32 + "  " + name + "   " for name in paths)
            return list(spacecraft.rosetta(lambda name, _: index if name == "rosetta-tab" else manifest))

        files = [stem + ".bds", extra + ".stl", extra + ".lbl", stem + ".lbl"]
        rows = collect(files)
        self.assertEqual([(r[2], r[5]) for r in rows], [("shape", "DSK"), ("derived shape", "STL")])
        self.assertEqual(rows[0][4], spacecraft.ROSETTA + stem + ".lbl")
        for bad in (files[1:], files[:-1], files + [stem + ".obj"], files + ["data/other.lbl"]):
            with self.assertRaises(ValueError):
                collect(bad)

    def test_spacecraft_downloads_keep_projections_and_alternative_formats(self):
        with (catalog.ROOT / "content/terrain/catalog.csv").open(encoding="utf-8", newline="") as f:
            rows = list(csv.DictReader(f))
        links = [r["download"] for r in rows]
        self.assertFalse(any(url.startswith(spacecraft.ROSETTA_ALIAS) for url in links))
        rosetta = [r for r in rows if r["download"].startswith(spacecraft.ROSETTA)]
        self.assertEqual(len(rosetta), 81)
        self.assertEqual(sum(r["format"] == "DSK" for r in rosetta), 36)
        for r in rosetta:
            self.assertEqual(r["source"], r["download"].rsplit(".", 1)[0] + ".lbl")
        self.assertEqual(sum(u.startswith(spacecraft.DAWN) and "_LAMO_L_" in u for u in links), 7)
        self.assertEqual(sum(u.startswith(spacecraft.DAWN) and "_STE_DTM" in u for u in links), 4)
        phobos = [r for r in rows if r["download"].startswith(spacecraft.PHOBOS)]
        self.assertEqual(len(phobos), 10)
        self.assertEqual(len({r["source"] for r in phobos}), 5)
        self.assertEqual({r["body"] for r in rows if r["format"] == "STL.GZ"}, {"Nix", "Hydra"})

    def test_phobos_needs_both_encodings_and_label(self):
        def listing(formats):
            return "".join(f'<a href="hrsc_dtm_dt5_{i}.{ext}">' for i in range(5) for ext in formats)

        items = list(spacecraft.phobos(lambda *_: listing(["img", "lbl", "jp2"])))
        self.assertEqual(len(items), 10)
        self.assertEqual(items[0][4], items[1][4])
        with self.assertRaisesRegex(ValueError, "Incomplete Phobos"):
            list(spacecraft.phobos(lambda *_: listing(["img", "lbl"])))

    def test_mercury_poles_separate_shadow_estimates_and_exclude_masks(self):
        rows = list(surveys.mercury_poles())
        self.assertEqual(len({r[-1] for r in rows}), 6)
        self.assertCountEqual([r[5] for r in rows], ["TIF"] * 4 + ["CUB", "ZIP"])
        self.assertEqual({r[:3] for r in rows}, {("Mercury", "planet", "elevation")})
        south = {r[3].split()[-1]: r[-1].split("/")[-1] for r in rows if "75S" in r[3]}
        self.assertEqual(south, {"interpolated": "HDEM_75S250M_ref2439p4km.tif",
                                 "filled": "HDEM_75S250M_ref2439p4km_filled.tif"})
        self.assertTrue(all("mask" not in r[-1] and "HDEC" not in r[-1] for r in rows))

    def test_alternate_surveys_keep_distinct_scales_and_data_types(self):
        rows = list(catalog.alternate_rows())
        self.assertEqual(len({row[-1] for row in rows}), 19)
        titan = [r for r in rows if r[-1].startswith(catalog.ECOMMONS)]
        self.assertEqual(len(titan), 5)
        self.assertEqual(sum("32PPD" in r[3] for r in titan), 3)
        self.assertTrue(all(r[5] == "CUB" and r[-1].endswith("/content") for r in titan))
        self.assertEqual({r[0] for r in rows if r[2] == "radius"}, {"162173 Ryugu", "Enceladus"})
        self.assertCountEqual([(r[2], r[5]) for r in rows if r[0] == "Enceladus"],
                              [("radius", "CSV")] + [("elevation", "TIF")] * 3)
        self.assertEqual([r[2] for r in rows if r[0] == "Ganymede"], ["synthetic relief"])
        self.assertEqual(sum(r[5] == "OBJ" for r in rows), 3)

    def test_birch_topography_keeps_distinct_products(self):
        rows = list(catalog.birch_rows())
        page = "https://data.astro.cornell.edu/titan_polar_mapping_birch/full_dataset/Topography%20Data/"
        self.assertEqual(len({r[-1] for r in rows}), 7)
        self.assertEqual({r[:3] for r in rows}, {("Titan", "satellite", "elevation")})
        self.assertTrue(all(r[4:6] == (page, "CUB") and r[-1].startswith(page) for r in rows))
        self.assertEqual(sum("DTM" in r[3] for r in rows), 3)
        self.assertEqual(sum("SARtopo" in r[3] for r in rows), 1)
        self.assertEqual({r[-1].removeprefix(page) for r in rows}, {
            "MOSAIC_DTM_EquiCylindrical_Global_PPD_64_2.cub",
            "MOSAIC_DTM_NPOLA_180W180E_55N90N_064PPD_v1.cub",
            "MOSAIC_DTM_SPOLA_180W180E_90S55S_064PPD_v1.cub",
            "North_DEM_LegeiaLevel_MRG_64-29_25-28_25-29_64-28.cub",
            "North_DEM_t48_t58_1404m_FINAL.cub",
            "SARTOPO_MOSAIC_032PPD_180W180E_90S90N.cub",
            "SOUTH_SPOLA_t57_t58_t65_mrg_grid_05May10_flat_lake_neg702_grid.cub",
        })

    def test_coefficients_keep_frames_and_reject_partial_or_mislabelled_records(self):
        def meta(name, url):
            record = int(url.rsplit("/", 1)[1])
            files = harmonics.MODELS[record][-1]
            return json.dumps({"id": record, "files": [{"key": key} for key in files]})

        rows = list(harmonics.planetary(meta))
        self.assertEqual(len({r[-1] for r in rows}), 38)
        self.assertEqual({r[2] for r in rows}, {"radius coefficients"})
        self.assertEqual(sum("LDEM128 principal" in r[3] for r in rows), 5)
        self.assertEqual(sum("LOLA mean Earth" in r[3] for r in rows), 4)
        self.assertTrue(all("BSHC" in r[3] for r in rows if r[5] == "SH.GZ"))
        self.assertEqual(sum("unnormalized" in r[3] for r in rows), 2)
        for bad in ({"id": 10809345, "files": []},
                    {"id": 42, "files": json.loads(meta("", "/10809345"))["files"]}):
            with self.assertRaisesRegex(ValueError, "coefficient inventory"):
                list(harmonics.planetary(lambda *_: json.dumps(bad)))

    def test_curtin_keeps_height_and_radius_separate(self):
        with (catalog.ROOT / "content/terrain/catalog.csv").open(encoding="utf-8", newline="") as f:
            records = [r for r in csv.DictReader(f) if r["download"].startswith(harmonics.CURTIN)]
        self.assertEqual(len(records), 36)
        self.assertCountEqual([r["product"] for r in records], ["radius"] * 12 + ["elevation"] * 12 +
                              ["radius coefficients"] * 3 + ["elevation coefficients"] * 9)
        for row in records:
            self.assertNotRegex(row["download"], r"RET20|ICE20|MSK|potential")
            if row["format"] in ("GRD", "BIN"):
                self.assertEqual("minus_6371000m" in row["download"], row["product"] == "radius")

        def listing(name, url):
            return "".join(f'<a href="{r["download"].removeprefix(url)}">' for r in records
                           if r["download"].startswith(url)) + '<a href="unrelated.grd">'

        self.assertEqual({r[-1] for r in harmonics.earth(listing)}, {r["download"] for r in records})
        with self.assertRaisesRegex(ValueError, "Missing Earth terrain"):
            list(harmonics.earth(lambda *_: ""))

    def test_published_downloads(self):
        path = catalog.ROOT / "content/terrain/catalog.csv"
        with path.open(encoding="utf-8", newline="") as f:
            reader = csv.DictReader(f)
            self.assertEqual(tuple(reader.fieldnames), catalog.FIELDS)
            rows = list(reader)
        self.assertEqual(len(rows), len({r["download"] for r in rows}))
        published = {tuple(r[field] for field in catalog.FIELDS) for r in rows}
        self.assertTrue(set(catalog.primary_rows()) <= published)
        self.assertEqual(len(set(catalog.gebco_rows())), 72)
        self.assertTrue(set(catalog.gebco_rows()) <= published)
        self.assertTrue(set(catalog.alternate_rows()) <= published)
        self.assertTrue(set(catalog.birch_rows()) <= published)
        self.assertTrue(set(surveys.mercury_poles()) <= published)
        self.assertEqual({r["product"] for r in rows},
                         {"shape", "derived shape", "radius", "elevation", "synthetic relief",
                          "elevation coefficients", "radius coefficients"})
        for row in rows:
            for url in (row["source"], row["download"]):
                self.assertEqual(urlsplit(url).scheme, "https")
                self.assertTrue(urlsplit(url).hostname)
            url = row["download"]
            ext = Path(urlsplit(url).path).suffix[1:].upper()
            if url.startswith(catalog.FIGSHARE):
                ext = {"44494754": "ZIP", "24176543": "STL.GZ", "24176603": "STL.GZ"}.get(
                    url.rsplit("/", 1)[1], "TIF")
            elif url.startswith(catalog.ECOMMONS):
                ext = "CUB"
            elif url == catalog.MENEC:
                ext = "TIF"
            elif row["product"] == "radius coefficients" and ext == "GZ":
                ext = ".".join(url.rsplit(".", 2)[1:]).upper()
            self.assertEqual("DSK" if ext == "BDS" else ext, row["format"])
            if row["product"] in ("radius", "elevation"):
                self.assertNotRegex(Path(url).stem.lower(), r"shade|slope|ortho|_error|quality")
        self.assertTrue(any(r["body"] == "Tethys" and r["product"] == "elevation" for r in rows))
        self.assertFalse(any("Occator" in r["dataset"] and "SPC181019" in r["download"]
                             for r in rows))


if __name__ == "__main__":
    unittest.main()
