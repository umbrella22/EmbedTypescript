# EmbedTS 文档

先在电脑上跑通应用，再决定怎么接固件。**不需要先检出引擎或 dangoOS 源码。** 从[第一个工程](guides/first-app.md)安装 CLI 与 SDK，回放计数器，或者运行无屏定时器。

安装示例固定使用 `0.6.0-dev.6`，升级已有工程请先看[更新日志](../CHANGELOG.md)。下文使用 `examples/`、`tests/` 的示例从仓库根目录运行。

## 写应用和调试

| 我想做什么 | 从这里开始 |
| --- | --- |
| 安装、建工程、检查交付物 | [第一个工程](guides/first-app.md) · [CLI 参数](../crates/builder/README.md) · [SDK 模块](../packages/sdk/README.md) |
| 哪些 TS 能编译、缺值与错误怎么处理 | [TypeScript 原生子集](guides/typescript.md) · [有界整数循环](guides/typescript.md#有界整数循环) |
| 用固定输入复现问题 | [离线回放与输入格式](guides/replay.md) · [无屏服务响应（dev.6）](guides/replay.md#没有屏幕按顺序回放扩展服务) |
| 在桌面点控件、看日志、修改后重跑 | [连接 EmbedScope](guides/preview.md) |
| 写界面与自定义图形 | [TSX 原生控件与状态](guides/tsx.md) · [局部画布和全屏绘制](guides/canvas.md) |
| 看完整应用 | [无屏抄表](../examples/water-meter/README.md) · [S31 三轴分析仪](guides/motion-lab.md) · [示例目录](../examples/README.md) |

## 接入现有固件

| 已有条件 | 接入方式 |
| --- | --- |
| C/C++ 或 Rust 工程，有自己的驱动和调度器 | [静态接入](integration/static-host.md)：生成 `.a` 和头文件，或引入 `no_std` Rust 包。换目标、修改业务后需重新编译链接。 |
| S31 固件已经有动态加载器 | [动态 ABI 4](integration/host-abi.md)：用 `app` 打包，按应用身份、服务名和版本协商能力。 |
| 需要调用产品自己的设备服务 | [声明类型化扩展](integration/service-extensions.md)：定义 TS 接口、版本和可选能力，宿主保留授权和驱动实现。 |
| 想让 TS 直接调用 C / Rust 宿主函数 | [生成定长服务绑定](integration/native-services.md)：检查契约变化，再生成头文件或 trait。 |

## 知识库

- [用 TypeScript 组织一帧图形](knowledge/graphics-components.md) · 从传感器快照、计算属性、`Frame` 与跨文件 `Draw` 组件到 [C3 姿态仪](../examples/c3-pfd/README.md)（dev.6）。

- [从 TS 到原生程序](knowledge/architecture.md)：编译器、运行时、宿主各负责什么？
- [为什么第二次 Reset 没有重画？](knowledge/inside-counter.md)：从回放追到信号、缓存和控件更新。
- [一帧的旅程](knowledge/inside-a-frame.md)：脏区、提交成功与面板传输有何区别？
- [资源预算](knowledge/budgets.md) · [平台验证范围](knowledge/validation.md)：区分桌面运行、最终链接、指令集仿真和真板测量。
