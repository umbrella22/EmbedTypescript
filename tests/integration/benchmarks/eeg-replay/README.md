# EEG Replay TS

ABI 4 通过 `asset:recording/` 读取包内数据，应用不再依赖绝对安装路径。

用 dangoOS 的第 9 段前 20 秒录音验证 EmbedTS AOT。应用在 S31 上把两路 24 位 ADC 码换算为微伏，计算双通道 Sigma RMS、Fp1 19 µV 阈值和五频带功率。播放以 500 SPS 的样本时钟为基准，每 200 ms 显示一个窗口。最后一帧停留在屏幕上，可用系统返回键回到启动器。

应用实现短片 Preload 模式。Rust 准备程序核对原始 `.eeg` 的文件头和载荷 CRC，将两路交错的 24 位 ADC 码按每 5,000 帧写入 Base64 文本，并生成 Rust DSP 的参考值。已有的每 2,000 帧 JSON 资源仍可读取。应用播放完以后才读取参考值。

应用通过 `rust:eeg-spectrum` 调用 Cargo 库中的样本解码、Sigma 包络、FIR 与 Welch/Goertzel。Sigma 滤波状态及返回的 RMS 保持 binary64，节间采样按 binary32 舍入。构建时把算法与 TS 应用链接进同一个 `.etapp`。要测 TS 单精度频谱版本，可在用于上板的 `launcher.json` 中设定 `"args": { "ts_spectrum": true }`。两路接收同一组 `f32` 样本和系数，并对照同一份 Rust 参考值。

## 构建与运行

从 EmbedTypescript 仓库根目录执行。示例以 `../esp-32` 为 dangoOS 工作树，其中包含 `firmware/eeg-dsp` 与 `resources/eeg/seg9-first20s.eeg`。

```sh
embedts_root="$PWD"
dango_root="$(cd ../esp-32 && pwd)"
mkdir -p "$embedts_root/target"
eeg_run="$(mktemp -d "$embedts_root/target/s31-eeg-replay.XXXXXXXX")"
eeg_bench="$embedts_root/tests/integration/benchmarks/eeg-replay"
mkdir "$eeg_run/app"
cp "$eeg_bench/app/launcher.json" "$eeg_run/app/"
cp -R "$eeg_bench/app/scripts" "$eeg_run/app/"
mkdir "$eeg_run/prepare"
cat > "$eeg_run/prepare/Cargo.toml" <<EOF
[package]
name = "embedts-eeg-prepare"
version = "0.1.0"
edition = "2024"
[workspace]
[[bin]]
name = "prepare"
path = "$eeg_bench/prepare.rs"
[dependencies]
base64 = "0.22"
eeg-dsp = { path = "$dango_root/firmware/eeg-dsp" }
EOF
cargo run --release --manifest-path "$eeg_run/prepare/Cargo.toml" -- \
  "$dango_root/resources/eeg/seg9-first20s.eeg" "$eeg_run/app"
cargo build --locked --manifest-path rust/Cargo.toml -p embedts-builder --bin embedts
rust/target/debug/embedts app "$eeg_run/app" \
  --workspace "$eeg_bench/app" --sdk "$embedts_root/typescript/packages/sdk" \
  --out "$eeg_run/dist"
rust/target/debug/embedts push "$eeg_run/dist/eeg-replay-ts" \
  --port /dev/cu.usbmodemmosaico_s31_r11 --run --follow
```

将串口替换为目标 S31 的 USB CDC 端口。设备可从启动器再次打开 **EEG Replay TS**。预期串口输出 `eeg.compare` 段的三项差异数为零，并在 `eeg.done` 后停留于最后一帧。可结束串口日志跟随。

## 计时口径

- `load_decode_ms` 是整个加载阶段。`storage_read_ms` 统计读取请求的往返。Base64 资源另报 `sample_decode_ms`（含 ADC 换算）与 `channel_split_ms`，JSON 资源另报 `json_parse_ms` 与 `adc_decode_ms`（含拆分通道）。
- `eeg.dsp` 记录算法实现、两路 Sigma、样本与系数准备、FIR 抽取、Goertzel 与频带聚合的分段耗时。
- `eeg.render` 报告绘制与等待 `present()` 的 P50、P95、最大值。`present()` 在系统 UI 线程接收 framebuffer 更改后返回。
- `eeg.cadence` 统计相邻 `present()` 回执间隔。`missed` 统计回执达到或超过下一个窗口的计划绘制时刻的次数。
