# @dango/sdk

`@dango/sdk` 提供 dangoOS 应用的宿主声明和应用帮助代码。构建器读取包导出并使用 tsrs 检查这些源文件。项目通过 `embedts.workspace.json` 的 `sdk` 或 CLI 的 `--sdk` 选择 SDK。包的 `embedts.s31.abi` 标识目标固件 ABI。

## S31 AOT

| 入口 | 支持的原生接口 |
| --- | --- |
| `@dango/sdk/system` | `nowMs`、`print`、`sleep`、`parseJsonNumber` |
| `@dango/sdk/display` | `open`、`rgb`、RGB565 framebuffer 绘制、内置字体、`present` 与 `close` |
| `@dango/sdk/game` | 参数、数组读取 `at`、更新已有元素 `setAt` 和随机数帮助函数 |
| `@dango/sdk/storage` | `exists`、`readText`、`writeText` |
| `@dango/sdk/view` | `label`、`button`、`mount`、`render` 与 `pollActions` |
| `@dango/sdk/native` | `emit`、JSON `request` / `requestVoid`、时钟与延时 |

`@dango/sdk/view` 根据状态生成带键的控件，`pollActions` 返回按钮绑定的字符串 action。应用处理 action 后用同一组控件键和事件绑定调用 `render`，在原生控件上更新文字与位置。宿主停止应用时清理其控件。完整用法见 [System Demo](../../examples/system-demo)。

文本存储和原生 LVGL 使用异步 JSON 服务。直接使用 `@dango/sdk/native` 请求时，结果应解码到显式类型。布局和生命周期契约见[宿主 ABI](../../../docs/host-abi.md)。像素绘制见 [Snake](../../examples/games/snake) 和 [Particle Radar](../../../tests/integration/benchmarks/particle-display)。

原生数值代码支持 `Math.floor`、`Math.abs`、双参数 `Math.min` / `Math.max`，以及 `Math.fround`、`Math.sqrt`、`Math.sin` 和 `Math.cos`。双向滤波和单精度舍入的用法见 [EEG Replay](../../../tests/integration/benchmarks/eeg-replay)。

历史 SDK 模块与其声明随示例源码保留。直接导入旧版 UI、硬件、图像、worker 或 brain API 的源程序需要适配当前 AOT 后端。用 `embedts check INPUT.ts` 检查原生目标兼容性。
