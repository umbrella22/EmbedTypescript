"""Transfer and instrumentation controls for the seven board passes."""
import sys
import tempfile
import unittest
from pathlib import Path
from zlib import crc32

import analyze


class AnalysisTests(unittest.TestCase):
    def test_wire_order_and_nonzero_origins(self):
        with tempfile.TemporaryDirectory(dir='.') as base:
            root = Path(base)
            frame = bytearray(240 * 320 * 2)
            for row, value in [(53, 0x1234), (54, 0x5678), (319, 0xabcd)]:
                x = 161 if row != 319 else 239
                start = (240 * row + x) * 2
                frame[start:start + 2] = value.to_bytes(2, sys.byteorder)
            ref = root / 'reference'
            ref.write_bytes(frame)
            # Share the same pixels across all 288 scenario steps.
            for k in range(6):
                for i in range(48):
                    (root / f'ref-{k}-{i}').hardlink_to(ref)
            log = root / 'wire'
            log.write_text(''.join(
                f'WIRE {m} {k} {i} 0 0 239,319,1,1 161,53,1,2\n'
                for m in range(analyze.MODES) for k in range(6) for i in range(48)
            ))
            frames = analyze.expected(log, root)
            self.assertEqual(frames[0, 0, 0], (3, 2, crc32(bytes.fromhex('abcd12345678'))))

    def test_sparse_panel_counts_match_host(self):
        rows = {}
        lines = []
        for m in range(3, analyze.MODES):
            for k in range(6):
                counts = [47, 5, 27, 28, 47, 0]
                for j, calls in enumerate(counts, 9):
                    rows['P', m, k, j] = (m, k, j, 0, calls)
                rows['P', m, k, 15] = (m, k, 15, 5414, 47)
                lines.append(f'SUBMIT {m} {k} {counts+[5414]}')
        with tempfile.TemporaryDirectory(dir='.') as base:
            log = Path(base) / 'host'
            log.write_text('\n'.join(lines))
            analyze.check_submissions(log, rows)
            rows['P', 6, 0, 14] = (6, 0, 14, 0, 1)
            with self.assertRaises(AssertionError):
                analyze.check_submissions(log, rows)

    def test_corrupt_duplicate_and_conflicting_valid_copy(self):
        def encoded(payload):
            return b'@%s*%08x\n' % (payload, crc32(payload))

        with tempfile.TemporaryDirectory(dir='.') as base:
            path = Path(base) / 'serial'
            data = encoded(b'D 6 2 123 5 0 9') * 2 + b'@D 6 2 0 0 0*00000000\n'
            path.write_bytes(data)
            self.assertEqual(analyze.read_uart(path), {('D', 6, 2): (6, 2, 123, 5, 0, 9)})
            path.write_bytes(data + encoded(b'D 6 2 124 5 0 9'))
            with self.assertRaisesRegex(ValueError, 'Conflicting valid records'):
                analyze.read_uart(path)

    def test_light_timing_and_missing_work(self):
        records = {}
        reference = {}
        for i in range(48):
            work = 100 if i != 47 else 40000
            period = 33000 if i != 47 else work
            pixels, flush = (64, 1) if i in (0, 47) else (0, 0)
            records['L', 13, 4, i] = (13, 4, i, work, period, pixels, flush)
            reference[6, 4, i] = (pixels, flush, 123)
        rows = analyze.light_batch(records, reference, 1, 6, 4)
        s = analyze.light_summary(rows)
        self.assertEqual((s['changed'], s['missed'], s['late']), (1, 1, 1))
        self.assertEqual(s['changed_us'], 40000)
        self.assertAlmostEqual(s['loop_hz'], 46e6 / (46 * 33000 + 39900))
        for bad in [(13, 4, 47, 40001, 40000, 64, 1), (13, 4, 47, 100, 100, 0, 0)]:
            records['L', 13, 4, 47] = bad
            with self.assertRaises(AssertionError):
                analyze.light_batch(records, reference, 1, 6, 4)
        del records['L', 13, 4, 47]
        with self.assertRaises(KeyError):
            analyze.light_batch(records, reference, 1, 6, 4)
