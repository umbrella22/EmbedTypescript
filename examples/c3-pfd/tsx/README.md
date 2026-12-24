# PFD TSX

The default [replay entry point](scripts/main.tsx) uses the EmbedTypescript
display v1 API and a synchronous `screen.frame` callback. It cycles through cruise,
aerobatics, warning, wireframe, hold and forced cruise. This simulator
does not read sensors. One step represents 100 ms of simulated time.

Build the compiler from this repository with
`cargo build --locked -p embedts-builder` in its root. Use the matching
0.6.0-dev.6 SDK and CLI for `Frame`, `Draw` and callable computed values. From this directory run `bash export.sh` to generate
the RV32IMC static Rust app for the [board host](../board/Cargo.toml).
Set EMBEDTS_ROOT or override EMBEDTS_CLI and EMBEDTS_SDK separately
when exporting from another location.

Pass a new directory to `bash export.sh` for a separate export. Treat the
generated code as replaceable. Edit scripts/main.tsx and re-export before
building a changed app. Neither the native-only test nor this source tree
depends on a previous Cargo build directory.

## Six-screen entry

Use `PFD_SOURCE=gallery bash export.sh` to build [gallery.tsx](scripts/gallery.tsx).
The [board service](sensors/gallery.d.ts) reports the page, time, step, mode
and optional touch coordinates. Flight, Home, Printer and EVA use the sensor
service. Solar and Monitor animate automatically. Serial AUTO selects
repeatable inputs on the five non-flight pages.
See [verification, fonts, BOOT and serial controls](../GALLERY.md).

## Live sensor entry

