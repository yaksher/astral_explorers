import csv
import gzip
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from frame_delays import (PERIOD, deadline_phase, missing_runs, outside_work,
                          paced_flags, presentation, serial_parts)
from frames import CLOCK, validate


class FrameDelays(unittest.TestCase):
    def test_serial_partition(self):
        row = dict(callback_ms="4", submit_ms="2", ready_ms="10", end_to_end_ms="13")
        parts = serial_parts(row)
        self.assertEqual(parts, (4., 2., 4., 3.))
        self.assertEqual(sum(parts), 13.)

    def test_gpu_finishes_before_commit_return(self):
        row = dict(callback_ms="4", submit_ms="2", ready_ms="5", end_to_end_ms="8")
        self.assertEqual(serial_parts(row), (4., 2., 0., 2.))

    def test_invalid_serial_duration(self):
        row = dict(callback_ms="4", submit_ms="2", ready_ms="5", end_to_end_ms="5")
        with self.assertRaises(ValueError):
            serial_parts(row)
        with self.assertRaises(ValueError):
            serial_parts(row | dict(submit_ms="0", ready_ms="6"))

    def test_deadline_counts_each_miss_once_even_when_clocks_overlap(self):
        row = dict(callback_ms="4", submit_ms="2", ready_ms="8", end_to_end_ms="24")
        self.assertEqual(deadline_phase(row), "after GPU")
        self.assertEqual(deadline_phase(row | dict(ready_ms="19")), "GPU pending")
        self.assertEqual(deadline_phase(row | dict(submit_ms="13")), "submit")
        self.assertEqual(deadline_phase(row | dict(callback_ms="17")), "callback")
        self.assertEqual(deadline_phase(row | dict(end_to_end_ms=str(PERIOD))), "on time")

    def test_presentation_unknown_and_visibility(self):
        row = dict(ready_ms="8")
        self.assertEqual(presentation(row), ("unknown", "unknown"))
        self.assertEqual(presentation(row | dict(target_ms="0", visible="0")), ("unknown", "occluded"))
        self.assertEqual(presentation(row | dict(target_ms="8", visible="1")), ("ready", "visible"))
        self.assertEqual(presentation(row | dict(target_ms="7", visible="1")), ("late", "visible"))

    def test_missing_and_long_intervals_are_independent(self):
        rows = [
            dict(presented_ms="0", interval_ms="0"),
            dict(presented_ms="10", interval_ms=str(1.5 * PERIOD)),
            dict(presented_ms="50", interval_ms="40"),
        ]
        missing, long = paced_flags(rows)
        self.assertEqual(missing, rows[:1])
        self.assertEqual(long, rows[2:])
        self.assertEqual(list(missing_runs(rows + rows[:1] * 2)), [rows[:1], rows[:1] * 2])

    def test_acquisition_and_queue_lower_bound(self):
        row = dict(callback_ms="4", submit_ms="2", gpu_ms="7", ready_ms="18")
        self.assertEqual(outside_work(row), 5.)
        self.assertEqual(outside_work(row | dict(ready_ms="12")), 0.)

    def test_occlusion_control_keeps_the_landing_clock(self):
        here = Path(__file__).parent
        visible = validate(here / "visible.csv.gz")
        covered = validate(here / "covered.csv.gz")
        self.assertEqual(len(visible), 10)
        for (case, mode), rows in visible.items():
            if mode == "paced":
                self.assertFalse(paced_flags(rows)[0], case)
        obscured = covered["landing", "paced"]
        for a, b in zip(visible["landing", "paced"], obscured, strict=True):
            for field in CLOCK:
                self.assertEqual(a[field], b[field])
        missing, _ = paced_flags(obscured)
        self.assertEqual(len(missing), 113)
        self.assertEqual(sum(presentation(r) == ("ready", "occluded") for r in missing), 105)

    def test_optional_profile_clocks(self):
        with gzip.open(Path(__file__).with_name("visible.csv.gz"), "rt") as f:
            rows = [r for r in csv.DictReader(f) if r["case"] == "launch"]
        with TemporaryDirectory() as folder:
            path = Path(folder) / "frames.csv.gz"

            def write(fields):
                with gzip.open(path, "wt", newline="") as f:
                    writer = csv.DictWriter(f, fields, extrasaction="ignore")
                    writer.writeheader()
                    writer.writerows(rows)

            write(rows[0].keys())
            self.assertEqual(len(validate(path)), 2)
            write([field for field in rows[0] if field != "target_ms"])
            with self.assertRaisesRegex(ValueError, "target_ms"):
                validate(path)
            for field, value in (("visible", "2"), ("target_ms", "nan"), ("queue_ms", "-1"),
                                 ("completion_ms", "inf"), ("drawable_ms", "3"), ("slot_wait_ms", "8")):
                with self.subTest(field=field):
                    old = rows[360][field]
                    rows[360][field] = value
                    write(rows[0].keys())
                    with self.assertRaisesRegex(ValueError, f"launch paced frame 0 {field}"):
                        validate(path)
                    rows[360][field] = old


if __name__ == "__main__":
    unittest.main()
