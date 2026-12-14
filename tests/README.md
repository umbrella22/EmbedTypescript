# 测试

`./scripts/check.sh` 从仓库根目录运行构建器、实际 SDK、Node 入口及 S31 示例的检查。Rust 构建测试需要安装 S31 目标。

[headless](integration/headless) 直接运行生成代码，覆盖时钟、等待取消、按键、类型化服务、可选降级和借用回复。运行 `cd tests/integration/headless && cargo test --locked --offline`，不依赖固件、LVGL、USB、Node 或 RISC-V 目标。

`tests/integration/ui-host` 在构建时用当前编译器和真实 SDK 生成 Rust，再在主机上执行。`semantics.ts` 同时由 Node 24+ 直接运行，测试逐行比较两边的输出；`screen.ts` 使用模拟显示服务，System Demo 使用内存 LVGL 显示器。可在该目录单独运行 `cargo test --locked --offline`（先 `cargo fetch --locked`）。Node 只用于开发测试，不是原生 CLI 的运行依赖；主机测试不代替 S31 实机验收。

`tests/integration/test_workspaces.py` 使用独立项目和外部 SDK 检查类型与打包。`scripts/check_distribution.py` 安装分发包，在空 PATH 下运行 `check`，再仅用 Rust 工具构建并比较两个入口生成的原生应用。

[Particle Radar](integration/benchmarks/README.md) 使用 S31 framebuffer 测试复杂绘图。

[Motion Lab](../docs/motion-lab.md) 覆盖真实 IMU 队列、帧间隔、应用堆与 STOP。`ui-host` 还会将完整分析仪降级后注入合成触摸，检查跨按钮拖动、暂停、文件缺失、写入读回和导出；此路径不代表真实触摸验收。