Use `PFD_SOURCE=sensors bash export.sh` to build [live.tsx](scripts/live.tsx)
in a fresh checkout. The local [service](sensors/index.d.ts) carries a
single coherent set of display values for each frame. The IMU and compass
are polled independently and the latest validated climate pair is reused.
See the [board instructions](../README.md#live-board-sensors) for units,
limitations and host simulation. The default replay and live entries share
the [instrument drawing functions](scripts/components).

## Reactive label experiment

[heading-probe.tsx](scripts/heading-probe.tsx) is a separate desktop
fixture. Run from this directory with a fresh output location.

```sh
root=../../..
"$root/target/debug/embedts" dev scripts/heading-probe.tsx \
  --sdk "$root/packages/sdk" --size 240x320 --steps 32 \
  --out ../board/out/heading-probe --locked --offline
```

The view has stable heading and attitude keys. Independent signals drive
a computed heading caption and the vertical horizon position. The trace
contains a mount at 0 ms, pitch at 50 ms, heading at 100 ms, both at
200 ms and unmount at 250 ms. Setting heading to the same value at 150 ms
produces no render. In the static export, the compiler guards the label
and the local canvas with separate signal versions.

This is a pitch-only test. In EmbedTS 0.6.0-dev.4 the embedded view.canvas
v1 list supports up to 32 flat rectangles. It cannot express the diagonal
lines and filled ground triangle used for roll. The main PFD keeps its
display v1 lease. The [current host](../board/src/embedts.rs) does not implement
the probe's view, view.canvas, view.unmount or timer wake requirements.
Do not open a second screen alongside the view. A future hybrid needs
one view owner, a richer drawing surface and one compatible LVGL provider.
Keep label position and clipping explicit and compare actual glyph pixels
before substituting native labels for the existing text commands.

The [replay](scripts/replay.tsx) uses reactive fields and named `computed` functions for
heading, battery percentage, voltage, airspeed, ground speed, altitude
and vertical speed. Each instance builds the bank arc, inner tick
endpoints and throttle dial vertices once. Each trace segment reuses
the endpoint of the preceding segment. The tape helper receives
formatted captions. The allocation comparisons below refer to earlier
builds and must be measured again for this layout. Live mode draws the
[dashboard](scripts/dashboard.tsx) directly from the snapshot.

## Optional retained panels

The generated app requires display v1 and queries two example-specific
capabilities through the core supports API once per six-scene cycle.
An ordinary host reporting neither capability receives all six panels
on every step. The application always advances the simulation, writes
its fields and calls present. Only pure drawing work may be omitted.

- With `pfd.panels` version 1, the host retains the last complete
  command list per panel. A scene's first frame must supply all six
  backgrounds in painter order. Later submissions replace whole
  panels in the same relative order. An omitted panel transfers its
  command vector to the next frame. A forced redraw can still replay
  the complete list.
- With both that capability and `pfd.rates` version 1, the rates block
  can be omitted when its power inputs are unchanged. The local host
  recognizes the instrument background and three cards as a ten-command
  prefix, checks the previous rates card and copies the remaining
  commands. Warning tiles and the chart use other complete layouts.
  Any layout change must update this agreement and the command oracle.

The [TSX producer](scripts/replay.tsx) gives each group an independent
`trackChanges()` binding. For example, `altitude(alt, vsi) || full`
observes both inputs even on a forced redraw. The alert blink affects
attitude. The chart advances on even steps. Power feeds the subpanel only
when the host retains it. Every scene starts with a forced redraw.

Read the seven derived captions by calling them, e.g. `headingText()`. Graphics functions
also cache eligible local expressions such as the G-load and temperature
captions when their inputs repeat. The live entry still supplies the whole
dashboard. Each entry owns its Screen and awaits one frame per step.
Only drawing helpers receive a borrowed Frame. The [readouts](scripts/components/readouts.tsx)
use typed Draw functions, with no screen argument or mount phase. The strip
renderer reports no persistent framebuffer, so automatic scene damage
tracking would not authorize dropping panel commands. Input comparisons
cannot confirm successful publication. The local host
owns both the lease and retention. A host that loses that state must
restart with a full scene before admitting patches. No SDK or public
rs_lvgl contract is extended by the two local capability names.

## Static component and canvas controls

These isolated host experiments used the [panel probe](scripts/panel-probe.tsx)
and a local EmbedTS build with computed-key guards. Each variant ran
through unmount at 450 ms. Three static-export runs per fixture gave
identical request streams. Desktop app allocation counts cover the
whole run. RV32 sizes measure the exported run future alone.

| Static labels before the three readings | Desktop allocations | Peak app bytes | RV32 future bytes | Mount / five patches, bytes |
| --- | ---: | ---: | ---: | ---: |
| 8 inline | 50 | 2,285 | 624 | 302 / 102 |
| 8 inside one component | 140 | 6,134 | 544 | 302 / 102 |
| 24 inline | 51 | 4,973 | 624 | 700 / 102 |
| 24 inside one component | 141 | 14,529 | 544 | 700 / 102 |

The component returned a view of the same keyed, literal labels and
took no arguments. Requests matched the corresponding inline page byte
for byte. The generated component path built a full node vector on each
evaluation. The flat page used the compiler's incremental renderer.
Inlining trades lower heap traffic for 80 extra bytes in this RV32 future.
Any compiler optimization must preserve widget limits, keys, scope,
lifecycle and evaluation order. The 28-node case needs view.widgets32.

For a second control, add 24 fixed 4 × 4 ticks at y = 10 to the pitch
canvas. Moving the top 24 rows into a separate canvas and subtracting
24 from the local y coordinates of the two moving rectangles
kept the six displayed frames pixel-identical in a software
reconstruction. Mount grew from 350 to 372 bytes. The five patches
fell from 582 to 102 bytes because two updates each omitted 24
ten-byte rectangles. This changes widget identity and requires a
disjoint region. A moving horizon that crosses the ticks needs a
different composition strategy.

### Reusing commands on the full display

In a separate host-only copy of [main.tsx](scripts/main.tsx), a capability
check allowed the producer to skip 35 static arc and tick lines and
10 aircraft rectangles on subsequent attitude updates. Each scene
started with a complete frame. The host restored both fragments in
painter order from the previous frame before computing damage. The
control host declined the capability. All three runs matched the
native command lists, raster output and transfer windows. This is a
scene-specific prototype. The regular app and SDK have no such API.

| Scene | Submitted commands over 47 updates, control → reuse |
| --- | ---: |
| Cruise or forced full | 5,414 → 3,299 |
| Aerobatics | 8,381 → 6,266 |
| Warning | 4,708 → 2,593 |
| Wireframe | 5,367 → 3,252 |
| Hold | 130 → 130 |

On an arm64 Mac, the median time per 288-step cycle fell from 2.572 to
2.079 ms across 16 alternating pairs of 12 cycles each after warmup.
This includes scene entry, producer polling, fragment restoration and
damage preparation. Rendering, SPI and device scheduling are excluded.
Each restored frame copies 45 commands of 56 bytes each, plus moves
to restore order. Verify this cost and cache invalidation on the target
before applying the approach more broadly.

## Compiler-selected panel updates

The separate [panel probe](scripts/panel-probe.tsx) uses three native
labels and a two-rectangle pitch display. It has no manual dirty flags.
From this directory run the compiler and check the desktop trace.
Use an unused output directory and Python 3.10 or later.

```sh
root=../../..
"$root/target/debug/embedts" dev scripts/panel-probe.tsx \
  --sdk "$root/packages/sdk" --size 240x320 --steps 32 \
  --out ../board/out/panel-probe --locked --offline
python3 ../tools/panel-check.py ../board/out/panel-probe/trace.json
```

The [checker](../tools/panel-check.py) accepts additional trace paths and compares
all nodes and logs. A pitch change updates only the canvas. Speed and
altitude also feed the shared warning label. An equal input, a changed
input with unchanged formatted output, and a change reverted within
one wake produce no service update. That alone cannot tell whether
the compiler rebuilt the node before the runtime discarded it.

An isolated compiler experiment on EmbedTS 0.6.0-dev.4 at
`8422151700b5378acfe518919bb88457203f91c8` tested the same source
against three builds. The stock AOT dependency analysis treats
`Math.floor(speed.get() / 10)` as untracked, despite lowering the
arithmetic to a specialized division. The first variant recognizes a
global single-argument numeric floor call only if the argument's
dependencies are known. The second also uses the existing stable output
revision for observed floor projections. This lets the display skip
formatting when raw speed changes from 640 to 645 but both show 64.

| Desktop compiler | App allocations | Peak app bytes | Future bytes |
| --- | --- | --- | --- |
| Stock | 63 | 1251 | 936 |
| Input version | 54 | 1011 | 1016 |
| Output revision | 48 | 1011 | 1032 |

All three traces per variant matched. Separate Rust hosts ran the static
exports and compared every request byte over three lifecycles. Each had
one mount, nine polls, five updates and one unmount. Wrapping the input
in a logging helper preserved all nine calls. The heading probe also
matched. The larger future is a cost of retained state. These metrics
describe the desktop fixture. This historical comparison used isolated compiler builds.
The main display v1 export was byte-identical across stock and output
revision builds, so the C3 measurements do not include a compiler gain.

## Scalar dependencies across three labels

The source compiler now recognizes the four numeric operations below.
Rebuild the source CLI before comparing against a previous compiler.
Only simple numeric expressions on direct signal reads use the
recomputed output key. Conditional and effectful reads keep conservative
handling. The historical variants below are experimental controls.

The [meter probe](scripts/meter-probe.tsx) exercises negative temperature,
absolute power, a changing clamp and a shared warning. Run the stock CLI
from this directory with a fresh output path. Additional trace paths
can be passed to the [checker](../tools/meter-check.py).

```sh
root=../../..
"$root/target/debug/embedts" dev scripts/meter-probe.tsx \
  --sdk "$root/packages/sdk" --size 240x320 --steps 32 \
  --out ../board/out/meter-probe --locked --offline
python3 ../tools/meter-check.py ../board/out/meter-probe/trace.json
```

At EmbedTS revision `8422151700b5378acfe518919bb88457203f91c8`,
an isolated compiler experiment compared four builds. The input guard
recognizes global numeric floor, abs, min and max calls of known arity
only when dependencies of every argument can be proven. The output
revision adds a memoized result. The last variant recomputes these
numeric projections, storing the output bits in the existing change
key with NaNs normalized and signed zeros distinct.

| Meter | Desktop app allocations | Peak app bytes | Desktop future bytes | RV32 future bytes |
| --- | ---: | ---: | ---: | ---: |
| Stock | 92 | 902 | 712 | 456 |
| Input guard | 66 | 789 | 1040 | 696 |
| Output revision | 54 | 789 | 1048 | 704 |
| Recomputed key | 54 | 789 | 888 | 576 |

RV32 sizes come from cross-compiling `size_of_val` of the exported
run future with the same minimal host. They exclude heap, task stack
and transport. The desktop allocator measures a different host.
On a variant with changing inputs but constant labels, app allocations
fell from 79 to 15. With both readings changing their display every
wake they stayed at 103. The [panel probe](scripts/panel-probe.tsx)
went from 63 to 48, with a 608 to 624 byte RV32 future.

The desktop traces matched across twelve inputs. For eleven of them,
including calls with side effects in a conditional or the second
argument and a reciprocal exposing signed zero, separate Rust hosts
also compared every static export request and log across three runs.
The heading control used the desktop trace only. These variants remain
experimental. Check extra evaluation cost and target memory before
adopting any guard. The stock and recomputed-key exports of the actual
PFD had identical Rust source. No board timings here depend on a patched
compiler.

## Earlier host allocation comparison

The board build has seven memoized captions. To isolate their effect,
compare the previous three-caption export with fixed geometry alone,
four extra captions alone, both changes, and both changes with the
extra captions read inside the tape function. Use the same display v1
adapter and compare all 288 command lists. Count System allocation and
reallocation requests around start/poll, excluding rendering. After a
warm-up cycle, five rotations of five measured cycles per export on an
arm64 Mac yielded the following per-cycle requests and median times.

| Export | Calls | Requested bytes | Producer ms |
| --- | ---: | ---: | ---: |
| Previous | 23,940 | 74,990 | 3.32 |
| Fixed geometry only | 23,940 | 74,990 | 2.88 |
| Extra captions only | 23,906 | 77,604 | 3.23 |
| Both, earlier tape build | 23,906 | 77,604 | 2.93 |
| Both, read at draw site, previous strip build | 22,754 | 73,541 | 3.02 |

The cached value is cloned on a memo hit. Passing a caption as an owned
argument also causes the generated tape helper to clone it for display.
Reading the memo at the draw site removed four requests per frame in
the host experiment. All variants emitted identical commands. Requested
bytes are cumulative traffic, not peak or retained heap. These host
timings do not estimate device frame rates.
