from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from collect import BLOCKS, FIELDS, LENGTH, LONG_RUN, check_images, table
from report import compare, pooled_p95, rank, read_runs


def sample(epoch=0):
    yield ["process", *FIELDS]
    for block in range(BLOCKS + 1):
        for edit in range(1, 1 + (LENGTH if block else LONG_RUN)):
            base = (epoch + block) * 1250 if epoch else 0
            yield [block, base + edit, edit % 2, 9, 20, 8, 15, 2, 1024, 2048, 21, edit % 3]


class ThermalRuns(unittest.TestCase):
    def test_long_run_is_separate(self):
        long_run, blocks = read_runs(sample())
        self.assertEqual(len(long_run), 100)
        self.assertEqual(len(blocks), 30)
        self.assertEqual(len(blocks[0]), 20)
        self.assertEqual(compare(blocks, "_ns", 95)[2:], (-25., -25., -25.))
        self.assertEqual(rank(list(range(1, 21)), 95), 19)

    def test_missing_duplicate_or_misordered(self):
        data = list(sample())
        for bad in (data[1:], data[:-1], data[:4] + data[5:], data + data[-1:]):
            with self.assertRaises(ValueError):
                read_runs(iter(bad))

    def test_pooled_tail_keeps_busy_hosts_together(self):
        normal = [{"restart_ns": 10, "swap_ns": 5}] * 20
        busy = [{"restart_ns": 40, "swap_ns": 30}] * 20
        before, after, delta, low, high = pooled_p95([normal, normal, busy])
        self.assertEqual((before, after, delta), (40e-6, 30e-6, -25.))
        self.assertEqual((low, high), (-50., -25.))

    def test_plain_and_compressed_tables_preserve_the_recording(self):
        with TemporaryDirectory() as tmp:
            for name in ("samples.csv", "samples.csv.gz"):
                path = Path(tmp) / name
                with table(path, "xt") as stream:
                    stream.write("process,edit\n0,1\n")
                with self.assertRaises(FileExistsError):
                    table(path, "xt")
                with table(path, "rt") as stream:
                    self.assertEqual(stream.read(), "process,edit\n0,1\n")

    def test_fresh_generation_ids_cannot_be_reused(self):
        data = list(sample(10))
        long_run, blocks = read_runs(iter(data))
        self.assertEqual(blocks[0][0]["edit"] - long_run[0]["edit"], 1250)
        data[101][1] = data[1][1]
        with self.assertRaisesRegex(ValueError, "generation"):
            read_runs(iter(data))

    def test_changed_paths_do_not_make_a_binary_distinct(self):
        with TemporaryDirectory() as tmp:
            build = Path(tmp)
            seen = set()
            for edit in (1, 1251):
                (build / f"worker_{edit}_valid").write_bytes(b"same executable")
                (build / f"module_{edit}_valid.dylib").write_bytes(str(edit).encode())
            check_images(build, 0, 1, seen)
            with self.assertRaisesRegex(ValueError, "duplicate image"):
                check_images(build, 1250, 1, seen)

    def test_corrupt_timing_memory_output_and_pairing(self):
        for field, value in [("restart_first", 1), ("restart_build_ns", 21), ("swap_ns", 10),
                             ("pause_ns", -1), ("initial_bytes", 2), ("resident_bytes", 0),
                             ("frames", 20), ("crossings", 19)]:
            data = list(sample())
            data[-1][FIELDS.index(field) + 1] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                read_runs(iter(data))


if __name__ == "__main__":
    unittest.main()
