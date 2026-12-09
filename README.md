# EmbedTS

EmbedTS 将面向嵌入式系统的 TypeScript 编译为原生应用。构建器使用 tsrs 检查源码，将受支持的 TypeScript 转成 Rust，再交叉编译为 **EmbedTS Application（`.etapp`）**。当前目标为 ESP32-S31。

| 目录 | 职责 |
| --- | --- |
| [rust/builder](rust/builder/README.md) | 原生 `embedts` 命令，类型检查、Rust AOT、目标检测、USB 安装 |
| [typescript](typescript/README.md) | 可选 pnpm 工作区，包含 SDK、应用源码和命令入口 |
| [typescript/examples](typescript/examples/README.md) | Hello、Snake 和旧版示例源码 |
| [docs](docs/architecture.md) | 构建、应用格式与原生宿主接口 |
| [tests](tests/README.md) | 脱离源码 checkout 的构建验证与设备显示基准 |

## 原生命令

使用预编译的 `embedts`，或从仓库根目录构建。S31 应用编译需要 Rust 和相应目标库。原生命令可在只有 Rust 工具的构建机上运行。安装已构建的应用只需 `embedts` 与 USB 端口。

```sh
(cd rust && cargo build -p embedts-builder --locked)
rust/target/debug/embedts doctor --target s31
rust/target/debug/embedts check typescript/examples/hello/scripts/main.ts
rust/target/debug/embedts build typescript/examples/hello/scripts/main.ts --out artifacts/hello.etapp
rust/target/debug/embedts app typescript/examples/games/snake --out artifacts/snake
rust/target/debug/embedts push artifacts/snake/snake --port PORT --run
```

`doctor` 和构建命令会在交互终端提示安装缺失的 Rust 目标。在 CI 中可显式传入 `--install-target`。应用源码目录使用 `embedts.workspace.json` 选择 SDK，例如 `{"sdk":"node_modules/@dango/sdk"}`。命令行 `--sdk SDK_DIR` 优先于项目配置。

EmbedTS 0.4.0 与 [dangoOS v0.8.0 的 EmbedTS 固件](https://github.com/umbrella22/dangoOS/releases/tag/v0.8.0) 一起使用。升级到 ABI 3 需更新固件并重新构建 `.etapp`。沿用应用 ID 安装会继续使用 `/data/appdata/<id>`。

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
