#!/usr/bin/env python3
"""Host-independent checks only: exact neutral source assembly and fixture math.
These must not be reported as an Apple compile or GPU result.
"""
import hashlib
import math
from pathlib import Path
import tempfile
import unittest

from make_source import HERE, ROOT, SOURCES, assemble


class NeutralSourceTests(unittest.TestCase):
    def test_exact_assembly_and_repeatability(self):
        pieces = [(ROOT / "native" / name).read_bytes() for name in SOURCES]
        appendix = (HERE / "probe_suffix.metal").read_bytes()
        result = assemble(ROOT)
        self.assertEqual(result, b"\n".join(pieces + [appendix]))
        self.assertEqual(hashlib.sha256(result).digest(), hashlib.sha256(assemble(ROOT)).digest())
        # Each needed actual or probe entry point has one definition.
        for kind, name in [
            (b"kernel void ", b"bakeAir"), (b"kernel void ", b"bakeClouds"),
            (b"kernel void ", b"bakeWeather"), (b"kernel void ", b"bakeCirrus"),
            (b"kernel void ", b"skyView"), (b"kernel void ", b"ae_probeFillVolume"),
            (b"kernel void ", b"ae_probeFillSheet"), (b"kernel void ", b"ae_probeSamples"),
            (b"vertex float4 ", b"ae_probeVertex"), (b"fragment float4 ", b"ae_probeFragment"),
        ]:
            self.assertEqual(result.count(kind + name + b"("), 1, name)
        # The prefix follows the relevant production include order, not a
        # reimplementation of the visual shader arithmetic.
        platform = (ROOT / "src/platform.rs").read_text(encoding="utf-8")
        pos = [platform.index(f'include_str!("../native/{s}")') for s in SOURCES]
        self.assertEqual(pos, sorted(pos))

    def test_missing_source_is_an_error(self):
        with tempfile.TemporaryDirectory() as temp:
            with self.assertRaises(FileNotFoundError):
                assemble(Path(temp))

    def test_field_dimensions_and_empty_camera_slack(self):
        for dw, dh, expected in [
            (1440, 900, (720, 450)),
            (2048, 2732, (864, 1152)),
            (130, 94, (65, 47)),  # nonuniform 8x8 threadgroups
        ]:
            scale = min(.5, 1152. / max(dw, dh))
            self.assertEqual((math.ceil(dw * scale), math.ceil(dh * scale)), expected)
            # Empty fixture center is behind an ordinary positive focal lens.
            # For every texel direction, origin (metres) exceeds outer radius.
            w, h = dw / 2, dh / 2
            focal = min(w, h) * .75
            z = focal / math.sqrt((w / 2)**2 + (h / 2)**2 + focal**2)
            self.assertGreater(1e8 * z, 6371008.4 + 70000.)
        # The visible control has a central ray going through the air shell:
        self.assertGreater(1e7, 6371008.4 + 70000.)
        self.assertGreater(70000., 0.)

    def test_orientation_sentinels_are_interior(self):
        samples = [(4, 4), (59, 4), (4, 43), (59, 43), (32, 24)]
        expected = [(0, 0, 255, 255)] + [(0, 255, 0, 255)] * 4
        actual = [(0, 0, 255, 255) if x < 19 and y < 11 else (0, 255, 0, 255)
                  for x, y in samples]
        self.assertEqual(actual, expected)
        self.assertTrue(all(0 <= x < 64 and 0 <= y < 48 for x, y in samples))


if __name__ == "__main__":
    unittest.main()
