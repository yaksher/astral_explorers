"""Regression gates for distinguishing ground re-entry and material turnover."""
import csv
import unittest

from ingress import GRID, HERE, tables

PHASES = ("prior", "before", "split", "first")


class Ingress(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.data = tables()
        cls.material = {(r["phase"], r["azimuth"], r["ring"]): r for r in cls.data["material"]}
        cls.sites = {(r["anchor"], r["i"], r["j"], r["phase"]): r for r in cls.data["sites"]}

    def test_checked_tables(self):
        for name, rows in self.data.items():
            with (HERE / "results" / (name+".csv")).open() as f:
                for a, b in zip(csv.DictReader(f), rows, strict=True):
                    self.assertEqual(list(a), list(b))
                    for k, value in b.items():
                        if isinstance(value, float):
                            self.assertAlmostEqual(float(a[k]), value, delta=1e-6)
                        else:
                            self.assertEqual(a[k], str(value))
                    if "full_m" in b:
                        self.assertEqual(b["full_m"], b["selected_m"])

    def test_split_precedes_reentry(self):
        a, b = self.data["split"]
        self.assertEqual(a["time_s"], b["time_s"])
        self.assertAlmostEqual(a["shift_m"], .1)
        self.assertAlmostEqual(b["shift_m"], .0352092284)
        self.assertAlmostEqual(a["work_J"] + b["work_J"], 180201.77, delta=.01)
        self.assertEqual(a["impulse_Ns"], b["impulse_Ns"])
        self.assertEqual(a["impulse_Ns"], 0)
        for name, mm in zip(PHASES, (1.852, -32.280, 9.149, -26.330), strict=True):
            mark = self.material[name, 109, 6]
            self.assertAlmostEqual(mark["full_m"]*1000, mm, delta=.001)
            if name != "prior":
                # The finite cylinder's lower intersection at the mark's
                # own site recovers its radial clearance by a second method.
                ray = self.sites[name, 0, 0, name]
                self.assertAlmostEqual(ray["bottom_m"], mark["full_m"], delta=1e-8)

    def test_new_sites_and_reoccupied_sites(self):
        for anchor, counts in (("before", [0, 9, 0, 0]), ("split", [9, 9, 3, 9]),
                               ("first", [8, 9, 0, 8])):
            inside = []
            for name in PHASES:
                sites = [self.sites[anchor, i, j, name] for i, j in GRID]
                self.assertTrue(all(abs(p["sdf_m"]) > 1e-6 and p["top_m"] > 0 for p in sites))
                inside.append(sum(p["sdf_m"] < 0 for p in sites))
            self.assertEqual(inside, counts)
        for i, j in GRID:
            a = self.sites["first", i, j, "before"]
            b = self.sites["first", i, j, "first"]
            if b["bottom_m"] < 0:
                self.assertGreater(b["bottom_m"] - a["bottom_m"], .06470)
        for name, mm in zip(PHASES, (-10.858, -39.069, 18.837, -10.839), strict=True):
            self.assertAlmostEqual(self.sites["first", 0, 0, name]["sdf_m"]*1000, mm, delta=.001)

    def test_advancing_side_fails_leading_support(self):
        for name in ("split", "first"):
            mark = self.material[name, 109, 6]
            self.assertGreater(mark["advance_mps"], 24.8)
            self.assertLess(mark["material_vn_mps"], -28.5)
            self.assertLess(mark["axial_vn_mps"], -23.3)
            for az, ring in ((108, 6), (109, 5)):
                neighbor = self.material[name, az, ring]
                self.assertLess(neighbor["from_mark_plane_m"], -.070)
                self.assertLess(neighbor["selected_m"], mark["selected_m"]-.073)
                self.assertLess(neighbor["full_m"], 0)
        self.assertGreater(self.material["first", 109, 6]["opening_mps"], .167)

    def test_axial_turnover_only(self):
        control, = self.data["spin"]
        self.assertGreater(self.material["split", 109, 6]["full_m"], .009)
        self.assertAlmostEqual(control["full_m"], -.02000185)
        # The fixed cylinder already enclosed the *destination* foot before
        # the pure turn and its lower intersection matches the turned label.
        prior = self.sites["spin", 0, 0, "split"]
        self.assertLess(prior["sdf_m"], -.008)
        self.assertAlmostEqual(prior["bottom_m"], control["full_m"], delta=1e-8)


if __name__ == "__main__":
    unittest.main()
