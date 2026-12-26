"""Offline regional index checks."""

import csv
import gzip
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import regional as r


class RegionalTests(unittest.TestCase):
    def test_longitudes(self):
        self.assertEqual(r.bounds(357, -1, 2, 3), (-3, -1, 2, 3))
        self.assertEqual(r.bounds(170, -1, 190, 3), (170, -1, -170, 3))
        self.assertEqual(r.bounds(0, -90, 360, 90), (-180, -90, 180, 90))

    def test_lroc_excludes_secondary_images(self):
        def record(name):
            fields = [""] * 27
            fields[2] = "set/LROLRC_2001/DATA/SDP/NAC_IFPASP/site/" + name
            fields[17] = "EAST"
            fields[21:26] = ["2.1", "11", "9", "315", "313"]
            return fields
        rows = [record(f"NAC_IFPASP_123_{x}.LBL") for x in ("SHADE", "GOODPIXEL", "DEM")]
        tile, = r.lunar_rows(rows)
        self.assertEqual(tile[3:8], (-47, 9, -45, 11, 2.1))
        self.assertTrue(tile[8].endswith("_DEM.LBL"))
        self.assertTrue(tile[9].endswith("_DEM.TIF"))

    def test_stac_paging_and_duplicate_cursor(self):
        with TemporaryDirectory() as tmp:
            def page(index, name):
                data = {"numberMatched": 2, "features": [{"collection": r.CTX, "id": name}]}
                (Path(tmp) / f"{r.CTX}-sorted-{index}.json").write_text(json.dumps(data))
            page(0, "A")
            page(1, "B")
            self.assertEqual([i["id"] for i in r.stac_items(Path(tmp), False, r.CTX)], ["A", "B"])
            page(1, "A")
            with self.assertRaises(ValueError):
                list(r.stac_items(Path(tmp), False, r.CTX))

    def test_stac_height_keys(self):
        with TemporaryDirectory() as tmp:
            item = {"collection": r.CTX, "id": "pair",
                    "assets": {k: {"href": k} for k in ("hillshade", "dem", "geoid_adjusted_dem")}}
            path = Path(tmp) / f"{r.CTX}-pair.json"
            path.write_text(json.dumps(item))
            links = r.resolve(Path(tmp), False, r.item_url(item))
            self.assertEqual(set(links), {"dem", "geoid_adjusted_dem"})

    def test_hirise_join_keeps_revisions_distinct(self):
        with TemporaryDirectory() as tmp:
            key = "DTEEC_001336_1560_001534_1560_U01"
            other = key[:-1] + "2"
            names = (key, other, key + "_hillshade", key.replace("DTE", "DTF"))
            objects = "".join(f"<Contents><Key>obs/{x}.tif</Key></Contents>" for x in names)
            (Path(tmp) / "hirise-0.xml").write_text(
                f"<ListBucketResult><IsTruncated>false</IsTruncated>{objects}</ListBucketResult>")
            files = r.hirise_files(Path(tmp), False)
            item = {"collection": r.HIRISE, "id": key, "bbox": [-34, -24, -33, -23]}
            ode = {"Count": 0, "Products": {"Product": []}}
            first, second = r.hirise_rows(ode, [item], files)
            self.assertEqual(first[3:7], tuple(item["bbox"]))
            self.assertEqual(first[-1], r.ARD + "obs/" + key + ".tif")
            self.assertEqual(second[3:7], ("",) * 4)

    def test_snapshot(self):
        path = r.ROOT / "content/terrain/regional.csv.gz"
        with gzip.open(path, "rt", encoding="utf-8") as stream:
            rows = list(csv.DictReader(stream))
        self.assertEqual(len(rows), len({row["id"] for row in rows}))
        self.assertEqual({x["series"] for x in rows},
                         {"HiRISE", "NAC_DTM", "NAC_IFPASP", "WAC_GLD100",
                          "HRSC_areoid", "HRSC_spheroid"})
        for row in rows:
            self.assertTrue((row["primary"] or row["usgs_hirise"]).startswith("https://"))
            if row["west"]:
                self.assertTrue(-180 <= float(row["west"]) <= 180)
                self.assertTrue(-180 <= float(row["east"]) <= 180)
                self.assertLessEqual(float(row["south"]), float(row["north"]))

    def test_hrsc_joins_official_index_by_file_and_rejects_missing_variants(self):
        def record(code):
            name = f"H0010_0009_{code}4.IMG"
            return [f"DATA/0010/{name}", name, "", "MEX-M-HRSC-5-REFDR-DTM-V1.0", "", ""]
        def result(code):
            p = dict(LabelURL=r.HRSC + record(code)[0].lower(), ProductURL="https://example.org",
                     Map_scale="50", Center_longitude="359.75", Westernmost_longitude="0.1",
                     Easternmost_longitude="359.7", Minimum_latitude="-1", Maximum_latitude="1",
                     Footprint_C0_geometry="POLYGON ((-1.1 0, -1 0.9, 0.5 -1, -1.1 0))")
            return {"Count": "1", "Products": {"Product": [p]}}
        records = [record(k) for k in ("DT", "ND", "DA", "BL")]
        data = {k: result(k) for k in ("DT", "DA")}
        a, b = r.hrsc_rows(records, data)
        self.assertEqual((a[1], b[1]), ("HRSC_areoid", "HRSC_spheroid"))
        self.assertEqual(a[3:8], (-1.1, -1, 0.5, 1, 50))
        self.assertEqual(b[3:8], a[3:8])
        for invalid in ({"DA": result("DA")}, {"DA": result("DT"), "DT": result("DA")}):
            with self.assertRaises(ValueError):
                list(r.hrsc_rows(records, invalid))
        with self.assertRaises(ValueError):
            list(r.hrsc_rows(records + [record("DA")], data))
        data["DA"]["Count"] = "2"
        with self.assertRaises(ValueError):
            list(r.hrsc_rows(records, data))

    def test_hrsc_pairs_and_meridian_crossings(self):
        path = r.ROOT / "content/terrain/regional.csv.gz"
        with gzip.open(path, "rt") as stream:
            pairs = {r["id"]: r for r in csv.DictReader(stream) if r["series"].startswith("HRSC_")}
        self.assertEqual(len(pairs), 2740)
        for name, row in pairs.items():
            code = "DT4" if row["series"] == "HRSC_spheroid" else "DA4"
            self.assertTrue(name.endswith(code))
            self.assertTrue(row["primary"].endswith(name.lower() + ".img"))
            other = pairs[name[:-3] + ("DA4" if code == "DT4" else "DT4")]
            for field in ("west", "south", "east", "north", "m_per_pixel"):
                self.assertEqual(row[field], other[field])
        key = "H3132_0000_DA4"
        self.assertIn(key, {x["id"] for x in r.candidates(path, "Mars", 4.9, 0)})
        self.assertNotIn(key, {x["id"] for x in r.candidates(path, "Mars", 4.9, 95)})
        self.assertEqual(pairs["H0010_0009_DT4"]["m_per_pixel"], "50.0")

    def test_site_search(self):
        path = r.ROOT / "content/terrain/regional.csv.gz"
        sites = list(r.candidates(path, "Moon", -3.01, -23.42))
        self.assertTrue(all(x["body"] == "Moon" for x in sites))
        self.assertIn("NAC_DTM_APOLLO12", {x["id"] for x in sites})
        self.assertTrue(any(x["usgs_hirise"] for x in r.candidates(path, "Mars", 18.44, 77.45)))
        for lat, lon in ((91, 0), (0, float("nan")), (0, -181)):
            with self.assertRaises(ValueError):
                list(r.candidates(path, "Moon", lat, lon))

    def test_site_on_both_sides_of_dateline(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "strip.csv.gz"
            with gzip.open(path, "wt") as dst:
                dst.write("body,west,south,east,north\nMoon,170,-1,-170,1\nMoon,,,,\n")
            for lon in (-180, -171, 171, 180):
                self.assertEqual(len(list(r.candidates(path, "Moon", 0, lon))), 1)
            self.assertEqual(list(r.candidates(path, "Moon", 0, 12)), [])


if __name__ == "__main__":
    unittest.main()
