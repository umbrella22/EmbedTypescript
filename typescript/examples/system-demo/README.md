# TS 系统示例

应用使用原生 LVGL 显示启动次数和系统运行时间。「刷新系统状态」产生一个 `refresh` action，更新计数和时间。启动次数记录在应用私有目录的 `launches.txt`，无效内容会从 1 重新计数。读写失败会中止启动并报告错误。字体、输入、应用导航和退出清理由 dangoOS 提供。

应用使用 ABI 3 的时钟、文本存储和二进制 View 服务。应用构建、安装和日志查看使用 Rust CLI。

```sh
embedts app typescript/examples/system-demo --port PORT --run --follow
```
