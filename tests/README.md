# 测试

`./scripts/check.sh` 从仓库根目录运行构建器、实际 SDK、Node 入口及两个 S31 示例的检查。Rust 构建测试需要安装 S31 目标。

`tests/integration/test_workspaces.py` 使用独立项目和外部 SDK 检查类型与打包。`scripts/check_distribution.py` 安装分发包，在空 PATH 下运行 `check`，再仅用 Rust 工具构建并比较两个入口生成的原生应用。

[Particle Radar](integration/benchmarks/README.md) 使用 S31 framebuffer 测试复杂绘图。
