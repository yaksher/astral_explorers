import csv
import gzip
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from checkpoint_images import case_settings, recording_ticks
from frames import WINDOWS, check_event, validate


class FrameArchive(unittest.TestCase):
    def test_current_windows_cover_recorded_events(self):
        for case, (name, start, count) in WINDOWS.items():
            tape = Path(__file__).with_name(name + ".kmr")
            self.assertGreaterEqual(start, 0, case)
            self.assertLessEqual(start + count, recording_ticks(tape), case)
            if name != "lune":
                self.assertEqual((start, count), (0, recording_ticks(tape)))
        for case in ("stage1", "stage2", "stage3", "map", "descent"):
            _, start, count = WINDOWS[case]
            self.assertEqual(start + count // 2, case_settings("lune-" + case)[1])
        self.assertEqual(WINDOWS["entry"], WINDOWS["map"])
        _, start, count = WINDOWS["landing"]
        self.assertEqual(start + count, case_settings("lune-end")[1])

    def test_live_event_must_occur_at_the_checkpoint(self):
        for case, before, after in [
            ("stage1", {"stages": "4"}, {"stages": "3"}),
            ("stage2", {"stages": "3"}, {"stages": "2"}),
            ("stage3", {"stages": "2"}, {"stages": "1"}),
            ("entry", {"body": "Earth"}, {"body": "Moon"}),
            ("descent", {"thrust": "false"}, {"thrust": "true"}),
        ]:
            _, start, count = WINDOWS[case]
            before["tick"] = after["tick"] = str(start + count // 2)
            rows = [before] * count
            rows[count // 2 - 1] = after
            check_event(case, rows)
            with self.assertRaisesRegex(ValueError, case):
                check_event(case, [before] + rows[:-1])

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
