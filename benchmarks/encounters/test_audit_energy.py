import io
import unittest
from audit_energy import audit, load
from compare_energy import ENERGY, KEY


class Audit(unittest.TestCase):
    def parse(self, *rows):
        return load(io.StringIO(",".join(KEY+ENERGY)+"\n"+"\n".join(rows)))

    def test_signed_kinetic_and_shuffle(self):
        a = "1,false,false,2,10,5,-1,2,3,1"
        b = "1,false,false,2,11,5,1,2,1,1"
        self.assertEqual(audit(self.parse(a,b)), audit(self.parse(b,a)))
        self.assertEqual(next(iter(audit(self.parse(a,b)).values())), (10,0,4,4,2))

    def test_errors_cancel_in_aggregate(self):
        a = "1,false,false,2,10,5,1,2,1,0"
        b = "1,false,false,2,11,5,1,2,3,0"
        with self.assertRaisesRegex(ValueError, r"10\): imbalance=1"):
            audit(self.parse(b,a))

    def test_negative_sink_tolerance(self):
        with self.assertRaisesRegex(ValueError, "sink=-"):
            audit(self.parse("1,false,false,2,10,5,1,2,3,-1"))
        audit(self.parse("1,false,false,2,10,5,1,2,2.000000001,-0.000000001"))


if __name__ == "__main__":
    unittest.main()
