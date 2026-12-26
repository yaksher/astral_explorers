import io
from pathlib import Path
import shutil
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from checkpoint_images import case_settings, recording_ticks
import paired_replay as replay
from replay_events import EVENTS
from replay_report import read


class PairedReplay(unittest.TestCase):
    def test_trace_requires_each_running_tick(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "test.csv"
            header = "tick,elapsed_ns,thread_ns\n"
            path.write_text(header + "1,300,45\n2,350,30\n")
            self.assertEqual(replay.read_ticks(path, 2), [45, 30])
            for payload in ["1,1,1", "1,1,1\n1,1,1", "2,1,1\n1,1,1", "1,1,1\n2,1,nan",
                            "1,1,-1\n2,1,1", "1,1,1\n2,1,1\n3,1,1", "1,1,1\n2,1,1,1"]:
                with self.subTest(payload=payload), self.assertRaises(ValueError):
                    path.write_text(header + payload + "\n")
                    replay.read_ticks(path, 2)

    def test_ranks_use_thread_time(self):
        self.assertEqual(replay.stats(list(range(100, 0, -1))), (100, 5050, 50, 95, 99))
        self.assertEqual(replay.stats([9, 8, 7]), (3, 24, 8, 9, 9))

    def test_never_overwrite_an_archive(self):
        with TemporaryDirectory() as tmp, patch.object(replay, "capture") as capture:
            output = Path(tmp) / "results.csv"
            output.write_text("prior experiment")
            args = ["paired_replay.py", str(output), "--compare", "one", "two"]
            with patch("sys.argv", args), patch("sys.stderr", io.StringIO()), self.assertRaises(SystemExit):
                replay.main()
            capture.assert_not_called()
            self.assertEqual(output.read_text(), "prior experiment")

    def test_measure_checked_in_tapes(self):
        source = Path(__file__).resolve().parent
        with TemporaryDirectory() as tmp:
            directory = Path(tmp)
            lines = (source / "contacts.txt").read_text().splitlines()
            for name in replay.FLIGHTS:
                path = directory / (name + ".kmr")
                shutil.copyfile(source / path.name, path)
                ticks = recording_ticks(path)
                path.with_suffix(".csv").write_text(
                    "tick,elapsed_ns,thread_ns\n" +
                    "".join(f"{i},999,{1 if i <= 12000 else 2}\n" for i in range(1, ticks + 1)))
                if name != "lune":
                    lines.append(f"{name} {ticks} Earth Flying")
            for i, event in enumerate(EVENTS):
                tick = case_settings("lune-" + event)[1]
                body = "Earth" if i < 3 else "Moon"
                status = "Landed" if event == "end" else "Flying"
                thrust = "true" if event == "descent" else "false"
                lines.append(f"lune {tick} {body} {status} t=1 stages={max(1, 3 - i)} "
                             f"topology=1 thrust={thrust} contacts=0")
            windows = ("lune_11999_12002", "lune_1_1", f"lune_{tick}_{tick}")
            state, rows = replay.measure(directory, lines, source, windows)
            self.assertEqual(rows[windows[0]], (4, 6, 1, 2, 2))
            self.assertEqual(rows[windows[1]], (1, 1, 1, 1, 1))
            self.assertEqual(rows[windows[2]], (1, 2, 2, 2, 2))
            with self.assertRaisesRegex(ValueError, "flight ended"):
                replay.measure(directory, lines, source, (f"lune_1_{tick + 1}",))
            self.assertEqual(rows["first_12000"], (12000, 12000, 1, 1, 1))
            self.assertEqual(rows["lune"][1], 2 * rows["lune"][0] - 12000)
            self.assertEqual(replay.measure(directory, lines + ["lune CPU ms p99=0.02"], source)[0], state)
            with self.assertRaisesRegex(ValueError, "contact groups"):
                replay.measure(directory, lines[1:], source)
            with self.assertRaisesRegex(ValueError, "milestone"):
                replay.measure(directory, lines[:-1], source)
            shutil.copyfile(source / "closing.kmr", directory / "lune.kmr")
            with self.assertRaisesRegex(ValueError, "recording differs"):
                replay.measure(directory, lines, source)

    def test_warmup_and_balanced_order(self):
        result = (({"lune": bytes(32)}, ()), {
            case: (12000, 12000, 1, 1, 1) for case in replay.CASES
        })
        with patch.object(replay, "record", return_value=result) as record:
            runs, pairs = read(io.StringIO(replay.capture(("a", "b"), (None, None), 4, 33)))
            self.assertEqual(record.call_count, 10)
            self.assertEqual((pairs, len(runs)), (4, 48))
        with patch.object(replay, "record", side_effect=[result, result, (({}, ()), {})]):
            with self.assertRaisesRegex(ValueError, "events changed"):
                replay.capture(("a", "b"), (None, None), 2, 33)
        with self.assertRaisesRegex(ValueError, "positive and even"):
            replay.capture(("a", "b"), (None, None), 3, 33)

    def test_window_order_and_repeated_bounds(self):
        windows = ("lune_21_22", "lune_1_3")
        rows = {case: (12000, 12000, 1, 1, 1) for case in replay.CASES}
        rows.update(lune_21_22=(2, 2, 1, 1, 1), lune_1_3=(3, 3, 1, 1, 1))
        with patch.object(replay, "record", return_value=(({"lune": bytes(32)}, ()), rows)) as record:
            output = replay.capture(("a", "b"), (None, None), 2, 33, windows)
            self.assertEqual(record.call_count, 6)
            self.assertTrue(all(c.args[-1] == windows[::-1] for c in record.call_args_list))
            self.assertEqual(len(read(io.StringIO(output))[0]), 32)
            self.assertLess(output.index(windows[1]), output.index(windows[0]))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            replay.capture(("a", "b"), (None, None), 2, 33, windows * 2)


if __name__ == "__main__":
    unittest.main()
