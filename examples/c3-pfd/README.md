# 实战派 ESP32-C3 姿态仪

先看[一帧图形如何组织](../../docs/knowledge/graphics-components.md)。这个示例默认导出可重复的回放。实机传感器版使用 `PFD_SOURCE=sensors`，[六屏示例](GALLERY.md)使用 `PFD_SOURCE=gallery`，启动后短按 BOOT 切页，串口可开启轮播。三个入口都需要当前仓库的 CLI 和 SDK。主机验证不访问串口。

| 想改什么 | 从这里开始 |
| --- | --- |
| 采样与提交 | [live.tsx](tsx/scripts/live.tsx) 每帧只请求一次 [snapshot](tsx/sensors/index.d.ts) |
| 页面与读数 | [dashboard.tsx](tsx/scripts/dashboard.tsx) 处理缺值和单位，[components](tsx/scripts/components) 复用绘图函数 |
| 固定输入和性能对照 | [replay.tsx](tsx/scripts/replay.tsx) 与 [原生几何](native/src/native.rs) |
| 板级宿主 | [runtime](board/src/runtime.rs) 调度每帧，[embedts](board/src/embedts.rs) 对接静态应用，[drivers](board/src/drivers) 连接 [ESP-IDF](board/main) |
| 局部刷新和诊断 | [renderer](board/src/renderer) 负责分条绘制，[diagnostics](board/src/diagnostics) 负责计时和全帧比对，[tools](tools) 放离线检查与串口工具 |

在 [main.tsx](tsx/scripts/main.tsx) 中，`screen.frame` 打开并提交这一帧。`replay` 只借用当前 `Frame`，按顺序混合刻度循环和自定义标签。[读数卡](tsx/scripts/components/readouts.tsx)用 `Draw` 标记。[计算属性](tsx/scripts/replay.tsx)将数值转换为可读文字。实时模式直接复用每帧的传感器快照。

## C3 flight display comparison

This simulated primary flight display has two producers. The
[native Rust renderer](native/src/native.rs) runs independently of the
[TSX project](tsx/README.md). Both use the same LVGL drawing commands,
fonts, RGB565 pixels and 240 × 320 viewport. The default replay requires no sensor input.
The sources and independent Cargo locks live outside build directories.

See the [C3 results and remaining costs](PERFORMANCE.md).

## Live board sensors

