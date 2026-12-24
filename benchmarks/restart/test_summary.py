import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from summary import FIELDS, summary


class Restart(unittest.TestCase):
    def parse(self, rows):
        with TemporaryDirectory() as d:
            p = Path(d) / "input.csv"
            p.write_text(",".join(FIELDS) + "\n" + "\n".join(rows))
            return summary(p)

    def test_one(self):
        self.assertEqual(self.parse(["1,80,100,3000,true,false"]), (1,80,80,80,3000,1,0))

    def test_multiple(self):
        self.assertEqual(self.parse(["1,80,100,1000,true,true", "2,40,90,1500,false,false",
                                     "3,60,60,2000,true,false"]), (3,60,80,80,2000,2,1))

    def test_bad_ids_and_time(self):
        for rows, message in [
            (["2,1,2,100,true,true"], "Expected restart 1"),
            (["1,1,2,100,true,true", "1,1,2,100,true,true"], "Expected restart 2"),
            (["1,2,1,100,true,true"], "invalid readiness"),
        ]:
            with self.subTest(rows=rows), self.assertRaisesRegex(ValueError, message):
                self.parse(rows)


if __name__ == "__main__":
    unittest.main()
