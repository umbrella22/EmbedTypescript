# TS Hello

最小 S31 原生应用。运行时输出 42 后退出。已有原生构建器时，在仓库根目录执行：

```sh
embedts app typescript/examples/hello --out artifacts/hello
embedts push artifacts/hello/ts-hello --port PORT --run --follow
```
