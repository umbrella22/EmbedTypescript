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

### 发布 Rust 包

1. 更新有变化的 crate 版本和用到新接口的最低依赖版本，提交相关锁文件。Builder 与 Runtime 保持同版，同时同步工具链及内部 SDK 的版本；这不发布 npm。Device 和 UI 可独立升级。注册表版本取自清单，不由 CI 猜测兼容级别。
2. 用 `python3 scripts/release_crates.py --tag crates-v<版本>` 或手动运行 [Publish Rust crates](../.github/workflows/crates.yml) 演练。检查输出的包名、版本和 SHA-256。脚本比较 crates.io 实包的源码、有效清单和 CLI 锁文件。同版不同内容、版本倒退或无意义的升版会报错。只在仓库外的临时副本中合并工作区，让 Cargo 同时验证尚未上线的依赖及 `scope`。
3. 确认发布后，在 `main` 已包含的提交上推送 `crates-v<本批次某个待发版本>`。一个标签发布**这批所有待发包**。只有标签自身的检查和演练都通过才会申请 crates.io 短期凭据。四个包的 Trusted Publisher 均需绑定 `umbrella22/EmbedTypescript`、`crates.yml`、环境 `crates-io`，该环境只允许 `crates-v*` 标签。
4. 按 **device → runtime → ui-rslvgl → builder** 发布，逐包核对演练摘要及索引。失败时检查日志，修复临时问题后重跑原任务，已确认的包不会重复上传；不要移动标签。发布后用 [仓库外验证](../scripts/check_crates.sh) 安装标准和 `scope` 版 CLI，测试原生模板和无屏宿主。

## 本地开发

构建器、运行时和 LVGL 适配器需要 Rust 1.101 或更新版本。仓库通过 [rust-toolchain.toml](../rust-toolchain.toml) 固定本地开发和 CI 使用的工具链。工作区测试会编译 S31 样例，需为这套工具链安装 `riscv32imafc-unknown-none-elf` 目标。LVGL 适配器测试另需 libclang。

```sh
cargo build -p embedts-builder --locked
target/debug/embedts doctor --target s31
cargo test --workspace --locked
cargo test --manifest-path crates/ui-rslvgl/Cargo.toml --locked
```

默认构建产物位于仓库根目录的 `target/`。`cargo clean` 会清除此目录，需保留的发行包和验收记录请放到工作区外。

接入新宿主可从[无屏测试](../tests/integration/headless/)和[宿主 ABI](../docs/integration/host-abi.md)开始。完整的验证步骤见[测试指南](../tests/README.md)。
