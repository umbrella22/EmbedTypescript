# 应用与示例

[实战派 C3 姿态仪](c3-pfd/README.md)使用源码版编译器。可以从[实时入口](c3-pfd/tsx/scripts/live.tsx)读起，也可以用桌面固定输入对照 TSX 和原生 Rust。还可以选择[BOOT 切页与六屏轮播](c3-pfd/GALLERY.md)，对照姿态仪、家居、储能、监护、打印机和 EVA 仪表。它独立构建 ESP-IDF 固件，不走 S31 启动器。

[无屏抄表](water-meter/README.md)是单独的静态链接示例。它用 TS 编写一次唤醒的业务，Rust 或 C 模拟外设计数和待发送队列，不在下面的八个 S31 应用包中。

`hello` 是最小 S31 原生应用，`games/snake` 使用 framebuffer、计时器与游戏辅助函数。`system-demo` 使用声明式 View、类型化按钮事件和应用私有存储。[Motion Lab](../docs/guides/motion-lab.md) 用多文件 TS、二进制输入与局部刷新做三轴采样、记录、回放和导出，需要新版服务。复杂绘图样例 [Particle Radar](../tests/integration/benchmarks/particle-display) 位于集成测试目录。

```sh
embedts app examples/hello --out artifacts/hello
embedts app examples/games/snake --out artifacts/snake
embedts app examples/system-demo --out artifacts/system-demo
embedts app examples/motion-lab --out artifacts/motion
embedts push artifacts/snake/snake --port PORT --run
```

`launcher.json` 在源码目录声明 `.ts` 或 [`.tsx`](../docs/guides/tsx.md) 入口。构建器写入生成目录的 `.etapp` 入口，保留应用 ID 与资源。设备使用对应 ID 的 `/data/appdata/<id>` 存储目录。

`headless` 演示无显示器的定时、逻辑按键和可选反馈。2048、Dino、Flappy 和 Snake 走标准设备与画布接口。Photo 由 dangoOS 的应用目录提供，独立引擎示例不依赖产品仓库。执行 `python3 scripts/build_examples.py artifacts/apps --compiler target/debug/embedts` 可一次构建全部八个示例。应用本身的构建和 USB 安装不依赖 Python。
