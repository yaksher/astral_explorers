#!/usr/bin/env python3
"""Read-only structural validation for 1440 × 900 still-gallery PNGs.

Validates chunk framing, required chunk ordering, dimensions and CRCs.
Does not decompress pixels, certify depicted content, or benchmark rendering.
"""
import argparse
from pathlib import Path
import struct
import sys
import zlib

SIGNATURE = b"\x89PNG\r\n\x1a\n"
DIMENSIONS = (1440, 900)
MAX_FILE_BYTES = 16 * 1024 * 1024
READ_BLOCK = 64 * 1024
DEPTHS = {
    0: (1, 2, 4, 8, 16),
    2: (8, 16),
    3: (1, 2, 4, 8),
    4: (8, 16),
    6: (8, 16),
}
CRITICAL = (b"IHDR", b"PLTE", b"IDAT", b"IEND")


class PngError(ValueError):
    """Malformed or unsupported gallery PNG envelope."""


def validate_png(stream, *, max_bytes=MAX_FILE_BYTES, dimensions=DIMENSIONS):
    """Return (width, height, file bytes, IDAT bytes) for a structural PNG.

    The cap is enforced before reading each declared chunk payload. Pixel
    decompression and semantic ancillary-chunk validation are out of scope.
    """
    consumed = 0

    def read_exact(size):
        nonlocal consumed
        if size > max_bytes - consumed:
            raise PngError("PNG exceeds gallery input size limit")
        data = stream.read(size)
        if len(data) != size:
            raise PngError("truncated PNG")
        consumed += size
        return data

    if read_exact(len(SIGNATURE)) != SIGNATURE:
        raise PngError("invalid PNG signature")

    header = None
    palette = False
    idat = False
    idat_closed = False
    idat_bytes = 0
    while True:
        size, kind = struct.unpack(">I4s", read_exact(8))
        if size > 0x7FFFFFFF or size + 4 > max_bytes - consumed:
            raise PngError("PNG chunk exceeds gallery input size limit")
        if not all(65 <= c <= 90 or 97 <= c <= 122 for c in kind) or not 65 <= kind[2] <= 90:
            raise PngError("invalid PNG chunk type")
        if header is None and kind != b"IHDR":
            raise PngError("IHDR must be first")
        if kind not in CRITICAL and 65 <= kind[0] <= 90:
            raise PngError("unknown critical PNG chunk")
        if kind == b"IHDR" and (header is not None or size != 13):
            raise PngError("invalid or duplicate IHDR")
        if kind == b"IEND" and size != 0:
            raise PngError("IEND must be empty")

        crc = zlib.crc32(kind)
        # Only IHDR needs its payload; stream every other chunk in bounded
        # blocks instead of trusting its declared length for allocation.
        if kind == b"IHDR":
            data = read_exact(size)
            crc = zlib.crc32(data, crc)
        else:
            left = size
            while left:
                block = read_exact(min(left, READ_BLOCK))
                crc = zlib.crc32(block, crc)
                left -= len(block)
        expected_crc, = struct.unpack(">I", read_exact(4))
        if crc != expected_crc:
            raise PngError(f"CRC mismatch in {kind.decode('ascii')}")

        if kind == b"IHDR":
            width, height, depth, color, compression, filtering, interlace = struct.unpack(
                ">IIBBBBB", data
            )
            if (width, height) != dimensions:
                raise PngError(f"expected {dimensions[0]}x{dimensions[1]}, got {width}x{height}")
            if depth not in DEPTHS.get(color, ()) or compression or filtering or interlace not in (0, 1):
                raise PngError("invalid IHDR format")
            header = (width, height, depth, color)
        elif kind == b"PLTE":
            if palette or idat or color in (0, 4) or not 3 <= size <= 768 or size % 3:
                raise PngError("invalid or misplaced PLTE")
            if color == 3 and size // 3 > 2 ** depth:
                raise PngError("palette exceeds indexed bit depth")
            palette = True
        elif kind == b"IDAT":
            if idat_closed or (color == 3 and not palette):
                raise PngError("misplaced IDAT or missing indexed palette")
            idat = True
            idat_bytes += size
        elif kind == b"IEND":
            if not idat or not idat_bytes:
                raise PngError("missing nonempty IDAT")
            if stream.read(1):
                raise PngError("trailing data after IEND")
            return width, height, consumed, idat_bytes
        elif idat:
            idat_closed = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("png", nargs="+", type=Path)
    args = parser.parse_args()
    failed = False
    for path in args.png:
        try:
            with path.open("rb") as stream:
                width, height, length, payload = validate_png(stream)
            print(f"{path}: {width}x{height}, {length} bytes, {payload} IDAT bytes; structure valid")
        except (OSError, PngError) as error:
            print(f"{path}: {error}", file=sys.stderr)
            failed = True
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
