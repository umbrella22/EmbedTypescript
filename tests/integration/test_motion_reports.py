"""Local Motion Lab receipt validation, no serial device or sample files needed."""
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).parent / 'benchmarks/motion-lab/analyze.py'
analyze = runpy.run_path(str(SCRIPT))['analyze']

LOG = '''native app start id=probe-other
native app start id=probe
app first-frame id=probe engine=native us=42
ts[probe]> motion.frames ms=10012 n=250 miss=1 p50=40 p95=42 p99=44 max=52
ts[probe]> motion.imu n=502 drop=0 gaps=0 pending=2 a=502 g=502 m=502
ts[probe]> motion.heap live=47 peak=61 stage=0
ts[probe]> motion.frames ms=20013 n=500 miss=1 p50=40 p95=42 p99=43 max=52
ts[probe]> motion.imu n=1005 drop=0 gaps=0 pending=2 a=1005 g=1005 m=1005
ts[probe]> motion.heap live=47 peak=62 stage=0
native stats id=probe live=0 peak=62 allocs=200 max_poll_us=4200
native app stop id=probe ok=true'''


class MotionReports(unittest.TestCase):
    def test_exact_id_and_window_deltas(self):
        report, _ = analyze(LOG, 20, app_id='probe', include_segments=True)
        self.assertEqual(report['segments'][1], dict(end_ms=20013, duration_ms=10001,
                         frames=250, miss=0, imu_samples=503, heap_live=47,
                         invalid=dict(a=0, g=0, m=0), cumulative_pending=2,
                         cumulative_p95=42, cumulative_p99=43))
        self.assertNotIn('segments', analyze(LOG, 20, app_id='probe')[0])

    def test_mixed_or_reset_counters_are_not_a_clean_run(self):
        with self.assertRaisesRegex(ValueError, 'one start'):
            analyze(LOG, 20)
        with self.assertRaisesRegex(ValueError, 'miss counter reset'):
            analyze(LOG.replace('n=500 miss=1', 'n=500 miss=0'), 20, app_id='probe')

    def test_invalid_magnetic_snapshot_is_a_failure_even_without_queue_loss(self):
        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / 'probe.log'
            log.write_text(LOG.replace('m=1005', 'm=1004'))
            proc = subprocess.run([sys.executable, SCRIPT, log, '--app-id', 'probe', '--seconds',
                                   '20', '--segments'], capture_output=True, text=True)
            self.assertNotEqual(proc.returncode, 0)
            result = json.loads(proc.stdout)
            self.assertEqual(result['status'], 'failed')
            self.assertEqual(result['segments'][1]['invalid'], dict(a=0, g=0, m=1))
            self.assertEqual(result['imu']['drop'], 0)
