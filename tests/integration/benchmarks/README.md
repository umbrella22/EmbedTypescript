# Particle Radar

Particle Radar 使用 S31 原生 framebuffer 绘制持续更新的粒子与雷达背景。帧循环使用 `present()` 等待设备，按目标帧率补足等待时间。启动参数位于应用的 `launcher.json`。

```sh
embedts app tests/integration/benchmarks/particle-display --out artifacts/radar
embedts push artifacts/radar/bench-particle-display --port PORT --run --follow
```

串口输出 `radar.begin`、`radar.frame` 与 `radar.done`。设备的首帧日志记录首个实际提交的原生帧，可用于对照应用启动和显示节奏。

# Page Wake

[32 槽位页面](page-wake/idle.tsx) 用于对照同一份 TSX 的不同编译结果。11 个温度档位标签、11 个直接读数和 10 个静态标签。100 次继续唤醒中只有第 32、64 轮写入；宿主应只收到两次 Render，退出时有 `exit` 日志。在仓库根目录运行：

```sh
cli="$PWD/target/debug/embedts"  # 先 cargo build --locked -p embedts-builder
src="$PWD/tests/integration/benchmarks/page-wake"
lab=$(mktemp -d)
"$cli" dev "$src/idle.tsx" --sdk "$PWD/packages/sdk" --steps 512 --out "$lab/replay" --locked
sed 's/i <= 100;/i <= 1000000;/' "$src/idle.tsx" > "$lab/long.tsx"
"$cli" build "$lab/long.tsx" --sdk "$PWD/packages/sdk" --mode static \
  --target "$(rustc --print host-tuple)" --emit rust --out "$lab/app" --locked
cat "$src/probe.rs" >> "$lab/app/src/lib.rs"
cargo test --release --locked --lib --manifest-path "$lab/app/Cargo.toml" wake_bench::measure -- --nocapture
```

原时长的回放用于查 `trace.json` 中的分配、峰值与节点。延长到一百万轮的版本只测主机，`run_ns` 是整次应用的耗时，包含挂载、轮询、两次更新和卸载，不含编译与测试框架启动。探针用立即返回的空事件与模拟等待，不睡眠、不驱动 LVGL。比较两个编译器时分别导出，交替运行，舍去预热轮并报告中位数。不能把它换算成设备唤醒延迟。

## 按生命周期测量

以下使用**原始 100 轮**页面，不能复用上面的百万轮产物。从仓库根目录构建，探针只追加到临时包：

```sh
cli="$PWD/target/debug/embedts"
src="$PWD/tests/integration/benchmarks/page-wake"
lab=$(mktemp -d)
"$cli" build "$src/idle.tsx" --sdk "$PWD/packages/sdk" --mode static \
  --target "$(rustc --print host-tuple)" --emit rust --out "$lab/page" --locked
cat "$src/phases.rs" >> "$lab/page/src/lib.rs"
cargo test --release --locked --lib --manifest-path "$lab/page/Cargo.toml" \
  wake_phases::measure -- --nocapture
```

[分段探针](page-wake/phases.rs)使用 `Instance::start(run(...))`，模拟等待首次返回 Pending，下一次 poll 恢复。宿主立即确认 View 请求，不模拟输送像素。探针检查请求顺序、首帧节点数、两个 Render 的时刻和修改数、挂载与退出日志、101 次事件轮询和 101 次等待。

| 输出 | 计时边界 |
| --- | --- |
| `mount` | 启动、能力检查、构造首帧、enter 和第一次空输入轮询，直到首次挂起 |
| `idle_mean` | 第 1–31、33–63、65–100 轮分三段计时；三段总和除以 98 |
| `update11`、`update22` | 第 32、64 轮各一次 poll，含信号写入、组帧、模拟 ACK 和下一次空输入轮询 |
| `unmount` | 第 101 次恢复，wake 返回 false、卸载、exit、任务释放与 STOP |

每个进程先预热 200 个完整生命周期，再测 3,000 个，输出各列 P50 / P95（ns）。`idle_mean` 的分位数是**每个生命周期内空轮平均耗时的分位数**，不是单轮尾延迟。结果含主机计时、宿主检查和调度开销，关注相同机器和设置下的交替对照；不能由此推出板上最大 poll 的成因。

## 无屏合成采样

从仓库根目录执行。主机需要 Rust 工具链与 C 链接器；可选的 RV32 复验另需 Rust 的 `riscv32imac-unknown-none-elf` 目标、RISC-V GCC / binutils 和支持 Zicntr 的 Spike。脚本离线构建，先按[测试指南](../../README.md)准备依赖。

```sh
cargo build --locked -p embedts-builder
lab=$(mktemp -d)
probe=tests/integration/benchmarks/headless/measure.sh
"$probe" target/debug/embedts packages/sdk "$lab/host"
"$probe" target/debug/embedts packages/sdk "$lab/rv" rv32
```

[合成采样](../headless/telemetry.ts) 每轮读取三份固定记录，经过解构、错误清理、数组投影和缺值回退。两个宿主都检查两行日志、同步完成和 STOP 后零存活，舍弃一轮预热。区间包括 start、宿主日志校验和 stop，不含编译、排序、输出报告。桌面用单调钟记录 1001 轮，单位 ns；RV32 用 `instret` 记录 101 轮指令数，不是时钟周期或设备延迟。p50 / p95 取排序后的最近秩。探针复用 8 KiB 涂栈、2 KiB 顺序分配区；`heap_peak` 是同时存活的请求字节，`arena_peak` 还包括对齐与尚未回绕的空间，`stack_watermark` 包含探针自身。均为这条路径的观测值，不是所有输入的上界。比较版本时保持脚本、TS、编译参数和工具链一致。
