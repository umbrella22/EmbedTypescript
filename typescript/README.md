# TypeScript 工作区

`packages/sdk/` 提供 `@embedts/sdk`。可选的 `packages/builder/` 包负责安装、校验和调用原生 `embedts`。

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm toolchain:build
pnpm typecheck
pnpm test
pnpm check:apps
pnpm build:apps
```

`check:apps` 和 `build:apps` 覆盖 Hello、Headless、System Demo、Motion Lab 和四个游戏。构建产物位于各应用的 `dist/APP_ID/`。成功的示例构建会替换该应用的上一份构建产物。直接使用原生 `embedts app` 时无需 pnpm。

`embedts.workspace.json` 选择 SDK。`embedts-toolchain.json` 固定编译器版本、S31 ABI、应用扩展名和 Rust 目标。`EMBEDTS_BIN` 可显式选择符合固定身份的本地二进制。[命令入口](packages/builder/README.md) 记录预编译分发的安装方式。
