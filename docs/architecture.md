# EmbedTS 架构

EmbedTS 在构建机将受限 TypeScript 编译为目标固件可加载的原生应用。应用以 launcher ID 安装，固件通过版本化宿主 ABI 提供显示、计时、LVGL 和文本存储。

```mermaid
flowchart LR
  Source[TypeScript 与 SDK] --> Check[tsrs 检查]
  Check --> Lower[S31 后端生成 Rust]
  Lower --> Link[Cargo 对目标编译和链接]
  Link --> Package[.etapp 与 launcher.json]
  Package --> Loader[S31 运行时]
  Loader --> Services[原生宿主服务]
```

| 阶段 | 契约 |
| --- | --- |
| 输入解析 | 最近的 `embedts.workspace.json` 或 `--sdk` 选择 TypeScript SDK，`launcher.json` 绑定入口与应用 ID |
| 检查与降级 | tsrs 解析和检查，S31 后端直接使用带类型的 AST。应用入口导出零参数 `main()` |
| 构建 | 应用 Cargo 项目使用独立的锁文件和按 ABI 缓存的目录。加锁覆盖源码更新、链接和取出 ELF |
| 交付 | `build` 输出单个 `.etapp`。`app` 构建启动清单、载荷、资源和含摘要的报告 |
| 运行 | S31 验证 ABI、段布局和重定位，加载器调用入口。显式挂起的服务请求由固件调度 |

应用格式与宿主函数表见[宿主 ABI](host-abi.md)。历史字节码验证记录保留于 `docs/history/` 和带日期的验证文档。
