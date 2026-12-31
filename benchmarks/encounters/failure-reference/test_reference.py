"""Regression and negative checks for the offline oracle and comparison."""
import unittest
from math import isclose

from reference import Case, D, P, V, X, observations
from reduce import difference, summarize


class FreeMemberTests(unittest.TestCase):
    def setUp(self):
        self.case = Case(0, 0, 6000, .2, .5153411258719854)

    def test_rigid_modes_have_no_reaction(self):
        # Deliberately nonzero spin, translation, orientation and velocity.
        state = [0.]*35
        for offset in [0, 12]:
            for i, (x, y) in enumerate([(0, 0), (1, 0), (0, 1), (1, 1)]):
                start = offset+3*i
                state[start:start+3] = [.01-.02*y, .03+.02*x, .02]
        state[X] = -1.
        state[V] = self.case.speed
        derivative = self.case.rhs(0., state, False)
        self.assertLess(max(map(abs, derivative[12:24])), 1e-12)
        self.assertEqual(derivative[V], 0.)

    def test_eccentric_contact_and_angular_balance(self):
        state = [0.]*35
        state[X] = .004
        # No strain. At 4 mm compression +24 N acts 0.2 m above cube 0.
        acc = self.case.rhs(0., state, False)
        self.assertAlmostEqual(acc[12], 24.)
        self.assertAlmostEqual(acc[14]/6, -4.8)
        self.assertAlmostEqual(acc[V]/4, -24.)
        self.assertAlmostEqual(acc[14]/6-self.case.y*acc[V]/4, 0.)

    def test_vertical_fitting_continuous_flow(self):
        state = [0.]*35
        state[7] = .016
        state[X] = -1.
        rate = self.case.rhs(0., state, False)
        self.assertAlmostEqual(rate[P+1]*.045, .006)
        self.assertAlmostEqual(rate[D]*.35, .36)
        state[P+1] = .006
        self.assertAlmostEqual(self.case.rhs(0., state, False)[D], 0.)

    def test_no_clipping_is_an_explicit_precondition(self):
        self.case.credit = 0.
        with self.assertRaises(AssertionError):
            next(observations(self.case, 100000, True))

    def test_energy_mismatch_and_missing_samples_are_rejected(self):
        rows = list(observations(self.case, 16000, True))
        result = summarize("test", self.case, "exp", 16000, rows)
        self.assertTrue(isclose(result["summary"]["impulse_Ns"], .2))
        with self.assertRaises(AssertionError):
            summarize("test", self.case, "exp", 16000, rows[1:])
        rows[4]["damping"] += .01
        with self.assertRaises(AssertionError):
            summarize("test", self.case, "exp", 16000, rows)

    def test_mean_peak_can_hide_a_reversed_reaction(self):
        rows = list(observations(self.case, 16000, True))
        expected = summarize("test", self.case, "exp", 16000, rows)
        for r in rows:
            r["f1x"] *= -1
        altered = summarize("test", self.case, "exp", 16000, rows)
        delta = difference(altered, expected)
        self.assertEqual(delta["peak_force_N"], 0.)
        self.assertGreater(delta["force_N"], 1.)


if __name__ == "__main__":
    unittest.main()
