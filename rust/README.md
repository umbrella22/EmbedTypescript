# Rust 工作区

`embedts-builder` 提供 TypeScript 检查、通用 Rust AOT、S31 链接、映像打包和 USB 安装。Cargo 编译构建器时使用内置配置和 Rust 模板。SDK 源码在检查或构建应用时读取。

```sh
cargo build -p embedts-builder --locked
target/debug/embedts doctor --target s31
cargo test --workspace --locked
```

通用 [Runtime](runtime/README.md) 和 [Device](device/README.md) 是独立工作区成员。

构建器需要 Rust 1.100 或更新版本。测试会构建 S31 原生样例，因此需要对应目标库。应用命令与格式见 [builder](builder/README.md)。
