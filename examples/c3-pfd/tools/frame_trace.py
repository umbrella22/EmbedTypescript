"""Validate a matched C3 completion trace and summarize each clock separately."""
import argparse
from math import ceil
from pathlib import Path
from statistics import mean
from typing import NamedTuple

CYCLE = 480
ORDER = 'ABBA'


class Step(NamedTuple):
    gap: int
    work: int
    prep: int
    plan: int
    hold: int
    pack: int
    submit: int
    wait: int
    tail: int
    check: int
    pixels: int
    windows: int
    signature: int

    @property
    def render(self):
        # Includes strip traversal, bookkeeping, estimation and unmetered CPU.
        return self.work - sum(self[2:10])

    @property
    def blocked(self):
        return self.wait + self.tail


def read_trace(lines):
    states = ['record', 'replay', 'live', 'done']
    phase = 0
    rows = []
    for line in lines:
        if any(marker in line for marker in ('PFD_FAIL', 'panic', 'abort()', 'Guru Meditation',
                                              'CORRUPT HEAP', 'Task watchdog', 'Brownout')):
            raise ValueError('device reported a failure')
        if phase and ('PFD_START' in line or 'ESP-ROM:' in line):
            raise ValueError('restart during trace')
        if 'PFD_TRACE' in line:
            if phase >= len(states) or line.strip() != 'PFD_TRACE ' + states[phase]:
                raise ValueError('unexpected trace state')
            phase += 1
            continue
        if 'PFD_STEP' not in line:
            continue
        fields = line.split()
        i = len(rows)
        if (phase != 3 or len(fields) != 16 or fields[0] != 'PFD_STEP'
                or i >= CYCLE * len(ORDER) or int(fields[1]) != i
                or fields[2] != ORDER[i // CYCLE]):
            raise ValueError(f'expected step {i} in ABBA order')
        row = Step(*map(int, fields[3:]))
        if (min(row) < 0 or max(row) > 0xffffffff or row.render < 0
                or not 0 < row.prep <= row.work <= row.gap
                or not row.windows <= row.pixels <= row.windows * 3840
                or (fields[2] == 'A' and row.hold)
                or (not row.windows and any(row[5:10]))):
            raise ValueError(f'inconsistent counters at step {i}')
        if i >= CYCLE and row[10:] != rows[i % CYCLE][10:]:
            raise ValueError(f'window or RGB565 mismatch at step {i}')
        rows.append(row)
    if phase != len(states) or len(rows) != CYCLE * len(ORDER):
        raise ValueError('incomplete trace')
    return rows


def summary(rows):
    gaps = sorted(row.gap for row in rows)
    n = len(rows)
    return {
        'frames': n,
        'fps': 1e6 / mean(gaps),
        'mean_abs_error_ms': mean(abs(g - 1e6 / 30) for g in gaps) / 1000,
        'p95_gap_ms': gaps[ceil(n * .95) - 1] / 1000,
        'p99_gap_ms': gaps[ceil(n * .99) - 1] / 1000,
        'max_gap_ms': gaps[-1] / 1000,
        'over_35ms': sum(g > 35000 for g in gaps),
        'over_50ms': sum(g > 50000 for g in gaps),
        'active_over_33333us': sum(r.work - r.hold > 33333 for r in rows),
        'active_ms': mean(r.work - r.hold for r in rows) / 1000,
        'pixels': mean(r.pixels for r in rows),
        'windows': mean(r.windows for r in rows),
        **{key + '_ms': mean(getattr(r, key) for r in rows) / 1000
           for key in (*Step._fields[1:10], 'render', 'blocked')},
    }


def transfer_gaps(blocks):
    # A poll with no damage still consumes time. Measure from the first
    # nonempty completion in each block, never across an arm boundary.
    gaps = []
    for block in blocks:
        elapsed = 0
        anchored = False
        for row in block:
            elapsed += row.gap
            if row.windows:
                if anchored:
                    gaps.append(elapsed)
                anchored = True
                elapsed = 0
    return sorted(gaps)


def transfer_summary(blocks):
    gaps = transfer_gaps(blocks)
    result = {'empty_steps': sum(not r.windows for block in blocks for r in block),
              'transfer_intervals': len(gaps)}
    if gaps:
        result.update(transfer_over_35ms=sum(g > 35000 for g in gaps),
                      transfer_over_50ms=sum(g > 50000 for g in gaps),
                      transfer_p95_ms=gaps[ceil(.95 * len(gaps)) - 1] / 1000,
                      transfer_p99_ms=gaps[ceil(.99 * len(gaps)) - 1] / 1000,
                      transfer_max_ms=gaps[-1] / 1000)
    return result


def transitions(blocks):
    # Gap = start interval + current work - previous work. Do not
    # synthesize a predecessor across two measurement blocks.
    pairs = [(a, b) for block in blocks for a, b in zip(block, block[1:])]
    starts = [b.gap - b.work + a.work for a, b in pairs]
    slow = [(a, b) for a, b in pairs if b.gap > 35000]
    result = {
        'pairs': len(pairs),
        'mean_start_error_ms': mean(abs(x - 1e6 / 30) for x in starts) / 1000,
        'starts_over_35ms': sum(x > 35000 for x in starts),
        'slow': len(slow),
    }
    if slow:
        result['slow_start_interval_ms'] = mean(b.gap - b.work + a.work for a, b in slow) / 1000
        for key in ('work', 'prep', 'plan', 'render', 'hold', 'pack', 'submit', 'blocked', 'check'):
            result['slow_delta_' + key + '_ms'] = mean(
                getattr(b, key) - getattr(a, key) for a, b in slow) / 1000
    return result


def report(arm, name, values):
    print(arm, name, ' '.join(f'{k}={round(v, 3)}' for k, v in values.items()))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('capture', type=Path)
    args = parser.parse_args()
    rows = read_trace(args.capture.read_text(errors='replace').splitlines())
    for arm in 'AB':
        blocks = [rows[i*CYCLE:(i+1)*CYCLE] for i, mode in enumerate(ORDER) if mode == arm]
        group = [row for block in blocks for row in block]
        report(arm, 'all', summary(group))
        report(arm, 'transitions', transitions(blocks))
        report(arm, 'nonempty', transfer_summary(blocks))
        for name, sample in [('gap>35ms', [r for r in group if r.gap > 35000]),
                             ('gap<=35ms', [r for r in group if r.gap <= 35000])]:
            if sample:
                stats = summary(sample)
                # Noncontiguous subsets have no meaningful frame rate.
                del stats['fps']
                report(arm, name, stats)


if __name__ == '__main__':
    main()
