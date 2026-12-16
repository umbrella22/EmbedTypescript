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

## 发布独立 SDK

工作区的 `@embedts/sdk` 和命令入口均保持私有。下列命令仅打包公开的 [`@embed-typescript/sdk`](sdk/)，并在临时目录中离线安装 tarball，检查三个原生模板、新包名的 TSX 入口和 Canvas。输出目录必须不存在。

```sh
python3 scripts/pack_sdk.py --compiler "$(command -v embedts)" --out artifacts/npm-sdk
```

[发布工作流](../.github/workflows/npm-sdk.yml) 的手动运行只做演练。发布时，先确认同版 `embedts-builder` 可从 crates.io 安装，且目标提交已在 `main` 上，再在该提交创建并推送 `sdk-v<packages/sdk/package.json 中的 version>` 标签。预发布版使用 `next`，正式版使用 `latest`。不要从工作区直接执行 `npm publish`。

npm Trusted Publisher 绑定 GitHub `umbrella22/EmbedTypescript`、文件 `npm-sdk.yml`、环境 `npmjs`，允许直接发布，无需长期令牌或单独的 dist-tag 管理权限。只有发布任务可获取 OIDC 令牌；它校验并上传测试过的同一份 tarball。版本已存在时仅接受相同的 SHA-512，不覆盖或移动标签。
