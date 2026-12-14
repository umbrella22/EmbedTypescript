# EmbedTS 架构

EmbedTS 在构建机将受限 TypeScript 或 [TSX](tsx.md) 编译为目标固件可加载的原生应用。应用以 launcher ID 安装，固件通过版本化宿主 ABI 提供显示、计时、LVGL 和文本存储。

```mermaid
flowchart LR
  Source[TypeScript / TSX 与 SDK] --> Check[tsrs 检查]
  Check --> Lower[S31 后端生成 Rust]
  Lower --> Link[Cargo 对目标编译和链接]
  Link --> Package[.etapp 与 launcher.json]
  Package --> Loader[S31 运行时]
  Loader --> Services[原生宿主服务]
  Services --> Device[embedts-device: Device + dispatch]
  Device --> Provider[板级驱动或模拟实现]
```

| 阶段 | 契约 |
| --- | --- |
| 输入解析 | 最近的 `embedts.workspace.json` 或 `--sdk` 选择 TypeScript SDK，`launcher.json` 绑定入口与应用 ID |
| 检查与降级 | tsrs 解析和检查，S31 后端直接使用带类型的 AST；TSX 静态布局和颜色在构建期求值。应用入口导出零参数 `main()` |
| 构建 | 应用 Cargo 项目使用独立的锁文件和按 ABI 缓存的目录。加锁覆盖源码更新、链接和取出 ELF |
| 交付 | `build` 输出单个 `.etapp`。`app` 构建启动清单、载荷、资源和含摘要的报告 |
| 运行 | S31 验证 ABI、段布局和重定位，加载器调用入口。显式挂起的服务请求由固件调度 |

设备服务契约与目标后端分离。按键、触摸、运动、电池、短音和反馈走 [embedts-device](../rust/device/README.md)，屏幕经同一 crate 的 `Surface` 表调用。S31 的加载器、USB 命令和驱动不进入该 crate。宿主从同一份设备能力清单回答安装协商、运行时探测和设备分发。

应用格式与宿主函数表见[宿主 ABI](host-abi.md)。历史字节码验证记录保留于 `docs/history/` 和带日期的验证文档。
