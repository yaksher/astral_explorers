#!/usr/bin/env python3
"""In-memory structural PNG fixtures; no gallery image is written or modified."""
import io
import struct
import unittest
import zlib

from check_gallery_png import DIMENSIONS, PngError, READ_BLOCK, SIGNATURE, validate_png


def chunk(kind, data=b""):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(
        ">I", zlib.crc32(kind + data)
    )


def header(width=1440, height=900, depth=1, color=0):
    return chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, depth, color, 0, 0, 0))


# Neutral grayscale test scanlines in memory, never a gallery image file.
PAYLOAD = zlib.compress(bytes((1 + 1440 // 8) * 900))
IDAT = chunk(b"IDAT", PAYLOAD)
END = chunk(b"IEND")
GOOD = SIGNATURE + header() + IDAT + END


class GalleryPngTests(unittest.TestCase):
    def validate(self, data, **kwargs):
        return validate_png(io.BytesIO(data), **kwargs)

    def test_valid(self):
        self.assertEqual(self.validate(GOOD), (*DIMENSIONS, len(GOOD), len(PAYLOAD)))

    def test_contiguous_split_idat(self):
        split = len(PAYLOAD) // 2
        data = SIGNATURE + header() + chunk(b"IDAT", PAYLOAD[:split]) + chunk(b"IDAT", PAYLOAD[split:]) + END
        self.assertEqual(self.validate(data), (*DIMENSIONS, len(data), len(PAYLOAD)))

    def test_invalid_dimensions_and_header_format(self):
        for bad in (header(1439, 900), header(1440, 901), header(depth=3), header(color=5)):
            with self.subTest(bad=bad):
                with self.assertRaises(PngError):
                    self.validate(SIGNATURE + bad + IDAT + END)

    def test_truncation_at_every_offset(self):
        for stop in range(len(GOOD)):
            with self.subTest(stop=stop):
                with self.assertRaises(PngError):
                    self.validate(GOOD[:stop])

    def test_invalid_signature_and_crc(self):
        with self.assertRaisesRegex(PngError, "signature"):
            self.validate(b"bad data" + GOOD[8:])
        damaged = bytearray(GOOD)
        damaged[8 + len(header()) + 8] ^= 1
        with self.assertRaisesRegex(PngError, "CRC"):
            self.validate(damaged)

    def test_input_bound_and_hostile_chunk_length(self):
        self.assertEqual(self.validate(GOOD, max_bytes=len(GOOD))[2], len(GOOD))
        with self.assertRaisesRegex(PngError, "size limit"):
            self.validate(GOOD, max_bytes=len(GOOD) - 1)
        hostile = SIGNATURE + header() + struct.pack(">I4s", 0xFFFFFFFF, b"IDAT")
        with self.assertRaisesRegex(PngError, "size limit"):
            self.validate(hostile)

    def test_large_ancillary_chunk_uses_bounded_reads(self):
        class BoundedStream(io.BytesIO):
            def read(self, size=-1):
                if not 0 <= size <= READ_BLOCK:
                    raise AssertionError("unbounded chunk read")
                return super().read(size)

        metadata = chunk(b"tEXt", b"Comment\0" + b"x" * (2 * READ_BLOCK))
        data = SIGNATURE + header() + metadata + IDAT + END
        self.assertEqual(validate_png(BoundedStream(data))[2], len(data))
        damaged = bytearray(data)
        damaged[8 + len(header()) + 8 + READ_BLOCK + 15] ^= 1
        with self.assertRaisesRegex(PngError, "CRC"):
            validate_png(BoundedStream(damaged))

    def test_required_order_and_data(self):
        for invalid in (
            SIGNATURE + IDAT + header() + END,
            SIGNATURE + header() + header() + IDAT + END,
            SIGNATURE + header() + END,
            SIGNATURE + header() + chunk(b"IDAT") + END,
            SIGNATURE + header() + IDAT + chunk(b"tEXt", b"Comment\0fixture") + IDAT + END,
            SIGNATURE + header() + IDAT + chunk(b"IEND", b"x"),
            SIGNATURE + header() + IDAT + END + b"x",
            SIGNATURE + header() + chunk(b"ABCD") + IDAT + END,
            SIGNATURE + header() + chunk(b"abca") + IDAT + END,
            SIGNATURE + header(color=3) + IDAT + END,
        ):
            with self.subTest(invalid=invalid[:32]):
                with self.assertRaises(PngError):
                    self.validate(invalid)


if __name__ == "__main__":
    unittest.main()
