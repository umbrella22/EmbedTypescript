# 测试

`./scripts/check.sh` 从仓库根目录运行构建器、实际 SDK、Node 入口及 S31 示例的检查。Rust 构建测试需要安装 S31 目标。

[test_static.py](integration/test_static.py) 复制 CLI、SDK 和入口到独立目录，实链 C11、运行 Rust 宿主、验证等待与失败路径，并对照动态清单。需要 `cc`。`python3 -m unittest discover -s tests/integration -p test_static.py` 单独运行。可选的 [RV32 裸机验证](../docs/freedom.md) 另需 Spike 与交叉工具，不纳入无硬件默认检查。

[实战派 ESP32-C3](integration/static/esp32c3) 由 ESP-IDF 链接同一份 headless 的 RV32IMC 静态库，在真板验证 GPIO9、ST7789 反馈、时钟与取消回收。见 [构建与验收步骤](../docs/freedom.md#立创实战派-esp32-c3-真板验证)。默认检查不会访问串口或刷写。

[headless](integration/headless) 直接运行生成代码，覆盖时钟、等待取消、按键、类型化服务、可选降级和借用回复。运行 `cd tests/integration/headless && cargo test --locked --offline`，不依赖固件、LVGL、USB、Node 或 RISC-V 目标。

`tests/integration/ui-host` 在构建时用当前编译器和真实 SDK 生成 Rust，再在主机上执行。`semantics.ts` 同时由 Node 24+ 直接运行，测试逐行比较两边的输出；`screen.ts` 使用模拟显示服务，System Demo 使用内存 LVGL 显示器。可在该目录单独运行 `cargo test --locked --offline`（先 `cargo fetch --locked`）。Node 只用于开发测试，不是原生 CLI 的运行依赖；主机测试不代替 S31 实机验收。

`tests/integration/test_workspaces.py` 使用独立项目和外部 SDK 检查类型与打包。`scripts/check_distribution.py` 安装分发包，在空 PATH 下运行 `check`，允许冷构建调用宿主链接器，再仅用 Rust 工具离线复编，对照静态归档和两个入口生成的动态应用。

[Particle Radar](integration/benchmarks/README.md) 使用 S31 framebuffer 测试复杂绘图。

[Motion Lab](../docs/motion-lab.md) 覆盖真实 IMU 队列、帧间隔、应用堆与 STOP。`ui-host` 还会将完整分析仪降级后注入合成触摸，检查跨按钮拖动、暂停、文件缺失、写入读回和导出；此路径不代表真实触摸验收。
