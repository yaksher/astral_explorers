"""Offline checks for JunoCam geometry and the pinned source manifest."""
import unittest

import numpy as np
from scipy.ndimage import gaussian_filter, map_coordinates
from scipy.spatial.transform import Rotation

import junocam as j
import juno_match as match
from juno_products import FRAMES, KERNELS, PHOTOS
import register_juno as registration


class GeometryTests(unittest.TestCase):
    def test_fitted_optics_and_registration(self):
        camera, shift = registration.read_solution()
        random = np.random.default_rng(44)
        scan, frame, band = [random.integers(n, size=1200) for n in (4, 28, 3)]
        x, y = random.uniform(25, 1628, 1200), random.uniform(0, 127, 1200)
        d = j.adjust(j.detector_ray(x, y, band), scan, frame, band, camera)
        recovered = j.to_detector(d, scan, frame, band, camera)
        self.assertLess(np.max(abs(recovered - np.column_stack((x, y)))), 1.e-5)
        # The two checks are excluded from camera and registration fitting.
        checks = j.radial([11.14, .5], [-27.26, 1.5])
        self.assertTrue(registration.held_out(checks).all())
        self.assertTrue(registration.held_out(checks, registration=True).all())
        mapped = registration.registered(checks, shift)
        east, north = j.tangent(checks)
        offsets = j.RADIUS * np.stack((j.dot(mapped, east), j.dot(mapped, north)), -1)
        np.testing.assert_allclose(offsets, [[14., -17.], [11., -21.]], atol=2.5)

    def test_correlation_and_refinement(self):
        rng = np.random.default_rng(129)
        survey = gaussian_filter(rng.normal(size=(3, 33, 33)), (0, 1.1, 1.1))*100
        dx, dy = np.array([[1.26, -2.17, .7], [-.35, .61, 1.39]])
        y, x = np.mgrid[8:25, 8:25]
        patch = np.stack([map_coordinates(grid, (y+b, x+a), order=3)
                          for grid, a, b in zip(survey, dx, dy)])
        patch = 1.4*patch + 120  # different exposure and background
        support = np.ones_like(survey, dtype=bool)
        sx, sy, _, _, good = match.correlate(patch, survey, support)
        self.assertTrue(good.all())
        u, v, score, good = match.refine(patch, survey, sx, sy)
        self.assertTrue(good.all() and (score > .995).all())
        np.testing.assert_allclose([u, v], [dx, dy], atol=.02)
        support[:, 16, 16] = False
        self.assertFalse(match.correlate(patch, survey, support)[-1].any())
        self.assertFalse(match.correlate(patch*0, survey, ~support)[-1].any())

    def test_radial_and_figure(self):
        up = j.radial([0, 0, 90, -30], [0, 90, 0, -120])
        np.testing.assert_allclose(up[:3], np.eye(3), atol=1e-15)
        lat, lon = j.angles(up)
        np.testing.assert_allclose(lat, [0, 0, 90, -30], atol=1e-12)
        np.testing.assert_allclose(lon[[0, 1, 3]], [0, 90, -120], atol=1e-12)
        np.testing.assert_allclose(j.radius(np.eye(3)), j.AXES)
        xyz = up * j.radius(up)[:, None]
        np.testing.assert_allclose(np.sum((xyz / j.AXES)**2, axis=-1), 1)
        east, north = j.tangent(up[[0]])
        np.testing.assert_allclose(east, [[0, 1, 0]])
        np.testing.assert_allclose(north, [[0, 0, 1]])
        moved = j.move(up[[0]], np.array([[10.]]), np.array([[20.]]))
        np.testing.assert_allclose(np.linalg.norm(moved, axis=-1), 1)
        self.assertGreater(moved[0, 0, 1], 0)
        self.assertGreater(moved[0, 0, 2], 0)

    def test_detector_round_trip(self):
        p = np.linspace(-.15, .15, len(j.PRIOR)) * j.PRIOR
        for band in range(3):
            x = np.array([0., 1647., 0., 1647., 814.])
            y = np.array([0., 0., 127., 127., 64.])
            for scan in range(4):
                frame = np.array([0, 27, 5, 18, 10])
                ray = j.adjust(j.detector_ray(x, y, band), scan, frame, band, p)
                actual = j.to_detector(ray, scan, frame, band, p)
                np.testing.assert_allclose(actual, np.stack((x, y), -1), atol=1e-5)

    def test_projection_and_stereo(self):
        rotation = Rotation.from_euler("y", 90, degrees=True).as_matrix()
        centers = np.array([[[j.RADIUS + 1000, -100., 0.]],
                            [[j.RADIUS + 1000, 100., 0.]]])
        rotations = np.broadcast_to(rotation, (2, 1, 3, 3)).copy()
        geo = j.Geometry(centers, rotations, np.array([1., 0., 0.]))
        directions = j.radial([0.2, -0.3], [0.1, -0.2])[None]
        xyz = directions[0] * j.radius(directions[0])[:, None]
        rays = []
        for scan in range(2):
            pixels = j.project(geo, np.zeros_like(j.PRIOR), np.array([scan]),
                               np.array([0]), 1, directions)[0]
            ray = j.detector_ray(pixels[:, 0], pixels[:, 1], 1) @ rotation
            rays.append(j.unit(ray))
            np.testing.assert_allclose(rays[-1], j.unit(xyz - centers[scan, 0]),
                                       atol=1e-12)
        mid, miss, sine = j.triangulate(centers[0, 0], rays[0],
                                       centers[1, 0], rays[1])
        np.testing.assert_allclose(mid, xyz, atol=1e-8)
        np.testing.assert_allclose(miss, 0, atol=1e-9)
        self.assertTrue(np.all(sine > 0.01))
        with self.assertRaisesRegex(ValueError, "convergence"):
            j.triangulate(centers[0, 0], rays[0], centers[1, 0], rays[0])

    def test_manifest(self):
        self.assertEqual(len(set(FRAMES)), 4)
        self.assertEqual(set(PHOTOS), {s + ext for s in FRAMES
                                       for ext in (".IMG", ".LBL")})
        self.assertEqual(len(KERNELS), 7)
        for digest in (*PHOTOS.values(), *KERNELS.values()):
            self.assertRegex(digest, r"^[0-9a-f]{64}$")


if __name__ == "__main__":
    unittest.main()
