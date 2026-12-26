"""Check the downloadable numerical inputs against the shipped search index."""

import csv
import unittest

import catalog
import gebco
import inner
import lunar
import outer
import shapes
import surveys


class TerrainSources(unittest.TestCase):
    def test_all_numeric_imports_are_searchable(self):
        wanted = {inner.source_url(body) for body in inner.GRIDS}
        wanted.update(grid.url for name, grid in shapes.GRIDS.items() if not name.endswith("_photo"))
        wanted.update(mesh.url for mesh in shapes.MESHES.values())
        wanted.update((outer.IO_DB, outer.TITAN, outer.ENCELADUS, outer.CRATERS))
        wanted.update(f"{outer.STEREO}{region}/{region}.tif" for region in outer.EUROPA)
        wanted.update(outer.FIGSHARE + number for group in outer.ORTHOGRAPHIC.values()
                      for number in group)
        wanted.update(lunar.sldem_url(zone) for zone, *_ in lunar.STRIPS)
        wanted.add(next(surveys.landing_strips())[-1])
        self.assertEqual(len(wanted), 27)
        wanted.update(gebco.BASE_URL + name for name in gebco.tiles())
        self.assertEqual(len(wanted), 99)
        with (catalog.ROOT / "content/terrain/catalog.csv").open(encoding="utf-8", newline="") as stream:
            downloads = {row["download"] for row in csv.DictReader(stream)}
        self.assertEqual(wanted - downloads, set())
        self.assertTrue({row[-1] for row in surveys.landing_strips()} <= downloads)


if __name__ == "__main__":
    unittest.main()
