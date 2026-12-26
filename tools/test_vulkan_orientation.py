"""Synthetic BGRA oracle fixtures; usable without graphics or Rust."""
import unittest
from test_vulkan import MARK, MARK_X, MARK_Y, SIZE, check_depth_hud


def reference():
    raw = bytearray(bytes((0, 0, 0, 255)) * SIZE * SIZE)
    for x, y, color in [(MARK_X, MARK_Y, MARK), (32, 20, (0,0,255,255)),
                        (14, 14, (255,0,0,255)), (32, 32, (0,255,0,255))]:
        offset = 4 * (y * SIZE + x)
        raw[offset:offset+4] = bytes(color)
    return bytes(raw)


def flipped(raw, horizontal=False, vertical=False):
    return b"".join(raw[i:i+4]
                    for y in range(SIZE)
                    for x in range(SIZE)
                    for i in [4 * ((SIZE-1-y if vertical else y) * SIZE +
                                   (SIZE-1-x if horizontal else x))])


class Orientation(unittest.TestCase):
    def test_crlf_expansion_changes_the_readback(self):
        expanded = reference().replace(b"\n", b"\r\n")
        for samples in ("1", "4"):
            with self.assertRaisesRegex(AssertionError, "incorrect BGRA size"):
                check_depth_hud(expanded, samples)

    def test_flips_and_mirrored_duplicates(self):
        for samples in ("1", "4"):
            check_depth_hud(reference(), samples)
            for h, v in [(True, False), (False, True), (True, True)]:
                with self.subTest(samples=samples, horizontal=h, vertical=v):
                    with self.assertRaisesRegex(AssertionError, "asymmetric HUD mark"):
                        check_depth_hud(flipped(reference(), h, v), samples)
            for x, y in [(SIZE-1-MARK_X, MARK_Y), (MARK_X, SIZE-1-MARK_Y)]:
                raw = bytearray(reference())
                offset = 4 * (y * SIZE + x)
                raw[offset:offset+4] = bytes(MARK)
                with self.assertRaisesRegex(AssertionError, "mirrored HUD mark"):
                    check_depth_hud(raw, samples)


if __name__ == "__main__":
    unittest.main()
