"""Check the meter's visible values and compare traces across compiler builds."""
import argparse
import json
from pathlib import Path


def check(path):
    data = json.loads(path.read_text())
    meta = data["meta"]
    assert meta["done"] and meta["virtual_ms"] == 450 and not meta["app_live_bytes"]
    assert not meta["unused_view"] and not meta["logs"]
    frames = data["frames"]
    assert [f["kind"] for f in frames] == ["mount"] + ["render"] * 5 + ["unmount"]
    assert [f["ms"] for f in frames] == [0, 150, 200, 250, 300, 400, 450]
    expected = [
        ["-24 C", "4 W", "OK"],
        ["-24 C", "5 W", "WARN"],
        ["-25 C", "5 W", "WARN"],
        ["-25 C", "3 W", "WARN"],
        ["-23 C", "3 W", "OK"],
        ["24 C", "6 W", "WARN"],
    ]
    for frame, labels in zip(frames[:-1], expected, strict=True):
        nodes = frame["nodes"]
        assert [node["kind"] for node in nodes] == ["Label"] * 3
        assert [node["text"] for node in nodes] == labels
        assert [node["position"] for node in nodes] == [[0, 0], [80, 0], [160, 0]]
    assert frames[-1]["nodes"] is None
    print(path, {k: meta[k] for k in ("app_allocations", "app_peak_bytes", "future_bytes")})
    return [(f["ms"], f["kind"], f["nodes"]) for f in frames]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", nargs="+", type=Path)
    if not __debug__:
        parser.error("Run with assertions enabled")
    first, *rest = parser.parse_args().trace
    reference = check(first)
    for trace in rest:
        assert check(trace) == reference, trace
