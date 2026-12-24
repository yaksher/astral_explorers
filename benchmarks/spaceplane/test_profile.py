"""Run with either python3 or python3 -O; no compiled game required."""
import unittest

from profile import cpu_rows, CPU_PAIRS, SAMPLES


class CpuRows(unittest.TestCase):
    def setUp(self):
        self.rows = [f"sample,{case},{scope},{i},10,20"
                     for case, scope in sorted(CPU_PAIRS)
                     for i in range(SAMPLES)]
        self.rows += ["end,ascent,6.5,195,0.94", "end,ascent-map,6.5,195,0.94",
                      "end,rover,6.5,40,8"]

    def parse(self):
        return cpu_rows("\n".join(self.rows))

    def test_complete(self):
        samples, ends = self.parse()
        self.assertEqual(len(samples), 3240)
        self.assertEqual(len(ends), 3)

    def test_bad_inputs(self):
        mutations = [
            lambda r: r.pop(359),
            lambda r: r.insert(1, r[0]),
            lambda r: r.__setitem__(-2, "end,ascent-map,6.5,194,0.94"),
            lambda r: r.__setitem__(-1, "end,rover,6.5,nan,8"),
            lambda r: r.__setitem__(0, r[0].replace(",10,20", ",-10,20")),
            lambda r: r.__setitem__(0, "sample,bogus,packet,0,10,20"),
            lambda r: r.__setitem__(-1, r[-2]),
            lambda r: r.pop(),
        ]
        for mutate in mutations:
            with self.subTest(mutation=mutate):
                original = self.rows.copy()
                mutate(self.rows)
                with self.assertRaises(ValueError):
                    self.parse()
                self.rows = original


if __name__ == "__main__":
    unittest.main()
