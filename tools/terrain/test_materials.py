"""Offline checks of material filtering and registration on the terrain globes."""

from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import numpy as np

import facets
import materials as m
import new_horizons


class MaterialTests(unittest.TestCase):
    def test_titan_dry_surface_crosses_the_northern_flyby_boundary(self):
        raw = (m.TERRAIN / "titan.alb").read_bytes()
        _, width, channels = m.HEADER.unpack_from(raw)
        self.assertEqual(channels, 1)
        data = np.frombuffer(raw, "u1", width ** 2 // 2, m.HEADER.size).reshape(-1, width)
        # In the T100 mosaic a broad arc in this band caused hundreds
        # of adjacent texels to differ by more than 25 brightness codes.
        band = data[40 * width // 360:60 * width // 360].astype(float)
        east = np.roll(band, 1, axis=1) - band
        south = np.diff(band, axis=0)
        jumps = np.count_nonzero(abs(east) > 25) + np.count_nonzero(abs(south) > 25)
        self.assertLess(jumps, 25)
        # Keep the dark tones around Ontario Lacus. The actual gap near
        # 68 S, 96 E is filled from nearby latitudes.
        self.assertLess(data[162 * width // 360, 354 * width // 360], 10)
        self.assertGreater(data[158 * width // 360, 276 * width // 360], 30)

    def test_mercury_bright_rays_are_already_registered(self):
        # The MDIS mosaic, unlike the GMT elevations, starts at 180°W.
        raw = (m.TERRAIN / "mercury.alb").read_bytes()
        _, width, _ = m.HEADER.unpack_from(raw)
        surface = np.frombuffer(raw, "u1", width * width // 2, m.HEADER.size).reshape(-1, width)
        lat = 90 - (np.arange(width // 2)[:, None] + .5) * 360 / width
        lon = (np.arange(width)[None, :] + .5) * 360 / width - 180
        for name, north, east in (("Kuiper", -11.30, -31.10), ("Hokusai", 57.84, 16.65),
                                  ("Debussy", -33.95, 12.54)):
            nearby = (lat - north)**2 + ((lon - east) * np.cos(np.deg2rad(north)))**2 < 1
            shifted = np.roll(nearby, width // 2, axis=1)
            self.assertGreater(surface[nearby].mean(), surface[shifted].mean() + 60, name)

    def test_fresnel_grid_removes_padding_and_averages_linear_power(self):
        source = np.full((16, 32), 12, dtype=np.uint8)
        source[:, 0] = 34
        source[:, -1] = 0
        padded = np.pad(source, ((1, 0), (1, 0)))
        tone, area = m.reduce_fresnel(padded, 16)
        np.testing.assert_allclose(tone[:, 0], 1 / 2.4)
        np.testing.assert_allclose(tone[:, 1:], 0, atol=1e-12)
        np.testing.assert_allclose(area[:, -1], .5)
        np.testing.assert_allclose(area[:, :-1], 1)
        with self.assertRaisesRegex(ValueError, "margin"):
            m.reduce_fresnel(padded[::-1], 16)

    def test_voyager_missing_north_stays_masked(self):
        for world in ("miranda", "titania", "triton"):
            raw = (m.TERRAIN / f"{world}.alb").read_bytes()
            _, width, count = m.HEADER.unpack_from(raw)
            surface = np.frombuffer(raw, "u1", width * width // 2 * count, m.HEADER.size)
            grid = surface.reshape(width // 2, width, count)
            self.assertTrue(np.all(grid[:width // 16] == 0), world)
            self.assertTrue(np.all(grid[-width // 16:, :, -1] == 255), world)

    def test_mvic_masks_the_same_ground_in_all_three_filters(self):
        cube = np.full((3, 16, 32), .25, dtype=np.float32)
        cube[:, 6, 2] = [.8, .9, 9]  # Hot blue pixel in the Charon product.
        cube[1, 6, 3] = new_horizons.ISIS_NULL
        cube[2, 7, 2] = -.05
        rgb, area = new_horizons.color(cube, 180, 16)
        self.assertGreater(area[3, 9], .20)
        self.assertLess(area[3, 9], .30)
        np.testing.assert_allclose(rgb[3, 9], (1.68 * .25)**.8)
        self.assertEqual(area[3, 1], 1.)

    def test_panchromatic_fallback_matches_overlap_and_preserves_missing_area(self):
        gray = np.broadcast_to(np.linspace(.1, .9, 64), (32, 64))
        rgb = np.stack([gray * k for k in (1, .75, .5)], axis=-1)
        color = np.ones_like(gray)
        color[:, :24] = 0
        visible = np.ones_like(gray)
        visible[:8, :24] = 0
        image = new_horizons.merge(rgb, color, gray, visible)
        np.testing.assert_allclose(image[15, 40, :3], rgb[15, 40])
        np.testing.assert_allclose(image[15, 10, :3], .75 * gray[15, 10])
        np.testing.assert_array_equal(image[3, 10], np.zeros(4))
        with self.assertRaisesRegex(ValueError, "No overlap"):
            new_horizons.merge(rgb, color, gray, 1 - color)
        with self.assertRaisesRegex(ValueError, "disagree"):
            new_horizons.merge(rgb, color, 1 - gray, visible)

    def test_panchromatic_fill_uses_nearby_color_across_seam_and_pole(self):
        gray = np.full((64, 128), .4)
        gray[45:] = .6
        rgb = gray[:, :, None] + np.array([.12, 0, -.12])
        area = np.zeros_like(gray)
        area[:, 64:] = 1
        visible = np.ones_like(gray)
        visible[25:40, 15:28] = 0
        # Values outside the color footprint must never tint the estimate.
        rgb[:, :64] = [.1, .2, .9]
        image = new_horizons.merge(rgb, area, gray, visible)
        np.testing.assert_allclose(image[32, 0], [.52, .4, .28, 1])
        np.testing.assert_allclose(image[0, 32], [.52, .4, .28, 1])
        np.testing.assert_allclose(image[32, 40], [.4, .4, .4, 1])
        np.testing.assert_array_equal(image[32, 20], np.zeros(4))
        full = new_horizons.taper(area) == 1
        np.testing.assert_array_equal(image[full, :3], rgb[full])
        gray[32, 0] += .1
        detail = new_horizons.merge(rgb, area, gray, visible)[32, 0]
        self.assertTrue(.04 < detail[1] - image[32, 0, 1] < .06)

    def test_read_albedo_separately_from_slope_and_ignore_unavailable_fits(self):
        header = b"X,Y,Z,Latitude,Longitude,Radius,Slope,Albedo\nkm,km,km,deg,deg,km,degrees,\n"
        rows = b"1,0,0,0,0,1,25,.065\n0,2,0,0,90,2,0,NaN\n"
        samples = facets.read_facets(BytesIO(header + rows))
        np.testing.assert_equal(samples, [[1, 0, 0, .065], [0, 2, 0, np.nan]])
        with self.assertRaises(ValueError):
            facets.read_facets(BytesIO(header.replace(b"Albedo", b"Tilt") + rows))

    def test_facet_filter_crosses_seam_and_masks_unobserved_regions(self):
        directions = facets.globe_rays(64).reshape(-1, 3)
        tones = np.where(directions[:, 0] < 0, .068, np.nan)
        samples = np.column_stack((directions, tones))
        image = facets.project(samples, 64)
        np.testing.assert_allclose(image[:, :, 0], .5 * image[:, :, 1])
        np.testing.assert_allclose(image[16, (0, -1)], [[.5, 1], [.5, 1]])
        np.testing.assert_array_equal(image[16, 32], [0, 0])
        samples[:, 3] = np.nan
        with self.assertRaises(ValueError):
            facets.project(samples, 64)

    def test_merged_color_uses_one_mask_and_wraps_to_east_positive(self):
        # One observed red post and three missing posts. A green or blue
        # value of zero alone must never erase an otherwise valid pixel.
        rgb = np.full((16, 32, 3), 255, dtype=np.uint8)
        rgb[8:10, :2] = 0
        rgb[8, 0] = [255, 0, 0]
        rgb[8:10, 2:4] = [0, 255, 0]
        image = m.reduce_color(rgb, 180, 16)
        self.assertEqual(image.shape, (8, 16, 4))
        support = image[4, 8, 3]
        self.assertGreater(support, 0)
        self.assertLess(support, 0.3)
        np.testing.assert_allclose(image[4, 8], [support, 0, 0, support])
        np.testing.assert_allclose(image[4, 9, :3], [0, image[4, 9, 3], 0])
        np.testing.assert_allclose(image, np.roll(m.reduce_color(rgb, 0, 16), 8, axis=1))

    def test_lost_polar_cap_uses_nearest_valid_latitude(self):
        valid = np.ones((16, 32))
        valid[:2] = valid[-2:] = 0
        data = np.repeat(np.arange(16)[:, None] / 16, 32, axis=1)
        data[valid == 0] = 0
        result = m.fill_poles(data, valid)
        np.testing.assert_array_equal(result[:2], 2 / 16)
        np.testing.assert_array_equal(result[-2:], 13 / 16)
        np.testing.assert_array_equal(result[2:-2], data[2:-2])
        with self.assertRaises(ValueError):
            m.fill_poles(data, np.zeros_like(valid))

    def test_writer_rejects_bad_input_and_retains_last_complete_file(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "surface.alb"
            m.write(path, np.full((8, 16), 0.5))
            good = path.read_bytes()
            self.assertEqual(good[8:], bytes([128]) * (128 + 32))
            for bad in (np.zeros((5, 10)), np.zeros((8, 16, 3)), np.zeros((8, 8)),
                        np.full((4, 8), np.nan), np.full((4, 8), 1.1)):
                with self.assertRaises(ValueError):
                    m.write(path, bad)
                self.assertEqual(path.read_bytes(), good)

    def test_packed_levels_have_constant_poles_and_premultiplied_coasts(self):
        for world, width in m.WIDTH.items():
            data = (m.TERRAIN / f"{world}.alb").read_bytes()
            channels = 4 if world in m.COLOR_MOSAICS or world in new_horizons.SOURCES else 1
            if world in ("earth", "deimos", "venus", "miranda", "titania"):
                channels = 2
            self.assertEqual(m.HEADER.unpack_from(data), (b"ALB\x01", width, channels))
            offset = m.HEADER.size
            while width >= 8:
                count = width * width // 2 * channels
                grid = np.frombuffer(data, "u1", count, offset).reshape(width // 2, width, channels)
                for pole in (grid[0], grid[-1]):
                    self.assertTrue(np.all(pole == pole[0]), world)
                if channels > 1 and world != "earth":
                    self.assertTrue(np.all(grid[:, :, :-1] <= grid[:, :, -1:]), world)
                offset += count
                width //= 2
            self.assertEqual(offset, len(data))

    def test_landmarks_at_full_resolution(self):
        def site(world, lat, east):
            raw = (m.TERRAIN / f"{world}.alb").read_bytes()
            _, width, count = m.HEADER.unpack_from(raw)
            x, y = int((180 + east) * width / 360), int((90 - lat) * width / 360)
            return raw[m.HEADER.size + (y * width + x) * count]

        for world, bright, dark, minimum in (
            ("earth", (25, 10), (0, 23), 100),        # Sahara and Congo
            ("moon", (-43.31, -11.36), (9, 31), 140),  # Tycho and Mare Tranquillitatis
            ("mars", (21, 20), (8.4, 69.5), 160),      # Arabia Terra and Syrtis Major
            ("mercury", (-11.3, -31.4), (30.5, 162.7), 110),
            ("enceladus", (45, -20), (-81, -30), 70),
            ("ceres", (19.7, -120.4), (0, 0), 120),    # Cerealia Facula
            ("vesta", (-33.62, 84.52), (13.38, -48.45), 45),
            ("phobos", (0, 30), (0, 60), 75),
            ("deimos", (0, -30), (0, -90), 95),
            ("pluto", (20, 177), (-5, 139), 130),     # Sputnik Planitia and dark equatorial terrain
            ("charon", (0, 0), (80, 0), 80),         # Equatorial plains and polar cap
            ("venus", (65.2, 3.3), (65.2, 20), 100),  # Maxwell Montes
            ("titan", (0, -120), (0, -150), 125),    # Xanadu and Shangri-La
            ("miranda", (-66.9, -34.3), (-24.8, -102.9), 15),
            ("titania", (-12.4, 45.2), (-15.8, -72.9), 45),
            ("triton", (-50, -90), (0, -90), 85),    # Southern cap
            ("iapetus", (80, 0), (10, -90), 45),
            ("io", (-18.71, 94), (-18.71, 104.72), 65),  # Pele
            ("europa", (-25.20, 85), (-25.20, 88.60), 22),  # Pwyll
            ("ganymede", (11.14, -27.26), (36, -131.6), 50),  # Tros and Galileo Regio
            ("callisto", (-56.5, -22.3), (0, 0), 85),  # Lofn
        ):
            self.assertGreater(site(world, *bright) - site(world, *dark), minimum, world)


if __name__ == "__main__":
    unittest.main()
