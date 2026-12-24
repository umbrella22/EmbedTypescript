"""Offline transfer analysis controls."""
from itertools import combinations
import unittest

import traffic


class TrafficTests(unittest.TestCase):
    def test_parallel_slices_match_exhaustive_partitions(self):
        # Enumerate all cuts, including gaps between nonempty rows.
        for size in range(1, 6):
            for lines in combinations(range(7), size):
                points = [(y, (y * 3) % 5) for y in lines] + [(lines[-1], 6)]
                for penalty in [0, 3, 350]:
                    costs = []
                    for mask in range(1 << (size - 1)):
                        cuts = [0] + [i for i in range(1, size) if mask & (1 << (i-1))] + [size]
                        total = 0
                        for start, stop in zip(cuts, cuts[1:]):
                            rows = lines[start:stop]
                            xs = [x for y, x in points if y in rows]
                            total += (rows[-1]-rows[0]+1) * (max(xs)-min(xs)+1)
                        n = len(cuts) - 1
                        costs.append((total + penalty*n, total, n))
                    self.assertEqual(traffic.partition(points, penalty), min(costs))

    def test_crop_edges_and_skipped_pixels(self):
        old = bytearray(240*320)
        new = old.copy()
        new[-240] = new[-1] = 1
        boxes = [(0, 318, 240, 2)]
        self.assertEqual(traffic.measure(old, new, boxes, 3), (2, 480, 1, 240, 2, 2))
        self.assertEqual(traffic.measure(old, new, boxes, 350), (2, 480, 1, 240, 240, 1))
        self.assertEqual(traffic.measure(old, old, [], 0), (0, 0, 0, 0, 0, 0))
        with self.assertRaises(AssertionError):
            traffic.measure(old, new, [(0, 318, 239, 2)], 3)
