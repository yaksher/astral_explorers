"""Offline checks for terrain name, product and site search."""

import csv
import math
import unittest

import find as f


class FindTests(unittest.TestCase):
    def test_default_game_roster(self):
        results = f.search()
        self.assertEqual(set(results), {"game"})
        self.assertEqual(results["game"]["total"], 21)
        self.assertEqual(len(results["game"]["matches"]), 21)
        self.assertEqual({r["body"].lower() for r in results["game"]["matches"]},
                         {p.stem for p in f.DATA.glob("*.dem")})
        for row in results["game"]["matches"]:
            self.assertTrue((f.ROOT / row["source"]).is_file())
            self.assertGreater(row["equatorial_spacing_m"], 0)

    def test_every_catalog_label(self):
        with (f.DATA / "catalog.csv").open(encoding="utf-8", newline="") as src:
            records = list(csv.DictReader(src))
        for body in {r["body"] for r in records}:
            rows = f.search(body, only="catalog", limit=len(records))["catalog"]["matches"]
            self.assertLessEqual({r["download"] for r in records if r["body"] == body},
                                 {r["download"] for r in rows}, body)
        self.assertEqual(f.search("1999 RQ36", only="catalog"),
                         f.search("Bennu", only="catalog"))
        self.assertEqual(f.search("1999 KW4", only="catalog")["catalog"]["total"], 2)
        self.assertEqual(f.search("1999 KW4 Beta", only="catalog")["catalog"]["total"], 1)

    def test_exact_aliases(self):
        for alias, name in (("Lune", "Moon"), ("Ceres", "1"),
                            ("Phobos", "Mars I"), ("1998 KY26", "1998KY26")):
            with self.subTest(alias=alias):
                result = f.search(alias)
                self.assertTrue(result)
                self.assertEqual(result, f.search(name))

    def test_namesakes(self):
        io = f.search("Io")
        self.assertTrue(io)
        self.assertNotIn("asteroids", io)
        asteroid = f.search("85 Io", only="asteroids")
        self.assertGreater(asteroid["asteroids"]["total"], 0)
        self.assertEqual(asteroid, f.search("Io", only="asteroids"))
        titan = f.search("Titan", only="game")
        titania = f.search("Titania", only="game")
        self.assertNotEqual(titan, titania)
        self.assertEqual(titan["game"]["total"], 1)
        self.assertEqual(titania["game"]["total"], 1)
        self.assertEqual(f.search("593"), f.search("Titania", only="asteroids"))

    def test_text(self):
        results = f.search("Mars", text="HRSC", only="game")
        self.assertEqual(results["game"]["total"], 1)
        self.assertFalse(f.search("Mars", text="HRSC", only="asteroids"))
        for options in ({"body": "..."}, {"limit": 0}, {"text": " "}, {"max_spacing": 5},
                        {"body": "Venus", "at": (0, 0)}, {"at": (0, 0)}):
            with self.assertRaises(ValueError):
                f.search(**options)

    def test_shared_dataset(self):
        for body in ("Ganymede", "Callisto"):
            with self.subTest(body=body):
                rows = f.search(body, only="catalog", limit=1000)["catalog"]["matches"]
                self.assertTrue(any(r["body"] == "Ganymede and Callisto" for r in rows))

    def test_catalog_limit_keeps_total(self):
        full = f.search("Moon", only="catalog", limit=1000)["catalog"]
        short = f.search("Moon", only="catalog", limit=2)["catalog"]
        self.assertGreater(full["total"], 2)
        self.assertEqual(short["total"], full["total"])
        self.assertEqual(short["matches"], full["matches"][:2])
        for row in short["matches"]:
            self.assertTrue(all(row[k] for k in ("body", "dataset", "source", "download")))

    def test_lunar_site(self):
        result = f.search("Moon", at=(-84.225586, 69.303844), max_spacing=5)
        self.assertEqual(set(result), {"sites"})
        rows = result["sites"]["matches"]
        self.assertTrue(any("Amundsen" in str(r) for r in rows))
        self.assertFalse(f.search("Moon", at=(-84.6, 73.5), max_spacing=5))

    def test_invalid_site_inputs(self):
        for at in ((91, 0), (0, 181), (math.nan, 0), (0, math.inf)):
            with self.subTest(at=at), self.assertRaises(ValueError):
                f.search("Moon", at=at)
        for spacing in (0, -1, math.nan, math.inf):
            with self.subTest(spacing=spacing), self.assertRaises(ValueError):
                f.search("Moon", at=(-90, 0), max_spacing=spacing)


if __name__ == "__main__":
    unittest.main()
