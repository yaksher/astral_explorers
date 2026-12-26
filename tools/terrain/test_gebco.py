"""Offline checks for GEBCO headers, signed values and global placement."""

from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch

import numpy as np
from PIL import Image

import gebco


def box(kind, payload):
    return struct.pack(">I4s", len(payload) + 8, kind) + payload


def header(size=2, depth=0x8f, components=1):
    ihdr = struct.pack(">IIHBBBB", size, size, components, depth, 7, 0, 0)
    return b"\x00\x00\x00\x0cjP  \r\n\x87\n" + box(b"jp2h", box(b"ihdr", ihdr))


class GebcoTests(unittest.TestCase):
    def test_signed_header_and_decoder_shift(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "tile.jp2"
            path.write_bytes(header())
            image = Image.fromarray(np.array([[0, 32767], [32768, 65535]], dtype=np.uint16))
            image.format = "JPEG2000"
            with patch.object(Image, "open", return_value=image):
                values = gebco.read_tile(path, 2)
            np.testing.assert_array_equal(values, [[-32768, -1], [0, 32767]])
            self.assertEqual(values.dtype, np.int16)
            for invalid in (header(depth=15), header(3), header(components=2), b"bad", header()[:-1]):
                path.write_bytes(invalid)
                with self.assertRaises(ValueError):
                    gebco._check_header(path, 2)

    def test_global_placement_and_manifest(self):
        self.assertEqual(gebco.tile_name(-30, -180), "S30W180.earth_gebco_01m_p.jp2")
        self.assertEqual(gebco.tile_name(0, 0), "N00E000.earth_gebco_01m_p.jp2")

        def fake_tile(path):
            name = path.name
            lat = int(name[1:3]) * (-1 if name[0] == "S" else 1)
            lon = int(name[4:7]) * (-1 if name[3] == "W" else 1)
            return np.full((2, 2), lat + lon, dtype=np.int16)

        def fake_source(cache, url, digest, fetch):
            self.assertEqual(len(digest), 64)
            self.assertFalse(fetch)
            return cache / url.rsplit("/", 1)[1]

        with patch.object(gebco, "SIZE", 2), patch("grid.source_path", side_effect=fake_source), \
                patch.object(gebco, "read_tile", side_effect=fake_tile):
            globe = gebco.read(Path("unused"))
        self.assertEqual(globe.shape, (12, 24))
        self.assertEqual(globe[0, 0], 60 - 180)
        self.assertEqual(globe[-1, -1], -90 + 150)
        self.assertEqual(globe[4, 12], 0)

    def test_missing_duplicate_and_bad_checksum(self):
        lines = gebco.MANIFEST.read_text(encoding="ascii").splitlines()
        self.assertEqual(len(gebco.tiles()), 72)
        with tempfile.TemporaryDirectory() as folder:
            manifest = Path(folder) / "test.sha256"
            with patch.object(gebco, "MANIFEST", manifest):
                for invalid in (lines[1:], lines + [lines[0]], ["x" + lines[0]] + lines[1:]):
                    manifest.write_text("\n".join(invalid), encoding="ascii")
                    with self.assertRaises(ValueError):
                        gebco.tiles()


if __name__ == "__main__":
    unittest.main()
