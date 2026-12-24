"""Regenerate or verify the 14 px gallery subset. Only --write needs lv_font_conv."""
from pathlib import Path
import argparse
import hashlib
import re
import subprocess
import tempfile
import shutil

ROOT = Path(__file__).resolve().parents[1]
DEST = ROOT / 'board/raster/gallery_han.c'
SHA = 'faa6c9df652116dde789d351359f3d7e5d2285a2b2a1f04a2d7244df706d5ea9'
NOTICE = """/* Gallery Han, derived from Noto Sans SC Regular.
 * Copyright 2014-2021 Adobe (http://www.adobe.com/).
 * SIL Open Font License 1.1, see OFL.txt. Generated with tools/gallery_font.py.
 */
"""


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--write', type=Path, metavar='NotoSansSC-Regular.otf')
    args = parser.parse_args()
    text = ''.join(p.read_text() for p in (ROOT / 'tsx/scripts/gallery').glob('*.tsx'))
    chars = ''.join(sorted(set(re.findall('[一-鿿]', text))))
    if args.write:
        if hashlib.sha256(args.write.read_bytes()).hexdigest() != SHA:
            raise SystemExit('Unexpected Noto Sans SC Regular source digest')
        with tempfile.TemporaryDirectory() as tmp:
            font = Path(tmp) / 'NotoSansSC-Regular.otf'
            shutil.copyfile(args.write, font)
            subprocess.run(['lv_font_conv', '--format', 'lvgl', '--size', '14', '--bpp', '4',
                            '--font', font.name, '--symbols', chars, '--no-compress',
                            '--no-kerning', '-o', DEST.name], cwd=tmp, check=True)
            data = (font.parent / DEST.name).read_text()
        data = data.replace('"lvgl/lvgl.h"', '"lvgl.h"')
        data = data.replace('.glyph_bitmap = glyph_bitmap,',
                            '.glyph_bitmap = glyph_bitmap,\n    .glyph_bitmap_len = sizeof(glyph_bitmap),')
        DEST.write_text(NOTICE + '\n'.join(line.rstrip() for line in data.splitlines()).rstrip() + '\n')
    actual = {chr(int(code, 16)) for code in re.findall(r'/\* U\+([0-9A-Fa-f]+)', DEST.read_text())}
    if actual != set(chars):
        raise SystemExit('Gallery glyph mismatch: ' + ''.join(sorted(actual ^ set(chars))))
    print(f'Gallery font covers {len(chars)} ideographs')


if __name__ == '__main__':
    main()