For the LCKFB SZPi ESP32-C3, select the [live TSX page](tsx/scripts/live.tsx)
instead of replay. The [board guide](https://wiki.lckfb.com/zh-hans/szpi-esp32c3/beginner/peripheral-routines.html)
describes the shared I²C bus on GPIO0 (SDA) and GPIO1 (SCL). The C driver
owns this bus on the display task. Do not attach a second bus owner.

| Device | Address | Screen output |
| --- | --- | --- |
| QMI8658C | `0x6a` | Gravity-relative roll and pitch, acceleration magnitude and gyro Z rate |
| QMC5883L | `0x0d` | Uncalibrated magnetic angle in the sensor XY plane |
| GXHTC3 | `0x70` | Temperature in °C and relative humidity in percent |

Use a fresh example checkout without a previous generated `board/app`. From
this directory with the source CLI built as described under Host checks, run
`PFD_SOURCE=sensors bash tsx/export.sh` and follow the board build steps
below. Use separate Cargo target directories for different exports.
The exported app requires `pfd.snapshot` v1. The host starts it immediately,
skipping the timing passes. Host runs use known test vectors, including
missing sensors. Only the ESP-IDF target accesses I²C.

Both entries share [instrument functions](tsx/scripts/components).
The side tapes remain simulated and are marked `SIM IAS/ALT`. No airspeed
or altitude is measured. Ground speed and climb on those tapes are simulated too. Temperature and humidity replace the demo throttle
and battery readings.

The [QMI8658C register definitions](https://qstcorp.com/upload/pdf/202202/QMI8658C%20datasheet%20rev%200.9.pdf)
assign bit 7 of CTRL2 and CTRL3 to self-test. The driver keeps these bits
clear and verifies the ±4 g and ±512 °/s settings before enabling sampling.
The climate conversion spans multiple frames. Both CRC bytes must match.
Missing readings show dashes and amber status. Hold the board within 15°
of level on both axes to see the magnetic angle. Motion affects gravity-based
tilt, and nearby magnets affect the field. Use the display for bench tests only.
The serial console reports `PFD_SENSORS` about every two seconds. The validity
bits are 1 for motion, 2 for magnetic field and 4 for temperature and humidity.
The `us` field measures the snapshot call before logging. After startup,
`frames * 1000000 / elapsed_us` measures the paced loop rate between logs,
including display transfers. It does not measure LCD scanout. The count
`incomplete` includes every sample in the interval with any validity bit clear.

To test decoding on a host, build and run
`cc -std=c11 -Wall -Wextra -Werror board/tests/sensor_data.c -o board/out/sensor_data && board/out/sensor_data`
after creating `board/out`. Run the board library tests with the TSX export
present for the unit conversion and invalid sample cases.

### Live frame pacing

The [live clock](board/main/frame_clock.h) targets 30 updates per second.
It advances a deadline by exactly 100 ms every three frames. The task
sleeps in 1 ms RTOS ticks, always yields for at least one tick and carries
at most 8,333 µs of lateness into the following frame. Slow frames still
finish their transfers. Sampling, draw order and the replay timing
protocol stay unchanged.

For a sensor comparison, use the [C3 build](#c3-build) with the default
Rust features. Replace the last CMake invocation with
`idf.py -B idf-compare -DIDF_TARGET=esp32c3 -DPFD_LIVE_COMPARE=ON build`.
Use a separate build directory to keep the comparison flag out of normal
builds. Only the comparison image repeats this sequence after each reset.

1. Capture UART from startup. The first completed frame establishes the
   time origin. Each block spans one 480-step animation cycle.
2. A waits relative to the work just completed. B uses the deadline.
   The controller runs A, B, B, A in that order, then continues with B.
   Keep the board in the same position. Real sensor inputs can differ.
3. Wait for at least 16 consecutive `PFD_RATE` lines, then run
   `python3 tools/live_rate.py capture.log`. Each line covers 120
   completed intervals. The reader rejects gaps, incorrect phase tags
   and resets. It reports the two arms separately from the steady tail.

Columns after `PFD_RATE` are batch number, policy, elapsed µs, summed
work µs, summed producer µs (including the sensor service), work p95 µs,
peak work µs, count of work times over 33,333 µs, count of completion
gaps over 35,000 µs, maximum gap µs, total transmitted pixels, current
internal free heap and task stack watermark. The p95 belongs to a single
batch. Work ends at the final DMA drain. Completion gaps include pacing
and reporting. Sensor values and screen content vary between cycles.
The display's optical refresh and tearing require a separate check.

### Matched frame timing

**Bench use only.** The optional diagnostic image starts on live inputs.
Sending the diagnostic command temporarily puts recorded values on screen,
including the usual live badge. The console reports the actual mode. Reset
returns to live operation. The normal build has no trace command.

Export the sensor entry, then follow the [C3 build](#c3-build) environment
setup. Use both switches below, in place of the two build commands. Do not
combine the trace with `PFD_LIVE_COMPARE`.

```sh
cargo build --release --locked --offline --lib --features frame-trace --target riscv32imc-unknown-none-elf
idf.py -B idf-trace -DIDF_TARGET=esp32c3 -DPFD_FRAME_TRACE=ON build
```

1. Start a 115200 baud UART capture. After all sensors are ready send
   `PFD/1 TRACE` on its own line with LF termination. Capture one session
   per file. A second request during a run is ignored.
2. `PFD_TRACE record` collects 480 sets of raw inputs in RAM. At
   `PFD_TRACE replay` the dashboard repeats the same 480 inputs four times.
   Physical polling and independent sensor reports continue. The TSX
   application and the side tapes advance on every frame.
3. A uses the normal deadline clock. B uses that clock and may spend up to
   eight additional ticks of the current frame budget before rendering.
   The estimate targets completion 26 ms after the scheduled start, with
   0.8 µs per clipped pixel and 750 µs per strip. These costs are specific
   to this experiment. No sleeping occurs with an outstanding DMA lease.
4. `PFD_TRACE live` restores live inputs. The recorder emits one saved row
   per live frame to keep the serial output out of the timed replay.
   `PFD_TRACE done` follows all 1,920 rows and release of the temporary
   storage (117,120 bytes plus allocation overhead). Allocation failure
   produces `PFD_TRACE no-memory` and leaves inputs live.
5. From the example root run `python3 tools/frame_trace.py capture.log`.
   It rejects incomplete or reordered traces, invalid phase totals and
   differences in pixel count, window count or CRC32 of ordered rectangles
   and RGB565 payloads. Equal CRCs are a regression check, not a proof of
   optical equivalence.

Each `PFD_STEP` reports index, arm, completion gap, elapsed work including
the optional hold, producer including I²C, damage planning, hold, staging
copy, panel submission, intermediate DMA waits, final drain, CRC cost,
pixels, windows and signature. Times are in microseconds. The analyzer
reports the remaining work as rendering, which also includes traversal,
estimation and accounting. DMA can overlap CPU work. Only blocking time
appears in the wait columns. The final drain marks host completion.
The `transitions` report reconstructs start spacing from adjacent completion
times and work durations. The `nonempty` report accumulates time across
no-damage steps until another transfer completes. Both omit transitions
between blocks. See the [measured trade-offs](PERFORMANCE.md).

## Shared display helpers

The current example uses [rs_lvgl transfer helpers](https://github.com/umbrella22/rs_lvgl/blob/v0.18.0/docs/display.md)
for two-span damage bands and outgoing window order. A single
`PanelTransform` splits and packs RGB565 windows to fit each DMA slot
and maps touch coordinates back into the logical scene. Portrait pages
use the identity transform and the landscape dashboard rotates clockwise. The 500-pixel split threshold, 16-row bands, opaque zones and
antialiasing clips belong to this scene. The ESP-IDF driver continues
to own its DMA staging slots, fences and timers. Other drivers can use
the independent Rust staging protocol. The recorded device results
predate extraction of the shared helpers.

### Optional tiled transfer experiment

After the combined host setup below, run this from the example directory.
Use the same static TSX export and run one replay at a time.

```sh
mkdir -p board/out
export CARGO_TARGET_DIR="$PWD/native/target"
export LVGL_EXTRA_C_DIR="$PWD/board/raster"
cargo test --manifest-path native/Cargo.toml --release --locked --offline \
  --features tiled-transfer --lib -- --test-threads=1
(cd board && cargo run --release --locked --offline --features tiled-transfer) > tiled.log
```

Compare the ordered WIRE rectangles with the default host.log by mode,
scene and step. Sum width × height and count the windows separately.
Use only a matching build's log for device validation. The feature affects
outgoing copies after drawing. It leaves the display driver, rendering
clips and forced refreshes unchanged. See the [cost model](PERFORMANCE.md#tiled-transfer-experiment).

## Host checks

Run these commands here with the repository's native C and bindgen
prerequisites. The first command runs the native-only offscreen check.

```sh
cargo run --manifest-path native/Cargo.toml --release --locked
```

For the combined check, build the CLI with
`cargo build --locked -p embedts-builder` from the repository root.
Return here. The example uses the registry versions of rs_lvgl 0.18
and escope-protocol 0.8. No sibling checkouts are required.
Export once to a fresh board/app. The verification script uses cached
dependencies, so populate the cache first if needed.

```sh
# Select PFD_SOURCE=sensors or PFD_SOURCE=gallery for a different entry.
bash tsx/export.sh
cargo fetch --manifest-path native/Cargo.toml --locked
cargo fetch --manifest-path board/Cargo.toml --locked
bash verify.sh > host.log
```

Use a separate copy of the example for another export. Keep
`EMBEDTS_ROOT` pointed at this repository if running a copy elsewhere.
The export script refuses to replace an existing app. Run the C and
Python controls here with `python3 -B -m unittest discover -s tools` and

```sh
mkdir -p board/out
for test in boot_command gallery_input sensor_data frame_clock live_profile; do
  cc -std=c11 -Wall -Wextra -Werror "board/tests/$test.c" -o "board/out/$test" && "board/out/$test" || exit 1
done
```

The native check compares command lists and incremental frames against
full redraws. Set PFD_REFERENCE to an existing directory of ref-K-I
images to also compare against an earlier run on the same host.
The combined check compiles the [strip backend](board/raster/strip.c)
with the same provider via LVGL_EXTRA_C_DIR. It writes raw host-endian
reference images in board/out and compares TSX and all native variants
pixel for pixel in replay. The [gallery](GALLERY.md) checks 720 frames. The sensor export checks 288 frames
against full redraws from the same snapshots. Run checks
serially. STEP rows contain build and refresh times in nanoseconds and
ordered flush rectangles for the three historical native reference modes.
WIRE records the actual seven board modes and transfer order. The two
time fields are producer and total microseconds. BACKEND reports direct
commands, cached digit labels, rejected direct commands (must be zero),
cached Montserrat 16 captions, local line calls, coverage hits and
coverage misses per batch. Each TSX pass must also emit
the same ordered commands as its native counterpart.
VISITS counts the commands inspected by the native reference draw
callback during that refresh. HOST rows use microseconds. Run the
index and damage unit tests with
`cargo test --manifest-path native/Cargo.toml --locked --release --lib -- --test-threads=1`.

Run the row conversion, line and ground coverage tests from here with
`LVGL_EXTRA_C_DIR="$PWD/board/raster" cargo test --manifest-path board/Cargo.toml --locked --release --lib -- --test-threads=1`.

## C3 build

The [panel driver](board/main/panel.c) targets the LCKFB ESP32-C3 with
an ST7789 on SPI2 at 20 MHz. The board uses a single
480-byte row to keep an idle LVGL display alive for layer and font
state. An unexpected screen refresh on the device fails the test. The
actual renderer uses one 7,680-byte scratch strip on the UI task stack
and two statically reserved 7,680-byte DMA staging buffers. Single-slot
controls use only the first buffer. The host reference display
retains a 16-row buffer for matching antialiasing boundaries.

Activate ESP-IDF 6.1.1 with the RISC-V GCC tools. Install the Rust
riscv32imc-unknown-none-elf target and use a local board/target
directory for Cargo. After export,
build from board with the following commands. Use `--features gallery`
in place of `--features tsx` for the six-screen export.

```sh
export CARGO_TARGET_DIR="$PWD/target"
export LVGL_EXTRA_C_DIR="$PWD/raster"
export CC_riscv32imc_unknown_none_elf=riscv32-esp-elf-gcc
export AR_riscv32imc_unknown_none_elf=riscv32-esp-elf-ar
export LVGL_SYSROOT="$(riscv32-esp-elf-gcc -print-sysroot)"
cargo build --release --locked --offline --lib --features tsx --target riscv32imc-unknown-none-elf
idf.py -B idf -DIDF_TARGET=esp32c3 build
```

These commands only build. Check the device's existing app partition
and preserve its bootloader, partition table and data when deploying.

## Reading a run

Each replay boot runs seven profiled passes (0–6), then repeats them in
forward and reverse order with lighter instrumentation. Each pass has six 48-step batches in order
(cruise, aerobatics, warning, wireframe, hold and forced full cruise).
Step zero is full and hold changes only at steps 12, 24 and 36. The
[planner](native/src/damage.rs) uses the original P3 clip for slants.
All modes retain the original raster clip and use overlapped DMA,
aligned packed byte swaps and numeric A8 masks
for Montserrat 10 and 18. The Montserrat 16 caption atlas, early line
rejection and bounded square fills are enabled throughout. Mode numbers
are local to this experiment.

| Mode | Producer | Change relative to the named control |
| --- | --- | --- |
| 0 | Rust | Small window first, cached short lines, one staging slot |
| 1 | Rust | Mode 0 with alternating staging slots |
| 2 | Rust | Mode 1 with a specialized ground mask |
| 3 | TSX | Retained panels and rates, single slot, uncached short lines |
| 4 | TSX | Mode 3 with the same short-line cache as mode 0 |
| 5 | TSX | Mode 4 with alternating staging slots |
| 6 | TSX | Mode 5 with the ground mask, same backend as mode 2 |

All modes send identical ordered windows. Modes 3–6 submit identical
TSX commands. The planner tracks two horizontal spans per 16-row band
before widening the raster clip. It omits an interior gap only when
doing so saves at least 500 pixels. Multi-band tape transfers stay whole.
With one staging slot the driver waits for the previous DMA transfer
before conversion. With two slots, conversion and any payload CRC can
overlap that transfer. Both wait before issuing the next panel command.
There is at most one transfer in flight.
No previous full image is stored on the C3.

The [scratch renderer](board/src/renderer/strips.rs) runs only with six opaque zones,
a single owner and no pending LVGL draw tasks. The display remains alive.
Each strip uses a padded stride and the original antialiasing clip.
Only the DMA staging copy can outlive a strip. The final transfer drains
before timing ends, boot polling or teardown. The bus column counts
blocking submission and wait time, excluding overlapped rendering.

The default path scans each intersecting zone in painter order. A bounded
[strip index experiment](PERFORMANCE.md#isolating-selection-cost) reduced
RV32 instructions on the host fixture but did not shorten the complete
C3 workload. No index storage is reserved on this path.

The [C experiment](board/raster/strip.c) depends on the LVGL 9.6.1
private task layout and one synchronous software draw unit. No pointers
to local descriptors escape the direct calls.
The local line path uses LVGL's half-plane masks for opaque one-pixel
strokes. It keeps the original AA clip. The 64-entry cache holds up to
84 coverage bytes per entry plus a 12-byte key with delta and relative
clip. Coverage is blended onto the current background using the current
color. The cache resets after each benchmark batch. All images include
the static cache, including when running a control. Timing slot 1
measures local lines. For the oversized ground triangle, modes 2 and 6 use
one LVGL antialiased edge mask only when both side edges clear the
entire clip with a conservative margin. Horizontal horizons and
ineligible edges keep the previous path. Compare slots 3 and 7 together
for the specialized and remaining software triangles.

The A8 digit banks handle one to four digits in Montserrat 10 and 18.
The Montserrat 16 atlas also covers signs, decimal points, G and degrees.
Only the built-in fonts and fixed caption alphabet are eligible.
Each glyph keeps separate advances for each following character.
Resolve the complete caption before blending it. Any unsupported
label follows the normal LVGL path.
After profiled mode 0 a bus control repeats the final full-width bottom
strip 20 times at the same coordinates without drawing or CRC. After
both light passes through the matrix the first live TSX frame drains
and the board prints PFD_DONE TSX_LIVE. The demo continues with mode 6.

Capture the entire 115200 baud UART run and analyze from board with
`python3 ../tools/analyze.py UART_LOG ../host.log`. The analyzer requires all
CRC-protected records. Profiled batches carry ordered payload CRCs
for comparison with host pixels and emit EmbedScope Metrics as hex
after SCOPE. See samples.csv and summary.csv in out. The light batches
disable pixel CRC, primitive timers and phase stamps. They retain
frame timing through drain, transfer counts, cache bookkeeping and
RTOS pacing. Compare their pixel counts and window counts to the same
host reference. See light.csv and cadence.csv. The board transmits
three copies of each batch after measurement.

The [TSX adapter](board/src/embedts.rs) timestamps each submitted panel background.
Setup ends at the first emitted background or at frame completion if
the list is empty. A zone lasts until the next emitted background or
the end of command production. Missing zones have zero duration.
The last phase slot counts submitted commands before host reuse.
The analyzer checks phase totals against build time and compares all
six update counts and the command count to host SUBMIT records.
Planning includes restoring any retained commands. See the
[negotiation and retention rules](tsx/README.md).

Both summaries exclude step zero. Profiled work includes command generation, damage
planning, screen or scratch rendering and flush including byte conversion,
CRC and SPI drain. Completion rate uses adjacent completion timestamps
within each scene, including pacing and excluding reporting. A 33,333 µs
work budget is the 30 Hz target. An unchanged step can complete without
sending any pixels. Hold has only three changed steps per batch.
Use changed_us for those steps, never loop_hz as the hold refresh rate.
Primitive and software-kernel times are inclusive,
overlap and include instrumentation overhead. Do not sum them. A payload
CRC validates submitted bytes, not panel scanout or optical quality.

## Offline traffic estimate

Run `python3 ../tools/traffic.py ../host.log --penalty 350` from board after
verification. [The model](tools/traffic.py) compares consecutive full
mode 5 reference images. It excludes the first step and empty transfers.
It reports actual changed pixels, scheduled pixels and windows, a single
tight crop per window, then the cheaper of horizontal and vertical
slices within each window. The objective is pixels plus a fixed penalty
per window. At 20 MHz RGB565, 350 pixel times correspond to 280 µs.
This is a sensitivity parameter. The model does not simulate DMA overlap,
compute cost, panel timing or the memory needed to retain frames.

## Enter the ROM downloader from a running demo

This development firmware listens on the C3's local UART0 at 115200 baud.
Close any serial monitor first. In the ESP-IDF Python environment with
pyserial and esptool 5, run from this example directory, with PORT set
to the specific board's serial device.

```sh
python3 tools/enter_boot.py "$PORT" --check
python3 tools/enter_boot.py "$PORT"
esptool --chip esp32c3 -p "$PORT" --before no-reset --after no-reset --no-stub flash-id
```

The first command checks the listener without confirming a restart.
The second confirms a fresh ticket and asks the application to restart.
The third probes ROM without requesting a hardware reset and leaves it
in download mode. Only a successful ROM probe confirms entry. If the
confirmation times out, check ROM before deciding whether to retry.

To leave ROM without flashing, run the following command with the same
port. It releases the BOOT strap before pulsing EN and checks for
PFD_START. Only replay exports run benchmarks before TSX resumes.

```sh
python3 tools/enter_boot.py "$PORT" --run
```

None of these commands writes flash. On the tested LCKFB board with
a USB-UART bridge, deasserting DTR and RTS in sequence at port open
could reset the MCU. The handshake keeps pyserial's default line states.
Only the initial query may retry. Confirmation is sent once. During
acceptance, using esptool 5.7.0 with `--after hard-reset` alone left the
device in ROM. The explicit reset sequence above restored the application.

The [listener](board/main/download.c) checks the RX FIFO after the
last panel transfer drains. It accepts only a complete LF-ended
request followed by a matching confirmation within three seconds.
The handshake rejects stray input. Anyone with console access can request
a restart. Keep this feature confined to a trusted development console.
The request sets a volatile ESP32-C3 boot selection bit. No persistent
setting, custom bootloader or eFuse change is involved. If the application
is halted, the port is unavailable or ROM cannot be reached, use physical
BOOT and RESET. A ROM downloader cannot run the application's commands.

The [host checks](#host-checks) exercise the serial handshake without opening a port.
