from unittest import TestCase
from zlib import crc32
import gallery


def record(page, pixels=100000, windows=44):
    text = f'G {page} 120 4760000 8500 10000 12000 0 120000 12000 {pixels} {windows} 120000 43000 311'
    return f'@{text}*{crc32(text.encode()):08x}'


class GalleryTests(TestCase):
    def test_serial(self):
        run = [record(i) for i in range(6)]
        self.assertEqual(len(gallery.capture(run*2)), 12)
        for bad in (run[:5], run[1:], run + ['PFD_FAIL'], run + ['ESP-ROM:'],
                    [run[0].replace('8500', '8501')] + run[1:]):
            with self.assertRaises(ValueError):
                gallery.capture(bad)

    def test_pinned_page_can_have_no_damage(self):
        idle = record(1, 0, 0)
        samples = gallery.capture([record(1), idle, record(4)], manual=True)
        self.assertEqual([s.pixels for s in samples], [100000, 0, 100000])
        with self.assertRaises(ValueError):
            gallery.parse(idle)
        for bad in (record(2, 0, 1), record(4, 20, 0), record(6), 'PFD_FAIL'):
            with self.assertRaises(ValueError):
                gallery.capture([idle, bad], manual=True)

    def test_oracle(self):
        lines = []
        for k in range(6):
            for i in range(120):
                w,h=(320,12) if k in (1,5) else (240,16)
                lines.extend((f'GALLERY {k} {i} 2 76800 20',
                              f'WIRE 6 {k} {i} 1 2 ' + ' '.join(f'0,{y},{w},{h}' for y in range(0,h*20,h)),
                              f'DM {k} {i} 0 0 0 0 0 0'))
        self.assertEqual(len(gallery.host(lines)), 720)
        samples = [gallery.parse(record(i)) for i in range(6)]
        for i in range(1, 6):
            samples[i] = samples[i]._replace(commands=240, pixels=9216000, windows=2400)
        gallery.compare_scripted(samples * 2, iter(lines))
        for change in (dict(commands=241), dict(pixels=9215999), dict(windows=2399)):
            with self.assertRaisesRegex(ValueError, 'eva differs'):
                gallery.compare_scripted(samples + samples[:-1] + [samples[-1]._replace(**change)], lines)
        for bad in (lines[:-1], lines[:-1]+['DM 5 119 0 0 0 0 1 0'],
                    [lines[0], lines[1].replace('0,0,240','1,0,240')] + lines[2:]):
            with self.assertRaises(ValueError):
                gallery.host(bad)
