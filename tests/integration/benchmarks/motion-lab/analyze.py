#!/usr/bin/env python3
"""Validate a stopped Motion Lab run; read a console log, never open a device."""
import argparse
import json
from pathlib import Path
import re

APP = "ts-motion-lab"
HEADER = "ms,ax,ay,az,gx,gy,gz,mx10,my10,mz10,valid"


class InvalidSnapshots(ValueError):
    """Keep diagnostics for a complete run without certifying its data."""
    def __init__(self, report):
        super().__init__('invalid sensor snapshots')
        self.report = {**report, 'status': 'failed', 'reason': str(self)}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def counters(line, fields):
    values = dict(re.findall(r"\b(\w+)=(\d+)\b", line))
    require(set(fields.split()) <= values.keys(), f"incomplete log record: {line}")
    return {name: int(values[name]) for name in fields.split()}


def sensor_timeline(lines, reports):
    """Order host warnings by uptime, not the serial arrival order of two cores.

    Only a dequeue has an exact report window: the app samples the clock before
    its first present, and a slow tick prints its start *after* all the work.
    """
    events = []
    for line in lines:
        match = re.fullmatch(r'(?:\[WARN\]\s+)?motion\.diag (mag|tick|dequeue) (.*)', line.strip())
        if not match:
            continue
        kind, payload = match.groups()
        fields = dict(re.findall(r'(\w+)=([^\s]+)', payload))
        require(fields.get('ms', '').isdecimal(), 'missing diagnostic uptime')
        event = {k: int(v) if v.isdecimal() else {'true': True, 'false': False}.get(v, v)
                 for k, v in fields.items()}
        event['kind'] = kind
        if kind == 'dequeue':
            require(fields.get('seq', '').isdecimal() and event['seq'] > 0
                    and isinstance(event.get('valid'), bool), 'invalid dequeue diagnostic')
            require(event.get('dropped') == 0, 'stream dropped samples at dequeue')
            # Reports with dropped samples or sequence gaps were rejected above.
            # None denotes the unreported tail between the last report and STOP.
            event['segment'] = next((i for i, r in enumerate(reports, 1)
                                     if r['imu']['n'] >= event['seq']), None)
        events.append(event)
    return sorted(events, key=lambda e: e['ms'])


def analyze(text, seconds=1800, self_test=False, *, app_id=APP, include_segments=False):
    # Match one run only. Do not silently mix cumulative counters across restarts.
    require(re.fullmatch(r"[A-Za-z0-9_-]{1,63}", app_id), "invalid application id")
    source = text.splitlines()
    start = [i for i, line in enumerate(source) if f"native app start id={app_id} " in line + " "]
    stop = [i for i, line in enumerate(source) if f"native app stop id={app_id} ok=true" in line]
    require(len(start) == len(stop) == 1 and start[0] < stop[0], "expected one start and clean stop")
    lines = source[start[0]:stop[0]]
    require(any(f"app first-frame id={app_id} " in line for line in lines), "missing first frame")
    messages = [line.split(f"ts[{app_id}]> ", 1)[1] for line in lines if f"ts[{app_id}]> " in line]
    stats = [line for line in lines if f"native stats id={app_id} " in line]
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
        previous = reports[-1]['imu'] if reports else dict(n=0, a=0, g=0, m=0)
        count = imu['n'] - previous['n']
        require(count > 0, 'stalled IMU')
        require(all(0 <= imu[k] - previous[k] <= count for k in 'agm'), 'invalid sensor counters')
        current['invalid'] = {k: count - (imu[k] - previous[k]) for k in 'agm'}
        require(heap['live'] <= heap['peak'] <= final['peak'], 'invalid heap statistics')
        if reports:
            prev = reports[-1]
            require(f['n'] > prev['frames']['n'], 'stalled workload')
            require(f['miss'] >= prev['frames']['miss'], 'miss counter reset')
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
    if include_segments:
        # The firmware logs cumulative histograms, so only counts and times can
        # be differenced. Never present cumulative percentiles as windowed ones.
        segments = []
        ms = frames = missed = samples = 0
        for snapshot in reports:
            frame = snapshot['frames']
            imu = snapshot['imu']
            segments.append(dict(end_ms=frame['ms'], duration_ms=frame['ms'] - ms,
                                 frames=frame['n'] - frames, miss=frame['miss'] - missed,
                                 imu_samples=imu['n'] - samples, heap_live=snapshot['heap']['live'],
                                 invalid=snapshot['invalid'], cumulative_pending=imu['pending'],
                                 cumulative_p95=frame['p95'], cumulative_p99=frame['p99']))
            ms, frames, missed, samples = frame['ms'], frame['n'], frame['miss'], imu['n']
        result['segments'] = segments
    events = sensor_timeline(lines, reports)
    if events:
        result['sensor_events'] = events
    if (any(any(row['invalid'].values()) for row in reports)
            or any(e['kind'] == 'dequeue' and not e['valid'] for e in events)):
        raise InvalidSnapshots(result)
    return result, csv


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('log', type=Path)
    parser.add_argument('--app-id', default=APP, help='exact ID of the installed test copy')
    parser.add_argument('--segments', action='store_true', help='include 10 s count deltas and cumulative percentiles')
    parser.add_argument('--seconds', type=int, default=1800)
    parser.add_argument('--self-test', action='store_true')
    parser.add_argument('--csv', type=Path, help='new destination for self-test data')
    args = parser.parse_args()
    if args.csv and not args.self_test:
        parser.error('--csv requires --self-test')
    try:
        report, rows = analyze(args.log.read_text(), args.seconds, args.self_test,
                               app_id=args.app_id, include_segments=args.segments)
    except InvalidSnapshots as error:
        print(json.dumps(error.report, indent=2))
        raise SystemExit(str(error)) from None
    if args.csv:
        with args.csv.open('x') as stream:
            stream.write('\n'.join(rows) + '\n')
    print(json.dumps(report, indent=2))
