"""Offline checks of Cassini geometry, rejection and the reconstructed relief."""

from pathlib import Path
import unittest

import numpy as np

from iapetus import FOCAL_PX, aggregate, consensus, frames, overlaps, radial, reference
from register_iapetus import TIE, correlate_patch, geometry


SURVEY = Path(__file__).resolve().parents[2] / "content/terrain/iapetus-stereo.npz"


class RegistrationTests(unittest.TestCase):
    def test_frames_and_overlaps(self):
        views = frames()
        self.assertEqual(len({v.number for v in views}), 13)
        self.assertEqual(len(list(overlaps(views))), 37)
        for v in views:
            np.testing.assert_allclose(v.rotation.T @ v.rotation, np.eye(3), atol=2e-8)
            self.assertAlmostEqual(np.linalg.det(v.rotation), 1., places=7)
            self.assertRegex(v.sha256, "^[0-9a-f]{64}$")
            # A point displaced by one pixel along camera X appears to
            # the left of the shifted boresight, independent of the frame.
            point = v.center_m + v.rotation @ [100., 0., 100. * FOCAL_PX]
            uv = v.project(point, v.shift_px)
            np.testing.assert_allclose(uv, [510.5, 511.5] + v.shift_px, atol=.003, rtol=0)

    def test_shared_point_reprojects_into_the_third_view(self):
        views = frames()
        point = reference(radial(-91., 29.)) + radial(-91., 29.) * 4500
        shifts = np.array([v.shift_px for v in views])
        ties = np.zeros(2, dtype=TIE)
        ties["i"] = 0
        ties["j"] = [4, 8]
        ties["uv1"] = views[0].project(point, shifts[0])
        ties["uv2"] = [views[i].project(point, shifts[i]) for i in ties["j"]]
        test = geometry(views, ties)
        separation, height, miss = test(shifts)
        np.testing.assert_allclose(separation, 0, atol=.005)
        np.testing.assert_allclose(height, 4.5, atol=.02)
        self.assertEqual(miss.shape, (1, 2))
        self.assertLess(np.linalg.norm(miss), .01)
        self.assertGreater(np.linalg.norm(test(np.zeros_like(shifts))[2]), 15.)

    def test_match_brightness_change_and_reject_ambiguous_texture(self):
        patch = np.random.default_rng(366).uniform(.01, .05, (45, 45))
        match = correlate_patch(.5 * patch[7:26, 18:37] + .01, patch)
        np.testing.assert_allclose(match, [5, -6, 1], atol=.03)
        self.assertIsNone(correlate_patch(np.ones((19, 19)), patch))
        patch[25:44, 25:44] = patch[1:20, 1:20]
        self.assertIsNone(correlate_patch(patch[1:20, 1:20], patch))


class ReliefTests(unittest.TestCase):
    def test_require_well_supported_stable_subcells(self):
        h = np.full((4, 16), 5200.)
        h[2:, 4:8] -= 4000
        ok = np.ones_like(h, dtype=bool)
        ok[1:, 8:12] = False
        quality = np.full_like(h, .93)
        quality[:, 12:] = .82
        z, weight = aggregate(h, ok, quality)
        np.testing.assert_equal(z, [[5200, np.nan, np.nan, np.nan]])
        np.testing.assert_allclose(weight, [[.93, 0, 0, 0]])

    def test_reject_spikes_and_discordant_or_isolated_matches(self):
        h = np.full((3, 9, 10), np.nan)
        h[:, 1:8, 1:8] = np.array([1000, 1200, 9000])[:, None, None]
        h[:, 4, 2] = 7000
        h[:, 4, 4] = [0, 1600, 4000]
        h[:, 4, 6] = [100, 200, 500]
        h[:, 3, 3] = [np.nan, np.nan, 100]
        h[:, 0, 9] = 123
        z, support = consensus(h)
        self.assertEqual((z[1, 1], support[1, 1]), (1100, 2))
        self.assertEqual((z[4, 6], support[4, 6]), (200, 3))
        for y, x in [(4, 2), (4, 4), (3, 3), (0, 9)]:
            self.assertEqual((z[y, x], support[y, x]), (0, 0))

    def test_masks_and_surface_area(self):
        with np.load(SURVEY) as data:
            z, support = data["heights_m"], data["support"]
        self.assertEqual(z.shape, (512, 1024))
        self.assertEqual(support.shape, z.shape)
        self.assertEqual(z.dtype, np.dtype("<i2"))
        self.assertEqual(support.dtype, np.uint8)
        np.testing.assert_equal(np.unique(support), [0, 2, 3])
        self.assertFalse(z[support == 0].any())
        self.assertLess(z.min(), -9000)
        self.assertGreater(z.max(), 9000)
        weights = np.sin(np.pi * (np.arange(512) + .5) / 512)
        area = np.average((support > 0).mean(axis=1), weights=weights)
        self.assertTrue(.12 < area < .13)

    def test_crater_bowls_and_ridge(self):
        with np.load(SURVEY) as data:
            z = data["heights_m"]
            ok = data["support"] > 0
        x = (np.arange(1024) + .5) * 360 / 1024 - 180
        y = 90 - (np.arange(512)[:, None] + .5) * 360 / 1024
        up = radial(x, y)
        # USGS planetary names are planetographic west. Convert to an
        # approximate centric center and compare only supported sectors.
        for west, graphic, radius in [(82.6, 33.8, 212), (28.4, 16.9, 290)]:
            lat = np.rad2deg(np.arctan(np.tan(np.deg2rad(graphic)) * (712.1 / 745.7) ** 2))
            distance = np.arccos(up @ radial(-west, lat)) * 735 / radius
            floor = z[ok & (.22 < distance) & (distance < .7)]
            rim = z[ok & (.85 < distance) & (distance < 1.12)]
            self.assertGreater(min(len(floor), len(rim)), 1500)
            self.assertGreater(np.median(rim) - np.median(floor), 3500.)
        strip = ok & (x > -104) & (x < -91)
        crest = z[strip & (abs(y) < 1.75)]
        slopes = z[strip & (abs(y) > 4) & (abs(y) < 8)]
        self.assertGreater(len(crest), 100)
        self.assertGreater(np.percentile(crest, 90) - np.median(slopes), 5000.)


if __name__ == "__main__":
    unittest.main()
