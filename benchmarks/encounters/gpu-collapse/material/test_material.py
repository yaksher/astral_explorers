import csv
from pathlib import Path
import unittest

from audit import audit, check, ledger, matrix
from reference import CASES, continuous, endpoint


class Material(unittest.TestCase):
    def test_81_joule_reference(self):
        p = CASES["compress"]
        self.assertEqual(p.energy, 81.)
        r = continuous(p)
        self.assertAlmostEqual(r["set"], .01374135, delta=1e-8)
        self.assertAlmostEqual(r["yield_s"], .00126570, delta=1e-8)
        self.assertAlmostEqual(r["plastic"], 34.3534, places=4)
        self.assertLess(r["yield_s"], r["peak_s"])
        self.assertLess(r["peak_s"], r["unload_s"])
        # Rounded values from c52cbfc4's independent v2 audit.
        for n, mm, joules in [(16, 2.1613, 5.5555), (32, 6.5861, 17.5111),
                              (64, 9.6743, 25.2154)]:
            d = endpoint(p, n)
            self.assertAlmostEqual(1000*d["set"], mm, delta=.0001)
            self.assertAlmostEqual(d["plastic"]+d["projection"], joules, delta=.0001)
            self.assertAlmostEqual(ledger(p, d), 0., places=9)
        self.assertAlmostEqual(d["numerical"], 22.2297, places=4)
        self.assertAlmostEqual(d["viscous"], 33.5540, places=4)

    def test_boundaries(self):
        for case in ["under", "elastic", "oscillator", "reverse"]:
            r = continuous(CASES[case])
            self.assertEqual((r["set"], r["plastic"], r["yield_s"]), (0., 0., -1.))
        r = continuous(CASES["brief"])
        self.assertGreater(r["set"], 0.)
        self.assertEqual(int(r["yield_s"]*960), int(r["peak_s"]*960))
        for case in ["cap-return", "cap-break"]:
            r = continuous(CASES[case])
            self.assertEqual((r["set"], r["plastic"]), (.35, 875.))
            self.assertLess(r["yield_s"], r["cap_s"])
            self.assertLess(r["cap_s"], max(r["peak_s"], r["break_s"]))
        for case in ["cap-break", "tension", "recontact"]:
            r = continuous(CASES[case])
            self.assertAlmostEqual(r["fracture"], 625.)
            if case == "tension":
                self.assertAlmostEqual(r["break_s"], .00085955, delta=1e-8)
                self.assertEqual(r["hit_s"], -1.)
            else:
                self.assertGreater(r["hit_s"], r["break_s"])
                self.assertAlmostEqual(r["hit_impulse"]**2/(2*CASES[case].mu), r["contact"])
        self.assertAlmostEqual(r["hit_s"], .00386195, delta=1e-8)
        short = continuous(CASES["same-step"])
        self.assertTrue(short["break_s"] < short["hit_s"] < 1/960)

    def test_energy_and_refinement(self):
        for name, p in CASES.items():
            r = continuous(p)
            self.assertGreaterEqual(r["viscous"], -1e-9)
            if not p.damping:
                self.assertAlmostEqual(r["viscous"], 0., places=9)
            # Independent small-step limit for permanent set and failure.
            d = endpoint(p, 65536)
            self.assertAlmostEqual(d["set"], r["set"], delta=5e-5, msg=name)
            self.assertAlmostEqual(d["break_s"], r["break_s"], delta=3e-6, msg=name)

    def test_metal(self):
        audit(Path(__file__).with_name("metal.csv"))

    def test_audit_rejects_corruption(self):
        with Path(__file__).with_name("metal.csv").open() as f:
            rows = list(csv.DictReader(f))
        for (key, p, budget, status), row in zip(matrix(), rows):
            if key != ("compress", "split", 16):
                continue
            s = {k: float(v) for k, v in row.items() if k not in ("device", "case", "method")}
            for k, bad in [("plastic", -1.), ("elapsed", 0.), ("peak_s", -1.),
                           ("status", 2.), ("q", float("nan")), ("viscous", 25.)]:
                with self.assertRaises(ValueError, msg=k):
                    check(key, p, budget, status, {**s, k: bad})
            return
        self.fail("missing compression result")


if __name__ == "__main__":
    unittest.main()
