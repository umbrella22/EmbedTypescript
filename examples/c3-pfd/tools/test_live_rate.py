import unittest
from live_rate import read_batches, summary


def capture():
    return [f'PFD_RATE {i} {arm} {4000000 + i * 1000} 3100000 500000 32000 37000 5 9 43000 2400000 56280 18840'
            for i, arm in enumerate('AAAABBBBBBBBAAAABB')]


class LiveRate(unittest.TestCase):
    def test_duration_weighted_and_separate_tail(self):
        rows = read_batches(['PFD_START', 'PFD_DONE TSX_LIVE', *capture()])
        data = summary(rows[4:12])
        self.assertEqual(data['frames'], 960)
        self.assertAlmostEqual(data['fps'], 960e6 / 32060000)
        self.assertEqual(data['gaps_over_35ms'], 72)
        self.assertEqual(data['work_over_33333us'], 40)
        self.assertEqual(summary(rows[16:])['frames'], 240)

    def test_reject_missing_duplicate_corrupt_and_reset(self):
        rows = capture()
        for invalid in (rows[:15], rows[:2] + rows[3:], rows + rows,
                        rows + ['PFD_RATE 18 B 32000'], rows + ['ESP-ROM:esp32c3'],
                        rows + ['PFD_FAIL line=0'], [rows[0].replace(' A ', ' B ')] + rows[1:],
                        [rows[0].replace(' 5 9 ', ' 121 9 ')] + rows[1:]):
            with self.assertRaises(ValueError):
                read_batches(invalid)
