import csv
import gzip
import io
from pathlib import Path
import tempfile
import unittest

from fleet import HEADER, difference, first_frame, groups, load, percentile, read, summarize


def fixture(recovery=False, approach=114, warp=False, assembly_warp=False):
    out = io.StringIO()
    out.write("running 1 test\n")
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(HEADER)
    workload = ([(scene, distant) for distant in (9, 500, 1000)
                 for scene in ("StackStep", "StackCruise", "StackReverse", "StackSeek")]
                if assembly_warp else [(scene, distant) for distant in (9, 500, 1000)
                 for scene in ("Step", "Cruise", "Reverse", "Seek")]
                if warp else groups(recovery))
    for scene, distant in workload:
        first = first_frame(recovery)
        for frame in range(first, first + 120):
            released = 4 if scene == "Launch" and frame >= 110 else 0
            contact = scene in ("Launch", "Approach")
            touch = approach if scene == "Approach" else 114
            hit = (int(scene in ("Reverse", "StackReverse") and frame == 120)
                   if warp or assembly_warp else int(contact and frame == touch))
            hits = hit if warp or assembly_warp else int(contact and frame >= touch)
            parts = 2 + 8 * (distant - 1) if assembly_warp else (1 if warp else 1000) + distant - released
            writer.writerow((scene, distant, frame, frame, frame + .5,
                             parts, released, hit, hits, 0, hit if warp or assembly_warp else 0,
                             "0123456789abcdef"))
    out.write("\ntest fleet_workload ... ok\ntest result: ok. 1 passed\n")
    return out.getvalue()


class FleetTest(unittest.TestCase):
    def test_assembly_warp(self):
        text = fixture(assembly_warp=True)
        rows = load(io.StringIO(text), assembly_warp=True)
        self.assertEqual([(rows[i]["scene"], rows[i]["distant"], rows[i]["ship_parts"])
                          for i in range(0, len(rows), 120)],
                         [(scene, d, 2 + 8 * (d - 1)) for d in (9, 500, 1000)
                          for scene in ("StackStep", "StackCruise", "StackReverse", "StackSeek")])
        out = io.StringIO()
        summarize(rows, out, assembly_warp=True)
        self.assertEqual(len(out.getvalue().splitlines()), 25)
        for invalid in (text.replace("StackReverse,9,120,", "StackReverse,9,119,", 1),
                        text.replace(",1,1,0,1,0123456789abcdef", ",1,1,0,0,0123456789abcdef", 1),
                        text.replace("StackStep,9,1,1,1.5,66,", "StackStep,9,1,1,1.5,65,", 1),
                        text[:text.index("StackSeek,1000,120,")], fixture(warp=True)):
            with self.assertRaises(ValueError):
                load(io.StringIO(invalid), assembly_warp=True)
        with self.assertRaises(ValueError):
            load(io.StringIO(text), warp=True)
        for options in ({"warp": True}, {"recovery": True}):
            with self.assertRaises(ValueError):
                load(io.StringIO(text), assembly_warp=True, **options)

    def test_warp(self):
        text = fixture(warp=True)
        rows = load(io.StringIO(text), warp=True)
        self.assertEqual(len(rows), 12 * 120)
        self.assertEqual([(rows[i]["scene"], rows[i]["distant"]) for i in range(0, len(rows), 120)],
                         [(scene, d) for d in (9, 500, 1000)
                          for scene in ("Step", "Cruise", "Reverse", "Seek")])
        out = io.StringIO()
        summarize(rows, out, warp=True)
        self.assertEqual(len(out.getvalue().splitlines()), 25)
        for column, value in ((5, "0"), (6, "1"), (7, "0"), (8, "0"), (10, "0")):
            lines = text.splitlines()
            index = next(i for i, line in enumerate(lines) if line.startswith("Reverse,9,120,"))
            fields = lines[index].split(",")
            fields[column] = value
            lines[index] = ",".join(fields)
            with self.subTest(column=column), self.assertRaises(ValueError):
                load(io.StringIO("\n".join(lines)), warp=True)
        for bad in (text.replace("Step,9,2,", "Step,9,1,", 1),
                    text[:text.index("Seek,1000,120,")], fixture()):
            with self.assertRaises(ValueError):
                load(io.StringIO(bad), warp=True)
        with self.assertRaises(ValueError):
            load(io.StringIO(text))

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
