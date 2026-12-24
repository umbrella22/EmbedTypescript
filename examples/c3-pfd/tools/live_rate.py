"""Summarize one complete C3 live ABBA capture, including all paced intervals."""
import argparse
from pathlib import Path
from typing import NamedTuple

BATCH = 120
BLOCK = 4


class Batch(NamedTuple):
    elapsed: int
    work: int
    prep: int
    p95: int
    peak: int
    misses: int
    slow: int
    worst_gap: int
    pixels: int
    free: int
    stack: int


def read_batches(lines):
    rows = []
    for line in lines:
        if any(marker in line for marker in ('PFD_FAIL', 'Guru Meditation', 'panic', 'CORRUPT HEAP',
                                              'assert failed', 'abort()', 'Task watchdog')):
            raise ValueError('device failure during capture')
        if rows and ('PFD_START' in line or 'ESP-ROM:' in line):
            raise ValueError('reset during capture')
        if 'PFD_RATE' not in line:
            continue
        parts = line.split()
        if len(parts) != 14 or parts[0] != 'PFD_RATE':
            raise ValueError('malformed PFD_RATE row')
        index = len(rows)
        expected = 'A' if index // BLOCK in (0, 3) else 'B'
        if int(parts[1]) != index or parts[2] != expected:
            raise ValueError(f'expected batch {index} in arm {expected}')
        row = Batch(*map(int, parts[3:]))
        if (min(row) < 0 or row.elapsed == 0 or row.work < row.prep
                or row.work > row.elapsed or row.peak < row.p95
                or row.peak > row.worst_gap or row.elapsed > BATCH * row.worst_gap
                or max(row.slow, row.misses) > BATCH):
            raise ValueError(f'inconsistent counters in batch {index}')
        rows.append(row)
    if len(rows) < 4 * BLOCK:
        raise ValueError('need all 16 ABBA batches from startup')
    return rows


def summary(rows):
    n = len(rows) * BATCH
    return {
        'frames': n,
        'fps': n * 1_000_000 / sum(r.elapsed for r in rows),
        'work_ms': sum(r.work for r in rows) / n / 1000,
        'prep_ms': sum(r.prep for r in rows) / n / 1000,
        'work_over_33333us': sum(r.misses for r in rows),
        'gaps_over_35ms': sum(r.slow for r in rows),
        'worst_gap_ms': max(r.worst_gap for r in rows) / 1000,
        'pixels_per_frame': sum(r.pixels for r in rows) / n,
        'min_free': min(r.free for r in rows),
        'stack_watermark': min(r.stack for r in rows),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('capture', type=Path)
    args = parser.parse_args()
    rows = read_batches(args.capture.read_text(errors='replace').splitlines())
    groups = {'A': rows[:BLOCK] + rows[3 * BLOCK:4 * BLOCK],
              'B': rows[BLOCK:3 * BLOCK], 'steady': rows[4 * BLOCK:]}
    for arm, batches in groups.items():
        if batches:
            print(arm, ' '.join(f'{key}={round(value, 3)}' for key, value in summary(batches).items()))


if __name__ == '__main__':
    main()
