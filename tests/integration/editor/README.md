# 多文件 TSX 的编辑器检查

从仓库根目录运行。先用工作区的 tsrs 检查[仪表入口](main.tsx)、[页面](pages/Dashboard.tsx)、[绘制组件](components/Heading.tsx)、[属性](components/types.ts)和[类型反例](contracts.tsx)。

```sh
pnpm exec tsrs --noEmit -p tests/integration/editor/tsconfig.json
node tests/integration/editor/check.mjs "$TYPESCRIPT_JS"
```

将 `TYPESCRIPT_JS` 设为待测编辑器或本地 TypeScript 安装中的 `lib/typescript.js` 完整路径。如果当前项目能直接解析 `typescript`，第二条命令可省略路径。检查程序使用 Node 24 和提供的 TypeScript 语言服务，不需要打开编辑器，也不向 SDK 或固件添加依赖。

语言服务读取真实 SDK，在内存里模拟输入标签、属性、联合类型值和绘制方法，检查跨文件跳转、悬停文档、查找引用、重命名范围和自动导入建议。它还会在内存中移除反例的预期错误注释，逐项检查诊断代码。类型反例不会由 `main.tsx` 导入。

`Draw` 在类型层使用 `undefined`，因此普通返回 `void` 的函数不能当标签。能通过类型检查的函数仍需满足 AOT 的绘制规则。语言服务测试只验证编辑器返回的数据，不执行设备程序。
