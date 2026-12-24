"""Validate a C3 six-screen loop or the offscreen pixel oracle."""
from pathlib import Path
from zlib import crc32
from typing import NamedTuple
import argparse

NAMES = ('flight', 'home', 'ess', 'monitor', 'printer', 'eva')
STEPS = 120


class Sample(NamedTuple):
    page: int
    frames: int
    elapsed: int
    p95: int
    p99: int
    peak: int
    over: int
    build: int
    commands: int
    pixels: int
    windows: int
    free: int
    stack: int
    allocations: int


def parse(line, *, manual=False):
    payload, _, checksum = line.strip().partition('*')
    if not payload.startswith('@G ') or checksum != '%08x' % crc32(payload[1:].encode()):
        raise ValueError('invalid gallery checksum')
    fields = payload[3:].split()
    if len(fields) != len(Sample._fields):
        raise ValueError('invalid gallery field count')
    r = Sample(*map(int, fields))
    if (min(r) < 0 or r.page >= len(NAMES) or r.frames != STEPS or not r.elapsed
            or not 0 < r.p95 <= r.p99 <= r.peak or r.over > STEPS
            or r.commands < STEPS or not r.free or not r.stack
            or r.pixels > STEPS * 76800 or bool(r.pixels) != bool(r.windows)
            or (not manual and r.pixels < 76800)):
        raise ValueError('invalid gallery counters')
    return r


def capture(lines, *, manual=False):
    result = []
    for line in lines:
        if any(s in line for s in ('PFD_FAIL', 'Guru Meditation', 'panic', 'abort()',
                                   'CORRUPT HEAP', 'assert failed', 'Task watchdog', 'Brownout')):
            raise ValueError('device failure')
        if result and ('PFD_START' in line or 'ESP-ROM:' in line):
            raise ValueError('device reset')
        if '@G ' not in line:
            continue
        row = parse(line, manual=manual)
        if not manual and row.page != len(result) % len(NAMES):
            raise ValueError('capture an uninterrupted automatic cycle starting on page 0')
        result.append(row)
    if not result or (not manual and len(result) % len(NAMES)):
        raise ValueError('missing pages')
    return result


def host(lines):
    counts = []
    frames = []
    windows = []
    checks = []
    for line in lines:
        fields = line.split()
        if not fields:
            continue
        if fields[0] == 'GALLERY':
            page, step, commands, pixels, transfers = map(int, fields[1:])
            if (not commands or not 0 <= pixels <= 76800 or (step == 0 and pixels != 76800)
                    or bool(pixels) != bool(transfers)):
                raise ValueError('invalid page submission')
            frames.append((page, step))
            counts.append((pixels, transfers))
        if fields[0] == 'WIRE':
            width, height = (320,240) if int(fields[2]) in (1,5) else (240,320)
            pixels = 0
            for window in fields[6:]:
                x, y, w, h = map(int, window.split(','))
                if not (0 <= x < x+w <= width and 0 <= y < y+h <= height and w*h <= 3840):
                    raise ValueError('out-of-range transfer')
                pixels += w*h
            windows.append((int(fields[2]), int(fields[3]), pixels, len(fields)-6))
        if fields[0] == 'DM':
            if fields[3:] != ['0'] * 6:
                raise ValueError('full redraw mismatch')
            checks.append(tuple(map(int, fields[1:3])))
    expected = [(k, i) for k in range(len(NAMES)) for i in range(STEPS)]
    if frames != expected or checks != expected or windows != [a+b for a,b in zip(frames, counts)]:
        raise ValueError('missing or inconsistent host evidence')
    return counts


def compare_scripted(samples, lines):
    """Check device submission totals against an independently verified host loop."""
    totals = [[0, 0, 0] for _ in NAMES]

    def records():
        for line in lines:
            fields = line.split()
            if fields and fields[0] == 'GALLERY':
                page, _, commands, pixels, windows = map(int, fields[1:])
                if not 0 <= page < len(NAMES):
                    raise ValueError('invalid gallery page')
                totals[page][0] += commands
                totals[page][1] += pixels
                totals[page][2] += windows
            yield line

    host(records())
    for r in samples:
        # Flight reads real sensors. Only the other five pages use identical inputs.
        if r.page and totals[r.page] != [r.commands, r.pixels, r.windows]:
            raise ValueError(f'{NAMES[r.page]} differs from host submission totals')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('log', type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--host', action='store_true')
    mode.add_argument('--manual', action='store_true',
                      help='allow pinned pages in arbitrary order, including idle blocks')
    mode.add_argument('--compare-host', type=Path, metavar='HOST_LOG',
                      help='check all scripted page totals against a host run')
    args = parser.parse_args()
    with args.log.open(errors='replace') as f:
        if args.host:
            print(len(host(f)), 'verified frames')
            return
        samples = capture(f, manual=args.manual)
    if args.compare_host:
        with args.compare_host.open(errors='replace') as f:
            compare_scripted(samples, f)
        print('scripted page totals match')
    print('page fps work_p95_ms work_p99_ms peak_ms over/120 build_ms cmds pixels windows free_B stack_B allocs')
    for r in samples:
        print(NAMES[r.page], f'{(r.frames-1)*1e6/r.elapsed:.2f}', f'{r.p95/1000:.2f}',
              f'{r.p99/1000:.2f}', f'{r.peak/1000:.2f}', r.over, f'{r.build/STEPS/1000:.2f}',
              f'{r.commands/STEPS:.1f}', round(r.pixels/STEPS), f'{r.windows/STEPS:.1f}',
              r.free, r.stack, r.allocations)


if __name__ == '__main__':
    main()
