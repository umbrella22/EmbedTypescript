# 应用开发包

- [@embedts/sdk](sdk/) 提供应用使用的类型声明、宿主能力清单和 Canvas 辅助函数。
- [@embedts/builder](builder/) 是可选的 Node.js 命令入口，负责安装、校验和调用原生 `embedts`。编译器实现在 [crates/builder](../crates/builder/)。

从**仓库根目录**运行下列命令。使用 [package.json](../package.json) 指定的 pnpm 和兼容的 Node.js 版本。直接使用原生 CLI 时无需安装 pnpm。

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm toolchain:build
pnpm check
pnpm test
pnpm build:apps
```

`pnpm check` 依次执行类型检查和八个[示例](../examples/)的原生检查。`build:apps` 会替换各示例上次生成的 `dist/APP_ID/`。要保留多个版本，请用 `embedts app` 指定新的 `--out` 目录。

[embedts.workspace.json](../embedts.workspace.json) 选择 SDK 和本地包，不限制示例的交付模式。[embedts-toolchain.json](../embedts-toolchain.json) 锁定命令入口接受的编译器版本、S31 ABI、扩展名和 Rust 目标。`pnpm toolchain:build` 将原生工具安装到根目录 `.embedts/`，也可用 `EMBEDTS_BIN` 指定身份匹配的本地二进制。预编译分发的用法见[安装指南](builder/README.md)。
