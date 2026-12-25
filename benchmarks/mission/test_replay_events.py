import unittest
from checkpoint_images import case_settings
from replay_events import check, EVENTS


def ticks():
    return [case_settings("lune-" + name)[1] for name in EVENTS]


def phase(tick, body, stages, contacts=0, status="Flying", thrust="false"):
    return f"lune {tick} {body} {status} t=1.000000000 stages={stages} topology=0 thrust={thrust} contacts={contacts}"


class Events(unittest.TestCase):
    def setUp(self):
        a, b, c, d, e = ticks()
        self.rows = [
            phase(1, "Earth", 3, 0),
            phase(a, "Earth", 2, 0),
            phase(b, "Earth", 1, 0),
            phase(c, "Moon", 1, 0),
            phase(c + 49, "Moon", 1, thrust="true"),
            phase(c + 761, "Moon", 1),
            phase(d, "Moon", 1, thrust="true"),
            phase(d + 132, "Moon", 1),
            phase(d + 221, "Moon", 1, thrust="true"),
            phase(e, "Moon", 1, status="Landed"),
            "lune touchdown=1.5 fuel=0.48 peak=4.69",
            "formation 3 Earth Flying t=1 stages=1 topology=0 thrust=false contacts=0",
        ]

    def test_match(self):
        self.assertEqual(list(check(self.rows).values()), ticks())
        # No phase at launch is required by the logger's format.
        self.assertEqual(list(check(self.rows[1:]).values()), ticks())

    def test_shifted_stage(self):
        tick = ticks()[0]
        self.rows[1] = phase(tick + 1, "Earth", 2, 0)
        with self.assertRaisesRegex(ValueError, f"first stage cut: expected tick {tick}, observed tick {tick+1}"):
            check(self.rows)

    def test_shifted_descent_ignition(self):
        tick = ticks()[3]
        self.rows[6] = phase(tick + 1, "Moon", 1, thrust="true")
        with self.assertRaisesRegex(ValueError, f"descent ignition: expected tick {tick}, observed tick {tick+1}"):
            check(self.rows)

    def test_missing_descent_ignition(self):
        tick = ticks()[3]
        # A contact at the old checkpoint or a later burn cannot substitute.
        self.rows[6:] = [phase(tick, "Moon", 1, 1),
                         "lune ContactGroup { first_pair: 1, contacts: [...] }",
                         phase(tick + 221, "Moon", 1, 1, thrust="true"),
                         phase(ticks()[4], "Moon", 1, 1, "Landed")]
        with self.assertRaisesRegex(ValueError, f"descent ignition: expected tick {tick}, observed tick missing"):
            check(self.rows)


if __name__ == "__main__":
    unittest.main()
