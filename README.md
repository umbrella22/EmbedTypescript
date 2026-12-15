# EmbedTS

EmbedTS 将面向嵌入式系统的 TypeScript 编译为原生应用。构建器使用 tsrs 检查源码，将受支持的 TypeScript 转成 Rust，既能生成 ESP32-S31 的动态 **EmbedTS Application（`.etapp`）**，也可将同一份源码[静态链接到 C 或 Rust 工程](docs/freedom.md)。静态应用不需要 dangoOS、显示屏或 USB。见 [Genesis 路线](docs/genesis.md) 和 [Exodus 迁移与最小工程](docs/exodus.md)。

| 目录 | 职责 |
| --- | --- |
| [rust/builder](rust/builder/README.md) | 原生 `embedts` 命令，类型检查、Rust AOT、目标检测、USB 安装 |
| [rust/runtime](rust/runtime/README.md) | `no_std + alloc` 的 SDK 实现、异步实例、借用回复和 ABI 适配 |
| [rust/device](rust/device/README.md) | 无芯片依赖的 `no_std` 宿主接口、逻辑设备与二进制协议 |
| [typescript](typescript/README.md) | 可选 pnpm 工作区，包含 SDK、应用源码和命令入口 |
| [typescript/examples](typescript/examples/README.md) | Hello、Headless、System Demo、Motion Lab 和四个游戏 |
| [docs](docs/architecture.md) | 构建、应用格式与原生宿主接口 |
| [tests](tests/README.md) | 脱离源码 checkout 的构建验证与设备显示基准 |

## TSX 与 Canvas

[从一个可点击的计数器开始](docs/tsx.md)。用 TSX 写函数组件、布局和点击事件，用 Canvas 写游戏、曲线或局部重绘。颜色可以写 `#abc`、`#65d7fa` 或 `rgb(124, 232, 192)`。布局与颜色字面量在构建机处理，设备端不需要前端框架。

[第一个工程](docs/first-app.md)：`embedts init counter` → `check` → `dev`，或用 `--template headless` / `extension`。`inspect` 可离线检查应用与静态导出，`monitor` 只监听串口。另见 [五档 S31 实测预算](docs/budgets.md)。

[在电脑上调试 TSX](docs/preview.md)：`embedts dev --scope --watch` 用 EmbedScope 查看真实 LVGL 控件、点击和截图，保存源码后重启应用（可选 `scope` 功能）。`--out` 保留离线单步回放和 Canvas 脏区对照。两者都不要求刷板。

[一帧的旅程](docs/inside-a-frame.md)：用同一个动画读懂 `signal`、`computed`、生成的 Rust、局部重绘和 S31 显示调度，亲手算一次为什么 2,688 B 的更新可能等 52 ms。

## 原生命令

使用预编译的 `embedts`，或从仓库根目录构建。S31 应用编译需要 Rust 和相应目标库。应用构建不需要 Python 或 Node.js；首次编译 Cargo 依赖时可能需要宿主链接器。安装已构建的应用只需 `embedts` 与 USB 端口。

```sh
(cd rust && cargo build -p embedts-builder --locked)
rust/target/debug/embedts doctor --target s31
rust/target/debug/embedts check typescript/examples/hello/scripts/main.ts
rust/target/debug/embedts build typescript/examples/hello/scripts/main.ts --out artifacts/hello.etapp
rust/target/debug/embedts app typescript/examples/games/snake --out artifacts/snake
rust/target/debug/embedts push artifacts/snake/snake --port PORT --run
```

`doctor` 和构建命令会在交互终端提示安装缺失的 Rust 目标。在 CI 中可显式传入 `--install-target`。应用源码目录使用 `embedts.workspace.json` 选择 SDK，例如 `{"sdk":"node_modules/@embedts/sdk"}`。命令行 `--sdk SDK_DIR` 优先于项目配置。

## C / Rust 静态集成

```sh
rust/target/debug/embedts build typescript/examples/headless/scripts/main.ts \
  --mode static --target "$(rustc --print host-tuple)" --emit staticlib \
  --launcher typescript/examples/headless/launcher.json --out artifacts/headless
cc -std=c11 -Iartifacts/headless tests/integration/static/host.c \
  artifacts/headless/libembedts_app.a -o artifacts/host
artifacts/host
```

`--emit rust` 生成可移植的 `no_std` Cargo 源码包。静态 C ABI v1 首先支持无屏应用，能力和内存边界、独立 Rust 工程及 RV32 裸机示例见 [Freedom](docs/freedom.md)。

## EmbedTS 0.6.0-dev.1：S31 ABI 4

与 dangoOS 0.9.0 固件和 `@embedts/sdk` 0.6.0-dev.1 配套使用。跨代升级使用匹配的 full ZIP，按包内说明同时安装字体和 v4 团子。**ABI 3 及更早的 `.etapp` 需从源代码重编。** 当前为本地开发版本，不是公开发行；0.5 候选与本版均为 ABI 4，加载仍取决于服务协商。 保留应用 ID 可继续访问 `/data/appdata/<id>`。刷写 full 会覆盖 NOR，安装资源无需格式化已挂载的 NAND。

触摸、运动、逻辑按键、短音、反馈和电池共用二进制设备入口。宿主按需实现 [`Device`](rust/device/README.md)，应用不再传入 GPIO 编号。使用 `@embedts/sdk/device` 的 `readTouch(0)` 读取快照，或 `readMotion(timeoutMs)` 等待采样。`push` 在开始传输前校验固件 ABI 和服务版本。见[宿主接口](docs/host-abi.md)和 [Motion Lab 三轴分析仪](docs/motion-lab.md)。

## 使用 pnpm 工作区

```sh
pnpm -C typescript install --frozen-lockfile --ignore-scripts
pnpm -C typescript toolchain:build
pnpm -C typescript check
pnpm -C typescript build:apps
```

`toolchain:build` 将本地编译器安装到 `typescript/.embedts/`。预编译分发的安装方式见[命令入口](typescript/packages/builder/README.md)。`embedts-toolchain.json` 锁定编译器版本、目标和原生 ABI。

## 验证

准备 Rust 目标和 pnpm 依赖后运行 `./scripts/check.sh`。CI 分别验证独立 Rust 源码、无 Rust 源码目录的 pnpm 消费端、发布包安装和使用仅含 Rust 工具的 PATH 构建应用。[工具链工作流](.github/workflows/toolchain.yml) 支持 Linux x64、macOS arm64 和 macOS x64 的构建器分发。
