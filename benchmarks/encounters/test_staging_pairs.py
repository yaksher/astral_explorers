import csv
import io
import unittest
from unittest.mock import patch

import staging_pairs as staging


def archive_rows():
    rows = [list(staging.HEADER)]
    for pair, first in enumerate(('before', 'after'), 1):
        for side in (first, 'after' if first == 'before' else 'before'):
            for steps in (1, 2, 4):
                for frame in range(110, 361):
                    # The first staging frame is deliberately expensive.
                    cost = 90000 if frame == 110 else 1000 * steps
                    pushes = (frame - 109) * steps
                    rows.append(list(map(str, (pair, first, side, steps, frame,
                                               cost, cost, 0, pushes, 100 * (frame - 109), 3, 0, 0))))
    return rows


def stream(rows):
    out = io.StringIO()
    csv.writer(out, lineterminator='\n').writerows(rows)
    out.seek(0)
    return out


class StagingPairsTest(unittest.TestCase):
    def test_only_a_successful_staging_probe_can_be_captured(self):
        rows = [r[3:] for r in archive_rows()[:1 + len(staging.KEYS)]]
        body = stream(rows).read()
        passed = f'test {staging.TEST} ... ok\ntest result: ok. 1 passed; 0 failed;\n'
        captured, run = staging.parse_log(body + passed)
        self.assertEqual(captured, rows[1:])
        self.assertEqual(run[4][-1].pushes, 1004)
        for bad in (body, body + body + passed, body + passed.replace('ok', 'FAILED')):
            with self.assertRaises(ValueError):
                staging.parse_log(bad)

    def test_transfer_and_momentum_limits(self):
        rows = [r[3:] for r in archive_rows()[1:1 + len(staging.KEYS)]]
        for index, value in ((5, '0'), (6, '50000'), (8, '1e-7'), (9, '1e-6'), (2, 'nan')):
            with self.subTest(index=index):
                bad = [row.copy() for row in rows]
                bad[-1][index] = value
                with self.assertRaises(ValueError):
                    staging.validate(bad)

    def test_archive_order_and_rejection(self):
        rows = archive_rows()
        runs = staging.load(stream(rows))
        self.assertEqual(len(runs['before']), 2)
        self.assertEqual(len(runs['after']), 2)
        self.assertEqual(len(runs['before'][0][1]), 251)
        for bad in (rows[:-1], rows[:1] + [rows[2], rows[1]] + rows[3:],
                    rows[:1] + [rows[1][:2] + ['after'] + rows[1][3:]] + rows[2:]):
            with self.subTest(first=bad[1][:5]), self.assertRaises(ValueError):
                staging.load(stream(bad))

    def test_missing_transfer_and_duplicate_clock_rejected(self):
        rows = archive_rows()
        missing_impulse = [row.copy() for row in rows]
        missing_impulse[2][9] = ''
        for bad in (rows[:1] + rows[252:],
                    rows[:252] + [row[:3] + ['1'] + row[4:] for row in rows[252:503]] + rows[503:],
                    missing_impulse):
            with self.assertRaises(ValueError):
                staging.load(stream(bad))

    def test_changed_transfer_in_later_pair_rejected(self):
        rows = archive_rows()
        row = next(row for row in rows[1:] if row[:4] == ['2', 'after', 'before', '1'])
        row[9] = '123'
        with self.assertRaisesRegex(ValueError, 'transfer fields changed'):
            staging.load(stream(rows))

    def test_decreasing_cumulative_transfer_rejected(self):
        rows = archive_rows()
        for row in rows[1:]:
            if row[3:5] == ['1', '200']:
                row[8] = '1'
        with self.assertRaises(ValueError):
            staging.load(stream(rows))

    def test_warm_timing_excludes_first_staging_frame(self):
        runs = staging.load(stream(archive_rows()))
        output = io.StringIO()
        # Bootstrap statistics are covered by fleet_compare tests.
        with patch.object(staging, 'comparison', return_value=('1000', '1000', '0', '0', '0')):
            staging.report(runs, output)
        rows = list(csv.DictReader(io.StringIO(output.getvalue())))
        self.assertEqual(len(rows), 12)
        for row in rows:
            steps = int(row['steps'])
            self.assertEqual(int(row['warm_frames']), 500)
            for side in ('before', 'after'):
                self.assertEqual(float(row[f'{side}_max_warm_us']), 1000 * steps)
                self.assertEqual(float(row[f'{side}_max_all_us']), 90000)
                self.assertEqual(int(row[f'{side}_over_1_60s']), 0)

    def test_transfer_report_keeps_quiet_pushes(self):
        runs = staging.load(stream(archive_rows()))
        output = io.StringIO()
        staging.report_transfers(runs, output)
        rows = list(csv.DictReader(io.StringIO(output.getvalue())))
        self.assertEqual(len(rows), 12)
        for row in rows:
            self.assertEqual(int(row['hits']), 0)
            self.assertEqual(int(row['pushes']), (int(row['frame']) - 109) * int(row['steps']))
            self.assertGreater(float(row['impulse_ns']), 0)


if __name__ == '__main__':
    unittest.main()
