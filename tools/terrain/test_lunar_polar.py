"""Offline checks for lunar south polar coverage and projection."""

import csv
import math
from pathlib import Path
import unittest

from lunar_polar import DATA, RADIUS, candidates, products, project


class LunarPolar(unittest.TestCase):
    def test_projection(self):
        self.assertEqual(project(-90, 0), (0, 0))
        x, y = project(-84, 45)
        west_x, west_y = project(-84, -45)
        self.assertAlmostEqual(x, -west_x)
        self.assertAlmostEqual(y, west_y)
        x180, y180 = project(-84, 180)
        xm180, ym180 = project(-84, -180)
        self.assertAlmostEqual(x180, xm180)
        self.assertAlmostEqual(y180, ym180)
        x, y = project(0, 90)
        self.assertAlmostEqual(x, 2 * 1737400)
        self.assertAlmostEqual(y, 0)
        nx, ny = project(84, 45)
        self.assertAlmostEqual(nx, -west_x)
        self.assertAlmostEqual(ny, -west_y)

    def test_survey_centers(self):
        with (DATA / "lunar_polar.csv").open(encoding="utf-8", newline="") as src:
            bounds = list(csv.DictReader(src))
        self.assertEqual(len(bounds), 86)
        self.assertEqual({r["file"] for r in bounds}, {name for name, _, _ in products()})
        for row in bounds:
            x, y = ((float(row[k + "min"]) + float(row[k + "max"])) / 2 for k in "xy")
            sign = 1 if float(row["north"]) > 0 else -1
            lat = sign * (90 - math.degrees(2 * math.atan(math.hypot(x, y) / (2 * RADIUS))))
            lon = math.degrees(math.atan2(x, -sign * y))
            found = {Path(r["primary"]).name for r in candidates(lat, lon, float(row["m_per_pixel"]))}
            self.assertIn(row["file"], found)

    def test_coverage_and_spacing(self):
        rows = list(candidates(-84.225586, 69.303844))
        fine = [r for r in rows if float(r["m_per_pixel"]) == 5]
        names = {Path(r["primary"]).name for r in fine}
        self.assertTrue(any(n.startswith("DM1_") and n.endswith(".tif") for n in names))
        self.assertIn("A3CLR22_0_Amundsen_Rim.zip", names)
        self.assertFalse(any(float(r["m_per_pixel"]) == 5
                             for r in candidates(-84.225586, 69.303844, 4.9)))
        self.assertFalse(list(candidates(84, 69, 5)))
        # Within the geographic bounding box but outside the projected DM1 rectangle.
        self.assertFalse(list(candidates(-84.6, 73.5, 5)))
        # Inside the square TIFF corners, outside nominal polar coverage.
        self.assertFalse(list(candidates(-87.49, 45, 5)))
        self.assertFalse(list(candidates(87.49, 45, 5)))
        self.assertFalse(list(candidates(0, 0)))

    def test_poles(self):
        for lon in (-180, 0, 145, 180):
            self.assertEqual({r["id"] for r in candidates(-90, lon, 5)},
                             {"Site04_final_adj_5mpp_surf", "LDEM_875S_5M"})
            self.assertEqual({r["id"] for r in candidates(90, lon, 5)}, {"LDEM_875N_5M"})
        for spacing in (0, -1, math.nan, math.inf):
            with self.assertRaises(ValueError):
                list(candidates(-90, 0, spacing))

    def test_coordinate_bounds(self):
        for lat, lon in [(-91, 0), (91, 0), (0, -181), (0, 181), (math.nan, 0), (0, math.inf)]:
            with self.subTest(lat=lat, lon=lon):
                with self.assertRaises(ValueError):
                    project(lat, lon)
                with self.assertRaises(ValueError):
                    list(candidates(lat, lon))
        for lat, lon in [(-90, -180), (-90, 180), (90, -180), (90, 180)]:
            list(candidates(lat, lon))


if __name__ == "__main__":
    unittest.main()
