# EquiLoud v0.1.0 — 等响度补偿音频效果（Magisk 模块）

## 介绍

手机音量调低时，人耳对低频的敏感度掉得比中频快，混音在低音量下就显得单薄。EquiLoud 在 AudioFlinger 的效果链里插入一个 AudioEffect，实时读取 framework 下发的音量，按 ISO 226:2003 等响曲线算出当前电平相对参考监听电平（90 phon）的频率补偿，用 16 段 peaking biquad 级联实现，出口接一级软限幅。

- 满音量时补偿恒为 0 dB，对原声透明
- 音量越低低频提升越多，1 kHz 恒为 0 dB
- 纯 Rust `cdylib`，导出 `AELI` 符号（库接口 3.0 / 3.1）
- `process()` 无堆分配、无锁、无系统调用
- Magisk 模块往现有 `audio_effects.xml` 里插节点，不整文件覆盖
- ABI：arm64-v8a / armeabi-v7a / x86_64
- 系统：Android 14–17（API 34–37）
- 许可：GPL-3.0-or-later

## 实测补偿

48 kHz，参考 90 phon，单段提升上限 15 dB 削顶。

| 音量 | 50 Hz | 2 kHz |
|---|---|---|
| 0 dB | 0.00 dB | 0.00 dB |
| −10 dB | +4.20 dB | −0.29 dB |
| −20 dB | +8.38 dB | −0.59 dB |
| −30 dB | +12.55 dB | −0.89 dB |
| −40 dB | +16.67 dB | −1.21 dB |
| −50 dB | +20.72 dB | −1.55 dB |
| −60 dB | +24.65 dB | −1.93 dB |

## 安装

```sh
adb push EquiLoud-v0.1.0.zip /data/local/tmp/
adb shell su -c "magisk --install-module /data/local/tmp/EquiLoud-v0.1.0.zip"
adb reboot
adb shell su -c "cat /data/local/tmp/equiloud.log"
```

下载：https://github.com/306266563/EquiLoud/releases/tag/v0.1.0

## 更新日志 — v0.1.0（首次发布）

新增：

- Rust 实现的 `libequiloud.so`，导出 `AELI` 效果库符号，3.0 / 3.1 两套 `create_effect` 入口
- ISO 226:2003 等响曲线计算，31 个锚点插值，A-weighting 交叉校验通过
- 16 段 peaking biquad 级联（20 Hz–16 kHz，Q = 1.5），正规方程最小二乘拟合，脊项 0.08，迭代 3 轮
- 软限幅器：阈值 0.90，上限 0.999，越限部分压进 0.90–0.999
- 音量跟随：`EFFECT_CMD_SET_VOLUME` 的 Q0.24 定点取最大值换算 dB，变化超过 0.35 dB 才重算曲线
- Magisk 模块壳：安装脚本、开机探测与 bind mount 回退、启动报告、卸载清理
- host 自测 8 项：A-weighting 交叉校验 / 曲线单调性 / 补偿曲线 / 拟合误差 / 音量档位 / 真实链路峰值 / 采样率兼容 / 长时间稳定性
- 配置注入参考实现 `test/xml_inject.py` 与 4 个夹具：完整 AOSP 配置、无 postprocess、自闭合 postprocess、postprocess 里没有 music stream

实测数据：

- 48 kHz 拟合最差误差 1.18 dB @ 20 kHz，单段最大提升 11.33 dB
- 44100 Hz 0.80 dB / 96000 Hz 3.44 dB / 192000 Hz 5.40 dB（各自最差处）
- 0 dB 音量下限幅参与率 28.1%，−6 dB 及以下 0.0%
- 5 秒满幅输入后最大状态量 2.4546，未发散

已知限制：

- 尚未在真机上验证，只做了 host 端自测和离线注入校验
- phon 由数字音量衰减推算，不是实测声压；扬声器灵敏度与下游处理会让绝对值有偏差
- 192 kHz 采样率下低频端拟合误差升到 5.40 dB
- 需要 root（Magisk 20.4+ / KernelSU / APatch），Android 14–17
