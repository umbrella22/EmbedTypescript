# 原生引擎

从仓库根目录运行 Cargo。构建 `embedts` 时，编译器内嵌配置、模板和生成代码需要的运行时源码；检查或编译应用时才读取 [SDK](../packages/sdk/)。

| 模块 | 入口 |
| --- | --- |
| [builder](builder/) | `embedts` 命令、类型检查、[AOT 降级](builder/src/aot/)、桌面预览、静态导出、S31 链接与 USB 部署 |
| [runtime](runtime/) | `no_std + alloc` 运行时、异步实例、响应式状态和视图差异比较 |
| [device](device/) | 逻辑设备接口、宿主 ABI 和可选 View 协议，不依赖具体芯片 |
| [ui-rslvgl](ui-rslvgl/) | 由宿主提供 LVGL 实例的 View 适配器，使用独立 Cargo 工作区 |

## 独立使用与发布

- 固件只需 `embedts-device` 和 `embedts-ui-rslvgl`（首发均为 `0.1.0`），由消费项目的 `Cargo.lock` 锁定；不要在固件中打开 `codegen`。
- `embedts-builder` 和 `embedts-runtime` 的首发为 `0.6.0-dev.1`。构建器精确依赖同版 Runtime，发布新版本时同步更新 `builder/Cargo.toml`。运行模拟器见[独立安装](../docs/guides/preview.md)。
- 内部依赖同时声明 `path` 和 `version`，仓库内联调走本地，Cargo 打包后只保留版本。模板从各自 crate 内嵌入；`Cargo.toml.in` 和 `Cargo.lock.in` 只在生成应用工程时才使用原文件名，避免 Cargo 把模板目录当作嵌套包排除。

**工具包与注册表分开发布。** 在 `main` 已包含的提交上推送 `embedts-v<版本>`，由 [Toolchain distributions](../.github/workflows/toolchain.yml) 在构建副本中同步版本，不改写分支。同一标签的检查和构建都通过后，[Publish toolchain release](../.github/workflows/release.yml) 将三个平台的[独立工具包](../docs/guides/first-app.md)、两个本地安装包和 `SHA256SUMS` 附到 GitHub Release。带预发布后缀的版本不替换 Latest。此流程不向 crates.io 或 npm 发布；[npm SDK](../packages/README.md) 仅由 `sdk-v*` 标签发布。

手动执行构建不会发布。若需补发，在原产物过期前从 `main` 运行 **Publish toolchain release**，输入原标签推送触发的 **Toolchain distributions** 运行 ID。它只复用该次构建，不覆盖不同内容的同名附件。仓库外复现时，在一次性源码副本中执行 `python3 scripts/stamp_toolchain.py embedts-v<版本>`，再用 `cargo build --release --locked -p embedts-builder` 构建。

发布 crate 时先检查 `cargo package --list`，按 **device → ui-rslvgl / runtime → builder** 的依赖顺序对有变化的包执行 `cargo publish --locked --dry-run`，确认后再发布并等待索引可用。适配器用 `--manifest-path crates/ui-rslvgl/Cargo.toml`；构建器增加 `--features scope` 验证可选依赖。发布后在仓库外用 `cargo install embedts-builder --version <版本> --locked --features scope` 复测，不使用路径补丁。

## 本地开发

构建器需要 Rust 1.100 或更新版本。工作区测试会编译 S31 样例，需先安装 `riscv32imafc-unknown-none-elf` 目标。LVGL 适配器测试另需 libclang。

```sh
cargo build -p embedts-builder --locked
target/debug/embedts doctor --target s31
cargo test --workspace --locked
cargo test --manifest-path crates/ui-rslvgl/Cargo.toml --locked
```

默认构建产物位于仓库根目录的 `target/`。`cargo clean` 会清除此目录，需保留的发行包和验收记录请放到工作区外。

接入新宿主可从[无屏测试](../tests/integration/headless/)和[宿主 ABI](../docs/integration/host-abi.md)开始。完整的验证步骤见[测试指南](../tests/README.md)。
