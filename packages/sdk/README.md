# @embedts/sdk

`@embedts/sdk` 提供通用的宿主声明和应用帮助代码。构建器读取包导出并使用 tsrs 检查这些源文件。项目通过 `embedts.workspace.json` 的 `sdk` 或 CLI 的 `--sdk` 选择 SDK。包的 `embedts.contract.abi` 标识目标固件 ABI。

## 从 npm 安装

```sh
npm install --ignore-scripts --save-exact @embed-typescript/sdk@0.6.0-dev.3
embedts init counter --sdk node_modules/@embed-typescript/sdk/abi4
embedts check counter/scripts/main.tsx
```

- 已发布的 CLI 模板、示例和 dangoOS 工厂应用使用 `@embedts/sdk/…`。给 `--sdk` 传上面的 **`abi4` 子目录**；这也是原生工具包内 `sdk/` 的内容。安装别名不会改变编译器读取的包名。
- 若新工程直接导入 `@embed-typescript/sdk/view` 等新名称，改在工程根的 `embedts.workspace.json` 里写 `{"sdk":"node_modules/@embed-typescript/sdk"}`。两个清单指向同一份源文件，单个工程只用一种导入名。SDK 不提供 Node.js 运行时。

## 标准能力

| 入口 | 支持的原生接口 |
| --- | --- |
| `@embedts/sdk/system` | `nowMs`、`print`、`sleep`、`parseJsonNumber` |
| `@embedts/sdk/display` | `open`、`rgb`、RGB565 framebuffer 绘制、内置字体、批量 `Screen.waveform`、`present` 与 `close` |
| `@embedts/sdk/game` | 参数、数组读取 `at`、更新已有元素 `setAt` 和随机数帮助函数 |
| `@embedts/sdk/storage` | `exists`、`readText`、`writeText` |
| `@embedts/sdk/view` | `runView`、`label`、`button`、`mount`、`render` 与 `pollActions` |
| `@embedts/sdk/numeric` | `f32`、`u32`、`f32Buffer` 和预留容量的 `numberArray` |
| `@embedts/sdk/device` | 服务版本查询、二进制 `readTouch` / `readMotion` / `readBattery`、逻辑按键、反馈、音调及启动参数 |
| `@embedts/sdk/canvas` | `cell` 网格、`contains` / `tapped` 命中、`meter` 与 `waveform`，使用已有 `Screen` |
| `@embedts/sdk/native` | `emit`、JSON `request` / `requestVoid`、[扩展调用的 `serviceResult`](../../docs/integration/service-extensions.md)、时钟与延时 |

`.tsx` 入口支持原生 `<view>`、组件、编译期行列/网格布局和画布绘图语句；`runView` 会在一批动作后刷新变化的控件。`Screen` 的颜色可写 `"#abc"`、`"#abcdef"` 或 `"rgb(12, 34, 56)"`，可复用的色板使用 `const ink = rgb("#abc")`。详见 [TSX 指南](../../docs/guides/tsx.md)和 [Canvas 指南](../../docs/guides/canvas.md)。

`@embedts/sdk/view` 根据状态生成带键的控件，`pollActions` 返回按钮绑定的字符串 action。应用处理 action 后用同一组控件键和事件绑定调用 `render`，在原生控件上更新文字与位置。宿主停止应用时清理其控件。完整用法见 [System Demo](../../examples/system-demo)。

`canvas` 是纯 TS 组件库，不额外打开屏幕。调用者管理 `begin()` / `present()`，绘制波形前自行清除背景。`waveform` 接受按时间排序的数组；等间隔环形数组可用 `Screen.waveform`（`display.waveform` v1）批量绘制，示例见 [Motion Lab](../../docs/guides/motion-lab.md)。

文本存储使用异步 JSON，原生 LVGL 和设备读写使用二进制请求。直接使用 `@embedts/sdk/native` 请求时，结果应解码到显式类型。布局和生命周期契约见[宿主 ABI](../../docs/integration/host-abi.md)。像素绘制见 [Snake](../../examples/games/snake) 和 [Particle Radar](../../tests/integration/benchmarks/particle-display)。

原生数值代码支持 `Math.floor`、`Math.abs`、双参数 `Math.min` / `Math.max`，以及 `Math.fround`、`Math.sqrt`、`Math.sin`、`Math.cos` 和 `Math.atan2`。双向滤波和单精度舍入的用法见 [EEG Replay](../../tests/integration/benchmarks/eeg-replay)。

本包使用宿主契约 ABI 4，不指定 CPU、操作系统或安装传输。原生能力使用声明文件，只有 `canvas` 是参与编译的 TS 库。旧 UI 改用 `view` 或 `display`，硬件改用 `device`，产品服务使用单独的扩展声明；移除旧线程、脚本大脑和同步 RPC 接口。文件路径相对于本应用的数据目录；`asset:` 前缀只读访问当前应用包文件，如 `readText("asset:recording/reference.json")`。
