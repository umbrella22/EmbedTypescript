# 测试

[实战派 C3](../examples/c3-pfd/README.md#host-checks)另有独立的原生像素和板级构建检查。常规检查包含图形函数、标量字段及文档示例的桌面测试，不会刷写开发板。

`./scripts/check.sh` 检查原生引擎、无屏宿主、LVGL 适配器、生成代码、SDK、命令入口和八个示例。它会交叉编译 S31 应用，不访问开发板。

[多文件 TSX 编辑器检查](integration/editor/README.md)包含标签、属性和帧方法提示、跳转、重命名、自动导入及错误用例。`pnpm typecheck` 覆盖类型用例。各编辑器的语言服务检查单独运行，需要指定其 TypeScript 路径。

## 首次准备

使用 Rust 1.101+（含 `rustfmt`）、Python 3.11+、C 工具链、libclang，以及 [package.json](../package.json) 指定的 Node.js 和 pnpm。请在仓库根目录安装目标和预取依赖。Rustup 按[工具链配置](../rust-toolchain.toml)选择版本，`check.sh` 会把当前选择传给在仓库外构建应用的 Cargo 子进程。适配器和两个测试宿主各有独立锁文件。

```sh
rustup target add riscv32imafc-unknown-none-elf
cargo fetch --locked
for project in crates/ui-rslvgl tests/integration/headless tests/integration/ui-host; do
  cargo fetch --locked --manifest-path "$project/Cargo.toml"
done
pnpm install --frozen-lockfile --ignore-scripts
./scripts/check.sh
```

## 单独验证

[test_static.py](integration/test_static.py) 复制 CLI、SDK 和入口到独立目录，实链 C11、运行 Rust 宿主、验证等待与失败路径，并对照动态清单。需要 `cc`。`python3 -m unittest discover -s tests/integration -p test_static.py` 单独运行。可选的 [RV32 裸机验证](../docs/integration/static-host.md) 另需 Spike 与交叉工具，不纳入无硬件默认检查。

[定长服务绑定](../docs/integration/native-services.md) 的 [契约与宿主](integration/test_atlas.py) 和 [响应脚本](integration/test_preview.py) 已纳入默认检查。另行执行 `cargo test --locked --offline -p embedts-builder --features scope --test scope` 验证真实 TCP 连接及热重建；`EMBEDTS_WATCH_ROUNDS=64` 用于拉长无屏失败与恢复用例。独立包检查 `scripts/check_standalone.py` 会对照同一工程的回放、C 与 Rust 输出。[RV32 三路对照](../examples/water-meter/README.md)和[ESP-IDF 最终链接](integration/static/esp-meter/run.sh)需额外工具，均不刷板。

[实战派 ESP32-C3](integration/static/esp32c3) 由 ESP-IDF 链接同一份 headless 的 RV32IMC 静态库，在真板验证 GPIO9、ST7789 反馈、时钟与取消回收。见 [构建与验收步骤](../docs/integration/static-host.md#立创实战派-esp32-c3-真板验证)。默认检查不会访问串口或刷写。

[headless](integration/headless) 直接运行生成代码，覆盖时钟、等待取消、按键、类型化服务、可选降级和借用回复。运行 `cd tests/integration/headless && cargo test --locked --offline`，不依赖固件、LVGL、USB、Node 或 RISC-V 目标。

`tests/integration/ui-host` 在构建时用当前编译器和真实 SDK 生成 Rust，再在主机上执行。`semantics.ts` 同时由 Node 24+ 直接运行，测试逐行比较两边的输出；`screen.ts` 使用模拟显示服务，System Demo 使用内存 LVGL 显示器。可在该目录单独运行 `cargo test --locked --offline`（先 `cargo fetch --locked`）。Node 只用于开发测试，不是原生 CLI 的运行依赖；主机测试不代替 S31 实机验收。

[TSX 原生控件](../docs/guides/tsx.md) 的测试在同一个 `ui-host` 工程：

- `cargo test --locked --offline --test signals -- --nocapture` 用主机专用计数器记录 TSX 节点的真实求值次数、发出的更新和 debug future 大小。`tests/protocol.rs` 测试二进制控件输入的边界。
- `page.tsx` 覆盖嵌套作用域、正常退出、失败和强停；`leases.tsx` 在同一个应用中反复交替 View 和 Canvas，并故意尝试重叠租用。`dashboard/scripts/main.tsx` 走真实 LVGL，主机注入开关、滑动和电量事件。
- S31 离线构建：在仓库根运行 `embedts app tests/integration/ui-host/dashboard --offline --out target/meter`。部署前确认板卡身份与服务版本，使用未占用的临时应用 ID；验收只移除该 ID。应用每次运行 100 个 tick，每 10 个 tick 请求一次电量。保持 Live、不触摸时，应报告 `meter release samples=10 ticks=100`、`live=0`、`ok=true`。在另一次运行里挂载后主动中断，预期没有 release 回调，但 STOP 仍成功。实际触摸须另外手验。
- 全量对照：仅将 `runPage` 的首个参数从 `() => <view …>…</view>` 改为 `() => { return <view …>…</view>; }`，保留相同的 `signal` / `computed`、事件、设备请求。对比 `native stats` 的 `allocs`、`peak` 和 `live`，排除被中断的轮次；这些是应用分配回调统计，不含宿主与 LVGL 的堆。

`tests/integration/test_workspaces.py` 使用独立项目和外部 SDK 检查类型与打包。`scripts/check_distribution.py` 安装分发包，在空 PATH 下运行 `check`，允许冷构建调用宿主链接器，再仅用 Rust 工具离线复编，对照静态归档和两个入口生成的动态应用。

[Particle Radar](integration/benchmarks/README.md) 使用 S31 framebuffer 测试复杂绘图。

[Motion Lab](../docs/guides/motion-lab.md) 覆盖真实 IMU 队列、帧间隔、应用堆与 STOP。`ui-host` 还会将完整分析仪降级后注入合成触摸，检查跨按钮拖动、暂停、文件缺失、写入读回和导出；此路径不代表真实触摸验收。
