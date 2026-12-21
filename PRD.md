# EquiLoud — 等响度补偿 Magisk 模块

## 问题

手机把音量调低时，人耳的频率响应会改变：低频和中低频的相对响度掉得比 1 kHz 快得多。混音在正常监听电平下是平衡的，一旦降到中低音量（约 60–75 phon 区间），低音变薄、鼓点发虚、人声失去厚度。系统自带的 EQ 是静态的，无法随音量变化。

## 目标

在 AudioFlinger 的效果链里插入一个 AudioEffect，实时读取 framework 下发的音量，按 ISO 226:2003 等响曲线计算当前电平下的频率补偿量，把中低音量下的频响关系拉回到参考监听电平的感知平衡。

## 成功标准

1. arm64-v8a 的 `libequiloud.so` 能被 `EffectsFactory` 加载，`AELI` 符号与 3.0/3.1 库接口版本匹配。
2. 音量从 100% 降到 0%，低频（40–200 Hz）补偿量从 0 dB 单调上升：−20 dB 档 50 Hz 约 +8.4 dB，−40 dB 档约 +16.7 dB，上限 15 dB 削顶；1 kHz 恒为 0 dB。
3. `process()` 无堆分配、无锁、无系统调用，只做 16 段 biquad 级联加一级软限幅。
4. Android 14–17（API 34–37）NullPointer 之后的内存布局下正常注册。

## 范围

做：
- 纯 Rust 的 `cdylib`，导出 `AELI` 音频效果库符号。
- ISO 226:2003 等响曲线计算 + 16 段 peaking biquad 级联拟合。
- 跟随 `EFFECT_CMD_SET_VOLUME` 动态更新。
- Magisk 模块壳，运行时把 effect 节点注入已有的 `audio_effects.xml` 后 bind mount。

不做：
- 不做通用 EQ、不做动态压缩、不做空间音频。
- 不改 AudioFlinger 二进制，不 hook framework。
- 不覆盖整个 `audio_effects.xml`（避免与 Dolby/Dirac 预置冲突）。

## 限制

- 目标机 MIUI/HyperOS，`/vendor/etc/audio_effects.xml` 路径与 AOSP 不完全一致，脚本需双路径探测。
- 需要 root（Magisk / KernelSU / APatch）。
- 扬声器实际声压未知，phon 由数字音量衰减量推算，是近似模型。
- 低电平时低频提升会抬高整体峰值。本实现不用固定 preamp（会白吃动态范围），而是在 `process()` 出口加一级软限幅，把越过 0.90 的部分压进 0.90–0.999 区间。

## 开发计划

1. Rust 工程 + ABI 层（`audio_effect.h` 的 C 结构体镜像）。
2. ISO 226 计算 + 滤波器组设计（离线矩阵求解）。
3. `process()` 实时路径。
4. NDK 交叉编译 arm64 / armv7 / x86_64。
5. Magisk 模块壳 + 注入脚本。
6. 实机验证（无设备时给出手动验证步骤）。
