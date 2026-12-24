import csv
import gzip
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from checkpoint_images import case_settings, recording_ticks
from frames import WINDOWS, validate


class FrameArchive(unittest.TestCase):
    def test_current_windows_cover_recorded_events(self):
        for case, (name, start, count) in WINDOWS.items():
            tape = Path(__file__).with_name(name + ".kmr")
            self.assertGreaterEqual(start, 0, case)
            self.assertLessEqual(start + count, recording_ticks(tape), case)
        for case, event in [("stage1", 6824), ("stage2", 65892),
                            ("map", 993144), ("descent", 1286150)]:
            self.assertEqual(case_settings("lune-" + case)[1], event)
            _, start, count = WINDOWS[case]
            self.assertEqual(start + count // 2, event)
        self.assertEqual(WINDOWS["entry"], WINDOWS["map"])
        _, start, count = WINDOWS["landing"]
        self.assertEqual(start + count, case_settings("lune-end")[1])

    def test_archives(self):
        here = Path(__file__).parent
        for name, expected in [("frames.csv.gz", 7558), ("confirm.csv.gz", 3600)]:
            result = validate(here / name)
            self.assertEqual(sum(map(len, result.values())), expected)

    def test_single_schedule_per_series(self):
        with gzip.open(Path(__file__).with_name("confirm.csv.gz"), "rt") as f:
            reader = csv.DictReader(f)
            landing = [r for r in reader if r["case"] == "landing"]
        with TemporaryDirectory() as root:
            path = Path(root) / "landing.csv.gz"
            for mode in ("serial", "paced"):
                for row in landing:
                    if row["mode"] == mode:
                        row["tick"] = str(WINDOWS["landing"][1] + int(row["frame"]) + 1)
                with gzip.open(path, "wt", newline="") as f:
                    writer = csv.DictWriter(f, reader.fieldnames)
                    writer.writeheader()
                    writer.writerows(landing)
                if mode == "serial":
                    with self.assertRaisesRegex(ValueError, "landing paced frame 0 tick"):
                        validate(path)
                else:
                    self.assertEqual(len(validate(path)), 2)

    def test_corruptions(self):
        path = Path(__file__).with_name("confirm.csv.gz")
        with gzip.open(path, "rt") as f:
            reader = csv.DictReader(f)
            fieldnames, rows = reader.fieldnames, list(reader)
        with TemporaryDirectory() as root:
            broken = Path(root) / "bad.csv.gz"
            for edit, message in [
                (lambda r: r[360].update(contacts="99"), "launch paced frame 0 contacts"),
                (lambda r: r[0].update(callback_ms="nan"), "launch serial frame 0 callback_ms"),
                (lambda r: r.pop(1), "launch serial frame 1 frame"),
                (lambda r: r.pop(359), "launch serial frame 359 frame"),
            ]:
                copy = [dict(row) for row in rows]
                edit(copy)
                with gzip.open(broken, "wt", newline="") as f:
                    writer = csv.DictWriter(f, fieldnames)
                    writer.writeheader()
                    writer.writerows(copy)
                with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                    validate(broken)


if __name__ == "__main__":
    unittest.main()
