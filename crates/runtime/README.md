# embedts-runtime

`no_std + alloc` 的通用 Rust Runtime。它不安装全局分配器或 panic handler，不包含加载器、驱动、线程、LVGL、USB 或 JS 引擎。`sdk::Host` 的最低实现是时钟、日志和休眠；其余方法默认报告不支持。能力查询的 `false` 表示服务不可用，传输失败为 `Err`，不能混为一谈。

- [SDK](src/sdk.rs) 实现字符串、集合、数组、数值、启动参数、存储和 Surface。`device`、`view` 使用 `embedts-device` 的字节契约。
- [Instance](src/instance.rs) 持有一个装箱的 future。宿主串行 `start` / `poll` / `stop`；定时器或请求就绪时才恢复。用 Rust 接入时宿主管理自身分配器、任务和 panic 策略。不是零堆模式。
- [bridge](src/bridge.rs) 借用 ABI 4 回调表。[S31 动态模板](../builder/src/s31/module/main.rs) 安装映像内分配器、panic 入口及 `app_entry`；独立 [C 模板](../builder/src/static_app/module/ffi.rs) 另行接入 C 分配与中止函数。CLI 将相同 Runtime 源文件嵌入工具链，应用链接不需要本仓库。

Rust 宿主需要 Rust 1.101 或更新版本。通过 `embedts-runtime = "=0.6.0-dev.8"` 接入。`codegen` 仅供构建器读取生成工程所需的模板，固件和普通宿主无需启用。

见[宿主契约](../../docs/integration/host-abi.md)和[无屏实例](../../tests/integration/headless/src/main.rs)。从仓库根执行 `cargo run --locked --offline --manifest-path tests/integration/headless/Cargo.toml`，预期输出 `elapsed=25 pressed=true`。这是开发宿主；独立工程与 `local-capabilities` 的查询语义见 [静态宿主指南](../../docs/integration/static-host.md)。
