"""Offline checks for the terrain atlas inventory and capture helpers."""

import base64
import json
import math
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from PIL import Image

import find
import gallery


class GalleryTests(unittest.TestCase):
    def test_inventory(self):
        data = gallery.inventory()
        expected = set("Mercury Venus Earth Moon Mars Phobos Deimos Ceres Vesta Io Europa "
                       "Ganymede Callisto Enceladus Titan Iapetus Miranda Titania Triton "
                       "Pluto Charon".split())
        worlds = data["worlds"]
        self.assertEqual(len(worlds), 21)
        self.assertEqual({w["body"] for w in worlds}, expected)
        for world in worlds:
            with self.subTest(body=world["body"]):
                self.assertEqual(len(world["camera"]), 3)
                for angle, limit in zip(world["camera"], (90, 180, 90)):
                    self.assertTrue(math.isfinite(angle) and abs(angle) <= limit)
                self.assertTrue(world["group"] and world["dataset"])
                self.assertTrue((find.DATA / world["source"]).is_file())
                self.assertTrue((find.ROOT / world["download"]).is_file())
                self.assertGreater(world["radius_km"], 0)
                self.assertGreater(world["width"], 0)
                self.assertGreater(world["height"], 0)
                self.assertLessEqual(world["min_m"], world["max_m"])
                self.assertTrue(0 <= world["packed_support_percent"] <= 100)

    def test_catalog_names(self):
        records = gallery.inventory()["records"]
        shared = [r for r in records if r["body"] == "Ganymede and Callisto"]
        self.assertTrue(shared)
        for row in shared:
            self.assertIn("ganymede", row["names"])
            self.assertIn("callisto", row["names"])
            self.assertNotIn("ganymedeandcallisto", row["names"])
        for name in ("Io", "Europa", "Titania"):
            with self.subTest(name=name):
                self.assertFalse(any(r["kind"] == "asteroid" and
                                     find.key(name) in r["names"] for r in records))

    def test_grid_payload(self):
        worlds = {w["body"]: w for w in gallery.inventory()["worlds"]}
        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            for name in worlds:
                with self.subTest(name=name):
                    world = worlds[name]
                    gallery.write_grid(world, out)
                    script = (out / f"{name}.js").read_bytes()
                    prefix = f'loadTerrain("{name}","'.encode("ascii")
                    suffix = b'");\n'
                    self.assertTrue(script.startswith(prefix) and script.endswith(suffix))
                    payload, weights = script[len(prefix):-len(suffix)].split(b'","')
                    self.assertEqual(base64.b64decode(payload, validate=True),
                                     (find.ROOT / world["download"]).read_bytes())
                    extra = base64.b64decode(weights, validate=True)
                    if len(world["layers"]) > 1:
                        with ZipFile(find.DATA / "provenance.zip") as archive:
                            self.assertEqual(extra, archive.read(name.lower() + ".weights"))
                        cells = 2 * (world["width"]**2 - 16) // 3
                        self.assertEqual(len(extra), (len(world["layers"]) - 1) * cells)
                    else:
                        self.assertEqual(world["layers"], ["Published model"])
                        self.assertFalse(extra)

    def test_page_preserves_text_without_injecting_markup(self):
        fixture = {"worlds": [], "records": [{"dataset": "A </script> B"}]}
        with TemporaryDirectory() as tmp:
            gallery.write_page(fixture, Path(tmp))
            html = (Path(tmp) / "index.html").read_text(encoding="utf-8")
        self.assertNotIn("{{", html)
        payload = html.split('id="inventory">', 1)[1].split("</script>", 1)[0]
        self.assertEqual(json.loads(payload), fixture)

    def test_capture_validation(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "view.png"
            image = Image.new("RGB", (20, 16), (10, 10, 10))
            image.save(path)
            with self.assertRaises(ValueError):
                gallery.check_view(path, image.size)
            image.putpixel((10, 8), (100, 100, 100))
            image.save(path)
            gallery.check_view(path, image.size)
            with self.assertRaises(ValueError):
                gallery.check_view(path, (21, 16))
            image.putpixel((0, 15), (100, 100, 100))
            image.save(path)
            with self.assertRaises(ValueError):
                gallery.check_view(path, image.size)


if __name__ == "__main__":
    unittest.main()
