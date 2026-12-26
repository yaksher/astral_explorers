"""Offline metadata join and field semantics for the DAMIT shape index."""

import gzip
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import damit


PAGE = """Total rows count: <strong>1</strong>
<table><tr><th>First</th></tr><tr>
<td><a href="/projects/damit/asteroid_models/view/777">777</a></td>
<td><a href="/projects/damit/asteroids/view/101">2 Pallas</a></td>
<td><span title="Calibrated Size" data-content="...">1 (Yes)</span></td>
<td><span title="Nonconvex">  </span></td>
<td><span title="Version">2011-02-20</span></td>
</tr></table>"""
OBJECT = dict(id="101", number="2", name="Pallas", designation="")
FIT = dict(id="777", asteroid_id="101", calibrated_size="1", nonconvex="", version="2011-02-20")


class DamitTests(unittest.TestCase):
    def test_read_fields_and_reject_changed_metadata(self):
        self.assertEqual(damit.parse_page(PAGE), (1, [FIT]))
        for bad in ("<html>error</html>", PAGE.replace("1 (Yes)", "Yes"),
                    PAGE.replace("Nonconvex", "Convex"), PAGE.replace("view/777", "view/")):
            with self.assertRaises(ValueError):
                damit.parse_page(bad)
        with TemporaryDirectory() as folder:
            path = Path(folder)
            (path / "models-0001.html.gz").write_bytes(gzip.compress(PAGE.replace(
                "<strong>1", "<strong>2").encode()))
            with self.assertRaisesRegex(ValueError, "pagination"):
                list(damit.page_models(path, False))

    def test_table_validation(self):
        with TemporaryDirectory() as folder:
            path = Path(folder)
            table = path / "asteroids.csv"
            table.write_text("\ufeffid,number,name,designation\n101,2,Pallas,\n", encoding="utf-8")
            self.assertEqual(damit.table(path, False, "asteroids"), [OBJECT])
            for bad in ("<html>error</html>", "id,number,name,designation\n101,2\n"):
                table.write_text(bad, encoding="utf-8")
                with self.assertRaises(ValueError):
                    damit.table(path, False, "asteroids")

    def test_join_keeps_fits_and_distinguishes_unset_flags(self):
        other = dict(FIT, id="778", calibrated_size="0", nonconvex="1")
        rows = damit.join([OBJECT], [FIT, other], [dict(FIT, calibrated_size="", nonconvex="0")])
        self.assertEqual(len(rows), 3)
        self.assertEqual([r[6:8] for r in rows],
                         [("km", "unknown"), ("unit volume", "nonconvex"), ("unknown", "convex")])
        self.assertTrue(rows[0][-1].endswith("/asteroid_models/view/777"))
        self.assertTrue(rows[2][-1].endswith("/tumblers/view/777"))
        self.assertEqual(damit.pack(rows), damit.pack(damit.join(
            [OBJECT], [other, FIT], [dict(FIT, calibrated_size="", nonconvex="0")])))
        with TemporaryDirectory() as folder:
            path = Path(folder) / "index.gz"
            path.write_bytes(damit.pack(rows))
            self.assertEqual(len(list(damit.search("Pallas", False, path))), 3)
            self.assertEqual(len(list(damit.search("2", True, path))), 1)
            self.assertFalse(list(damit.search("7", False, path)))

    def test_reject_missing_or_duplicate_references(self):
        for bodies, models in (([OBJECT] * 2, [FIT]), ([OBJECT], [FIT] * 2),
                               ([], [FIT]), ([OBJECT], [dict(FIT, nonconvex="2")])):
            with self.assertRaises(ValueError):
                damit.join(bodies, models, [])

    def test_published_snapshot(self):
        rows = list(damit.search())
        self.assertEqual(len({r["source"] for r in rows}), len(rows))
        self.assertEqual(sum(r["family"] == "model" for r in rows), 37792)
        self.assertEqual(sum(r["family"] == "tumbler" for r in rows), 8)
        for query, expected in (("2008TC3", "2008 TC3"), ("Kamo'oalewa", "Kamo‘oalewa"),
                                ("pALLas", "Pallas")):
            matches = list(damit.search(query))
            self.assertTrue(any(expected in (r["name"], r["designation"]) for r in matches))
        self.assertEqual({r["number"] for r in damit.search("2")}, {"2"})
        self.assertTrue(all(r["scale"] == "km" for r in damit.search("", km=True)))


if __name__ == "__main__":
    unittest.main()
