`ascii.bin` contains the 95 printable ASCII glyphs in each of Espressif's
`esp_painter_basic_font_{12,16,…,48}` bitmaps in increasing height order.
SPDX-FileCopyrightText: 2026 Espressif Systems (Shanghai) CO LTD

SPDX-License-Identifier: CC0-1.0

Source: dangoOS `b8fb82a`, `firmware/runtime/app-host/vendor/display/basic_font_*.c`.
Only the `bitmap` arrays, concatenated without headers, are included. Each
row is MSB-first, byte-padded, width = height / 2. This is not a View font.
