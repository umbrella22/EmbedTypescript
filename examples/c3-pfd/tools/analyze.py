"""Compare CRC-protected C3 rows to host WIRE areas and full RGB565 frames."""
import argparse
import ast
import array
import csv
import sys
from pathlib import Path
from statistics import mean, median
from zlib import crc32

MODES = 7


def read_uart(path):
    records = {}
    duplicates = rejected = 0
    for raw in path.read_bytes().splitlines():
        if b'@' not in raw:
            continue
        text, _, checksum = raw.partition(b'@')[2].partition(b'*')
        if checksum != b'%08x' % crc32(text):
            rejected += 1
            continue
        tag, *words = text.decode('ascii').split()
        row = tuple(map(int, words))
        key = (tag, *row[:2 if tag in ('B', 'D', 'S') else 3])
        if key in records:
            if row != records[key]:
                raise ValueError(f'Conflicting valid records {key}')
            duplicates += 1
        records[key] = row
    print(f'{len(records)} distinct records, {duplicates} duplicate copies, {rejected} rejected copies')
    return records


def expected(log, images):
    frames = {}
    # Compute each wire-order reference only once across all modes.
    images_by_step = {}
    for line in log.read_text().splitlines():
        if not line.startswith('WIRE '):
            continue
        _, m, k, i, _, _, *rects = line.split()
        if (k, i) not in images_by_step:
            buf = array.array('H')
            buf.frombytes((images / f'ref-{k}-{i}').read_bytes())
            assert len(buf) == 240 * 320
            if sys.byteorder == 'little':
                buf.byteswap()
            images_by_step[k, i] = buf.tobytes()
        wire = images_by_step[k, i]
        count = crc = 0
        for rect in rects:
            x, y, w, h = map(int, rect.split(','))
            assert 0 <= x < x+w <= 240 and 0 <= y < y+h <= 320
            for j in range(y, y+h):
                start = 2*(240*j+x)
                crc = crc32(wire[start:start+2*w], crc)
            count += w*h
        key = (int(m), int(k), int(i))
        assert key not in frames
        frames[key] = count, len(rects), crc
    assert len(frames) == MODES*6*48
    return frames


def check_submissions(log, records):
    seen = set()
    for line in log.read_text().splitlines():
        if not line.startswith('SUBMIT '):
            continue
        _, mode, scene, payload = line.split(maxsplit=3)
        m, k = int(mode), int(scene)
        assert (m, k) not in seen
        seen.add((m, k))
        counts = [records['P', m, k, j][4] for j in range(9, 15)]
        commands = records['P', m, k, 15][3]
        assert counts + [commands] == ast.literal_eval(payload), (m, k)
    assert seen == {(m, k) for m in range(3, MODES) for k in range(6)}


def light_batch(records, reference, run, m, k):
    rows = []
    batch = run * MODES + m
    for i in range(48):
        r, scene, step, work, period, pixels, flush = records['L', batch, k, i]
        assert (r, scene, step) == (batch, k, i)
        assert (pixels, flush) == reference[m, k, i][:2]
        assert 0 < work <= period
        rows.append(dict(run=run, mode=m, scene=k, step=i, total=work,
                         period=period, pixels=pixels, flush=flush))
    return rows


def light_summary(rows):
    # The last record does not carry a start-to-start interval.
    steps = rows[1:]
    assert len(steps) == 47
    dt = [a['period'] - a['total'] + b['total'] for a, b in zip(steps, steps[1:])]
    assert min(dt) > 0
    work = [s['total'] for s in steps]
    sent = [s['total'] for s in steps if s['pixels']]
    return dict(run=rows[0]['run'], mode=rows[0]['mode'], scene=rows[0]['scene'],
                changed=len(sent), mean_us=mean(work), p95_us=sorted(work)[44],
                changed_us=mean(sent) if sent else None, loop_hz=1e6/mean(dt),
                missed=sum(t > 33333 for t in work), late=sum(t > 33333 for t in dt))


