"""Exercise the harmonic coefficient formats with tiny, local examples."""

from io import BytesIO
from pathlib import Path
import gzip
import math
import struct
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import numpy as np

from stats import atlas_stats
from synthesize import Model, bake, coefficients, complex_coefficients, models, read_binary, read_text, read_titan


class CoefficientTests(unittest.TestCase):
    def test_catalog_encodings_and_ranges(self):
        cases = list(models())
        self.assertEqual(len({m.name for m in cases}), 50)
        self.assertEqual(sum(m.radius for m in cases), 41)
        self.assertEqual({m.encoding for m in cases}, {"binary", "text", "shadr", "dov"})
        self.assertEqual([m.limit for m in cases if m.encoding == "shadr"], [148])
        self.assertEqual([m.limit for m in cases if m.name.endswith("11519.sh.gz")], [11519])

    def test_binary_truncation_reads_sines_after_entire_cosine_block(self):
        data = struct.pack("<14d", 0, 2, 1, 2, 3, 4, 5, 6, 0, 0, -3, 0, -5, -6)
        c, s = read_binary(BytesIO(data), 2, 1)
        np.testing.assert_array_equal(c, [[1, 0], [2, 3]])
        np.testing.assert_array_equal(s, [[0, 0], [0, -3]])
        for bad in (data[:-8], data + b"!", data[:9], data[8:]):
            with self.assertRaises(ValueError):
                read_binary(BytesIO(bad), 2, 1)

    def test_compression_and_numeric_checks(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "test.sh.gz"
            model = Model("Moon", path.name, 1, True, "binary")
            for value in (1, np.nan, np.inf):
                path.write_bytes(gzip.compress(struct.pack("<8d", 0, 1, value, 0, 2, 0, 0, -3)))
                if value == 1:
                    c, s = coefficients(path, model, 1)
                    self.assertEqual((c[1, 1], s[1, 1]), (2, -3))
                else:
                    with self.assertRaises(ValueError):
                        coefficients(path, model, 1)
            path = Path(tmp) / "test.zip"
            with ZipFile(path, "w") as archive:
                archive.writestr("test.dat", b"0 0 1 0\n1 0 2 0\n1 1 3 -3\n")
            c, s = coefficients(path, Model("Earth", path.name, 1, False, "text"), 1)
            self.assertEqual((c[1, 1], s[1, 1]), (3, -3))

    def test_shadr_includes_mean_radius_in_kilometres(self):
        header = b"2439.4,1,0,1,1,2,0,0\n"
        data = b"0,0,2439.401,0,91,0\n1,0,0.002,0,92,0\n1,1,-0.003,0.004,93,94\n"
        c, s = read_text(BytesIO(header + data), 1, 1, shadr=True)
        np.testing.assert_allclose(c, [[2439401, 0], [2, -3]])
        np.testing.assert_allclose(s, [[0, 0], [0, 4]])
        with self.assertRaises(ValueError):
            read_text(BytesIO(header + data.replace(b"1,1,", b"1,0,")), 1, 1, shadr=True)

    def test_titan_signed_orders_normalization_and_phase(self):
        data = b"0 0 2574761 17\n1 0 1 7\n1 1 2 8\n1 -1 -3 9\n"
        for raw in (data, data.replace(b" ", b",")):
            c, s = read_titan(BytesIO(raw), 1, 1)
            self.assertEqual(c[0, 0], 2574761)
            np.testing.assert_allclose([c[1, 0], c[1, 1], s[1, 1]], np.array([1, -2, 3]) / math.sqrt(3))
        with self.assertRaises(ValueError):
            read_titan(BytesIO(data.replace(b"-1", b"1")), 1, 1)

    def test_complex_order_and_phase_for_high_degree_transform(self):
        c = np.array([[1, 0, 0], [2, 3, 0], [4, 5, 6]])
        s = np.array([[0, 0, 0], [0, 7, 0], [0, 8, 9]])
        packed = complex_coefficients(c, s)
        np.testing.assert_allclose(packed[:3] / math.sqrt(4*math.pi), [1, 2, 4])
        np.testing.assert_allclose(packed[3:] / math.sqrt(2*math.pi), [-3+7j, -5+8j, 6-9j])

    def test_radius_is_subtracted_once_but_elevation_keeps_its_datum(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            out = root / "small.dem"
            path = root / "Titan_shape_Mitri2014_unnorm.sh"
            path.write_text("".join(f"{n} {m} {2574760 if not n else 0} 0\n"
                                    for n in range(7) for m in range(-n, n+1)))
            _, degree, radius = bake(path, out, 8)
            self.assertEqual((degree, radius), (3, 2574760))
            self.assertEqual(atlas_stats(out.read_bytes())[2:4], (0, 0))
            bake(path, out, 16, radius_m=2575000)
            self.assertEqual(atlas_stats(out.read_bytes())[2:4], (-240, -240))
            with self.assertRaises(ValueError):
                bake(path, out, 16, degree=7)
            path = root / "Earth2012.topo_air.SHCto2160.zip"
            with self.assertRaisesRegex(ValueError, "only to radius"):
                bake(path, out, 16, radius_m=6371000)
            with ZipFile(path, "w") as archive:
                archive.writestr(path.with_suffix(".dat").name, "0 0 232 0\n")
            with patch("synthesize.models", return_value=[Model("Earth", path.name, 0, False, "text")]):
                bake(path, out, 16)
            self.assertEqual(atlas_stats(out.read_bytes())[2:4], (232, 232))


if __name__ == "__main__":
    unittest.main()
