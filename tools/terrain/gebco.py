"""Read the GMT GEBCO 1-minute signed elevation tiles into a global raster."""

from pathlib import Path
import re
import struct

BASE_URL = "https://oceania.generic-mapping-tools.org/server/earth/earth_gebco/earth_gebco_01m_p/"
SIZE = 1800
MANIFEST = Path(__file__).with_suffix(".sha256")


def tile_name(south, west):
    lat = f"{'S' if south < 0 else 'N'}{abs(south):02d}"
    lon = f"{'W' if west < 0 else 'E'}{abs(west):03d}"
    return f"{lat}{lon}.earth_gebco_01m_p.jp2"


def tiles():
    """Validate the manifest even for the standard-library-only catalog."""
    entries = {}
    for line in MANIFEST.read_text(encoding="ascii").splitlines():
        digest, name = line.split()
        if name in entries or not re.fullmatch("[0-9a-f]{64}", digest):
            raise ValueError(f"Invalid GEBCO entry for {name}")
        entries[name] = digest
    expected = {tile_name(lat, lon) for lat in range(-90, 90, 30) for lon in range(-180, 180, 30)}
    if entries.keys() != expected:
        raise ValueError("GEBCO manifest does not cover the globe")
    return entries


def _boxes(stream, end):
    while stream.tell() < end:
        header = stream.read(8)
        if len(header) != 8:
            raise ValueError("Truncated JP2 box")
        length, kind = struct.unpack(">I4s", header)
        start = stream.tell()
        if length < 8 or start + length - 8 > end:
            raise ValueError("Invalid JP2 box length")
        yield kind, start + length - 8
        stream.seek(start + length - 8)


def _check_header(path, size):
    with path.open("rb") as stream:
        if stream.read(12) != b"\x00\x00\x00\x0cjP  \r\n\x87\n":
            raise ValueError("Expected a JP2 signature")
        for kind, end in _boxes(stream, path.stat().st_size):
            if kind != b"jp2h":
                continue
            for child, child_end in _boxes(stream, end):
                if child == b"ihdr":
                    if child_end - stream.tell() != 14:
                        raise ValueError("Invalid JP2 image header")
                    height, width, components, depth, compression, _, _ = struct.unpack(
                        ">IIHBBBB", stream.read(14)
                    )
                    if (height, width, components, depth, compression) != (size, size, 1, 0x8f, 7):
                        raise ValueError("Expected a square signed 16-bit grayscale JP2")
                    return
        raise ValueError("Missing JP2 image header")


def read_tile(path, size=SIZE):
    import numpy as np
    from PIL import Image

    _check_header(path, size)
    with Image.open(path) as image:
        if image.format != "JPEG2000" or image.size != (size, size) or image.mode != "I;16":
            raise ValueError("Unexpected decoded JP2 format")
        # OpenJPEG level-shifts signed samples into Pillow's unsigned mode.
        return (np.asarray(image).astype(np.int32) - 32768).astype(np.int16)


def read(cache, fetch=False):
    """Return north-up metres, with 180°W at the left and longitude increasing east."""
    import numpy as np
    from grid import source_path

    entries = tiles()
    globe = np.empty((6 * SIZE, 12 * SIZE), dtype=np.int16)
    for south in range(-90, 90, 30):
        for west in range(-180, 180, 30):
            name = tile_name(south, west)
            path = source_path(Path(cache), BASE_URL + name, entries[name], fetch)
            row = (60 - south) // 30 * SIZE
            col = (west + 180) // 30 * SIZE
            globe[row:row + SIZE, col:col + SIZE] = read_tile(path)
    return globe


if __name__ == "__main__":
    import argparse
    import hashlib

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=Path("target/terrain-earth"))
    parser.add_argument("--fetch", action="store_true", help="download missing tiles")
    args = parser.parse_args()
    heights = read(args.cache, args.fetch)
    print(f"{heights.shape[1]} × {heights.shape[0]}, {heights.min()} to {heights.max()} m")
    print("SHA-256 (little-endian i16)", hashlib.sha256(heights.astype("<i2", copy=False)).hexdigest())
