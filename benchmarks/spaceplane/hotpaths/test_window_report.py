import csv
import io
from contextlib import redirect_stdout
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from window_report import load, report, FIELDS


class Window(unittest.TestCase):
    def test_archive(self):
        path = Path(__file__).with_name("window.csv")
        runs = load(path)
        self.assertEqual([len(r) for r in runs.values()], [28, 28])
        with redirect_stdout(io.StringIO()) as output:
            report(path)
        self.assertIn("host wall ms", output.getvalue())

    def test_bad_archive(self):
        original = Path(__file__).with_name("window.csv").read_text().splitlines()
        with TemporaryDirectory() as d:
            path = Path(d) / "damaged.csv"
            path.write_text("\n".join(original[:2] + original[3:]))
            with self.assertRaisesRegex(ValueError, "run 1 frame 2"):
                load(path)
            row = original[2].split(",")
            row[5] = "0"
            path.write_text("\n".join(original[:2] + [",".join(row)] + original[3:]))
            with self.assertRaisesRegex(ValueError, "stage sum"):
                load(path)

    def test_one_row(self):
        with TemporaryDirectory() as d:
            path = Path(d) / "one.csv"
            with path.open("w") as f:
                writer = csv.writer(f)
                writer.writerow(FIELDS)
                writer.writerow([1,0,10,10,1,10,1,2,3,4])
            with redirect_stdout(io.StringIO()) as output:
                report(path)
            self.assertIn("n/a n/a n/a", output.getvalue())


if __name__ == "__main__":
    unittest.main()
