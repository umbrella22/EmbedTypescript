#!/usr/bin/env python3
"""Validate a stopped Motion Lab run; read a console log, never open a device."""
import argparse
import json
from pathlib import Path
import re

APP = "ts-motion-lab"
HEADER = "ms,ax,ay,az,gx,gy,gz,mx10,my10,mz10,valid"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def counters(line, fields):
    values = dict(re.findall(r"\b(\w+)=(\d+)\b", line))
    require(set(fields.split()) <= values.keys(), f"incomplete log record: {line}")
    return {name: int(values[name]) for name in fields.split()}


def analyze(text, seconds=1800, self_test=False):
    # Match one run only. Do not silently mix cumulative counters across restarts.
    source = text.splitlines()
    start = [i for i, line in enumerate(source) if f"native app start id={APP}" in line]
    stop = [i for i, line in enumerate(source) if f"native app stop id={APP} ok=true" in line]
    require(len(start) == len(stop) == 1 and start[0] < stop[0], "expected one start and clean stop")
    lines = source[start[0]:stop[0]]
    require(any(f"app first-frame id={APP} " in line for line in lines), "missing first frame")
    messages = [line.split(f"ts[{APP}]> ", 1)[1] for line in lines if f"ts[{APP}]> " in line]
    stats = [line for line in lines if f"native stats id={APP} " in line]
    require(len(stats) == 1, "expected a final allocation report")
    final = counters(stats[0], "live peak allocs max_poll_us")
    require(final['live'] == 0, "live application allocations after STOP")
    reports, current = [], {}
    fields = {"frames": "ms n miss p50 p95 p99 max", "imu": "n drop gaps pending a g m", "heap": "live peak stage"}
    for message in messages:
        name = message.partition(' ')[0].removeprefix('motion.')
        if name not in fields:
            continue
        require(name == list(fields)[len(current)], f"lost or reordered telemetry: {message}")
        current[name] = counters(message, fields[name])
        if name != 'heap':
            continue
        f, imu, heap = current['frames'], current['imu'], current['heap']
        require(abs(f['ms'] - (len(reports) + 1) * 10000) < 1000, 'missing 10 s report')
        require(f['n'] and f['p50'] <= f['p95'] <= f['p99'] <= f['max'], 'invalid frame histogram')
        require(imu['drop'] == imu['gaps'] == 0, 'stream dropped or skipped samples')
        require(imu['a'] == imu['g'] == imu['m'] == imu['n'] > 0, 'invalid sensor snapshots')
        require(heap['live'] <= heap['peak'] <= final['peak'], 'invalid heap statistics')
        if reports:
            prev = reports[-1]
            require(imu['n'] > prev['imu']['n'] and f['n'] > prev['frames']['n'], 'stalled workload')
        reports.append(current)
        current = {}
    require(reports and not current and f['ms'] >= seconds * 1000, 'incomplete measurement interval')
    fps = f['n'] * 1000 / f['ms']
    rate = imu['n'] * 1000 / f['ms']
    require(20 <= fps <= 30 and 48 <= rate <= 52, 'outside workload cadence')
    csv = []
    if self_test:
        require(heap['stage'] == 10 and 'motion.saved verified=true rows=100' in messages
                and 'motion.replay complete' in messages, 'incomplete record or playback test')
        csv = [s.removeprefix('motion.csv ') for s in messages if s.startswith('motion.csv ')]
        require(len(csv) == 102 and csv[0] == HEADER and csv.pop() == 'end', 'incomplete CSV export')
        for line in csv[1:]:
            parts = list(map(int, line.split(',')))
            require(len(parts) == 11 and parts[-1] == 7, 'invalid CSV row')
    else:
        require(heap['stage'] == 0 and not any(s.startswith('motion.action') for s in messages),
                'interactive workload is not an uninterrupted live soak')
    result = dict(reports=len(reports), elapsed_ms=f['ms'], fps=round(fps, 4),
                  imu_hz=round(rate, 4), frames=f, imu=imu, allocations=final,
                  heap_live_range=[min(r['heap']['live'] for r in reports), max(r['heap']['live'] for r in reports)],
                  csv_rows=max(0, len(csv)-1))
    return result, csv


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('log', type=Path)
    parser.add_argument('--seconds', type=int, default=1800)
    parser.add_argument('--self-test', action='store_true')
    parser.add_argument('--csv', type=Path, help='new destination for self-test data')
    args = parser.parse_args()
    if args.csv and not args.self_test:
        parser.error('--csv requires --self-test')
    report, rows = analyze(args.log.read_text(), args.seconds, args.self_test)
    if args.csv:
        with args.csv.open('x') as stream:
            stream.write('\n'.join(rows) + '\n')
    print(json.dumps(report, indent=2))
