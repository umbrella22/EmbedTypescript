import unittest

from frame_trace import CYCLE, ORDER, read_trace, summary, transitions, transfer_gaps


def capture():
    yield 'PFD_TRACE record'
    yield 'PFD_TRACE replay'
    yield 'PFD_TRACE live'
    for i in range(CYCLE * len(ORDER)):
        arm = ORDER[i // CYCLE]
        hold = 0 if arm == 'A' else 4000
        yield (f'PFD_STEP {i} {arm} {34000 if i % 2 else 38000} {22000 + hold} '
               f'11000 700 {hold} 430 1500 40 80 77 5000 8 {i % CYCLE}')
    yield 'PFD_TRACE done'


class FrameTrace(unittest.TestCase):
    def test_separates_hold_active_and_tail(self):
        rows = read_trace(capture())
        a, b = summary(rows[:CYCLE]), summary(rows[CYCLE:2*CYCLE])
        self.assertEqual(a['frames'], CYCLE)
        self.assertAlmostEqual(a['fps'], 1e6 / 36000)
        self.assertEqual(a['over_35ms'], CYCLE // 2)
        self.assertEqual(b['p95_gap_ms'], 38)
        self.assertEqual(a['active_ms'], b['active_ms'])
        self.assertEqual(b['work_ms'] - a['work_ms'], 4)
        self.assertEqual(b['blocked_ms'], .12)
        self.assertEqual(b['render_ms'], 8.173)

    def test_transitions_keep_block_boundaries_and_account_for_work(self):
        r = read_trace(capture())[0]._replace(gap=33000)
        late = r._replace(gap=39000, work=r.work + 6000, wait=r.wait + 2000)
        stats = transitions([[r, late], [late, r]])
        self.assertEqual(stats['pairs'], 2)
        self.assertEqual(stats['slow'], 1)
        self.assertEqual(stats['slow_start_interval_ms'], 33)
        self.assertEqual(stats['slow_delta_work_ms'], 6)
        self.assertEqual(stats['slow_delta_render_ms'], 4)
        self.assertEqual(stats['slow_delta_blocked_ms'], 2)

    def test_transfer_cadence_excludes_empty_steps_but_keeps_their_time(self):
        r = read_trace(capture())[0]._replace(gap=33000)
        empty = r._replace(windows=0, pixels=0, gap=20000)
        self.assertEqual(transfer_gaps([[empty, r, empty, r], [r, r, empty]]),
                         [33000, 53000])
        self.assertEqual(transfer_gaps([[empty, empty], [r]]), [])

    def test_rejects_partial_or_unmatched_traces(self):
        lines = list(capture())
        for bad in (lines[:-1], lines[:4] + lines[5:], lines + lines,
                    lines[:6] + ['PFD_START'] + lines[6:],
                    lines[:5] + ['PFD_FAIL'] + lines[5:]):
            with self.assertRaises(ValueError):
                read_trace(bad)
        for index, old, new in [(3, ' A ', ' B '), (3, ' 11000 ', ' 32000 '),
                                (4, ' 0 430 ', ' 1 430 '), (4, ' 8 ', ' 0 '),
                                (3 + CYCLE, ' 5000 ', ' 5001 '),
                                (3 + CYCLE, ' 8 0', ' 8 1')]:
            bad = lines.copy()
            bad[index] = bad[index].replace(old, new)
            with self.assertRaises(ValueError):
                read_trace(bad)
