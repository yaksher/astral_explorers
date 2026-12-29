import csv
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from cases import verify
from summarize import samples, summarize

HERE = Path(__file__).resolve().parent


class Timing(unittest.TestCase):
    def test_parity(self):
        verify(HERE/"parity.csv")

    def test_clocks(self):
        rows = list(summarize(HERE/"raw.csv"))
        with (HERE/"summary.csv").open() as file:
            self.assertEqual(list(csv.DictReader(file)),
                             [{k:str(v) for k,v in row.items()} for row in rows])
        self.assertEqual(len(rows),40)

    def test_reject_incomplete_or_corrupt(self):
        with (HERE/"raw.csv").open() as stream:
            data = list(csv.DictReader(stream))
        with TemporaryDirectory() as directory:
            path = Path(directory)/"bad.csv"
            for bad in (data[:-1], [data[1],data[0],*data[2:]],
                        [dict(data[0],gpu_us="1e10"),*data[1:]],
                        [dict(data[0],arm="mixed"),*data[1:]]):
                with path.open("w") as stream:
                    writer = csv.DictWriter(stream,fieldnames=data[0])
                    writer.writeheader()
                    writer.writerows(bad)
                with self.assertRaises(ValueError):
                    samples(path)


if __name__ == "__main__":
    unittest.main()
