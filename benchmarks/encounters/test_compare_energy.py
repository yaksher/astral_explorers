import io
import unittest

from compare_energy import ENERGY, KEY, difference, load


class Comparison(unittest.TestCase):
    def parse(self, *rows):
        return load(io.StringIO(",".join(KEY + ENERGY) + "\n" + "\n".join(rows)))

    def test_order_and_negative_kinetic(self):
        a = "1,false,false,2,10,5,-1,2,3,1"
        b = "1,false,false,2,11,5,1,2,3,1"
        self.assertIsNone(difference(self.parse(a, b), self.parse(b, a)))
        self.assertIn("missing release", difference(self.parse(a, b), self.parse(a)))
        self.assertIn("unexpected release", difference(self.parse(a), self.parse(a, b)))

    def test_changed(self):
        a = self.parse("1,false,false,2,10,5,-1,2,3,1")
        b = self.parse("1,false,false,2,10,6,-2,3,3,1")
        text = difference(a, b)
        for s in ("released_j=+1", "kinetic_j=-1", "structural_j=+1", "heat_j=+0", "sink_j=+0"):
            self.assertIn(s, text)

    def test_duplicate_nonfinite_and_malformed(self):
        a = "1,false,false,2,10,5,-1,2,3,1"
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.parse(a, a)
        for v in ("nan", "inf", "-inf"):
            with self.assertRaisesRegex(ValueError, "nonfinite"):
                self.parse(f"1,false,false,2,10,5,{v},2,3,1")
        with self.assertRaisesRegex(ValueError, "malformed"):
            self.parse("1,false,false,2,10,5,-1,2,3")


if __name__ == "__main__":
    unittest.main()