def summarize(records, reference, dest):
    phases = ['rect', 'line', 'text', 'triangle', 'sw_fill', 'sw_line', 'sw_text', 'sw_triangle']
    samples = []
    batches = []
    _, _, strips, elapsed = records['S', 0, 0]
    assert strips == 20 and elapsed > 0
    print(f'Bus-only bottom strip replay: {elapsed} us for {strips} strips')
    for m in range(MODES):
        for k in range(6):
            batch = records['B', m, k]
            _, _, free, low, largest, stack, live, peak, blocks, allocs, tx = batch
            assert 0 < low <= free and 0 < largest <= free and stack > 0 and 0 <= live <= peak
            _, _, direct, cached, fallback, captions, lines, hits, misses = records['D', m, k]
            assert fallback == 0 and direct > 0 and cached > 0
            assert 0 < captions <= direct
            assert 0 <= hits and 0 <= misses and hits + misses <= lines <= direct
            assert lines > 0
            if m != 3:
                assert misses > 0  # Cold start. Hits depend on the scene.
            else:
                assert hits == misses == 0
            group = []
            for i in range(48):
                row = records['F', m, k, i]
                _, _, _, build, render, io, pixels, flush, period, crc, check, bus, plan = row
                assert (pixels, flush, crc) == reference[m, k, i], (m,k,i,row,reference[m,k,i])
                assert min(build, plan, bus, check) >= 0 and plan <= render and bus + check <= io
                total = build + render + io
                assert total <= period
                group.append(dict(mode=m, scene=k, step=i, total=total, build=build,
                                  plan=plan, draw=render-plan, bus=bus, crc_time=check,
                                  other_io=io-check-bus, period=period, pixels=pixels,
                                  flush=flush, crc=crc))
            samples.extend(group)
            assert tx == sum(s['flush'] for s in group)
            steps = group[1:]
            periods = [a['period']-a['total']+b['total'] for a, b in zip(steps, steps[1:])]
            assert min(periods) > 0
            work = [s['total'] for s in steps]
            result = dict(mode=m, scene=k, mean_us=mean(work), median_us=median(work),
                          p95_us=sorted(work)[44], hz=1e6/mean(periods),
                          missed=sum(t > 33333 for t in work),
                          changed=sum(s['pixels'] > 0 for s in steps), free=free, low=low, live=live, direct=direct, cached=cached, captions=captions, fast_lines=lines, mask_hits=hits, mask_misses=misses,
                          largest=largest, stack=stack, peak=peak, blocks=blocks, allocs=allocs)
            for key in ['build','plan','draw','bus','crc_time','other_io','pixels','flush']:
                result[key] = mean(s[key] for s in steps)
            for j, name in enumerate(phases):
                _, _, _, usec, calls = records['P',m,k,j]
                result[name] = usec/47
                result[name+'_calls'] = calls/47
            producer = ['setup', 'attitude', 'speed', 'altitude', 'heading', 'instruments', 'footer']
            for j, name in enumerate(producer, 8):
                result[name] = result[name+'_updates'] = 0
                if m >= 3:
                    _, _, _, usec, calls = records['P',m,k,j]
                    assert 0 <= calls <= 47 and usec >= 0
                    if j == 8:
                        assert calls == 47
                    if not calls:
                        assert not usec
                    result[name] = usec/47
                    result[name+'_updates'] = calls
            result['commands'] = 0
            if m >= 3:
                assert abs(sum(result[n] for n in producer)-result['build']) < 1e-6
                _, _, _, commands, calls = records['P',m,k,15]
                assert calls == 47 and commands > 0
                result['commands'] = commands
            print(m, k, ' '.join(f'{key}={result[key]:.2f}' for key in
                  ['hz','mean_us','build','plan','draw','bus','pixels','missed']))
            batches.append(result)
    light, summaries = [], []
    for run in range(2):
        for m in range(MODES):
            for k in range(6):
                rows = light_batch(records, reference, run, m, k)
                light.extend(rows)
                summaries.append(light_summary(rows))
    assert len(records) == MODES*6*(2+8+48)+1+6*8*(MODES-3)+len(light)
    for filename, rows in [('samples.csv', samples), ('summary.csv', batches),
                           ('light.csv', light), ('cadence.csv', summaries)]:
        with (dest / filename).open('w',newline='') as f:
            w = csv.DictWriter(f,fieldnames=list(rows[0]))
            w.writeheader()
            w.writerows(rows)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('uart',type=Path)
    parser.add_argument('host',type=Path)
    parser.add_argument('--images',type=Path,default=Path('out'))
    parser.add_argument('--dest',type=Path,default=Path('out'))
    args = parser.parse_args()
    if __debug__ is False:
        raise RuntimeError('Run with assertions enabled')
    assert b'PFD_DONE TSX_LIVE' in args.uart.read_bytes()
    records = read_uart(args.uart)
    check_submissions(args.host, records)
    summarize(records,expected(args.host,args.images),args.dest)
