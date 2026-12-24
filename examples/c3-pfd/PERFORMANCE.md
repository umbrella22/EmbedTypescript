# Native PFD on the LCKFB ESP32-C3

## Landscape gallery · C3 allocation boundary

The first landscape build completed flight, home, solar, monitor and printer.
At EVA entry it reported `PFD_FAIL line=0 live=89690`. In this adapter line
zero indicates an allocation failure. The previous page reported 137,100
free internal bytes. That total does not give the size of the largest
available contiguous block. The error record does not identify the request
that failed.

The 418-command instrument exceeded the previous 352-command reservation.
At 56 bytes per command, doubling a full buffer would request 39,424
contiguous bytes before releasing the previous 19,712 bytes. The new
reservation of 432 commands costs 24,192 bytes per list, an extra 8,960
bytes across two lists compared with the old reservation. The
[regression test](native/src/paint.rs) exercises repeated orientation
changes and verifies stable list storage through 418 commands. The
[wave generator](tsx/scripts/gallery/eva.tsx) also replaces a 256-element
table with a normalized triangular signal. These changes were tested
together. Their individual effects on the failure have not been isolated.

Before the failure the automatic run achieved 29.86, 23.85, 21.20,
24.60 and 21.25 completed frames per second on pages 0–4. EVA did
not finish a block. The earlier portrait-only results below cover
different scenes and cannot establish a speedup for this revision.

### Landscape results

A 737,056-byte application built for RV32IMC with ESP-IDF 6.1.1, rs_lvgl
0.17 and LVGL 9.6.1 ran on a 160 MHz LCKFB C3 with a 20 MHz SPI panel.
Application SHA-256
`f0ee9ab2759d7cdec772ac8818c95bc0fc54eb0e301a3f0b13889565e22ff2f0`.
The merged image passed full readback. Two automatic cycles produced
12 CRC-checked records. Commands, pixels and transfers matched the host
for all ten scripted visits. Flight read live sensors. The host compared
720 incremental frames with full redraws.

Each automatic FPS pools 238 completion intervals. P95 is the larger
visit P95 and the late count includes page entry. Budgets are 33.333 ms
for flight and 40 ms for each other page. Pinned FPS uses one separate
120-frame visit per page, selected over serial with touch and sensor
handling enabled. Completion includes DMA drain. These results do not
measure physical scanout, touch accuracy or long-term stability.

| Page | Automatic FPS | Work P95 ms | Late / 240 | Pinned FPS |
| --- | ---: | ---: | ---: | ---: |
| Flight | 23.47 | 60.52 | 136 | 29.32 |
| Home | 23.82 | 8.41 | 12 | 25.17 |
| Solar | 21.21 | 86.80 | 110 | 23.69 |
| Monitor | 24.59 | 22.56 | 6 | 25.05 |
| Printer | 20.99 | 62.93 | 131 | 21.42 |
| EVA | 23.28 | 40.11 | 20 | 23.75 |

Flight inputs changed between automatic visits. The first visit sent
807,295 pixels and completed at 29.43 FPS. The second sent 2,950,828
pixels and completed at 19.51 FPS with substantially different measured
accelerometer vectors. This is an uncontrolled input change. A repeatable
optimization comparison requires the same input trace.

The smallest free-heap sample across the automatic and pinned blocks
was 130,100 bytes. The minimum recorded task stack margin was
63,736 bytes. The final two blocks ran on live flight.

## Page selection and transfer experiments · host only

The BOOT-enabled build starts on flight. The automatic-cycle device
measurements below predate this change. Use `PFD/1 PAGE AUTO` for the
same page sequence. Pinned pages now keep their previous frame when
the statistics counter wraps. A separate host run repeated every page
twice, comparing 1,440 frames with full LVGL redraws. At the second
block boundary the host flight fixture sent 39,230 pixels instead of
76,800. Live sensor inputs will differ.

On the same 720-frame inputs, the optional `tiled-transfer` feature
reduced EVA payload from 2,492,929 to 2,351,630 pixels but raised its
transfer count from 1,819 to 1,938. At 20 MHz the raw time saved is
about 113 ms per 120 frames, before tile planning and window overhead.
Both variants matched full redraws. Keep splitting optional pending
board timing.

A host prototype walked equal-length lists backwards to skip updates
beneath an unchanged opaque rectangle. This reduced EVA payload from
2,629,426 to 2,502,491 pixels when drawing the scope unconditionally.
With the existing explicit visibility branch it increased payload by
202 pixels as the order of span insertion changed. The reverse scan
was left out. A separate test reused the existing thin-line coverage
cache on the canvas. All 720 frames matched, with 5,589 hits and 4,818
misses on cacheable EVA lines. Neither experiment establishes a C3 speedup.

## Six-screen C3 gallery · 2026-12-24

The [gallery](GALLERY.md) runs on an LCKFB ESP32-C3, ST7789, 20 MHz SPI,
240 × 320 RGB565, 16-row scratch and two DMA buffers. The static release
build used riscv32imc, ESP-IDF 6.1.1, the development EmbedTS compiler
(0.6.0-dev.5, ABI 4), rs_lvgl 0.17 and LVGL 9.6.1. The 718,272-byte
application SHA-256 was
`f91e447c99d6806534015a133f5daf12b74b74798988d5aea8119c37b0b88048`.

Two uninterrupted automatic cycles yielded 12 valid CRC records and
1,440 completed frames. Each row pools 238 completion intervals across
two visits. Work includes page entry and final DMA drain. P95 is the
larger of the two visit P95s. Over counts work samples exceeding 33,333 µs
for flight or 40,000 µs otherwise, independent of pacing and LCD scanout.

| Page | Completed FPS | P95 ms | Over / 240 | Commands/frame | Pixels/frame | Windows/frame |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Live flight | 29.51 | 37.42 | 32 | 211.1 | 7,993 | 7.7 |
| Home | 24.54 | 44.42 | 14 | 144.7 | 5,135 | 3.7 |
| Storage | 23.61 | 82.14 | 14 | 118.5 | 11,717 | 7.2 |
| Monitor | 25.01 | 22.20 | 4 | 337.0 | 1,732 | 4.7 |
| Printer | 24.40 | 58.06 | 14 | 89.0 | 6,849 | 3.0 |
| EVA | 15.11 | 110.19 | 194 | 274.8 | 20,774 | 15.2 |

### What limits the workload

- Monitor executes more commands than EVA but sends about one twelfth
  as many pixels. The two EVA visits each spent a mean 12.04 ms preparing
  a frame. Its mean RGB565 payload alone takes at least 16.62 ms at
  20 MHz. These counters cannot split the remaining cost into damage,
  rasterization, SPI overhead and overlap. Measure those phases before
  choosing a shared optimization.
- A full frame takes at least 61.44 ms on this bus. In the host trace,
  storage sends seven full frames per visit, on entry and six modal
  transitions. EVA sends over 50,000 pixels in eight frames per visit,
  including six 72,642-pixel warning transitions. This explains a lower
  bound on spikes but leaves most of EVA's 97 overruns per visit open.
- On the host, drawing the entire scope before covering it and explicitly
  skipping it under the opaque warning gave identical RGB565 bytes in all
  120 EVA frames. The explicit branch saved 163 commands on each of 15
  frames. Totals fell from 35,415 to 32,970 commands, 2,629,426 to
  2,492,929 pixels and 1,918 to 1,819 windows. Only the skip version ran
  on the board. No hardware speedup is inferred from this comparison.

### Verification and limits

All 720 incremental host frames matched full LVGL redraws. Both board
cycles matched host command, pixel and window totals per scripted page.
Flight uses live inputs on the board. Each flight visit started with
incomplete sensor data and reached valid mask 7 within the next periodic
report. The inactive pages do not poll sensors. The lowest observed
page-end free internal heap was 144,844 bytes and the task stack low-water
mark was 66,760 bytes. This short test cannot establish long-term stability.

A separate UART check pinned EVA and flight for two blocks each, then
restored AUTO and observed pages 5, 0, 1. These blocks are excluded above.
No physical scanout timing, touch input or S31 comparison was measured.

## Opaque coverage and glyph reuse · 2026-12-24

Keep the current ordered scan. Retain a 16-entry glyph cache as a
candidate for a future board comparison. Neither experiment changes the
default renderer. These measurements are for software replay with LVGL
9.6.1, without TSX execution, Rust damage planning, SPI or DMA.

### Inputs and correctness

- The instrument fixture contains 288 frames of the live TSX program
  driven by simulated sensors. It records 46,490 actual clipped calls and
  4,703 transmitted windows after Rust selection. The replay preserves
  padded scratch stride, layer clips and final crops. Its 44,236,800 bytes
  of RGB565 match the earlier independent full redraw.
- The second fixture models a 336 × 200 chart with a grid, three 64-point
  waveforms and changing 12 px labels, based on the Motion Lab plot.
  It is synthetic and does not execute the S31 application.
- A stress fixture adds alternating edge colors, mixed text and an overlay.
  One third of the frames use an opaque rectangle across the plot. The
  other frames use rounded corners or leave the rightmost column visible.

All seven host variants matched the reference bytes for every frame.
Omitting either the corner check or one column of coverage caused exactly
96 wrong frames in the stress case. A constant edge initially hid the
one-column error because the scratch storage still contained that color.

A separate 18,720-label comparison caught an early kerning bug. In
`AVATAR`, the three A positions do not necessarily share an advance.
A shared mutable advance displaced 280 pixels in one 12 px sample.
The corrected run stores each position's advance before drawing.
All three capacities then matched the original label path, including
clipped, overlapping and changing-color text.

### Candidates

**Coverage.** Walk backwards within a selected zone and discard the
prefix only if a later square opaque fill covers the complete visible
target. Leave the original raster clip intact. This skipped only 167
calls on the instrument and none on the chart. The stress case skipped
21,937 of 92,073 calls. A mandatory reverse scan is hard to justify.
Consider it only where the producer already knows a layer replaces
everything below it.

**Text.** Leave the existing digit and caption paths intact. The prototype
handles short, single-line printable ASCII labels in built-in Montserrat
10 and 12. A four-way cache owns A8 masks and metrics. It checks the next
character for kerning, clips against the current layer and blends over
the current destination. Resolve and pin the whole run before painting.
Unsupported sizes, wrapping, unavailable masks or collisions fall back
without partially changing the destination. Sixteen entries handled
3,906 of 3,906 eligible instrument calls and 2,230 of 2,304 chart calls.
That count includes empty runs. There were 12,021 mask hits across 15,676
instrument lookups. The mask bank alone takes 2,112 bytes, excluding
temporary storage, instrumentation and code.

### Measured reductions

Values are percentage reductions against the original path in the same
fixture. Negative numbers indicate overhead. Host measurements use
Apple Clang 21 at `-O2` on arm64. Each of 14 rotated and reversed orders
included one warmup and four timed passes of 288 frames per variant.
Take the median of each four-pass group, compare against that order's
reference, then report the median reduction across orders. Simulation
was running concurrently. Small timing differences are noisy.

Spike 1.1.1-dev ran RV32IMC with Zicntr, GCC 16.1 at `-Os`. Its
columns measure retired instructions against the first baseline in
each binary. Every simulated frame was compared with the host reference
outside the counter interval. Both measurements include scratch setup,
selected-command replay and RAM copies. The reverse scan sees already
filtered commands, so it would cost more if run over the original scene.
The decode control uses the same 16-entry storage and fast layout but
decodes each mask again, isolating the extra benefit of reuse.

