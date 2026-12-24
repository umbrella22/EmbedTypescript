# Six-screen C3 gallery

The [TSX app](tsx/scripts/gallery.tsx) boots into the live flight instrument.
**Release BOOT during reset, then tap it after the screen lights up** to
advance through six pages. The current page stays open until the next press.
Hold the board with its original top edge on the left for Home and EVA.
The [interactive designs](prototype/index.html) share one browser preview.
The [original five pages](prototype/archive/) and [flight reference](prototype/00-pfd.html)
remain available separately.

| Page | Inputs and controls |
| --- | --- |
| 0 · [Flight](tsx/scripts/dashboard.tsx) | Tilt to move the horizon. Heading, load and climate use the board sensors. The speed and altitude tapes are simulated. |
| 1 · [Home](tsx/scripts/gallery/home.tsx) | Live temperature and humidity. Tilt to dim the lamp. Tap a room or drag the slider to keep a manual level. Tap the lamp for warm/cool and tilt control, the readings for A/C or the window for movie mode. |
| 2 · [Solar](tsx/scripts/gallery/ess.tsx) | A simulated day lasts 48 seconds. Tap the sky for clouds, the power flow for protection mode, or drag the chart to set the time. Tap a power reading to return to automatic time. |
| 3 · [Monitor](tsx/scripts/gallery/monitor.tsx) | The synthetic signals sweep automatically. Tap the traces to cycle through normal, fast, disconnected and automatic modes. Tap the lower panel for a five-second simulated pressure measurement. |
| 4 · [Printer](tsx/scripts/gallery/printer.tsx) | Tilt to level the bed. Hold both axes within ±0.2° for one second to start or resume. Tilt away to pause. Tap the bed while level to pause or resume. Tap the left or right of the header to change files and reset progress. |
| 5 · [EVA](tsx/scripts/gallery/eva.tsx) | Tilt around two axes for thrust and steering, or hold and drag on the screen. The 45-segment gauge, seven-segment speed, twin traces and 10 × 7 matrix respond together. At 94% thrust or timer expiry the display goes red. |

The examples do not operate appliances or a printer. Vehicle readouts and
medical signals are simulations. Touch is optional. A missing contact,
multiple fingers or an out-of-bounds sample produces no active point.
The HTML includes extra controls such as continuous shade and load sliders.
Firmware uses discrete modes and the board's physical inputs. The rendered
pixels come from TSX and LVGL, without a browser or full-screen bitmap.

See the [C3 measurements](PERFORMANCE.md) for the test conditions and earlier builds.

## Run offscreen

