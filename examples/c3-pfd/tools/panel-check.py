"""Validate the PFD view trace and compare normalized traces from other builds."""
import argparse
import json
from pathlib import Path


def check(path):
    data = json.loads(path.read_text())
    meta = data["meta"]
    assert meta["done"] and meta["virtual_ms"] == 450 and not meta["app_live_bytes"]
    assert not meta["unused_view"]
    frames = data["frames"]
    assert [f["kind"] for f in frames] == ["mount"] + ["render"] * 5 + ["unmount"]
    assert [f["ms"] for f in frames] == [0, 50, 200, 250, 300, 350, 450]
    expected = [
        ("STAB", "64", "148", 86),
        ("STAB", "64", "148", 94),
        ("WARN", "58", "148", 94),
        ("WARN", "58", "110", 94),
        ("WARN", "66", "110", 80),
        ("STAB", "66", "158", 80),
    ]
    for frame, (mode, speed, altitude, y) in zip(frames[:-1], expected, strict=True):
        nodes = frame["nodes"]
        assert [node["kind"] for node in nodes] == ["Label"] * 3 + ["Canvas"]
        assert [node["text"] for node in nodes[:3]] == [mode, speed, altitude]
        assert nodes[3]["canvas"] == {
            "clear": 4984,
            "rects": [[0, y, 156, 172 - y, 33379], [0, y, 156, 2, 63455]],
        }
    assert frames[-1]["nodes"] is None
    print(path, {k: meta[k] for k in ("app_allocations", "app_peak_bytes", "future_bytes")})
    return [(f["ms"], f["kind"], f["nodes"]) for f in frames], meta["logs"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", nargs="+", type=Path)
    if not __debug__:
        parser.error("Run with assertions enabled")
    first, *rest = parser.parse_args().trace
    reference = check(first)
    for trace in rest:
        assert check(trace) == reference, trace
