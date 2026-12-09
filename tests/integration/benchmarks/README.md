# Particle Radar

Particle Radar 使用 S31 原生 framebuffer 绘制持续更新的粒子与雷达背景。帧循环使用 `present()` 等待设备，按目标帧率补足等待时间。启动参数位于应用的 `launcher.json`。

```sh
embedts app tests/integration/benchmarks/particle-display --out artifacts/radar
embedts push artifacts/radar/bench-particle-display --port PORT --run --follow
```

串口输出 `radar.begin`、`radar.frame` 与 `radar.done`。设备的首帧日志记录首个实际提交的原生帧，可用于对照应用启动和显示节奏。
