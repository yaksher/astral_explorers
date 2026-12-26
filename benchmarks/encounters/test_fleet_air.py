"""Guard the shape and physical comparisons of the atmospheric fleet trace."""

import csv
import io
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import fleet_air as air


class FleetAirTest(unittest.TestCase):
    def test_motion_and_contact_changes(self):
        key = ("Launch", 1, 110, 0)
        before = {key: ((1, 1), [0.] * 20)}
        after = {key: ((1, 1), [3., 4.] + [0.] * 13 + [0.125, 2., -6., -9., 1.])}
        out = io.StringIO()
        air.report(before, after, out)
        sample = next(csv.DictReader(out.getvalue().splitlines()))
        self.assertEqual(float(sample["max_delta_pos_m"]), 5.)
        self.assertEqual(float(sample["max_delta_contact_s"]), 0.125)
        self.assertEqual(float(sample["max_delta_impulse_n_s"]), 11.)
        self.assertEqual(float(sample["max_delta_loss_j"]), 1.)
        for counts in [(0, 1), (1, 2)]:
            with self.assertRaises(ValueError):
                air.report(before, {key: (counts, [0.] * 20)}, out)

    def test_only_complete_finite_runs(self):
        log = ",".join(air.HEADER) + "\n"
        row = "air,{1},{0},{2},{3},0,0" + ",0" * 20 + "\n"
        log += "".join(row.format(*key) for key in sorted(air.EXPECTED))
        with TemporaryDirectory() as directory:
            path = Path(directory) / "test.log"
            path.write_text(log)
            self.assertEqual(len(air.read(path)), 7920)
            for bad in (log.rsplit("\n", 2)[0], log + row.format("Launch", 2, 5, 8),
                        log[:-2] + "NaN\n", log + "test result: FAILED\n"):
                path.write_text(bad)
                with self.assertRaises(ValueError):
                    air.read(path)
