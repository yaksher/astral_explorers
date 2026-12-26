import csv
import gzip
import io
from pathlib import Path
import tempfile
import unittest

from fleet import HEADER, difference, first_frame, groups, load, percentile, read, summarize


def fixture(recovery=False, approach=114):
    out = io.StringIO()
    out.write("running 1 test\n")
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(HEADER)
    for scene, distant in groups(recovery):
        first = first_frame(recovery)
        for frame in range(first, first + 120):
            released = 4 if scene == "Launch" and frame >= 110 else 0
            contact = scene in ("Launch", "Approach")
            touch = approach if scene == "Approach" else 114
            writer.writerow((scene, distant, frame, frame, frame + .5,
                             1000 + distant - released, released,
                             int(contact and frame == touch), int(contact and frame >= touch), 0, 0,
                             "0123456789abcdef"))
    out.write("\ntest fleet_workload ... ok\ntest result: ok. 1 passed\n")
    return out.getvalue()


class FleetTest(unittest.TestCase):
    def test_recovery(self):
        text = fixture(True)
        rows = load(io.StringIO(text), recovery=True)
        self.assertEqual(len(rows), 240)
        self.assertEqual([(r["distant"], r["frame"]) for r in (rows[0], rows[119], rows[120], rows[-1])],
                         [(0, 114), (0, 233), (1000, 114), (1000, 233)])
        out = io.StringIO()
        summarize(rows, out, recovery=True)
        self.assertEqual(len(out.getvalue().splitlines()), 5)
        for invalid in (text.replace("Approach,0,114,", "Approach,0,115,", 1),
                        text.replace("Approach,1000,114,", "Approach,1000,115,", 1)):
            with self.assertRaises(ValueError):
                load(io.StringIO(invalid), recovery=True)
        with self.assertRaises(ValueError):
            load(io.StringIO(text))
        with self.assertRaises(ValueError):
            load(io.StringIO(fixture()), recovery=True)

    def test_matching_and_timing(self):
        a = load(io.StringIO(fixture()))
        b = load(io.StringIO(fixture().replace(",1,1.5,", ",2,3.5,")))
        self.assertIsNone(difference(a, b))
        out = io.StringIO()
        summarize(a, out)
        self.assertEqual(len(out.getvalue().splitlines()), 17)
        self.assertEqual(percentile(list(range(1, 121)), .95), 114)

    def test_first_difference(self):
        a = load(io.StringIO(fixture()))
        b = load(io.StringIO(fixture()))
        b[121]["casts"] = 4
        self.assertIn("Launch/0/2: casts differs", difference(a, b))

    def test_gzip_and_csv(self):
        with tempfile.TemporaryDirectory() as directory:
            plain = Path(directory) / "fleet.csv"
            zipped = Path(directory) / "fleet.csv.gz"
            plain.write_text(fixture(), encoding="utf-8")
            with gzip.open(zipped, "wt", encoding="utf-8") as stream:
                stream.write(fixture())
            self.assertIsNone(difference(read(str(plain)), read(str(zipped))))

    def test_invalid(self):
        text = fixture()
        for bad in (
            text.replace(",".join(HEADER), "bad header"),
            text.replace("Transfer,0,2,", "Transfer,0,1,", 1),
            text.replace("Transfer,0,2,", "Transfer,0,3,", 1),
            text.replace("Transfer,0,1,1,1.5,", "Transfer,0,1,nan,1.5,", 1),
            text.replace("Transfer,0,1,1,1.5,", "Transfer,0,1,-1,1.5,", 1),
            text.replace("Transfer,0,1,1,1.5,", "Transfer,0,1,1,inf,", 1),
            text.replace("Transfer,0,1,1,1.5,", "Transfer,0,1,?,1.5,", 1),
            text.replace("fleet_workload ... ok", "fleet_workload ... FAILED", 1),
            text.replace("test result: ok.", "test result: FAILED.", 1),
            text.replace("120.5,1000,0,0,0,", "120.5,1000,0,1,1,", 1),
            text.replace("0123456789abcdef", "xyz", 1),
            text.replace(",1000,0,0,0,0,0,", ",999,0,0,0,0,0,", 1),
            text.replace(",1000,0,0,0,0,0,", ",1000,0,0,1,0,0,", 1),
            text + ",".join(HEADER) + "\n",
            text[:text.index("Approach,1000,120,")],
        ):
            with self.subTest(bad=bad[:90]), self.assertRaises(ValueError):
                load(io.StringIO(bad))


if __name__ == "__main__":
    unittest.main()