| Variant | PFD host | PFD RV32 | Chart host | Chart RV32 |
| --- | ---: | ---: | ---: | ---: |
| Coverage only | −2.76% | −0.04% | −1.69% | −0.06% |
| Fast layout with fresh masks | 2.96% | 4.86% | 1.30% | 1.59% |
| 8 entries · 1,056 B | 4.92% | 5.16% | −0.17% | 0.89% |
| 16 entries · 2,112 B | 9.96% | 8.45% | 3.01% | 3.16% |
| 32 entries · 4,224 B | 10.40% | 9.36% | 4.25% | 4.07% |
| Coverage and 16 entries | 9.25% | 8.41% | 4.05% | 3.10% |

In the deliberately overlay-heavy control, coverage alone reduced host
time by 19.76% and RV32 instructions by 19.10%. Combining it with 16
entries yielded 24.33% and 22.82%. The 16-entry text path alone won
11 of 14 host orders on both the instrument and the chart. Doubling its
bank saved less than one additional percentage point of RV32 instructions
on each. No device timing, target memory headroom or FPS gain follows
from this test. A future C3 comparison should include final DMA drain,
deadline misses and available heap before enabling any new cache.

## Raster costs and transfer overlap · 2026-12-24

This diagnostic used the original ordered scan and LVGL 9.6.1 on the
160 MHz ESP32-C3. It kept the 20 MHz RGB565 panel, TSX inputs, both
staging slots, payload CRC and final transfer drain. An isolated build
replaced the [frame pacing experiment](README.md#matched-frame-timing)
with a transfer control. The ordinary example has no new instrumentation.

- **A** used the normal pipeline. After a submission the UI could render,
  pack and checksum the next payload before waiting for the preceding one.
- **B** forced an immediate drain after each submission. Every such wait
  was charged to the trace's tail field. Compare the sum of intermediate
  and tail waits. Neither arm inserted a voluntary hold.
- A board cycle counter bracketed each synchronous drawing call from the
  first dispatch check through completion of the selected path. Totals
  include interruptions, timing and classification inside the bracket.
  They exclude Rust traversal, setup, staging and SPI. A timer control ran
  once per step. Counts refer to clipped calls across strips, so one shape
  may appear repeatedly. No class times were added to the enclosing frame.

The board recorded 480 live inputs, then replayed them in ABBA order
while physical sensor polling continued. All four blocks matched by
step on window count, pixel count and CRC over coordinates and RGB565.
Each block submitted 3,094 windows and 2,418,990 pixels and executed
21,447 clipped calls. There were no rejected commands.

### Which calls cost time on the C3?

The normal pipeline averaged 4.093 ms inside drawing calls per step
including steps with no damage. The empty timer pair averaged 0.398 µs.
The 5.805 ms residual in the frame trace already includes these calls,
traversal and other bookkeeping. Class totals are aggregated per block
and cannot explain individual slow steps.

| Calls in A | Mean ms per step | Share of drawing calls by time |
| --- | ---: | ---: |
| Solid and rounded fills | 1.485 | 36.28% |
| Text | 1.094 | 26.73% |
| Lines | 0.945 | 23.09% |
| Triangles including ground | 0.569 | 13.90% |

Solid fills alone consumed 0.830 ms per step, rounded fills 0.656 ms.
The general label path took 0.550 ms in 736 calls across 960 steps
(717 µs per call). Slants outside the measured cache hits and misses
took 0.774 ms per step. Only four calls reached the general triangle
kernel. Most triangle time went to ground coverage and its edge.
For the next experiment, measure redundant opaque coverage and repeated
label work before changing any kernel. Preserve clip, paint order, masks,
font and blending. These are workload priorities, not library defaults.

### How much time does overlap save?

| Metric per arm | A · normal | B · immediate wait |
| --- | ---: | ---: |
| Mean work through final drain | 22.969 ms | 26.226 ms |
| Mean intermediate + tail wait | 1.671 ms | 4.132 ms |
| Mean submit | 1.411 ms | 1.743 ms |
| Mean preparation | 11.679 ms | 11.677 ms |
| Work over 33,333 µs | 109 / 960 | 263 / 960 |
| P95 step completion gap | 49.401 ms | 54.984 ms |
| Completion gaps over 50 ms | 46 / 960 | 113 / 960 |
| P95 gap between nonempty transfers at step end | 76.553 ms | 78.389 ms |

Averaging each input's two repetitions per arm, B minus A was 3.257 ms
on average (12.4% of B) and 2.827 ms at the median. The difference in
explicit waits was 2.461 ms. Submission, residual CPU work and other
stages also varied. The full delta measures the effect of wait placement
on this instrumented pipeline. It cannot isolate DMA occupancy or the
incremental benefit of another slot. CRC itself cost about 1.04 ms per
step in both arms and can overlap the earlier transfer.

The gain grew from 1.138 ms for 2–5 windows (146 inputs) to 6.448 ms
for 10–15 (105 inputs). Only two inputs had exactly one window.
Each arm included 164 steps without damage. Nonempty intervals include
the intervening idle steps and exclude block boundaries. These clocks
measure software completion, not panel scanout.

Keep the normal pipeline. At most one transfer owns a buffer at a time.
Do independent work before waiting, protect pending storage, and drain
the last transfer. The board returned to live TSX before reporting.
After reporting, 15 complete sensor reports covered 904 intervals in
30.14 seconds with all three sensor groups valid and no incomplete reads.

### Host comparison of rendering paths

The 10-dev test was confined to the host. Three separate executables
replayed the same 288 host sensor fixture frames. Two called the standard
LVGL draw functions. The third used the existing 9.6.1 direct software
kernels in [strip.c](board/raster/strip.c) inside the same display event.
The direct path checked that no pending task forced a fallback. All three
used the same bounding-box rejection and explicit layer clips, 240 × 320
RGB565, 16-row strips, four-byte stride alignment and Montserrat sizes.
The full case dispatched 101,310 commands per pass.

The table shows the median of 60 pass averages in microseconds per frame
on an arm64 Mac with Apple Clang 21 and `-O2`. Each pass rendered all
288 frames. Two rounds each ran all six executable orders, with one
warmup and five measured passes per invocation. Timing included full
refresh, the RAM flush copy and completion, excluding file I/O. The line,
triangle, text and fill cases retain all six zone backgrounds. Their times
are not additive. The last measured pass in every invocation was checked
for identical output across the three paths by SHA-256. Full output was
also compared byte for byte against the previous host reference.

| Full redraw workload | 9.6.1 standard | 10-dev 3c5c764b6 standard | 9.6.1 direct |
| --- | ---: | ---: | ---: |
| Full instrument | 167.40 | 164.54 | 119.70 |
| Zone backgrounds | 41.89 | 40.57 | 40.52 |
| Lines | 85.21 | 82.28 | 62.04 |
| Triangles | 52.60 | 49.51 | 46.65 |
| Text | 95.43 | 100.57 | 77.99 |
| Other fills | 58.67 | 54.34 | 50.07 |

The two standard paths had overlapping timing distributions. Their full
case medians differed by only 2.86 µs. The direct path kept a substantial
advantage on this workload, notably on lines and text. These runs do not
measure the C3, partial damage or accelerated draw units. The 10-dev
snapshot removes the 9.6 task layout and changes the draw-buffer API.
The [upstream migration guide](https://lvgl.io/docs/open/changelog/migration-v10)
is a moving target. No 10 backend or new Rust ABI is enabled here.

## Ordered strip selection · 2026-12-24

**Keep the original scan.** A bounded index saved selector instructions in
simulation. On the LCKFB ESP32-C3 it added 672 bytes to the aligned scratch
object and did not reduce mean frame work. The ordinary example has no
additional index or runtime switch.

The comparison used one ESP-IDF 6.1.1 image with the 160 MHz CPU, 20 MHz
panel, existing DMA buffers, TSX producer and normal start deadlines. A
used the ordered scan and B populated one reusable index per refresh.
The candidate ranked zones with 32–256 commands and at least five estimated
dirty bands by command count times band hits. It indexed only the first
highest-scoring zone. The original AA clip and exact intersection checks
remained in effect. The 668-byte index held offsets into the immutable
list. Alignment brought total scratch size from 7,680 to 8,352 bytes.

The experiment replaced the optional [timing trial](README.md#matched-frame-timing)
with the selector switch. Both arms had zero deliberate hold. All four
480-step ABBA blocks matched on window count, pixel count and geometry
plus payload CRC for each step. Each block sent 3,636,742 pixels in
4,108 windows. The figures below include idle steps and trace overhead.

| Metric per arm | A · scan | B · index |
| --- | ---: | ---: |
| Steps after drain per second | 29.952 | 29.953 |
| Mean work | 26.280 ms | 26.337 ms |
| Strip rendering and residual CPU | 7.297 ms | 7.298 ms |
| Blocked including final drain | 2.289 ms | 2.338 ms |
| Work over 33.333 ms | 140 / 960 | 141 / 960 |
| Completion gap p95 / p99 | 49.788 / 56.217 ms | 49.708 / 56.120 ms |
| Nonempty gap p95 / p99 | 65.948 / 80.363 ms | 65.946 / 79.854 ms |

Pairing the two observations of every input, the index cost 57.51 µs
more work on average, including 48.75 µs more blocking. It saved 31.91 µs
on average for the 32 inputs with at least 16 windows but cost 108.72 µs
for the 162 inputs with six to nine windows. Earlier or later submissions
can change overlap with DMA. These timings do not isolate a hardware cause
or measure physical scanout. The comparison image used 616,864 bytes.
After the trace, 904 live sampling intervals took 30.137 seconds with all
three sensor validity bits present and no incomplete reads.

### Isolating selection cost

The host runs checked 288 sensor fixture frames and 2,016 replay frames
against the full redraw oracle. The ordered rectangles for 34,929 outgoing
windows, submission summaries and all 510 stored snapshots matched the
pre-index run. The 32-entry cap applies independently per 16-row band.
Overflow falls back to the complete ordered list for that band.

In a separate Spike RV32IMC harness, the 288 sensor fixture command lists,
damage windows and actual layer clips drove the selector twice. The measured
region included setup and ordered command/bounds hashing in place of the
rasterizer. It excluded the producer, LVGL and the panel. Hashes agreed on
every frame. Retired instructions fell from 18,349,200 to 13,789,790
(24.85%). Only 216 of 288 frames improved. The 67 frames without an
eligible zone cost 1.15% more in aggregate from checking eligibility.

| IDs per band | Minimum estimated hits | Millions of instructions |
| ---: | ---: | ---: |
| 16 | 5 | 15.373 |
| 24 | 5 | 14.224 |
| 32 | 3 | 13.807 |
| 32 | 5 | 13.790 |
| 32 | 7 | 13.894 |
| 32 | 9 | 13.900 |
| 40 | 5 | 13.729 |

An extra 160 bytes for 40 IDs saved about 0.33 percentage points of the
baseline. The candidate used 32. The two thresholds are tuning choices for
this workload. Large commands covering most bands can defeat the index.

### LVGL 10 development snapshot

A separate host experiment replayed all 288 sensor fixture command lists
with the original text, colors and zone clips through the standard draw
functions. Both native builds used the software renderer, RGB565, 240 × 320,
16-row strips, four-byte stride alignment and the same Montserrat sizes.
LVGL 9.6.1 and 10-dev at `3c5c764b6`
produced identical bytes across 22,118,400 pixels. All 288 frames matched
the Rust scratch path as well. This tests a full redraw with explicit layer
clipping. The private 9.6 task wrappers were excluded. No 10 firmware was
built and the result says nothing about its timing on a device.

## Matched completion jitter · 2026-12-24

The [frame trace](README.md#matched-frame-timing) build recorded 480 live
inputs on the LCKFB C3, then replayed them four times in ABBA order. Real
I²C sampling continued. The sensor values supplied to TSX repeated, as did
the 480-step simulated tapes. Each corresponding step had the same window
count, pixel count and CRC32 over ordered window geometry and RGB565 bytes.
Both arms averaged 7,306 pixels and 8.43 windows per step. The 160 MHz CPU,
20 MHz SPI clock, resolution, DMA slots and drawing order stayed fixed.

A used the normal start deadlines. B also estimated refresh cost after
damage planning and could hold a light frame before starting its strips.
Each column covers 960 steps including no-damage frames. These timestamps
come from the display task after the last DMA drain.

| Metric | A · deadline | B · split wait |
| --- | ---: | ---: |
| Completions/s | 29.939 | 29.943 |
| Mean absolute deviation from 33.333 ms | 7.901 ms | 6.426 ms |
| Completion gap p95 / p99 | 50.647 / 57.981 ms | 48.533 / 57.523 ms |
| Longest completion gap | 61.968 ms | 61.815 ms |
| Gaps over 35 / 50 ms | 382 / 60 | 351 / 36 |
| Work excluding deliberate hold | 26.222 ms | 26.229 ms |
| Deliberate hold | 0 ms | 1.355 ms |
| Work exceeding 33.333 ms excluding hold | 153 | 154 |

**Why a long gap can follow an on-time start.** Completion spacing equals
start spacing plus the change in work duration. In A, 240 of the 382
long gaps occurred even though the current step took at most 33.333 ms.
For those 382 transitions, mean start spacing was 33.323 ms and mean
completion spacing was 43.177 ms. The previous step averaged 4,673 pixels
in 5.4 windows, the current one 10,020 pixels in 11.5 windows. The table
uses consecutive steps within a block and excludes cross-block comparisons.

| Phase | A mean per step | Change from preceding step on gaps over 35 ms |
| --- | ---: | ---: |
| Producer including sensors | 11.619 ms | +0.006 ms |
| Damage plan | 0.961 ms | +0.262 ms |
| Strip rendering and residual CPU work | 7.470 ms | +5.388 ms |
| Staging copy | 0.700 ms | +0.495 ms |
| Panel submission | 1.754 ms | +1.186 ms |
| Blocking waits including final drain | 2.212 ms | +1.418 ms |
| Ordered window and payload CRC | 1.507 ms | +1.099 ms |

The residual includes estimation, strip traversal and accounting.
Submission averaged 208 µs per window. Intermediate waits averaged
1.575 ms per step and the final drain 0.636 ms. Other CPU work can hide
DMA time. CRC work also overlaps transfers, so subtracting its time cannot
predict an uninstrumented result.

**Keep A as the default.** B held 268 steps and reduced completion jitter
without reducing active work. It added latency between sampling and transfer.
Each arm had 80 steps without a transfer. Counting only consecutive nonempty
completions within each block gives 878 intervals per arm, carrying forward
all intervening time. Gaps over 50 ms fell from 103 to 78 and p99 dropped
from 78.967 to 73.763 ms, but p95 rose from 64.773 to 66.741 ms. Unchanged
content can legitimately need no transfer. Neither interval series measures
physical scanout. The next experiment should isolate strip drawing on
frames with many dirty windows, holding the ordered pixel stream fixed.

The diagnostic and regular ESP-IDF 6.1.1 app images were 616,144 and
614,432 bytes respectively. Only the diagnostic image was installed.
After reporting stopped, 15 complete sensor windows covered 904 intervals
in 30.141 s with all three validity bits and no incomplete reads. This
short live check measures polling cadence only.

## Bounded integer loops · 2026-12-24

This comparison starts with the optimized producer in the next section.
The same [sensor application](tsx/scripts/live.tsx) ran on the same 160 MHz
C3 and 240 × 320 panel. The compiler recognizes a subset of fixed-step loops
and uses integer operations where it can prove the result is exact. Checked
array reads still consult the current length. There are no display-specific
rules in the optimization.

The local comparison firmware used the paired method below. Both producers
received the same sensor words, alternated execution order and emitted
identical commands on all 492 steps. The means exclude 12 warm-up steps.

| Mean per step, 480 pairs | Previous | Integer loops |
| --- | ---: | ---: |
| Attitude region, ms | 4.047 | 3.788 |
| Other work within the poll, ms | 6.723 | 6.919 |
| **Producer poll excluding sensor sampling, ms** | **10.770** | **10.706** |
| Poll plus the shared driver sample, ms | 12.303 | 12.240 |
| Rust allocator calls during poll | 60.44 | 60.44 |
| Drawing commands | 209.90 | 209.90 |

The attitude region took 6.4% less time. Other regions and setup cost
more in this build. The net poll saving was 64 µs (0.59%), ranging from
32 to 97 µs across the eight 60-step group means. The timed host callbacks
alone took 1.013 and 1.089 ms, already included in the poll. Instrumentation
and code placement can affect a difference this small. This run cannot
separate their effects or establish a frame-rate improvement.

After the paired phase the instrumented build ran only the new application.
Across 1,680 completion intervals it averaged 30.010 completions/s, 12.342 ms
in production and 21.923 ms of total work, with 4,743 pixels sent per frame.
Work exceeded 33.333 ms on 107 steps. There were 678 completion gaps above
35 ms, with a maximum of 61.950 ms. These are host completion times. The
30 Hz schedule and changing sensor input limit comparisons across runs.

In a separate RV32IMC Spike command sink, all 32 step signatures matched.
For the same 15 near-level steps used below, mean retired instructions
went from 466,970 to 464,775 with loop lowering, 448,281 with integer
array indices and 436,193 with the remaining arithmetic optimizations
(6.59% less overall). The eight missing-sensor and eight tilted steps
used 6.57% and 8.43% fewer instructions respectively. A separate
[headless loop](../../tests/integration/headless/integers.ts) running
only the first 100-iteration sum returned 5091 with both compilers and
used 61,518 and 26,528 instructions per poll. None of these counts
include panel I/O. The desktop sensor and replay fixtures matched all
2,304 window sequences, submit records and 510 saved images.

The comparison app image was 653,920 bytes. The regular ESP-IDF 6.1.1
app image shrank from 614,688 to 614,400 bytes with the same build options.

After readback verification the regular sensor application started once.
The initial sample was incomplete. Excluding the initial report and the
first reporting window, all 20 windows had all three sensor flags and no
incomplete samples. They covered 1,207 intervals in 40.234 s, about 30
sensor polls/s. The regular image has no paired or completion probes.

## Live TSX producer · 2026-12-24

The producer reads sensors and prepares drawing commands. Damage planning,
rasterization and SPI transfer follow it. We used the same panel, strip
planner, clock and [live TSX entry](tsx/scripts/live.tsx) as the pacing
experiment below. Both builds used binary64 arithmetic, the original
sensor service and the same drawing resolution.

A local comparison build linked the previous and updated standalone Rust
exports as separate applications. Each step read the sensors once, then
passed the same ten raw words to both applications. Each application decoded
the data, built its own service reply and generated its own command lists.
The first producer alternated every frame. Before rendering the new output,
the host checked equality of the six ordered panel lists, including text,
coordinates and RGB colors. All 492 comparisons passed. We excluded 12
warm-up steps and measured eight groups of 60, covering one tape cycle.

| Mean per paired step | Before | After |
| --- | ---: | ---: |
| Shared driver sample, ms | 1.526 | 1.526 |
| Resume through request entry, ms | 0.210 | 0.203 |
| Decode, angles and JSON value construction, ms | 0.852 | 0.857 |
| Reply through frame begin, ms | 0.496 | 0.474 |
| Begin through first panel, ms | 0.835 | 0.725 |
| Attitude region, ms | 4.380 | 4.047 |
| Left and right tapes, ms | 2.099 | 1.728 |
| Heading, ms | 0.488 | 0.422 |
| Lower panel and footer, ms | 2.998 | 2.592 |
| **Producer poll without sampling, ms** | **12.359** | **11.048** |
| **Poll plus shared sample, ms** | **13.884** | **12.574** |
| Rust allocator calls during poll | 119.86 | 60.43 |
| Commands | 209.90 | 209.90 |

The eight group means saved 1.295–1.343 ms per step. Panel boundaries
are the corresponding background commands, so the time includes work
leading up to the next panel. Timers inside the host draw and text callbacks
accounted for 1.044 and 1.112 ms respectively within those totals. They
include instrumentation overhead. The callback measurement did not improve.
The shared driver timer excludes serial logging. This experiment does not
isolate the cost of every allocation or prove that the frame rate increased.

A separate RV32IMC Spike probe held input and host behavior fixed, counted
retired instructions between polls and hashed the submitted commands.
All 32 step signatures matched, including missing sensors and a tilted
input. On the 15 non-startup steps with the same near-level input, mean
instructions fell from 549,326 to 482,084 with checked integer conversion
and shorter coordinate slices, then to 469,525 with direct template
construction and 466,970 with borrowed synchronous text. The probe used
a bounded arena and a command sink. These counts do not predict ESP32
cycles, heap fragmentation or transfer time. Independent desktop checks
matched all 2,304 window sequences and 510 saved images across the sensor
fixture and tiled replay.

Once the comparison finished, the instrumented image ran only the new
producer for 1,680 measured completion intervals. It averaged 29.998
completions/s, 12.714 ms in production and 22.986 ms of total work with
5,355 pixels transferred per frame. Work exceeded 33.333 ms on 113 steps.
688 completion gaps exceeded 35 ms and the longest was 62.146 ms.
The minimum sampled internal heap was 178,424 bytes and the stack
watermark was 67,112 bytes. Different sensor movement changes damage, so
compare producer time with the paired rows above. The regular image is
614,688 bytes, down from 616,992 bytes with the same build options.
The two-application probe (656,672 bytes) is separate from the regular
firmware and its counters are absent from the default build.

After installing the regular build, the first sample was incomplete during
sensor startup. The following 20 complete windows after warm-up covered
1,207 intervals in 40.237 s at 29.997 sensor polls/s with no incomplete
samples. This is a short sensor-cadence check. The regular image does not
report display completion intervals.

## Live TSX pacing · 2026-12-24

An LCKFB C3 at 160 MHz ran the [sensor entry](tsx/scripts/live.tsx)
on a 240 × 320 ST7789 at 20 MHz SPI. Both policies used one
ESP-IDF 6.1.1 comparison image, 16-row clips, two staging slots,
the default strip planner and the same live sensor service. The display
owner timestamped completions after draining the last transfer.
[Reproduction and counters](README.md#live-frame-pacing).

| Clock | Intervals | Completions/s | Mean work ms | Mean producer ms | Work over 33.333 ms | Gaps over 35 ms | Worst gap ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| A · relative delay | 960 | 29.224 | 26.876 | 13.592 | 158 | 416 | 65.090 |
| B · deadline | 960 | 29.957 | 27.180 | 13.615 | 155 | 378 | 62.244 |

Each 480-interval block covered one tape cycle. The four rates in
acquisition order were 29.206, 29.960, 29.955 and 29.242. The deadline
recovered time lost to tick rounding and overruns. Both policies had
long gaps, and the task still missed the work budget on 155 of the 960
deadline steps. Work includes sensor polling, TSX and rendering through
the last transfer. The producer alone includes sampling and generation
of drawing commands. Sensor inputs varied, with 7,424 versus 7,608
transmitted pixels per step on average. These numbers support a pacing
gain. They cannot establish a rendering speedup or panel scanout rate.

Both arms reported the same minimum sampled free internal heap of
178,520 bytes and task stack watermark of 67,576 bytes. The comparison
image was 617,664 bytes. A separate build with the comparison disabled
was 616,992 bytes and used the deadline from startup. Only the comparison
image was measured on the board.

The next 2,640 completion intervals ran on B at 29.986/s. Mean work
was 25.562 ms with 357 work overruns. The worst gap was 62.350 ms.
This tail transferred fewer pixels per frame (6,343) and is excluded
from the paired result. The independent sensor log included incomplete
startup readings, then 75 complete reporting windows spanning 4,503
frames with all three validity bits set and no incomplete reads. The
155-second capture covers startup and short-term behavior only.

## Earlier experiments

The following measurements predate the move from [rs_lvgl](https://github.com/umbrella22/rs_lvgl/tree/v0.17.0/examples/c3-pfd).
They describe specific builds and replay inputs. See the [current guide](README.md)
to repeat checks before attributing a result to a new compiler or firmware.

## Tiled transfer experiment

On 2026-12-23 a separate comparison firmware ran on the LCKFB C3
with a 240 × 320 RGB565 ST7789, 20 MHz SPI, 16-row clips, two staging
slots and one pending DMA transfer. All modes collected tile metadata.
The baseline kept the original windows. Crop tightened their bounds.
Split also tried one vertical cut. Keep the baseline on this board.

| Software completions/s | Baseline | Crop | Split |
| --- | ---: | ---: | ---: |
| Rust cruise | 28.34 | 28.00 | 27.87 |
| Rust aerobatics | 19.22 | 18.56 | 18.23 |
| TSX cruise | 26.97 | 26.36 | 26.28 |
| TSX aerobatics | 18.03 | 17.45 | 17.17 |

Each rate covers 92 adjacent intervals in forward and reverse passes
after the first refresh of each scene. It includes pacing and the last
DMA drain. It does not measure optical refresh. A repeat TSX baseline
gave 26.96 and 18.03 completions/s. A separate pass matched host CRCs,
pixel counts and window counts for 2,016 frames. In 50 of 188 active
scene steps the split policy sent identical windows but still added
0.950 ms on average in TSX. The pixel cost model below omits that work.

### Host cost model

The optional [planner](native/src/damage/tiles.rs)
stores the local bounds of changed commands in 15 × 20 tiles, each
16 × 16 pixels. This costs 600 bytes per damage record. Two temporary
arrays of 15 areas total 480 bytes in source. Actual stack high water
on C3 is unknown. Planning requires no heap allocation or previous
framebuffer. Each original outgoing window is tightened, then split
vertically at most once if that saves **more than 500 additional pixels**.
This example uses an opaque background and its own conservative damage
bounds. The full antialiasing clip is rendered before the outgoing crop.

Three [host replays](README.md#optional-tiled-transfer-experiment) each
matched all 2,016 reference images across seven modes. An independent
shadow reconstructed from the outgoing rectangles also matched. The
default build retained the previous window sequence. The opt-in RV32IMC
release linked with ESP-IDF 6.1.1, producing a 594,800-byte application
image. The comparison firmware above used a separate build.

| TSX 6 subset | Mean pixels, default → tiled | Mean windows, default → tiled | Modeled cost reduction |
| --- | ---: | ---: | ---: |
| Historical late cruise steps | 19,576 → 17,609 | 17.09 → 18.91 | 3.76% |
| Cruise or wireframe | 16,243 → 15,075 | 14.28 → 15.40 | 2.58% |
| Aerobatics | 29,074 → 26,072 | 22.11 → 25.26 | 3.56% |
| Warning | 10,650 → 10,289 | 12.77 → 12.94 | 1.62% |
| Hold, three changed steps | 10,560 → 9,503 | 5 → 5 | 8.10% |
| Forced full | 76,800 → 76,800 | 20 → 20 | 0% |

Each scene excludes its first step. The late subset reuses the 44
work misses from the earlier forward and reverse passes below, including
repeated step indices. Cost is pixels + 500 × windows. It excludes CPU
planning, DMA overlap and scheduling. A separate crop-only control
saved 3.56% of pixels on that subset without adding windows. Compared
with that control, the chosen splits saved 55,860 pixels for 80 extra
windows. The two fixed plans break even at 698.25 pixel times per extra
window. Measure that overhead on the driver before enabling splitting.

## Staging and horizon comparison · 2026-12-23

One boot on a 160 MHz LCKFB C3, ST7789, SPI at 20 MHz, 240 × 320
RGB565, 16-row strips, ESP-IDF 6.1.1 and LVGL 9.6.1. See the
[mode definitions and replay procedure](README.md). All seven modes
use the same split windows, antialiasing and short-line kernel. All
TSX modes retain panels and rates. TSX 4 is the previous TSX 6 control.

### Completion rate after DMA drain

The table pools light forward and reverse passes by elapsed time.
Each pass excludes the initial full refresh from each 48-step scene.
There are 94 work samples and 92 adjacent completion intervals per cell.
An interval includes RTOS pacing. A miss exceeds 33,333 µs. The last
three columns describe mode 6. Hold has only six updates in 94 steps
and is excluded from the rate comparison.

| Scene | Rust 0 | Rust 1 | Rust 2 | TSX 3 | TSX 4 | TSX 5 | TSX 6 | p95 work ms | Work misses | Interval misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Cruise | 28.35 | 28.53 | 28.70 | 26.88 | 27.01 | 27.20 | 27.48 | 47.26 | 44 | 56 |
| Aerobatics | 18.81 | 19.19 | 19.73 | 17.51 | 17.70 | 18.03 | 18.47 | 62.33 | 94 | 92 |
| Warning | 28.84 | 29.01 | 29.39 | 28.13 | 28.22 | 28.38 | 28.58 | 40.73 | 22 | 52 |
| Wireframe | 28.73 | 29.01 | 29.02 | 27.47 | 27.68 | 27.95 | 27.95 | 45.64 | 36 | 52 |
| Forced full | 11.75 | 12.14 | 12.15 | 11.17 | 11.32 | 11.66 | 11.68 | 86.47 | 94 | 92 |

### Mean work per step, ms

Each column includes command generation through the last transfer.
The first TSX pair isolates the 6 KiB coverage cache. Compare 0 → 1
and 4 → 5 for the second staging slot, then 1 → 2 and 5 → 6 for the
single horizon mask. All modes reserve both slots and the cache.

| Scene | Rust 0 | Rust 1 | Rust 2 | TSX 3 | TSX 4 | TSX 5 | TSX 6 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Cruise | 30.32 | 29.86 | 29.02 | 33.87 | 33.60 | 33.14 | 32.30 |
| Aerobatics | 52.21 | 51.19 | 49.82 | 56.26 | 55.62 | 54.61 | 53.23 |
| Warning | 25.44 | 25.17 | 23.84 | 28.58 | 28.42 | 28.18 | 26.83 |
| Wireframe | 28.72 | 28.15 | 28.15 | 32.25 | 31.93 | 31.35 | 31.35 |
| Forced full | 84.53 | 81.91 | 81.77 | 89.00 | 87.83 | 85.21 | 85.05 |

### What the instrumentation changes

The first pass also times individual kernels and computes a payload CRC.
The additional staging slot can hide part of that checksum cost. Compare
the profiled and light deltas before predicting a benefit outside the
benchmark. Triangle time includes both the new mask and remaining
software triangles. Blocking SPI covers submission and waiting.

| Profiled cruise, ms | Work | Build | Plan | Draw | Blocking SPI | CRC | Triangle |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 34.52 | 4.29 | 1.19 | 15.52 | 8.27 | 3.30 | 1.89 |
| 1 | 32.56 | 4.28 | 1.19 | 14.91 | 6.95 | 3.31 | 1.84 |
| 2 | 31.69 | 4.28 | 1.19 | 14.00 | 7.07 | 3.31 | 1.50 |
| 3 | 37.72 | 7.47 | 1.29 | 15.71 | 8.04 | 3.30 | 1.75 |
| 4 | 37.42 | 7.46 | 1.29 | 15.19 | 8.24 | 3.29 | 1.88 |
| 5 | 35.86 | 7.47 | 1.29 | 14.93 | 6.95 | 3.31 | 1.85 |
| 6 | 34.98 | 7.47 | 1.29 | 14.01 | 7.07 | 3.31 | 1.51 |

### Decisions and limits

- **P23.** Light mode 6 cruise reached 27.48 completions/s, yet 44 of
  94 work samples exceeded budget. Those steps averaged 19,576 pixels
  in 17.09 windows versus 13,310 in 11.80 on the other 50 steps.
  This correlation makes damage grouping worth testing next. Even
  native mode 2 missed 20 work deadlines. Neither sustained 30 Hz.
- **P24.** One extra 7,680-byte staging slot saved 0.46 ms per light
  cruise step for both producers and 2.62 ms for TSX forced full.
  Profiled TSX cruise saved 1.56 ms overall, including 1.29 ms less
  blocking SPI. Keep this a driver choice. The bus-only replay of
  twenty 240 × 16 strips took 64.29 ms.
- **P25.** The ground mask saved 0.84 ms in TSX cruise and 1.37 ms in
  aerobatics. Wireframe showed no material difference. This shortcut
  relies on scene geometry and private software renderer interfaces.
  The separate short-line cache saved only 0.27 ms in TSX cruise.
- **P26.** Light cruise took 3.28 ms more for TSX than Rust on the
  same backend. In hold, TSX averaged 1.59 ms across all steps versus
  5.08 ms for Rust. Changed steps averaged 16.08 and 17.27 ms
  respectively. The [scalar projection tests](tsx/README.md) measured
  a separate compiler experiment. They did not alter this firmware.

All 2,016 profiled steps matched host pixel-stream CRCs and transfer
counts. All 4,032 light steps matched counts. The 42 distinct EmbedScope
events matched the heap and frame records. Minimum reported internal
free heap was 172,640 bytes. These are short, paced completion samples
from one boot. They do not verify optical scanout, thermal endurance
or performance on another target.

## Combining retained TSX, split DMA and line coverage · 2026-12-23

One fixed-order boot of the earlier seven modes, LCKFB C3
at 160 MHz, 20 MHz SPI, 240 × 320 RGB565, 16-row strip, ESP-IDF 6.1.1,
LVGL 9.6.1, size-optimized RV32IMC. Each scene starts with a full frame.
Exclude it from timings. Work includes CRC and the final DMA drain.
Completions/s include pacing over 46 intervals. A miss exceeds 33,333 µs.
Earlier sections have independent mode numbers.

| Scene | Rust 0 | Rust 1 | Rust 2 | TSX 3 | TSX 4 | TSX 5 | TSX 6 | 6 p95 work ms | 6 work misses /47 | 6 interval misses /46 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Cruise | 25.85 | 26.90 | 27.11 | 23.55 | 24.25 | 24.48 | 25.65 | 52.80 | 28 | 29 |
| Aerobatics | 16.07 | 16.83 | 17.11 | 14.96 | 14.94 | 15.27 | 16.16 | 71.26 | 47 | 46 |
| Warning | 27.92 | 28.43 | 28.43 | 26.56 | 27.09 | 27.00 | 27.83 | 45.04 | 12 | 23 |
| Wireframe | 26.58 | 27.65 | 27.72 | 24.17 | 24.63 | 24.98 | 26.25 | 51.51 | 28 | 29 |
| Forced full | 9.61 | 9.90 | 10.01 | 9.10 | 9.32 | 9.32 | 9.69 | 103.89 | 47 | 46 |

### Cruise by phase, mean ms per step

| Mode | Work | Build | Plan | Draw | Blocking SPI | CRC | Other I/O |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | 36.29 | 4.31 | 1.17 | 17.78 | 7.51 | 3.32 | 2.20 |
| 1 | 33.82 | 4.30 | 1.18 | 15.09 | 7.95 | 3.32 | 1.97 |
| 2 | 33.51 | 4.30 | 1.18 | 14.58 | 8.14 | 3.32 | 1.98 |
| 3 | 41.69 | 9.99 | 1.24 | 17.48 | 7.48 | 3.32 | 2.18 |
| 4 | 39.90 | 7.48 | 1.20 | 17.83 | 7.30 | 3.84 | 2.24 |
| 5 | 39.24 | 7.49 | 1.28 | 17.48 | 7.49 | 3.32 | 2.18 |
| 6 | 36.71 | 7.49 | 1.28 | 14.52 | 8.13 | 3.32 | 1.97 |

### Line and triangle costs

| Scene | Line ms, 0 / 1 / 2 | Triangle ms, 0 / 1 / 2 | Draw ms, 0 / 1 / 2 | 2 hits / eligible | TSX 5 → 6 work saved ms |
| --- | --- | --- | --- | --- | --- |
| Cruise | 6.15 / 4.68 / 4.01 | 1.86 / 1.86 / 2.01 | 17.78 / 15.09 / 14.58 | 918 / 1386 | 2.52 |
| Aerobatics | 11.85 / 10.38 / 9.31 | 3.63 / 3.56 / 3.59 | 33.48 / 30.68 / 29.64 | 1682 / 3478 | 3.52 |
| Warning | 6.94 / 6.36 / 5.95 | 2.07 / 2.04 / 2.20 | 15.78 / 14.22 / 14.01 | 526 / 743 | 2.46 |
| Wireframe | 6.68 / 4.70 / 4.04 | 0.29 / 0.41 / 0.50 | 15.97 / 13.06 / 12.51 | 918 / 1386 | 2.92 |
| Hold | 0.00 / 0.00 / 0.00 | 0.00 / 0.00 / 0.00 | 0.51 / 0.51 / 0.51 | 14 / 60 | 0.00 |
| Forced full | 11.08 / 7.90 / 6.28 | 2.13 / 2.27 / 2.29 | 57.52 / 52.46 / 50.95 | 2468 / 3755 | 4.20 |

Line time measures the stock software line call in mode 0 and the
local mask path in modes 1 and 2. Triangle time measures LVGL software
triangles. Both are included in draw. Hold has only three steps with
pixel transfers, all on the tapes. Cache counts cover all 48 steps,
including the initial full frame. Each batch starts with a cold cache.


### What to keep

- **P19.** The merged and split retained TSX paths submit the same
  29,414 commands across the six timed batches. Moving from mode 4 to
  mode 5 saves 0.66 ms per cruise step, including 0.52 ms less checksum
  work. Blocking SPI grows by 0.18 ms. The smaller pixel payload also
  changes the cost of profiling, so repeat without CRC before choosing
  a production policy. Warning changes from 27.09 to 27.00 completions/s.
- **P20.** Specializing one-pixel strokes while retaining LVGL's edge
  masks saves 2.47 ms of cruise work from mode 0 to 1. The triangle
  path stays unchanged as a control. At 3.63 ms per aerobatic step in
  mode 0, triangles were a smaller cost than lines at 11.85 ms. This
  specialized backend relies on pinned private LVGL interfaces.
- **P21.** Relative coordinates allow short lines to share coverage
  across translations. Host cruise hits increased from 237 to 918 on
  1,386 lookups compared with the preliminary absolute-coordinate cache.
  The latter used an 80-byte coverage limit versus 84 bytes here.
  The final cache saves another 0.31 ms of work in cruise and 0.83 ms
  in aerobatics over mode 1. Keep this an explicit RAM trade. The ELF
  reserves 6,144 bytes for masks and keys. Minimum reported internal
  free heap was 180,320 bytes, and minimum reported stack
  headroom was 66,984 bytes. The largest free block never dropped
  below 114,688 bytes at the sampled boundaries.
- **Combined.** With identical ordered windows, mode 6 completes 8.95%
  more cruise frames per second than full TSX mode 3. Work misses drop
  from 41 to 28, interval misses from 45 to 29. Even native mode 2
  misses 24 work budgets in cruise. No steady 30 Hz claim is justified.
  The TSX demo continues in mode 6. P22 is a separate host test.

### When DMA ordering helps

A general correctness rule is to wait for the **last** DMA read of a
buffer before reusing it. In this driver the renderer can immediately
reuse the scratch strip because it copied the pixels to separate DMA
storage. The next upload must wait before changing that storage.

The ordering result is conditional. For a single staging buffer, let
two disjoint pieces take A and B microseconds of payload time, with
A ≤ B. The first must finish before staging the second. If the next
strip takes R microseconds to render, sending the shorter piece first
can save `min(B, R) - min(A, R)` versus sending the longer one first.
This assumes the same transfer costs in either order and ignores
scheduling and setup overhead. There is no advantage if R ≤ A or
there is no work left to overlap.

Replaying the previous comparison's 66 reordered cruise pairs at 20 MHz
gives an ideal payload-only difference of 0.814 ms per step with enough
overlap. The observed difference in blocking time was 0.816 ms. For
59 aerobatic pairs the corresponding values were 1.206 and 1.176 ms.
At 40 MHz the cruise estimate falls to 0.407 ms with sufficient overlap.
Only 20 MHz was measured. These estimates compare two orders of the
same windows. They say nothing about whether splitting a window pays
for the extra commands. Modes 4 and 5 test the combined policy here.

A queued controller, a scan-synchronized panel or a framebuffer with
continuous scanout needs its own scheduling tests. Never reorder
overlapping draws or break a panel's transaction order. Keep DMA
lifetime and completion explicit in the shared API. The decision to
split or reorder belongs to the driver.

### Verification

Three consecutive host runs checked 2,016 steps each against full RGB565
redraws and all 1,152 TSX command lists against Rust. Another three runs
switched between full and retained modes on one TSX instance for 3,456
steps each. A separate line test compared both paths with stock LVGL
for 2,500 input combinations, including reversed and degenerate lines,
color changes, partial clips, translations and a padded stride.

One paced combined deployment passed byte-for-byte readback. The 2,016
target steps matched the host's pixel counts, ordered payload CRCs and
transfer counts. All 42 backend summaries, 24 submission summaries and
42 distinct EmbedScope events matched. Altered CRCs, invalid counters
and phase totals were rejected. The board reported `PFD_DONE TSX_LIVE`
after draining the first demo frame. This short run does not establish
unprofiled performance, optical frame rate, tearing or endurance.

A [separate compiler experiment](tsx/README.md) checked whether
computed values can skip native node construction. It used desktop
traces and host execution of static exports. The board application
continues to use the existing display v1 producer.

## Retained TSX panels and DMA order · 2026-12-23

One fixed-order boot on the LCKFB ESP32-C3 with the previous seven modes.
160 MHz, SPI 20 MHz, 240 × 320 RGB565, 16-row software strip, ESP-IDF
6.1.1, LVGL 9.6.1, RV32IMC size-optimized release. Exclude the initial
full step from each batch. Completion rates use 46 intervals including
pacing. Work uses 47 steps including CRC and final DMA wait. A miss
exceeds 33,333 µs. Historical sections below use their own mode numbers.

| Scene | Rust (0) /s | Full TSX (3) /s | Panels (4) /s | Panels + rates (6) /s | Mode 6 p95 work ms | Mode 6 work misses /47 | Mode 6 interval misses /46 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Cruise | 25.98 | 23.56 | 24.05 | 24.48 | 57.98 | 29 | 31 |
| Aerobatics | 15.95 | 14.80 | 15.14 | 15.13 | 76.37 | 47 | 46 |
| Warning | 28.12 | 26.90 | 27.28 | 27.30 | 47.01 | 15 | 28 |
| Wireframe | 26.39 | 23.97 | 24.43 | 24.85 | 57.64 | 28 | 30 |
| Forced full | 9.77 | 9.24 | 9.33 | 9.42 | 107.05 | 47 | 46 |

### Cruise by phase in milliseconds

| Mode | Mean work | Build | Plan | Draw | Blocking SPI | CRC | Other I/O | Completed/s |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | 36.11 | 4.25 | 1.11 | 17.63 | 7.22 | 3.83 | 2.07 | 25.98 |
| 1 | 35.91 | 4.24 | 1.18 | 17.00 | 8.15 | 3.31 | 2.03 | 25.77 |
| 2 | 35.08 | 4.24 | 1.18 | 17.00 | 7.34 | 3.30 | 2.02 | 26.36 |
| 3 | 41.75 | 10.08 | 1.16 | 17.41 | 7.21 | 3.83 | 2.06 | 23.56 |
| 4 | 40.34 | 8.72 | 1.12 | 17.40 | 7.21 | 3.83 | 2.06 | 24.05 |
| 5 | 39.59 | 8.73 | 1.20 | 16.99 | 7.35 | 3.30 | 2.02 | 24.38 |
| 6 | 39.31 | 7.60 | 1.20 | 17.41 | 7.21 | 3.83 | 2.06 | 24.48 |

### TSX producer results

| Scene | Commands, 3 / 4 / 6 | Mean build ms, 3 / 4 / 6 | Mean planning ms, 3 / 4 / 6 | Allocations per 48 steps, 3 / 4 / 6 |
| --- | --- | --- | --- | --- |
| Cruise | 9497 / 7717 / 5414 | 10.08 / 8.72 / 7.60 | 1.16 / 1.12 / 1.20 | 4085 / 3048 / 2484 |
| Aerobatics | 10358 / 8381 / 8381 | 11.07 / 9.70 / 9.72 | 1.48 / 1.43 / 1.45 | 2801 / 2483 / 2483 |
| Warning | 7195 / 4708 / 4708 | 8.73 / 6.64 / 6.64 | 0.98 / 0.93 / 0.94 | 3843 / 2505 / 2505 |
| Wireframe | 9450 / 7670 / 5367 | 9.97 / 8.65 / 7.51 | 1.10 / 1.06 / 1.14 | 4066 / 3052 / 2488 |
| Hold | 9846 / 130 / 130 | 9.98 / 0.67 / 0.70 | 0.51 / 0.14 / 0.15 | 3924 / 186 / 186 |
| Forced full | 9497 / 7717 / 5414 | 10.07 / 8.73 / 7.60 | 0.16 / 0.16 / 0.23 | 4060 / 3046 / 2482 |

### What changed

P16 retains the host's drawing commands for omitted opaque panels.
P17 checks dependencies before submitting TSX commands. In cruise, modes
3 and 6 have identical output windows. The latter submits 43.0% fewer
commands and spends 24.6% less time building them. Mean work drops by
2.44 ms (5.8%). Completions increase by 3.9%. Work misses fall from 43
to 29 and interval misses from 43 to 31. Draw and blocking SPI time
barely move. This still misses the 30 Hz target. The previous firmware
measured 23.40 completions/s with different damage and producer code.
Use mode 3 for the matched comparison.

Hold sends pixels on only three of 47 steps. Mean work on the other
44 drops from 10.57 to 0.72 ms. On the three updates it drops from
27.62 to 20.09 ms. Reporting the paced loop frequency as frame rate
would count idle work as screen updates.

Across six scenes, the producer submits 55,843 / 36,323 / 29,414
commands in modes 3 / 4 / 6. Rust allocation requests fall from 22,779
to 12,628 between modes 3 and 6. Both cruise batches end with 42,167
live requested bytes and peak at 42,190. This saves allocation traffic
without shrinking the observed peak. The minimum reported internal heap
free, largest free block and UI task stack headroom across the run are
186,480, 114,688 and 66,984 bytes respectively.

P18 changes transfer order on 17 cruise steps. Across all 47 steps,
mode 2 saves 0.82 ms of blocking SPI and 0.83 ms of work over mode 1.
In aerobatics, order changes on 34 steps and saves 1.17 ms of work
on average across the batch. There is no order change in hold or
forced full. For TSX, mode 5 leads in aerobatics at 15.54 completions/s.
Mode 6 leads in cruise and remains the live demo. No mode combines
mode 6's retained rates with mode 5's split transport. Measure that
combination before projecting gains. Aerobatics still spends 32.74 ms
drawing in mode 6, leaving little budget even before transfer and build.

### Reading these comparisons

Modes 0, 3, 4 and 6 use identical output windows. In modes 3–6 the
same TSX application queries the local host once per cycle. The full
submission control includes the signal bookkeeping. Mode 4 elides
unchanged panels. Mode 6 also retains the rates commands within the
instrument panel. Restoration is charged to planning. Command counts
measure the producer before restoration. Allocation counts include the
initial full step. Each frame still constructs a complete ordered
display list on the host side before drawing.

Mode 1 and mode 2 send the same sets of rectangles. Mode 2 sends
the narrower part of a split strip first, giving the second part a
chance to overlap the next render. The final transfer always drains.
Only compare mode 1 to mode 2 to isolate that order change. Mode 5 also
changes the damage policy relative to mode 4.

This probe does not change the general display contract. TSX performs
explicit dependency comparisons, while the compiler provides memoized
captions. The PFD-specific retention agreement is described in the
[TSX guide](tsx/README.md). None of these numbers establish automatic
dependency tracking for arbitrary business code or native widgets.

### Where these optimizations belong

- A Rust display API can expose damage bounds, actual stride, buffer
  lifetime and completion. A driver can choose an order for disjoint
  writes when scanout and synchronization permit it. The driver still
  owns the DMA buffer until completion. This experiment cannot justify
  reordering arbitrary LVGL operations.
- An EmbedTS compiler could track dependencies of pure paint fragments
  with stable identity and a bounded cache per owner. It must preserve
  signal writes, events, effects and presentation order. If dependencies
  are unknown, submit the full list. If a lease, layout, font, clipping
  or style changes, invalidate the affected cache before reuse.
- The ten-command prefix and the even-step chart update are local facts
  about this dashboard. A general implementation would need explicit
  fragment boundaries and a full fallback. The current example treats a
  broken negotiated layout as a test failure.

### Verification and limits

Three serial host runs compared all 2,016 steps against full redraws
per run, including 1,152 TSX steps checked against native commands.
Three additional host runs each exercised 3,456 steps, switching the
same TSX instance between full and retained modes at cycle boundaries.
All comparisons matched. The C3 image passed byte-for-byte readback.
All 2,016 target payload CRCs, pixel and transfer counts matched host
expectations. All 42 backend summaries, 24 TSX submission summaries
and 42 distinct EmbedScope metrics agreed. UART decoding recovered
2,629 distinct records with two duplicate copies each and no rejects.
Altered phase totals, counts, backend status and payload CRCs failed
the offline checks as expected.

The board reported `PFD_DONE TSX_LIVE` after the first unprofiled
demo frame drained. This single fixed-order run does not measure
unprofiled cadence, panel scanout, visible tearing or endurance.

## Bounded damage and caption rendering · 2026-12-23

One fixed-order boot of the earlier seven-mode comparison on
the LCKFB ESP32-C3, 160 MHz, SPI 20 MHz, 240 × 320 RGB565, ESP-IDF
6.1.1, LVGL 9.6.1, size-optimized RV32IMC. The numbers below use this
boot only. Earlier tables have their own mode numbers. Each group
has 48 steps. Exclude the initial full frame. Completion rate uses 46
intervals with pacing. Work includes checksums and the last DMA wait.

| Scene | Control (0) /s | Damage (1) /s | Combined Rust (5) /s | TSX (6) /s | Rust / TSX p95 work ms | Work misses /47 (5, 6) | Interval misses /46 (5, 6) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Cruise | 23.80 | 23.63 | 25.39 | 23.40 | 54.20 / 59.52 | 26, 38 | 29, 41 |
| Aerobatics | 15.22 | 15.19 | 15.78 | 14.81 | 72.09 / 75.79 | 47, 47 | 46, 46 |
| Warning | 27.60 | 27.29 | 27.78 | 26.66 | 44.75 / 49.49 | 14, 16 | 25, 27 |
| Wireframe | 24.26 | 24.11 | 26.00 | 24.04 | 52.26 / 57.50 | 24, 34 | 28, 35 |
| Forced full | 9.53 | 9.53 | 9.63 | 9.17 | 103.86 / 109.05 | 47, 47 | 46, 46 |

### Cruise by phase in milliseconds

| Mode | Work | Build | Plan | Draw | Blocking SPI | CRC | Other I/O | Completed/s |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | 40.85 | 4.33 | 1.06 | 22.30 | 7.22 | 3.82 | 2.11 | 23.80 |
| 1 | 41.14 | 4.32 | 1.14 | 21.92 | 8.39 | 3.31 | 2.06 | 23.63 |
| 2 | 37.49 | 4.32 | 1.06 | 19.30 | 7.01 | 3.82 | 1.98 | 25.42 |
| 3 | 40.27 | 4.32 | 1.06 | 21.50 | 7.44 | 3.82 | 2.12 | 24.05 |
| 4 | 36.57 | 4.32 | 1.06 | 18.22 | 7.18 | 3.82 | 1.97 | 25.80 |
| 5 | 36.75 | 4.32 | 1.14 | 17.84 | 8.25 | 3.30 | 1.91 | 25.39 |
| 6 | 41.87 | 9.40 | 1.17 | 17.84 | 8.25 | 3.29 | 1.91 | 23.40 |

### TSX producer intervals in milliseconds

| Scene | Setup | Attitude | Speed | Altitude | Heading | Instruments | Footer | Total |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Cruise | 0.97 | 3.67 | 0.91 | 0.94 | 0.41 | 2.29 | 0.21 | 9.40 |
| Aerobatics | 1.40 | 3.83 | 1.05 | 1.12 | 0.41 | 2.42 | 0.27 | 10.51 |
| Warning | 1.15 | 3.23 | 0.93 | 0.71 | 0.39 | 1.54 | 0.19 | 8.13 |
| Wireframe | 0.97 | 3.60 | 0.91 | 0.93 | 0.42 | 2.28 | 0.21 | 9.32 |
| Hold | 0.97 | 3.80 | 0.88 | 0.76 | 0.41 | 2.22 | 0.22 | 9.26 |
| Forced full | 0.97 | 3.67 | 0.91 | 0.94 | 0.41 | 2.28 | 0.21 | 9.40 |

### What changed on this board

The strongest cruise configuration here was mode 4. The 16 px caption
atlas alone (0 → 2) saved 3.36 ms of work. Early off-strip line
rejection and bounding square fills alone (0 → 3) saved 0.58 ms.
Together (0 → 4) they lowered work from 40.85 to 36.57 ms. The
comparison includes the same instrumented SPI transport throughout.

The damage policy cut cruise traffic by 13.8%, but its extra windows
cost time. With the other improvements in place (4 → 5), mean blocking
SPI rose from 7.18 to 8.25 ms as CRC time fell from 3.82 to 3.30 ms.
Mean work rose by 0.18 ms. In aerobatics the same policy reduced work
from 62.61 to 62.34 ms. These small differences need repeated boots.
Prefer the simpler mode 4 policy for a follow-up cruise control.
The flashed TSX path uses mode 5, so its direct Rust comparison is
mode 5. No TSX plus mode 4 rate was measured.

### Transfer policy and rendering

Each of 20 bands stores two horizontal spans in the detailed damage
pass (320 bytes of span data on RV32). Raster clips stay unchanged for
slanted lines. The additional crop uses only the two command lists.
The C3 has no previous RGB565 frame. An interior gap needs to save at
least 500 pixels to split a transfer. The first transfer must drain
before the second can reuse staging.

| Scene | Control pixels / windows | Numeric bounds only, host | Numeric bounds and gap |
| --- | ---: | ---: | ---: |
| Cruise | 18,841 / 12.32 | 17,712 / 12.21 | 16,243 / 14.28 |
| Aerobatics | 36,456 / 15.79 | 34,600 / 15.89 | 29,074 / 22.11 |
| Warning | 14,004 / 10.53 | 13,264 / 10.53 | 10,650 / 12.77 |
| Hold, three changes | 11,845 / 5 | 10,560 / 5 | 10,560 / 5 |

A separate host replay reordered each split pair to send its smaller
side first. The window sets and final pixels matched. For nonfinal
pairs the first payload averaged 1,972 pixels in cruise and would fall
to 954. At 20 MHz the difference is 0.81 ms of payload time potentially
overlapped with subsequent drawing. Total bytes stay the same. Only
left-first ran on the device. Neither this estimate nor the host-only
numeric bounds column describes measured device latency.

### Producer and memory changes

TSX now calculates fixed tick endpoints once and reuses adjacent chart
endpoints. The host checks all 288 TSX command lists against native Rust
before rendering. The producer intervals run from one panel's background
command to the next. They include the simulation, formatting, SDK calls
and time spent appending commands. They do not isolate the cost of the
language runtime. The first frame, including TSX initialization, is
excluded from steady-state timing.

The previous stroke cache was removed. The linked digit banks and
strides take 2,140 bytes. The new caption atlas takes 3,240 bytes
including pair advances and alignment. Together they use 5,016 fewer
bytes than the previous caches. The target retains one 480-byte idle
LVGL display row instead of two 7,680-byte buffers. The dedicated
7,680-byte scratch strip and 7,680-byte DMA buffer remain. This is
19,896 bytes less storage for those specific objects. All modes pay for
the same allocations. Overall heap headroom also depends on other
linked code and runtime state.

### Verification and limits

Three unchanged host runs verified full redraws, incremental frames,
TSX commands and ordered transfers. All 2,016 C3 payload CRCs, pixel
counts and flush counts matched. All 42 backend summaries agreed with
the host. All copies of 2,479 distinct records passed CRC and 126
EmbedScope packets decoded into 42 matching events. Each of the seven
TSX phase counters contributed 47 samples per scene and their summed
duration equaled the measured producer time. The internal heap low
water mark was 186,480 bytes. Minimum reported task stack headroom was
67,800 bytes. Replaying 20 full-width strips took 64.229 ms.

In cruise the attitude and lower instrument intervals together account
for 5.96 of 9.40 ms of TSX command preparation. Even a hold step
regenerates commands. The next useful control is to retain unchanged
panels while updating the attitude independently. Preserve painter
order, delete stale commands and compare every output pixel. The
current demo still uses one display v1 stream.

One boot cannot establish repeatability. Instrumented completion
rates exclude reporting between scenes and include CRC. The first
subsequent TSX demo frame drained successfully. Its ongoing rate,
optical quality, tearing and endurance were not measured.

## Standalone software strips · 2026-12-23

One fixed-order boot of the previous comparison on
the LCKFB ESP32-C3, 160 MHz, SPI 20 MHz, 240 × 320 RGB565, ESP-IDF
6.1.1, LVGL 9.6.1, size-optimized RV32IMC. The numbers below use this
boot only. Earlier tables have their own mode numbers. Each group
has 48 steps. Exclude the initial full frame. Completion rate uses 46
intervals with pacing. Work includes checksums and the last DMA wait.

| Scene | LVGL screen (0) /s | Scratch (1) /s | Combined Rust (5) /s | TSX (6) /s | Rust / TSX p95 work ms | Work misses /47 (5, 6) | Interval misses /46 (5, 6) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Cruise | 12.92 | 24.08 | 24.15 | 21.31 | 57.28 / 63.70 | 34, 47 | 33, 46 |
| Aerobatics | 9.21 | 15.23 | 15.39 | 14.00 | 73.05 / 79.76 | 47, 47 | 46, 46 |
| Warning | 15.45 | 27.71 | 27.84 | 26.45 | 44.63 / 50.58 | 13, 17 | 24, 24 |
| Wireframe | 13.23 | 24.44 | 24.51 | 21.73 | 57.07 / 63.44 | 34, 44 | 33, 44 |
| Forced full | 6.47 | 9.33 | 9.56 | 9.01 | 104.74 / 111.40 | 47, 47 | 46, 46 |

### Cruise by phase in milliseconds

| Mode | Work | Build | Plan | Draw | Blocking SPI | CRC | Other I/O | Completed/s |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | 76.74 | 4.30 | 1.58 | 55.43 | 7.91 | 3.85 | 3.69 | 12.92 |
| 1 | 40.02 | 4.29 | 0.98 | 21.05 | 7.51 | 3.81 | 2.38 | 24.08 |
| 2 | 40.19 | 4.29 | 0.98 | 21.17 | 7.54 | 3.81 | 2.39 | 23.99 |
| 3 | 39.82 | 4.29 | 0.98 | 21.13 | 7.49 | 3.81 | 2.11 | 24.18 |
| 4 | 40.10 | 4.29 | 0.98 | 21.11 | 7.51 | 3.81 | 2.39 | 24.09 |
| 5 | 39.90 | 4.29 | 0.98 | 21.20 | 7.48 | 3.81 | 2.13 | 24.15 |
| 6 | 46.22 | 10.63 | 0.98 | 21.18 | 7.48 | 3.81 | 2.13 | 21.31 |

### What the comparison isolates

- Modes 0 and 1 issue the same 6,238 direct commands, 544 digit labels
  and 599 transfers over the cruise batch. The standalone layer removes
  screen traversal, root drawing and normal refresh and flush machinery
  together. It still calls LVGL software kernels. The difference does
  not isolate a single LVGL function or establish a generic widget gain.
  Draw excludes damage planning and measured I/O. It includes CPU work
  concurrent with DMA. Other I/O includes copying, conversion and callback
  overhead.
- Merging tape windows mattered most on hold. Only three steps sent
  pixels. Their mean work fell from 23.73 ms (mode 2) to 21.08 ms (1).
  Cruise changed by only 0.17 ms. Packed byte swaps alone reduced
  cruise other I/O from 2.38 to 2.11 ms (1 → 3). The original scalar
  path handles rows without word alignment and a final odd pixel.
- Changing the raster clip was unsafe for image equivalence. An 8-row
  split changed pixel (155, 263) on the initial cruise frame. Keeping
  16 rows only for the lower instruments still changed two attitude
  pixels on step 6. A 32-row paired clip changed one pixel on step 12.
  All three candidates were rejected before flashing.
- The linked A8 digit data and strides occupy 2,140 bytes. The 48 stroke
  entries occupy 8,256 bytes. Combined they fit within the previous
  10,400-byte digit cache. The scratch layer separately reserves 7,680
  bytes on the 81,920-byte task stack. All modes share the same binary
  and allocations, including both LVGL buffers.

### Offline traffic estimate

[Reference frame analysis](tools/traffic.py) counts 2,272 changed pixels
per cruise step against 18,841 sent. Cropping to one exact bounding box
per window would send 14,168 pixels. With a hypothetical 350 pixel-time
penalty per window, splitting along one axis would send 7,530 pixels
across 21.57 windows instead of 12.32. This assumes exact prior pixels.
Two full RGB565 frames would require 307,200 bytes. A practical C3 test
would need smaller state, such as tighter command coverage per strip.
There is no measured timing gain from this offline estimate.

### What to keep

The scratch path accounts for most of the observed change. The extra
stroke cache restored 302 draws in cruise, but mean work was 40.10 ms
versus 40.02 ms without it. The two small changes together saved just
0.12 ms relative to mode 1. The cache remains a comparison arm in this
binary. A smaller build could omit it before adding any general API.

In modes 5 and 6, cruise drawing and measured I/O each differ by less
than 0.03 ms across producers. TSX spends an additional 6.34 ms on
command production. Profile command submission and repeated formatting
separately before changing rendering again. The current display v1 host
still uses a single canvas stream and seven computed captions. It has
no separately mounted reactive labels.

### Validation and limits

Three host runs matched the full LVGL reference and prior frames.
All 2,016 device payload CRCs, pixel counts and transfer counts matched
the host. All 42 backend summaries matched, with zero rejected commands.
All three copies of 2,437 UART records passed CRC and 126 EmbedScope
packets decoded into 42 matching events. Minimum reported internal heap
was 166,656 bytes and minimum stack headroom was 66,728 bytes. The raw
20-strip control took 64.242 ms. Relative to the previous firmware,
the TSX pass made 1,152 fewer Rust allocation requests over 288 steps,
consistent with the [host comparison](tsx/README.md).

The firmware signaled TSX_LIVE after the first drained demo frame.
These are instrumented completion rates. A single boot does not show
between-run variance, optical scanout, tearing, endurance or the rate
with profiling disabled. The scratch route assumes opaque panels and
the pinned synchronous backend. It is local to this example.

## Tape, software drawing and transfer experiments · 2026-12-23

One LCKFB C3 boot, 160 MHz, 20 MHz SPI, 240 × 320 RGB565, ESP-IDF
6.1.1, LVGL 9.6.1, size-optimized RV32IMC. Mode numbers in this section
refer to the earlier firmware. All seven passes use the same
two LVGL buffers, one staging buffer and the same linked code. The
firmware enables DMA overlap only in modes 5 and 6. It captures 48
steps per batch. Step zero initializes each scene. Rates below cover 46
subsequent completion intervals including pacing and excluding reporting.
Work includes instrumentation, conversion, CRC and final transfer drain.

| Scene | P3 (0) /s | Optimized Rust producer (5) /s | TSX (6) /s | Mean work ms, 0 → 5 → 6 | Rust / TSX p95 ms |
| --- | ---: | ---: | ---: | --- | --- |
| Cruise | 9.70 | 13.01 | 11.94 | 102.39 → 76.25 → 83.15 | 94.52 / 101.69 |
| Aerobatics | 6.23 | 9.27 | 8.69 | 159.39 → 106.88 → 114.05 | 125.42 / 132.64 |
| Warning | 11.97 | 15.47 | 14.11 | 82.75 → 64.04 → 70.20 | 76.80 / 83.14 |
| Wireframe | 9.89 | 13.28 | 12.19 | 100.27 → 74.64 → 81.51 | 92.50 / 99.74 |
| Forced full | 4.06 | 6.48 | 6.21 | 245.83 → 153.55 → 160.52 | 155.77 / 162.87 |

Every moving work sample exceeded 33,333 µs. Hold had 44 unchanged
steps with no transfer. Mean work for its three actual changes was
105.84 ms in mode 0, 33.09 ms in mode 5 and 40.93 ms in mode 6.
All three mode 5 hold changes met the work budget. None did in mode 6.

### Same-boot controls

| Mode | Experiment | Cruise work ms | Cruise /s | Hold ms per change |
| --- | --- | ---: | ---: | ---: |
| 0 | P3 Rust submission | 102.39 | 9.70 | 105.84 |
| 1 | C submission control against 0 | 104.44 | 9.50 | 107.82 |
| 2 | Tape grouping against 0 | 101.97 | 9.74 | 47.86 |
| 3 | Direct fills and software kernels against 2 | 96.88 | 10.24 | 44.83 |
| 4 | Digit cache against 3 | 90.57 | 10.96 | 42.65 |
| 5 | Overlap against 4 | 76.25 | 13.01 | 33.09 |
| 6 | Compiled TSX producer against 5 | 83.15 | 11.94 | 40.93 |

- **Tapes.** On hold changes, grouping adjacent side strips reduced
  transfers from 19 to 5 per change even though mean pixels rose from
  10,270 to 11,845. In cruise, transfers only fell from 12.40 to 12.32.
- **Rendering.** The C submission control still enters C once per
  selected Rust command. It did not improve cruise. The direct variant
  shares LVGL's line, triangle, label and rounded fill kernels. Sloped
  edges retain their original clip. Both optimized producers use this
  experimental C path. No pure C application or independent software
  rasterizer was measured.
- **Overlap.** Mean blocking submit and wait time fell from 21.11 to
  7.90 ms in cruise. Rendering concurrent with DMA is excluded from
  this number. Twenty repeated 240 × 16 transfers took 64.233 ms in
  isolation, including panel setup and drain. A full RGB565 screen at
  20 MHz requires at least 61.44 ms of payload time.
- **Producer.** During cruise, command production took 4.27 ms in Rust
  and 11.19 ms in TSX. Refresh excluding flush and planning took 55.35 ms
  in both, still the largest cost. See the [host allocation controls](tsx/README.md).
  The measured TSX pass uses one display v1 stream with reactive captions.
  It still submits every command and does not mount separate view labels.
- **Memory.** The second buffer costs 7,680 bytes. The measured ELF
  reserves 10,400 bytes for four digit banks for every mode. Only sizes
  10 and 18 matched numeric-only input over all 288 command lists. A
  separate host experiment used 10 slots of 56 and 156 bytes plus 20
  stride bytes (2,140 total). Three runs matched all pixels, command
  counts and transfer rectangles. The smaller variant was host-only in
  this earlier experiment. The standalone strip comparison above tested
  it on the board.

### Evidence limits

Three host runs matched the original RGB565 frames and full redraws.
The device matched all 2,016 ordered payload CRCs, pixel counts and
transfer counts, and all 42 backend summaries. No direct fallback
occurred. All three copies of 2,437 records passed CRC. All 126
EmbedScope packets decoded into 42 events matching the independent
heap and last-step counters. TSX_LIVE followed the first drained frame
of the next TSX cycle. One fixed-order boot cannot establish run-to-run
variance. Rates measure instrumented frame completions. The continuing
demo disables measurement. Optical scanout, tearing, endurance, alternate
buffer heights and a fully independent TSX view owner remain untested.

## P2 and P3 comparison · 2026-12-23

One boot in fixed order on the [same panel configuration](README.md),
160 MHz C3, 20 MHz SPI, 240 × 320 RGB565, 16-row buffers, IDF 6.1.1,
LVGL 9.6.1, size-optimized release. Each mode runs six 48-step batches.
The rates cover 46 consecutive completion intervals after the first step,
including pacing. Work covers 47 steps including wire CRC and SPI drain.
Serial reporting pauses between batches are excluded.

| Scene | P2 scan /s | P1 + P2 /s | P2 + P3 /s | Mean work ms, in order | P3 p95 ms | Pixels per step, P2 → P3 |
| --- | ---: | ---: | ---: | --- | ---: | ---: |
| Cruise | 8.52 | 8.54 | 9.74 | 116.69 → 116.40 → 101.89 | 143.75 | 29,261 → 18,841 |
| Aerobatics | 5.96 | 5.98 | 6.25 | 166.71 → 166.28 → 158.86 | 179.40 | 40,986 → 36,408 |
| Warning | 9.81 | 9.83 | 12.00 | 101.37 → 101.11 → 82.45 | 112.44 | 27,117 → 13,995 |
| Wireframe | 8.73 | 8.76 | 9.95 | 113.88 → 113.48 → 99.72 | 141.25 | 29,261 → 18,841 |
| Forced full cruise | 4.09 | 4.09 | 4.12 | 243.97 → 243.52 → 242.07 | 245.89 | 76,800 → 76,800 |

Every moving step and interval exceeded 33,333 µs. Hold changed on only
three steps. Those took 104.98 ms on average with P3, all over budget.
The other 44 steps sent no pixels. Treat small differences cautiously
given the single boot and warmed buffers.

### Transfer and rendering

The [planner](native/src/damage.rs) bounds the horizon sweep over
13 columns of 12 pixels each. Every 16-row band retains one additional
bounding box for transfer. The [renderer](native/src/paint.rs) rejects
commands outside the visible output, including off-window text and
horizon lines. It preserves the LVGL clip and label layout. This keeps
the edge sample at (161, 53) in cruise step 9. The synchronous sink crops
the actual strided rows after rasterization. No extra framebuffer or
additional transfers were needed.

Compared with P2 scan, cruise averaged 12.40 transfers in both cases.
SPI fell from 29.52 to 21.32 ms, CRC from 5.96 to 3.87 ms and refresh
outside flush from 71.75 to 67.56 ms. Planning rose from 1.30 to 1.50 ms.
Line calls fell from 92.38 to 59.23 and label calls from 20.02 to 17.09.
Aerobatics still spent 101.03 ms in refresh outside flush, including
21.03 ms in label submission and rendering. This makes repeated text
and scale drawing worth profiling separately before changing the bus.

The P1 index reduced mean cruise work by 0.29 ms relative to P2 scan.
After aerobatics, requested live Rust heap was 46,444 bytes with P2,
49,564 with the index and 46,444 with P3. P3 releases both frame
indices as the frames rotate. These are end-of-batch Rust requests,
not total chip memory. The compact transfer bounds use 120 bytes per
frame plus state. The TSX loop shares P3 without the index.

### Verification

Three consecutive host runs matched original RGB565 images, full redraws
and the TSX producer. Both P2 controls reproduced all 288 previous P1 + P2
transfer traces. Each P3 rectangle was contained in its P2 counterpart.
All 864 native C3 records matched ordered pixel CRCs, pixel counts and
transfer counts. All three copies of 1,026 records passed CRC. All 54
EmbedScope packets decoded to 18 events consistent with heap and final
step measurements. The first TSX frame drained and signaled TSX_LIVE.
No live TSX FPS, optical output, tearing or endurance measurement was made.

## Earlier P1 and P2 comparison · 2026-12-23

See the [build and replay guide](README.md). One instrumented boot on a
160 MHz C3, 20 MHz SPI, 240 × 320 RGB565, 16-row buffers, IDF 6.1.1,
LVGL 9.6.1, release size optimization. Mode 0 uses the previous optimized
renderer, mode 1 adds the command index and mode 2 adds split damage and
tighter numeric glyph bounds. All three reuse the same fixed geometry.
Use the same-boot control below for comparisons. The earlier image below
had a different code layout and measured 7.27 completed cruise steps/s.

| Scenario | Baseline /s | P1 /s | P1 + P2 /s | Mean work ms, all three modes | Final p95 ms |
| --- | ---: | ---: | ---: | --- | ---: |
| Cruise | 7.09 | 7.11 | 8.65 | 140.51 → 140.11 → 114.80 | 147.30 |
| Aerobatics | 6.10 | 6.12 | 6.11 | 162.91 → 162.61 → 162.76 | 182.90 |
| Warning | 8.00 | 8.03 | 9.94 | 124.35 → 124.02 → 100.07 | 119.69 |
| Wireframe | 7.23 | 7.26 | 8.87 | 137.56 → 137.24 → 112.04 | 143.74 |
| Forced full cruise | 4.16 | 4.16 | 4.16 | 239.93 → 239.52 → 239.52 | 245.11 |

All 47 work samples and 46 completion intervals in each moving batch
exceeded 33,333 µs. Step zero and serial reporting pauses are excluded.
Work includes pixel CRC and completion cadence includes pacing. Hold
changed only 3 times in 47 steps. All three changes missed the budget.

### What the index bought

The [band index](native/src/paint.rs) keeps ordered byte indices per
zone and falls back to scanning for oversized lists or multi-band clips.
Cruise callback visits on the host fell from 1,130 to 206 per step.
On the C3, planning rose from 1.16 to 1.43 ms, refresh outside flush fell
from 86.21 to 85.58 ms and the net work saving was just 0.40 ms. After
warm-up, requested live Rust memory rose from 46,324 to 49,444 bytes.
The buffers retain capacity across passes. A split-only control would
help decide whether to keep the index on memory-constrained boards.

### What reduced the work

[Damage tracking](native/src/damage.rs) keeps up to two spans per band.
It merges small gaps, respects the 32-window limit and preserves attitude
clipping. For the bundled Montserrat 16 numeric subset, only glyph rows
3 through 14 are dirty. Label layout and draw coordinates stay unchanged.
Revalidate those bounds with any change to fonts or the label repertoire.

| Scenario | Pixels per step before → after | Flushes before → after | Pixels skipped by gaps alone |
| --- | ---: | ---: | ---: |
| Cruise | 38,045 → 29,261 | 14.00 → 12.40 | 592 |
| Aerobatics | 44,778 → 40,986 | 14.68 → 16.15 | 2,915 |
| Warning | 34,120 → 27,117 | 12.62 → 10.62 | 0 |
| Wireframe | 38,045 → 29,261 | 14.00 → 12.40 | 592 |
| Hold | 2,140 → 684 | 0.64 → 1.21 | 1,456 |

The last column sums gaps between final rectangles on each strip in the
host STEP trace, relative to joining them while keeping the new bounds.
Only a small share of the cruise savings came from gaps. During cruise
label calls dropped from 33.21 to 20.02 per step and their inclusive
time fell from 19.80 to 13.50 ms. Total refresh outside flush now costs
70.52 ms, SPI 29.28 ms and pixel CRC 5.96 ms. In aerobatics the extra
windows cost drawing work. P2 saved 2.34 ms on the bus against P1 but
refresh increased from 98.33 to 101.59 ms. Total work rose by 0.16 ms.
Test a window cost threshold before making splitting more aggressive.

### Evidence and scope

Three consecutive host passes matched the full unindexed redraws and
previous images, including the TSX producer. All 864 C3 steps matched
ordered host payload CRCs, pixel counts and flush counts. Mode 0 matched
all 288 prior optimized transfer records. All 1,026 unique telemetry rows
were recovered. All 54 EmbedScope copies decoded and 18 unique events
matched the primary counters. Modes 1 and 2 again had identical steady
full-refresh timings. That path bypasses dirty planning. Treat it as
a control only. One boot in fixed order cannot establish precision across
boots. The probe returned to full-screen TSX after its first flush.
The [reactive label test](tsx/README.md) ran separately on the host.
No optical, endurance or post-comparison TSX FPS measurement was taken.

## Earlier geometry and single-span comparison

One instrumented boot, 2026-12-23. See the [build and replay guide](README.md).
The same firmware runs the original native renderer, a geometry cache,
then the cache with finer invalidation. Each mode has six 48-step batches.
The final TSX demo starts after the comparison and is outside these timings.
The C3 ran at 160 MHz with ESP-IDF 6.1.1, release size optimization,
LVGL 9.6, 240 × 320 RGB565, 16-row buffers and synchronous 20 MHz SPI.

### What changed

[Geometry](native/src/native.rs) reuses 69 points for the bank arc, tick
marks and throttle dial. The moving horizon still follows the simulated
input. [Damage tracking](native/src/damage.rs) compares commands, includes
both previous and current bounds and uses the strip swept by the horizon
instead of invalidating the entire ground triangle. Affected attitude bands
keep the full instrument width. Tighter horizontal clipping changed an
antialiased pixel at (161, 53) in cruise step 9.

### Completed steps per second

Each rate spans the 46 completion intervals after the first step. Work
times are arithmetic means over steps 1–47, including payload CRC.
Reporting pauses between batches are excluded.

| Scenario | Original | Cache | Cache + damage | Mean work before → after (ms) | Mean pixels before → after |
| --- | ---: | ---: | ---: | ---: | ---: |
| Cruise | 4.69 | 4.92 | 7.27 | 212.28 → 136.92 | 62,100 → 38,045 |
| Aerobatics | 5.16 | 5.27 | 6.22 | 192.70 → 159.61 | 60,752 → 44,778 |
| Warning | 5.34 | 5.46 | 8.22 | 186.51 → 121.06 | 56,223 → 34,120 |
| Wireframe | 4.78 | 5.01 | 7.43 | 208.24 → 134.04 | 62,100 → 38,045 |
| Forced full cruise | 4.07 | 4.23 | 4.23 | 245.17 → 235.68 | 76,800 → 76,800 |

All 47 measured steps and all 46 intervals in each row and mode missed
the 33,333 µs budget. Optimized cruise p95 work was 169.77 ms. Hold sent
pixels on only 3 of 47 steps, all three above budget. The remaining 44
steps did no panel I/O. Its loop rate would overstate visible updates.

### Cruise time per step

| Stage | Original ms | Cache ms | Cache + damage ms |
| --- | ---: | ---: | ---: |
| Simulation, formatting and command generation | 13.91 | 4.38 | 4.38 |
| Planning and frame swap | 0.80 | 0.80 | 1.05 |
| LVGL refresh outside flush | 120.64 | 120.38 | 82.90 |
| Panel window, transfer and drain | 58.35 | 58.35 | 36.97 |
| Pixel CRC | 12.60 | 12.60 | 7.73 |
| Other flush work including conversion | 5.98 | 5.98 | 3.90 |

The main gain came from avoiding redraw and transfer. Average cruise
flushes fell from 18.60 to 14.00. At 20 Mbit/s, 38,045 pixels alone need
30.44 ms on the wire at 16 bits each. The measured bus span already
exceeds the entire frame budget. LVGL refresh exceeds it independently.

The [timing wrappers](board/src/diagnostics/profile.rs) recorded 19.03 ms for label
calls, 13.51 ms for rectangles, 13.11 ms for lines and 3.99 ms for
triangles in optimized cruise. Software text rendering alone recorded
16.83 ms. These inclusive spans overlap. Their sum cannot attribute the
whole refresh. The wireframe control kept the same transfer volume and
only reduced refresh by 2.81 ms relative to optimized cruise.

### Follow-up goals recorded before P1 and P2

1. Reduce repeated work in [paint](native/src/paint.rs). A host replay
   counted 1,130 command visits for 200 submissions per optimized cruise
   step. Index commands by band and measure the cost of indexing as well
   as drawing. Preserve order and the clipping boundary for diagonal lines.
2. Split widely separated changes only when saved pixels justify extra
   window setup and the invalidation queue can hold them. A host comparison
   of successive reference images found about 2,272 changed pixels per
   cruise step. That count requires complete images and does not represent
   a deployable rectangle plan. Avoid a second full framebuffer on the C3.

### Evidence limits

Three serial host runs matched the original RGB565 images and forced
redraws for every step, including TSX. All 864 native C3 records matched
host pixel counts, flush counts and concatenated big-endian pixel CRCs.
All 1,026 distinct batch, operation and frame records had three valid
copies. All 54 EmbedScope packets decoded to 18 unique events whose heap
and last-step metrics agreed with the batch records. The board drained
the first TSX transfer and signaled TSX_LIVE. Optical output, tearing,
long-term stability and live TSX frame rate were not measured here.

Modes ran in fixed order and reused warmed buffers. In forced full cruise,
modes 1 and 2 bypass damage planning and run equivalent code. Their 47
post-initialization timing rows matched exactly at microsecond resolution.
The reason for exact equality is unconfirmed. Treat this as a control only,
without inferring run-to-run precision. No second write or reset was used.
