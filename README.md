# EmbedTS

**English** · [简体中文](README.zh-CN.md) &nbsp; / &nbsp; [Examples](examples/) · [SDK](packages/sdk/) · [CLI](crates/builder/) · [Architecture](docs/architecture.md)

Write an embedded application in TypeScript or TSX. EmbedTS checks a supported subset of TypeScript, generates Rust, and compiles it ahead of time. The device runs native code without a JavaScript VM, browser, or frontend framework.

Use TSX for native controls, Canvas for custom graphics, or the same SDK without a display. Run a desktop replay, package an ESP32-S31 app for dangoOS, or link the application into a C or Rust host.

## Run a counter without a board

Without a checkout, install with `cargo install embedts-builder --version 0.6.0-dev.1 --locked`. Add `--features scope` for live simulation. Use the standalone kit's `sdk/` or fetch just the SDK with npm:

```sh
npm install --ignore-scripts --save-exact @embed-typescript/sdk@0.6.0-dev.1
embedts init counter --sdk node_modules/@embed-typescript/sdk/abi4
embedts check counter/scripts/main.tsx
```

The `abi4` directory preserves the templates’ `@embedts/sdk` imports. After `init`, the project has its own SDK copy. See [standalone installation](crates/builder/README.md).

From the repository root, use Rust 1.100+ with Cargo and a host linker. The native CLI does not require Node.js or Python. The first build may download Cargo dependencies.

```sh
cargo build --locked -p embedts-builder
cli=./target/debug/embedts
"$cli" init artifacts/counter
"$cli" check artifacts/counter/scripts/main.tsx
"$cli" dev artifacts/counter/scripts/main.tsx \
  --input artifacts/counter/.embedts-src/input.json --steps 24 --out artifacts/replay
```

Open `artifacts/replay/index.html` and step through **Add → Add → Reset**. The label reads `Count 0 / Double 0`, then `1 / 2`, `2 / 4`, and `0 / 0`. Use fresh directories for `init` and `--out`. Preview runs native code on your computer; only run trusted projects.

The generated [counter](crates/builder/templates/counter.tsx) binds two native buttons to a signal. The label reads the signal and its cached double:

```tsx
import { signal, computed, runPage } from "@embedts/sdk/view";
import { sleep } from "@embedts/sdk/system";

export async function main(): Promise<void> {
  const count = signal(0);
  const twice = computed(() => count.get() * 2);
  await runPage(
    () => <view theme={{ accent: "#147d73", radius: 14, font: "title" }}>
      <label key="title" text="EmbedTS" x={48} y={92} width={320} height={48} />
      <label key="value" text={`Count ${count.get()} / Double ${twice.get()}`}
        x={48} y={162} width={380} height={56} />
      <button key="add" text="Add" onClick="add" x={48} y={252} width={180} height={72} />
      <button key="reset" text="Reset" onClick="reset" x={252} y={252} width={180} height={72} />
    </view>,
    action => {
      if (action === "add") count.set(count.get() + 1);
      if (action === "reset") count.set(0);
    },
    async () => { await sleep(16); return true; },
  );
}
```

Change `* 2` to `* 3` in `artifacts/counter/scripts/main.tsx`, rename `Double` to `Triple`, and repeat `dev` with `--out artifacts/triple`. Compare the two replays with the same input. [How the compiler tracks dependencies →](docs/inside-counter.md)

## Choose a delivery path

| Destination | Command | Output |
| --- | --- | --- |
| [Desktop](docs/preview.md) | `dev --out` | A replay and `trace.json`; the optional `scope` feature adds live LVGL inspection with EmbedScope |
| [ESP32-S31](docs/host-abi.md) | `app` | An installable directory with `launcher.json`, an `.etapp` image, and assets |
| [C firmware](docs/freedom.md) | `build --mode static --emit staticlib` | A static library and header for headless hosts using C ABI v1 |
| [Rust firmware](docs/freedom.md) | `build --mode static --emit rust` | A `no_std` Cargo source package for a host that implements `sdk::Host` |

**ESP32-S31.** Install the `riscv32imafc-unknown-none-elf` Rust target. These commands build and inspect the counter locally; they do not write to a device.

```sh
./target/debug/embedts doctor --target s31
./target/debug/embedts app artifacts/counter --out artifacts/s31
./target/debug/embedts inspect artifacts/s31/counter
```

**C or Rust.** Start with the [headless example](examples/headless/scripts/main.ts). The [host walkthrough](docs/freedom.md) builds the same source for C, Rust, and an ESP32-C3 board. Static hosts supply the platform services; they do not need dangoOS or its app loader.

## Explore the repository

| Task | Start here |
| --- | --- |
| Write an app | [First project](docs/first-app.md) · [TSX and Canvas](docs/tsx.md) · [Motion Lab](examples/motion-lab/) · [All examples](examples/) |
| Trace an update | [Counter internals](docs/inside-counter.md) · [From signal to pixels](docs/inside-a-frame.md) · [Measured S31 resource budgets](docs/budgets.md) |
| Work on the engine | [Compiler and CLI](crates/builder/) · [AOT lowering](crates/builder/src/aot/) · [Runtime](crates/runtime/) |
| Integrate a host | [Device contracts](crates/device/) · [LVGL adapter](crates/ui-rslvgl/) · [Typed extensions](docs/exodus.md) |
| Maintain the toolchain | [SDK](packages/sdk/) · [Optional Node.js wrapper](packages/builder/) · [Build scripts](scripts/) · [Tests](tests/) · [Genesis roadmap](docs/genesis.md) |

Cargo and pnpm both run from the repository root. For SDK and example development, see the [package workflow](packages/README.md). Run `./scripts/check.sh` after installing the S31 target, pnpm dependencies, and the [host test prerequisites](tests/README.md).

## Compatibility and license

`0.6.0-dev.1` is a development build. Pair the matching SDK with dangoOS 0.9.0 for S31 **ABI 4**. Rebuild ABI 3 and older images from source. Keep the app ID to reuse `/data/appdata/<id>`. `push` checks the firmware ABI and requested services before transfer. For a firmware upgrade, use the matching full package and follow its font and asset instructions; a full flash overwrites NOR.

[MIT](LICENSE). Examples retain their own licenses and source records. See [NOTICE](NOTICE.md).
