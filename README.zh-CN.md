# EmbedTS

[English](README.md) · **简体中文** &nbsp; / &nbsp; [文档导航](docs/README.md) · [更新日志](CHANGELOG.md) · [应用示例](examples/) · [SDK](packages/sdk/) · [命令行](crates/builder/) · [架构](docs/knowledge/architecture.md)

用 TypeScript 或 TSX 开发嵌入式应用。EmbedTS 检查受支持的 TypeScript 语法，将源码转换为 Rust，再提前编译为原生代码。设备端无需 JavaScript 虚拟机、浏览器或前端框架。

用 TSX 编写原生控件，用 Canvas 绘制自定义图形，也可以用同一套 SDK 编写无屏应用。开发时在电脑上回放，交付时可以打包成 dangoOS 的 ESP32-S31 应用，或直接链接到 C、Rust 宿主。

## 不接开发板，先跑一个计数器

以下两种方式任选一种。需要 Rust 1.100 及以上版本、Cargo 和本机链接器。预览会在本机执行原生代码，请只运行可信项目。

**不检出源码**。在空目录安装 CLI 和 SDK。需要实时模拟时，给 `cargo install` 加上 `--features scope`。

```sh
cargo install embedts-builder --version '=0.6.0-dev.6' --locked
npm install --ignore-scripts --save-exact @embed-typescript/sdk@0.6.0-dev.6
embedts init counter --sdk node_modules/@embed-typescript/sdk/abi4
embedts check counter/scripts/main.tsx
embedts dev counter/scripts/main.tsx --input counter/.embedts-src/input.json --steps 24 --out replay
```

打开 `replay/index.html`。`abi4` 子目录保留模板的 `@embedts/sdk` 导入名。`init` 会把 SDK 复制到工程，后续编译无需 npm。不使用 npm 时，可选[独立工具包](docs/guides/first-app.md)。

**从源码构建**。在仓库根目录执行。原生 CLI 不依赖 Node.js 或 Python，首次构建可能需要下载 Cargo 依赖。

```sh
cargo build --locked -p embedts-builder
cli=./target/debug/embedts
"$cli" init artifacts/counter
"$cli" check artifacts/counter/scripts/main.tsx
"$cli" dev artifacts/counter/scripts/main.tsx \
  --input artifacts/counter/.embedts-src/input.json --steps 24 --out artifacts/replay
```

dev.6打开 `artifacts/replay/index.html`。两种方式都可以单步回放 **Add → Add → Reset**。标签从 `Count 0 / Double 0` 依次变为 `1 / 2`、`2 / 4`，最后回到 `0 / 0`。`init` 和 `--out` 需要使用新目录。

[计数器模板](crates/builder/templates/counter.tsx)把两个原生按钮绑定到同一个计数信号。标签读取当前值和由 `computed` 缓存的两倍值：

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

试着把 `artifacts/counter/scripts/main.tsx` 中的 `* 2` 改为 `* 3`，把 `Double` 改为 `Triple`。重新执行 `dev`，这次用 `--out artifacts/triple`，对照同一组点击产生的两份回放。[继续读：编译器如何追踪依赖 →](docs/knowledge/inside-counter.md)

## 选择交付方式

| 运行环境 | 命令 | 产物 |
| --- | --- | --- |
| [桌面回放](docs/guides/replay.md) | `dev --out` | 单步回放和 `trace.json`；启用 `scope` 后还可通过 [EmbedScope 实时检查 LVGL 控件](docs/guides/preview.md) |
| [ESP32-S31](docs/integration/host-abi.md) | `app` | 包含 `launcher.json`、`.etapp` 映像和资源的可安装目录 |
| [C 固件](docs/integration/static-host.md) | `build --mode static --emit staticlib` | 静态库和头文件，适用于实现 C ABI v1 的无屏宿主 |
| [Rust 固件](docs/integration/static-host.md) | `build --mode static --emit rust` | `no_std` Cargo 源码包，宿主实现 `sdk::Host` |

**ESP32-S31**：先安装 `riscv32imafc-unknown-none-elf` Rust 目标。以下命令只在本机打包并检查计数器，不会写入设备。

```sh
./target/debug/embedts doctor --target s31
./target/debug/embedts app artifacts/counter --out artifacts/s31
./target/debug/embedts inspect artifacts/s31/counter
```

**C 或 Rust**：从[无屏示例](examples/headless/scripts/main.ts)开始。[宿主接入指南](docs/integration/static-host.md)演示如何把同一份源码分别接入 C、Rust 和 ESP32-C3 开发板。静态宿主提供板级服务，无需 dangoOS 或动态加载器。

**原生服务绑定**：`embedts init room --template native` 提供带模拟输入、C 和 Rust 宿主的独立工程。用 `contract` 检查定长扩展签名，用 `--native-services` 从现有声明生成 Rust / C 接口。见[上手步骤](docs/guides/first-app.md)和[绑定要求](docs/integration/native-services.md)。

**无屏自定义服务**：[抄表示例](examples/water-meter/README.md)用 TS 处理累计读数、去重和队满重试。可在桌面或 RV32 裸机仿真中链接同一份 Rust 模拟宿主，不依赖 LVGL。

## 按任务查找源码和文档

| 想做什么 | 从这里开始 |
| --- | --- |
| 写一个应用 | [第一个工程](docs/guides/first-app.md) · [TypeScript 子集](docs/guides/typescript.md) · [TSX](docs/guides/tsx.md) · [Canvas](docs/guides/canvas.md) · [Motion Lab](docs/guides/motion-lab.md) · [全部示例](examples/) |
| 追踪一次更新 | [计数器原理](docs/knowledge/inside-counter.md) · [一帧的旅程](docs/knowledge/inside-a-frame.md) · [S31 实测资源预算](docs/knowledge/budgets.md) |
| 修改引擎 | [编译器与 CLI](crates/builder/) · [AOT 降级](crates/builder/src/aot/) · [运行时](crates/runtime/) |
| 接入新宿主 | [设备契约](crates/device/) · [LVGL 适配器](crates/ui-rslvgl/) · [类型化扩展](docs/integration/service-extensions.md) |
| 维护工具链 | [SDK](packages/sdk/) · [可选 Node.js 命令入口](packages/builder/) · [构建脚本](scripts/) · [测试](tests/) · [平台验证范围](docs/knowledge/validation.md) |

Cargo 和 pnpm 均从仓库根目录运行。修改 SDK 和示例时参阅[开发包工作流](packages/README.md)。准备好 S31 目标、pnpm 依赖和[主机测试环境](tests/README.md)后，运行 `./scripts/check.sh`。

## 兼容性与许可

`0.6.0-dev.6` 为开发版本。S31 使用 **ABI 4**，请配套使用同版 SDK 和 dangoOS 0.11.0。ABI 3 及更早的应用需从源码重新编译，保留应用 ID 可继续使用 `/data/appdata/<id>`。`push` 在传输前校验固件 ABI 和所需服务。跨代升级固件请使用匹配的 full 包，并按说明安装字体和团子资源；完整刷写会覆盖 NOR。

项目使用 [MIT 许可证](LICENSE)。各示例保留独立的许可和来源记录，详见 [NOTICE](NOTICE.md)。
