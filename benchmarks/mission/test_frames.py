import csv
import gzip
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from frames import validate


class FrameArchive(unittest.TestCase):
    def test_archives(self):
        here = Path(__file__).parent
        for name, expected in [("frames.csv.gz", 7558), ("confirm.csv.gz", 3600)]:
            result = validate(here / name)
            self.assertEqual(sum(map(len, result.values())), expected)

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
