import unittest
from rank_rebounds import load, rank, counts, HEADER


class Rebounds(unittest.TestCase):
    def test_rank_counts_thresholds_and_shuffle(self):
        a = "drop,tiny,0,8,2,1,0.1,6.43,1,2"
        b = "drop,tiny,0,12,1,0,0.1,6,0,1"
        c = "drop,long,90,8,2,1,0.1,8,0,1"
        rows = load([",".join(HEADER), a,b,c])
        self.assertEqual(rank(rows), rank(load([c,b,a])))
        self.assertAlmostEqual(rank(rows)[1].ratio * 100, 80.375)
        self.assertEqual((rank(rows)[1].bodies,rank(rows)[1].tears), (2,1))
        self.assertEqual(counts(rows), [(("long",90),1,1), (("tiny",0),1,2)])

    def test_duplicate_and_malformed(self):
        a = "drop,tiny,0,8,2,1,0.1,6.43,1,2"
        with self.assertRaisesRegex(ValueError,"duplicate"):
            load([a,a])
        for row in [a.replace(",8,",",0,"),a.replace("6.43","nan"),"drop,tiny,0"]:
            with self.assertRaisesRegex(ValueError,"malformed"):
                load([row])


if __name__ == "__main__":
    unittest.main()
