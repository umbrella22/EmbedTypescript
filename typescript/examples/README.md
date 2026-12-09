# 应用与示例

`hello` 是最小 S31 原生应用，`games/snake` 使用 framebuffer、计时器与游戏辅助函数。`system-demo` 使用声明式 View、类型化按钮事件和应用私有存储。复杂绘图样例 [Particle Radar](../../tests/integration/benchmarks/particle-display) 位于集成测试目录。

```sh
embedts app typescript/examples/hello --out artifacts/hello
embedts app typescript/examples/games/snake --out artifacts/snake
embedts app typescript/examples/system-demo --out artifacts/system-demo
embedts push artifacts/snake/snake --port PORT --run
```

`launcher.json` 在源码目录声明 `.ts` 入口。构建器写入生成目录的 `.etapp` 入口，保留应用 ID 与资源。设备使用对应 ID 的 `/data/appdata/<id>` 存储目录。

2048、Dino、Flappy、Photo 与默认 brain 源码保留作历史参考。其旧入口或 API 需要移植才能编译成 S31 原生应用。