Build the source CLI from the repository root with
`cargo build --locked -p embedts-builder`. Use a fresh example directory
without a previous board/app. Follow the [host prerequisites](README.md#host-checks)
and run from examples/c3-pfd with the required dependencies cached.

```sh
PFD_SOURCE=gallery bash tsx/export.sh
bash verify.sh > gallery-host.log
python3 tools/gallery.py --host gallery-host.log
```

The verifier selects Cargo feature `gallery` from the generated capabilities.
The host uses repeatable flight inputs. Each of 720 incremental frames must
match a full LVGL redraw, including every overlay transition. The log checker
requires all 720 frame identities and matching transfer counts and areas.
Selected native-endian RGB565 images are in board/out/6-PAGE-STEP.565.
Compare steps 0 and 48 on page 2, 0 and 84 on page 4, or 0 and 84 on
page 5. Decode pages 1 and 5 at 320 × 240 and all others at 240 × 320. For a different export, use a new output and Cargo target directory.

## Run on a board

Follow the [C3 build](README.md#c3-build), replacing `--features tsx` with
`--features gallery`. Use the default CMake options without the separate
frame-trace and pacing experiments. A gallery export needs the gallery
feature for the additional fonts. The sensor-only and replay exports do not.

The board starts on live flight and keeps the selected page. Once the screen
lights up, press and release BOOT to advance one page. Page 5 wraps to 0.
Holding the key does not repeat. A press during automatic rotation selects
the next page and stops rotation. No selection is written to flash.
Keep BOOT released through power-on and reset. The [LCKFB board guide](https://wiki.lckfb.com/zh-hans/szpi-esp32c3/beginner/preparatory-work.html)
describes the button and the [ESP32-C3 boot straps](https://docs.espressif.com/projects/esptool/en/latest/esp32c3/advanced-topics/boot-mode-selection.html)
determine when GPIO9 selects the ROM downloader.

A timer samples GPIO9 every 5 ms, requiring 20 ms of stable input for
both press and release. The display task consumes presses after draining
DMA. A serial page command wins if both arrive in the same frame.

Each statistics block covers 120 completed steps. The work budgets are 33,333 µs for
the flight page and 40,000 µs for each other page. Normal interaction follows elapsed time.
In AUTO the five non-flight pages use repeatable inputs indexed by step,
so slow frames extend a cycle. AUTO ignores touch. Flight stays live. The display owner waits for the final DMA completion before advancing.
UART0 at 115200 accepts LF-terminated lines between drained frames.

| Command | Result |
| --- | --- |
| `PFD/1 PAGE 5` | Pin EVA with sensor and touch input. Replace 5 with any page from 0 to 5. |
| `PFD/1 PAGE 0` | Keep the live flight display active. |
| `PFD/1 PAGE AUTO` | Start a repeatable automatic rotation from page 0. |

A manual jump discards a partial statistics block. For a comparable run,
send `PFD/1 PAGE AUTO`, then capture whole loops starting at page 0 without
pressing BOOT or sending further commands. Run `python3 tools/gallery.py capture.log`. The checker rejects
truncated cycles, CRC failures, resets within a capture and out-of-order
pages. To compare the five scripted pages against the host oracle, run
`python3 tools/gallery.py capture.log --compare-host gallery-host.log`.
This checks totals per visit. It cannot verify physical panel pixels.
For BOOT or serial selection use `python3 tools/gallery.py --manual capture.log`.
This accepts individual blocks in any page order. A pinned static page can
legitimately send zero windows. Automatic captures still require a full
page entry and all six pages in order.
Keep the console exclusive. A live serial monitor may interfere
with board programming.

The CRC-protected `@G` record contains page, frame count, elapsed microseconds
between first and last completion, P95/P99/maximum work in microseconds,
number of over-budget work samples, total producer microseconds, commands,
pixels, windows, current free internal heap bytes, task stack low-water mark
in bytes and Rust allocation calls after the first frame. P95 and P99 are
nearest ranks over 120 samples including page entry. FPS uses 119 intervals
including pacing. Work ends at the last DMA wait. Neither value measures
LCD scanout. The original periodic sensor log spans inactive pages, so use
the gallery records for per-page rates.

## Rendering boundaries

The [board service](tsx/sensors/gallery.d.ts) supplies the page, step, mode,
clock in milliseconds and logical contact in one request. The existing flight path keeps its panel clips. The five
additional pages submit complete opaque command lists in painter order.
An opaque full clear drops preceding commands. The board compares the old
and new lists, includes both sides of edits, renders with the original
16-row antialiasing clip and crops outgoing windows. Page entry forces a
complete redraw. Starting another 120-step block on a pinned page retains
the previous frame and compares step 119 with step 0. No additional panel-sized framebuffer is needed on C3.

The physical display remains 240 × 320. For pages 1 and 5 the renderer
uses a 320 × 240 logical surface and rotates each outgoing rectangle
clockwise while copying into its DMA slot. The mapping is
`(x, y) → (239 − y, x)`. Touch applies the inverse. The raster scratch
holds 320 × 16 RGB565 pixels in gallery builds. A full-width transfer
uses at most 12 rows per 3,840-pixel DMA slot. The two DMA slots retain
their original size. A transfer split never changes the 16-row raster clip.

Each text command accepts at most 23 UTF-8 bytes with no NUL. Keep
ASCII separators outside Han-only strings.

## Font source

[Gallery Han](board/raster/gallery_han.c) is a 14 px, 4 bpp bitmap subset of
[Noto Sans SC Regular](https://github.com/notofonts/noto-cjk/tree/main/Sans/SubsetOTF/SC),
Copyright 2014-2021 Adobe (http://www.adobe.com/). Distributed under the
[SIL Open Font License 1.1](board/raster/OFL.txt). The Latin labels use
LVGL Montserrat. Keep Chinese labels separate at 14 px. The
[generator](tools/gallery_font.py) checks the source digest and compares
the glyph set with all ideographs in the five page modules.

To update the subset, install lv_font_conv 1.5.3 on the developer PATH
and run `python3 tools/gallery_font.py --write /path/to/NotoSansSC-Regular.otf`.
The normal firmware build uses the checked-in C file without a font converter.
