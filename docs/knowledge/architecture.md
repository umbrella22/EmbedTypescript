# EmbedTS 架构

EmbedTS 在构建机将受限 TypeScript 或 [TSX](../guides/tsx.md) 编译为可静态链接或动态加载的原生应用。应用逻辑只面向宿主契约。目标后端选择 CPU 和链接方式，产品决定驱动、功能与权限。

```mermaid
flowchart LR
  Source[TypeScript / TSX 与 SDK] --> Check[tsrs 检查]
  Check --> Lower[通用 AOT 生成 Rust]
  Lower --> Runtime[embedts-runtime]
  Runtime --> Static[静态交付]
  Static --> C[C ABI v1 / .a 与 .h]
  Static --> Rust[no_std Rust 包 / Host]
  Runtime --> Link
  Lower --> Link[S31 动态目标链接]
  Link --> Package[.etapp 与 launcher.json]
  Package --> Loader[S31 运行时]
  Loader --> Services[原生宿主服务]
  Services --> Device[embedts-device: Device + dispatch]
  Device --> Provider[板级驱动或模拟实现]
```

| 阶段 | 契约 |
| --- | --- |
| 输入解析 | 最近的 `embedts.workspace.json` 或 `--sdk` 选择 TypeScript SDK，`launcher.json` 绑定入口与应用 ID |
| 检查与降级 | tsrs 解析和检查，[通用降级器](../../crates/builder/src/aot/mod.rs) 直接使用带类型的 AST；TSX 静态布局和颜色在构建期求值。应用入口导出零参数 `main()` |
| 构建 | 应用 Cargo 项目使用独立的锁文件和按 ABI 缓存的目录。加锁覆盖源码更新、链接和取出 ELF 或归档 |
| 交付 | `build` 默认输出单个 `.etapp`；[静态模式](../integration/static-host.md) 生成 C 归档或 Rust 源码包及两份报告。`app` 构建启动清单、载荷、资源和含摘要的报告 |
| 运行 | 静态应用由宿主链接并驱动。S31 动态加载时验证 ABI、段布局和重定位，加载器调用入口。显式挂起的服务请求由固件调度 |

设备服务契约与目标后端分离。按键、触摸、运动、电池、短音和反馈走 [embedts-device](../../crates/device/README.md)，屏幕经同一 crate 的 `Surface` 表调用。S31 的加载器、USB 命令和驱动不进入该 crate。宿主从同一份设备能力清单回答安装协商、运行时探测和设备分发。

[Runtime](../../crates/runtime/README.md) 与设备协议不依赖 `rs_lvgl_sys`。View 字节编解码器是 `embedts-device` 的可选 `view` 模块，LVGL 是其中一个消费者。`embedts-builder` 以 `default-features = false` 构建时也不引入串口库。`@embedts/sdk` 只声明标准能力；[类型化扩展](../integration/service-extensions.md) 由使用方加入工作区，应用的 `requires` / `optional` 与宿主 ABI 单独协商。

应用格式与宿主函数表见[宿主 ABI](../integration/host-abi.md)。目标平台的实测边界见[平台验证范围](validation.md)。
