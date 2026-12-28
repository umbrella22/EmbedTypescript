# EmbedTS Changelog

## 0.6.0-dev.8 — 2026-12-28

- AOT 生成的文本比较和模板追加可直接读取不可变字符串。可变值仍按原顺序求值，无屏应用也能使用这项优化。
- [控件事件](docs/guides/tsx.md#用-runpage-管理页面生命周期)在同步回调中借用动作名，纯按钮页不再为每批点击收集名称副本。保留整批校验、同名控件、动态名称和卸载后的字符串所有权。
- 构建器、运行时与 SDK 同步升级到 `0.6.0-dev.8`。请重新构建 S31 应用，静态应用请重新导出并链接。动态宿主 ABI 4 和静态 C ABI 1 保持不变。独立的 `embedts-device` 和 `embedts-ui-rslvgl` 版本不变。

## 0.6.0-dev.7 — 2026-12-27

- 构建器、运行时和 `@embed-typescript/sdk` 同步到 `0.6.0-dev.7`。npm 预发布通道为 `next`。请用同版 SDK 重建 S31 应用，静态应用请重新导出并链接。动态宿主 ABI 4 和静态 C ABI 1 保持不变。
- 构建器、运行时和 LVGL 适配器的最低 Rust 版本为 1.101。仓库固定使用 1.101.0。编译器升级到 tsrs 7.1.0 正式版，对应 TypeScript 7.1.2。独立的 `embedts-device 0.1.2` 保持不变。
- `embedts-ui-rslvgl 0.4.0` 和 C3 示例使用 rs_lvgl 0.19，可选诊断使用 EmbedScope 0.9。请同步升级宿主中直接链接的 rs_lvgl 依赖，用 `cargo tree -i rs_lvgl_sys` 确认只有一个 0.19.x 实例。无屏应用无需引入显示依赖。
- 有界整数循环在 `i32` 上下限使用 `checked_add` 判断结束，移除恒真的边界比较。新增正向、反向循环的边界回归测试。

## 0.6.0-dev.6 — 2026-12-24

- 工具链、运行时和 SDK 同步升级至 `0.6.0-dev.6`。请重新导出静态应用，并用同版 SDK 重建 S31 应用。动态宿主 ABI 4 和静态 C ABI 1 保持不变。
- `embedts-ui-rslvgl 0.3.0` 仅接受 `rs_lvgl_sys 0.18.x`，可选诊断升级到 EmbedScope 0.8。请同步升级直接依赖，确保只有一个 LVGL 提供者。
- 六屏示例通过 `PanelTransform` 统一旋转传输和触摸坐标，主机回放会校验实际打包后的像素。

- [实战派 C3 六屏示例](examples/c3-pfd/GALLERY.md)新增 `PFD_SOURCE=gallery` 入口和同名板级 Cargo feature。默认停在实时姿态仪，亮屏后短按 BOOT 切页。家居和 EVA 使用横屏，家居、打印找平和 EVA 使用传感器输入，光伏和模拟监护自动播放。支持单点触控、中文子集、串口选页、自动轮播和逐页统计。默认回放和单独的传感器入口保持可用。

- [实战派 C3 逐帧诊断](examples/c3-pfd/README.md#matched-frame-timing)可选记录同输入四轮对照，分别统计绘制、提交、DMA 等待与完成间隔。普通构建不启用，诊断固件也需串口指令启动回放。
- AOT 可为[有界整数循环](docs/guides/typescript.md#有界整数循环)生成整数运算和数组读取代码。无屏 TS 与 TSX 共用，保留数组越界检查和 `number` 语义。请用配套的 dev.6 编译器与运行时重新生成并构建应用，宿主 ABI 不变。
- 减少模板字符串的临时分配。全屏 TSX 同步绘制可以借用字面量、不可变局部文本和直接的只读参数值。图元只校验实际传入的坐标，未使用的槽位仍填零。使用配套的 dev.6 编译器和运行时重新构建即可生效，应用语法和宿主 ABI 不变。见[图形函数的文本开销](docs/knowledge/graphics-components.md#文本的分配与借用)。

- 新增 `await screen.frame(clear, ctx => { … })`、借用的 `Frame` 和同步 `Draw` 图形函数。TSX 标签可与普通循环、条件和绘图方法混写。绘制中途失败会关闭本次屏幕租约。桌面预览报告完整重画的原因。手写开帧和提交、`<canvas screen>`、`<scene>` 与返回片段的函数仍可用。
- `computed` 现在可以通过 `caption()` 读取可追踪的纯计算。保留 getter 和 `.get()`。类型迁移时只读信号可用 `{ get(): T }`，`Signal<T>` 不再继承可调用的 `Computed<T>`。见[响应式字段](docs/guides/tsx.md#局部求值)。
- 新增[图形函数与标量字段](docs/knowledge/graphics-components.md)。全屏 Canvas 和 Scene 可以调用返回 JSX 片段的同步函数。编译器可复用纯局部计算与重复的格式化结果。直接绑定的 `reactive` 对象支持普通字段和只读标量 getter，保留现有信号 API。新增 `trackChanges()`，可在宿主支持保留时显式比较面板输入。需要配套的 dev.6 SDK 和编译器重新生成应用，宿主协议不变。
- [整帧绘制](docs/guides/canvas.md)增加线段和实心三角形。自动场景展开后最多 32 条指令。单缓冲 RGB565 宿主能提供稳定像素边界时，文字、圆角和线面图元也能局部刷新。无法确定边界时完整重画。
- 从 rs_lvgl 迁入[实战派 C3 姿态仪](examples/c3-pfd/README.md)。实时传感器和固定输入回放共用图形函数。静态宿主、Rust 对照和桌面检查可独立构建。
- [C3 传感器版](examples/c3-pfd/README.md#live-frame-pacing)按 30 Hz 时间表调度，慢帧后限制追赶幅度。保留原来的固定回放节奏，另提供可选的同固件调度对照和串口分析工具。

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
