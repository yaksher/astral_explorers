from contextlib import redirect_stdout
import io
from pathlib import Path
import unittest
from frames import PERIOD, validate
from presentation_gaps import gaps, recovery, report


class Gaps(unittest.TestCase):
    def test_leading_internal_trailing(self):
        samples = [
            (0, 0), (5, 0), (20, 15), (0, 0), (0, 0), (75, 55),
            (0, 0), (0, 0),
        ]
        rows = [{"presented_ms": p, "interval_ms": i} for p, i in samples]
        self.assertEqual(gaps(rows), [(0, 0, 1, 0), (3, 4, 5, 55), (6, 7, None, None)])
        self.assertEqual(gaps(rows[:1]), [(0, 0, None, None)])
        self.assertEqual(gaps(rows[1:3]), [])

    def test_debt(self):
        self.assertEqual(recovery([PERIOD, 0]), (0, None, None, 0))
        peak, frame, clear, final = recovery([PERIOD + 5, PERIOD + 1, PERIOD - 2, PERIOD - 5])
        self.assertAlmostEqual(peak, 6)
        self.assertEqual((frame, clear, final), (1, 2, 0))
        peak, frame, clear, final = recovery([PERIOD + 5, PERIOD + 1, PERIOD - 2])
        self.assertAlmostEqual(peak, 6)
        self.assertEqual((frame, clear), (1, None))
        self.assertAlmostEqual(final, 4)

    def test_archives(self):
        for name in ("frames.csv.gz", "confirm.csv.gz"):
            path = Path(__file__).with_name(name)
            series = validate(path)
            for (case, mode), rows in series.items():
                if mode == "paced":
                    self.assertEqual(sum(b-a+1 for a,b,_,_ in gaps(rows)),
                                     sum(float(r["presented_ms"]) == 0 for r in rows))
            with redirect_stdout(io.StringIO()) as output:
                report(path)
            self.assertIn("serial:", output.getvalue())
            self.assertIn("missing frames", output.getvalue())


if __name__ == "__main__":
    unittest.main()
