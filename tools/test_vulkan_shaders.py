"""Check ground storage and sampling independently of the graphics driver."""

import struct
import unittest
from unittest.mock import patch

from vulkan_shaders import ground_storage, translate


HEADER = [0x07230203, 0x10000, 0, 20, 0]
SHADER = [2 << 16 | 17, 1]
EXTENDED = [2 << 16 | 17, 49]
SAMPLED = [9 << 16 | 25, 4, 3, 1, 0, 1, 0, 1, 0]
OUTPUT = [9 << 16 | 25, 5, 3, 1, 0, 0, 0, 2, 1]


def binary(words):
    return struct.pack(f"<{len(words)}I", *words)


class GroundFormats(unittest.TestCase):
    def test_only_array_grain_uses_the_short_mip_path(self):
        calls = "ground.sample(ss,uv,level(lod)); noise.sample(ss,uv,level(lod));"
        with patch("vulkan_shaders.ARRAY_VOLUMES", True):
            self.assertEqual(translate(calls),
                             "sampleGround(ground,sampler_ss,uv,lod); sampleVolume(noise,sampler_ss,uv,lod);")
        with patch("vulkan_shaders.ARRAY_VOLUMES", False):
            self.assertEqual(translate(calls),
                             "ground.SampleLevel(sampler_ss,uv,lod); noise.SampleLevel(sampler_ss,uv,lod);")

    def test_only_storage_format_changes(self):
        for dimension in (1, 2):  # single array slice on macOS, native 3D elsewhere
            image = OUTPUT.copy()
            image[3] = dimension
            source = binary(HEADER + SHADER + SAMPLED + image)
            for rg, fmt in [(True, 13), (False, 4)]:
                expected = HEADER + (EXTENDED if rg else []) + SHADER + SAMPLED + image[:-1] + [fmt]
                self.assertEqual(ground_storage(source, rg), binary(expected))

    def test_preserves_existing_capability(self):
        source = HEADER + SHADER + EXTENDED + OUTPUT
        self.assertEqual(ground_storage(binary(source), True), binary(source[:-1] + [13]))

    def test_unexpected_shader_shape_stops_the_build(self):
        for code in ([], SHADER, HEADER + [0], HEADER + SAMPLED,
                     HEADER + OUTPUT[:-1], HEADER + OUTPUT + OUTPUT,
                     HEADER + OUTPUT[:-1] + [4], HEADER + [1 << 16 | 25]):
            with self.subTest(code=code), self.assertRaises(ValueError):
                ground_storage(binary(code), True)


if __name__ == "__main__":
    unittest.main()
