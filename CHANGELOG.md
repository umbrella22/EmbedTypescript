# EmbedTS Changelog

## embedts-ui-rslvgl 0.2.0 — 2026-12-23

- The standalone UI adapter requires `rs_lvgl_sys` 0.17.x and uses EmbedScope 0.7 for optional inspection. Upgrade the host's direct rs_lvgl dependencies together. Check `cargo tree -i rs_lvgl_sys` for a single provider.
- The local preview and host tests use the same dependency versions. The compiler, CLI and SDK stay at 0.6.0-dev.5. S31 ABI 4 is unchanged.

## 0.6.0-dev.5 — 2026-12-23

EmbedTS skips redundant TSX work across simple components, precompiles static Canvas rectangles and reduces request buffer growth. S31 ABI 4 and static C ABI 1 are unchanged.

### TSX 与 Canvas

- 简单函数组件支持 `runPage` 逐节点更新。编译器能追踪参数可静态分析的 `Math.floor`、`Math.abs`、双参数 `Math.min` 和 `Math.max`。计算结果没变时，只依赖这个结果的标签可以跳过重复构造。
- 内嵌 Canvas 中连续的字面量矩形可预编译为有序指令块，动态矩形仍按原顺序求值。
- `embedts-device 0.1.2` 在编码含 2 至 32 个矩形的 Canvas 更新时提前预留空间。桌面回放同一组 48 个挂载与更新请求，编码缓冲区的扩容次数从 290 次降至 16 次，输出字节完全一致。这项测量只覆盖请求编码。

### 升级

使用 `0.6.0-dev.5` 构建器重新构建应用。运行时与 `@embed-typescript/sdk` 同步到该版本，npm 预发布通道为 `next`。现有 SDK 调用和宿主协议保持不变。使用增量更新时，建议同时比较异步任务大小和堆占用。

[TSX 组件](https://github.com/umbrella22/EmbedTypescript/blob/embedts-v0.6.0-dev.5/docs/guides/tsx.md#函数组件里的局部更新) · [Canvas](https://github.com/umbrella22/EmbedTypescript/blob/embedts-v0.6.0-dev.5/docs/guides/canvas.md) · [对比 dev.4](https://github.com/umbrella22/EmbedTypescript/compare/embedts-v0.6.0-dev.4...embedts-v0.6.0-dev.5)

## 0.6.0-dev.4 — 2026-12-22

The optional EmbedScope simulator now builds with rs_lvgl_sys 0.13.0. S31 ABI 4 and static C ABI 1 are unchanged.

### 模拟器与升级

- 启用 `scope` 的构建器使用 `embedts-ui-rslvgl 0.1.2`，显式选择模拟器所需的字体和控件。构建器和适配器共享同一个 `rs_lvgl_sys`，本版锁定 0.13.0。
- 使用原生预览时，运行 `cargo install embedts-builder --version '=0.6.0-dev.4' --locked --features scope`。独立工具包仍提供标准 CLI。
- 构建器、运行时和 `@embed-typescript/sdk` 同步至 `0.6.0-dev.4`。npm 预发布通道为 `next`。本次未更改 SDK 接口或设备服务协议。

[原生预览](https://github.com/umbrella22/EmbedTypescript/blob/embedts-v0.6.0-dev.4/docs/guides/preview.md) · [安装与升级](https://github.com/umbrella22/EmbedTypescript/blob/embedts-v0.6.0-dev.4/docs/guides/first-app.md) · [对比 dev.3](https://github.com/umbrella22/EmbedTypescript/compare/embedts-v0.6.0-dev.3...embedts-v0.6.0-dev.4)

## 0.6.0-dev.3 — 2026-12-20

EmbedTS now distinguishes missing samples from zero readings and host failures from invalid replies. The native TypeScript subset expands without changing S31 ABI 4 or static C ABI 1.

### 应用开发

- **缺值处理**：支持可选字段、可选链、`??` 和 TSX 可选属性。例如 `sample.sensor?.value ?? -1` 在读数为零时仍返回 `0`，只有缺值时才返回 `-1`。
- **数据处理**：新增记录与数组解构、本地函数默认参数、可选参数和受限的剩余参数。支持稠密数组索引更新、`filter`、`forEach`、`find`、`some`、`every`，以及标量 `Map` 和更多 `Set` 操作。越界写入会报错，不会创建空洞。
- **控制流**：支持 `switch` 贯穿、无标签 `break` / `continue`、`catch (e)`、重新抛出和 `try/catch/finally`。清理时可以直接 `await`，但 STOP、原生 panic 或断电时不能依赖它保护硬件。

### 宿主服务

- `@embedts/sdk/native` 新增 `serviceResult()`。用 `await serviceResult(read(...))` 区分正常业务值、宿主拒绝（`host`）和回复解码失败（`decode`）。只有结构化错误回复才提供 `code`，不从错误文本推断。
- 直接 `await read(...)` 仍会在失败时抛错。封装只适用于导入的扩展调用，不自动重试，也不把取消视为成功。Rust 宿主的 `request_json_detailed()` 提供默认实现，已有实现无需改写。

### 升级与验证

- 将 `embedts-builder`、`embedts-runtime` 和 `@embed-typescript/sdk` 对齐到 `0.6.0-dev.3`。npm 预发布通道为 `next`。使用 `embedts init` 的旧工程还需更新 `.embedts-src/sdk/` 副本，再重新编译应用；静态宿主需重新链接。
- 新增无屏采样回放、Node 语义对照、静态 C 服务成败和异步清理测试。桌面 C 宿主与 RV32 Spike 仿真可复验资源用量；S31 离线构建不代表真板验收。

[TypeScript 子集](https://github.com/umbrella22/EmbedTypescript/blob/embedts-v0.6.0-dev.3/docs/guides/typescript.md) · [服务扩展示例](https://github.com/umbrella22/EmbedTypescript/blob/embedts-v0.6.0-dev.3/docs/integration/service-extensions.md) · [安装与升级](https://github.com/umbrella22/EmbedTypescript/blob/embedts-v0.6.0-dev.3/docs/guides/first-app.md) · [对比 dev.2](https://github.com/umbrella22/EmbedTypescript/compare/embedts-v0.6.0-dev.2...embedts-v0.6.0-dev.3)
