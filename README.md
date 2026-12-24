# EmbedTS

**English** · [简体中文](README.zh-CN.md) &nbsp; / &nbsp; [Documentation](docs/README.md) · [Changelog](CHANGELOG.md) · [Examples](examples/) · [SDK](packages/sdk/) · [CLI](crates/builder/) · [Architecture](docs/knowledge/architecture.md)

Write an embedded application in TypeScript or TSX. EmbedTS checks a supported subset of TypeScript, generates Rust, and compiles it ahead of time. The device runs native code without a JavaScript VM, browser, or frontend framework.

Use TSX for native controls, Canvas for custom graphics, or the same SDK without a display. Run a desktop replay, package an ESP32-S31 app for dangoOS, or link the application into a C or Rust host.

## Run a counter without a board

Choose one of the two paths below. Both need Rust 1.100+, Cargo and a host linker. Only run trusted projects: preview executes native code on your computer.

**Without a checkout.** In an empty directory, install the CLI and SDK. Add `--features scope` to `cargo install` for live simulation.

```sh
cargo install embedts-builder --version '=0.6.0-dev.6' --locked
npm install --ignore-scripts --save-exact @embed-typescript/sdk@0.6.0-dev.6
embedts init counter --sdk node_modules/@embed-typescript/sdk/abi4
embedts check counter/scripts/main.tsx
embedts dev counter/scripts/main.tsx --input counter/.embedts-src/input.json --steps 24 --out replay
```

Open `replay/index.html`. The `abi4` directory preserves the templates’ `@embedts/sdk` imports. After `init`, the project has its own SDK copy. To skip npm, use the [standalone kit](docs/guides/first-app.md).

**From source.** Run from the repository root. The native CLI does not require Node.js or Python. The first build may download Cargo dependencies.

```sh
cargo build --locked -p embedts-builder
cli=./target/debug/embedts
"$cli" init artifacts/counter
"$cli" check artifacts/counter/scripts/main.tsx
"$cli" dev artifacts/counter/scripts/main.tsx \
  --input artifacts/counter/.embedts-src/input.json --steps 24 --out artifacts/replay
```

For the source build, open `artifacts/replay/index.html`. In either replay, step through **Add → Add → Reset**. The label reads `Count 0 / Double 0`, then `1 / 2`, `2 / 4`, and `0 / 0`. Use fresh directories for `init` and `--out`.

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

Change `* 2` to `* 3` in `artifacts/counter/scripts/main.tsx`, rename `Double` to `Triple`, and repeat `dev` with `--out artifacts/triple`. Compare the two replays with the same input. [How the compiler tracks dependencies →](docs/knowledge/inside-counter.md)

## Choose a delivery path

| Destination | Command | Output |
| --- | --- | --- |
| [Desktop](docs/guides/replay.md) | `dev --out` | A replay and `trace.json`; the optional `scope` feature adds [live LVGL inspection with EmbedScope](docs/guides/preview.md) |
| [ESP32-S31](docs/integration/host-abi.md) | `app` | An installable directory with `launcher.json`, an `.etapp` image, and assets |
| [C firmware](docs/integration/static-host.md) | `build --mode static --emit staticlib` | A static library and header for headless hosts using C ABI v1 |
| [Rust firmware](docs/integration/static-host.md) | `build --mode static --emit rust` | A `no_std` Cargo source package for a host that implements `sdk::Host` |

**ESP32-S31.** Install the `riscv32imafc-unknown-none-elf` Rust target. These commands build and inspect the counter locally; they do not write to a device.

```sh
./target/debug/embedts doctor --target s31
./target/debug/embedts app artifacts/counter --out artifacts/s31
./target/debug/embedts inspect artifacts/s31/counter
```

**C or Rust.** Start with the [headless example](examples/headless/scripts/main.ts). The [host walkthrough](docs/integration/static-host.md) builds the same source for C, Rust, and an ESP32-C3 board. Static hosts supply the platform services; they do not need dangoOS or its app loader.

**Native service bindings.** Try `embedts init room --template native` for a standalone replay and working C and Rust hosts. Use `contract` to review fixed-size service signatures and `--native-services` to generate Rust or C bindings from existing declarations. See the [walkthrough](docs/guides/first-app.md) and [binding requirements](docs/integration/native-services.md).

**Custom services without a display.** The [water meter example](examples/water-meter/README.md) runs one TypeScript task per reading, handles a full outbox, and links a simulated Rust host for desktop or bare-metal RV32. It does not depend on LVGL.

## Explore the repository

| Task | Start here |
| --- | --- |
| Write an app | [First project](docs/guides/first-app.md) · [TypeScript subset](docs/guides/typescript.md) · [TSX](docs/guides/tsx.md) · [Canvas](docs/guides/canvas.md) · [Motion Lab](docs/guides/motion-lab.md) · [All examples](examples/) |
| Trace an update | [Counter internals](docs/knowledge/inside-counter.md) · [From signal to pixels](docs/knowledge/inside-a-frame.md) · [Measured S31 resource budgets](docs/knowledge/budgets.md) |
| Work on the engine | [Compiler and CLI](crates/builder/) · [AOT lowering](crates/builder/src/aot/) · [Runtime](crates/runtime/) |
| Integrate a host | [Device contracts](crates/device/) · [LVGL adapter](crates/ui-rslvgl/) · [Typed extensions](docs/integration/service-extensions.md) |
| Maintain the toolchain | [SDK](packages/sdk/) · [Optional Node.js wrapper](packages/builder/) · [Build scripts](scripts/) · [Tests](tests/) · [Platform validation](docs/knowledge/validation.md) |

Cargo and pnpm both run from the repository root. For SDK and example development, see the [package workflow](packages/README.md). Run `./scripts/check.sh` after installing the S31 target, pnpm dependencies, and the [host test prerequisites](tests/README.md).

## Compatibility and license

`0.6.0-dev.6` is a development build. Pair the matching SDK with dangoOS 0.11.0 for S31 **ABI 4**. Rebuild ABI 3 and older images from source. Keep the app ID to reuse `/data/appdata/<id>`. `push` checks the firmware ABI and requested services before transfer. For a firmware upgrade, use the matching full package and follow its font and asset instructions; a full flash overwrites NOR.

[MIT](LICENSE). Examples retain their own licenses and source records. See [NOTICE](NOTICE.md).
