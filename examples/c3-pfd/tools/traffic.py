"""Estimate transfer headroom from full reference frames, offline only."""

import argparse
from pathlib import Path
from statistics import mean


def partition(points, penalty):
    """Find the cheapest set of parallel slices of one window, in pixel units."""
    lines = {}
    for along, across in points:
        low, high = lines.get(along, (across, across))
        lines[along] = min(low, across), max(high, across)

    # Each entry is (cost, pixels, windows) for a prefix of nonempty lines.
    # A final rectangle may span gaps. A longer suffix never costs less
    # for the rectangle itself, even if it reduces the number of windows.
    ordered = sorted(lines.items())
    best = [(0, 0, 0)]
    for j, (end, (low, high)) in enumerate(ordered):
        candidate = (float('inf'), 0, 0)
        for i in range(j, -1, -1):
            start, (a, b) = ordered[i]
            low, high = min(low, a), max(high, b)
            pixels = (end - start + 1) * (high - low + 1)
            if pixels + penalty > candidate[0]:
                break
            cost, total, count = best[i]
            candidate = min(candidate, (cost + pixels + penalty, total + pixels, count + 1))
        best.append(candidate)
    return best[-1]


def measure(previous, frame, windows, penalty):
    changed = {(j % 240, j // 240) for j, (a, b) in enumerate(zip(previous, frame)) if a != b}
    count = len(changed)
    sent = cropped = split = used = 0
    for x, y, w, h in windows:
        assert 0 <= x < x+w <= 240 and 0 <= y < y+h <= 320
        sent += w*h
        part = {(u, v) for u, v in changed if x <= u < x+w and y <= v < y+h}
        if not part:
            continue
        changed -= part
        xs, ys = zip(*part)
        cropped += (max(xs)-min(xs)+1) * (max(ys)-min(ys)+1)
        _, pixels, n = min(partition(part, penalty), partition(zip(ys, xs), penalty))
        split += pixels
        used += n
    assert not changed and count <= split <= cropped <= sent
    assert split + used*penalty <= sent + len(windows)*penalty
    return count, sent, len(windows), cropped, split, used


def report(log, images, penalty):
    # Use mode 5 and the exact, ordered wire windows verified by analyze.py.
    rows = [line.split() for line in log.read_text().splitlines() if line.startswith('WIRE 5 ')]
    assert len(rows) == 6*48
    print('scene steps changed sent windows cropped split split_windows')
    for k in range(6):
        batch = []
        for i in range(48):
            _, _, scene, step, _, _, *rects = rows[k*48+i]
            assert (int(scene), int(step)) == (k, i)
            frame = memoryview((images / f'ref-{k}-{i}').read_bytes()).cast('H')
            assert len(frame) == 240*320
            if i:
                windows = [tuple(map(int, r.split(','))) for r in rects]
                result = measure(previous, frame, windows, penalty)
                if windows:
                    batch.append(result)
            previous = frame
        print(k, len(batch), *(round(mean(v), 2) for v in zip(*batch)))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('host', type=Path)
    parser.add_argument('--images', type=Path, default=Path('out'))
    parser.add_argument('--penalty', type=int, default=350, help='cost per window in pixel units')
    args = parser.parse_args()
    if args.penalty < 0 or not __debug__:
        parser.error('Use a non-negative window cost and enable assertions')
    report(args.host, args.images, args.penalty)
