# EquiLoud v0.1.1 — 兼容 KernelSU / APatch，加云更新

## 这一版改了什么

v0.1.0 只能在 Magisk 上装，更新要自己下 zip。v0.1.1 把这两件事都补上：

- **一个 zip 三家管理器通用**。`customize.sh` 是唯一入口，Magisk、KernelSU、APatch 都从各自的 `install_module` 路径 source 它，不依赖 `META-INF/`。安装时打印探测到的管理器（`manager: Magisk` / `KernelSU` / `APatch`）。
- **SELinux 标签显式设置**。落在 `system/vendor/lib*/soundfx` 的库标 `vendor_file`，从 `/vendor/etc` 或 `/odm/etc` 拿的配置标 `vendor_configs_file`，`/system` 下的保持 `system_file`。v0.1.0 一律按 `system_file` 处理，在 vendor 分区上会被 `audioserver` 拒载。
- **bind 兜底改成按目录覆盖**。KernelSU 没有 metamodule 时，模块目录不会挂到 `/vendor`，只挂 `/system`。现在 `post-fs-data.sh` 会检查四个 `soundfx` 目录，库里已经可见（overlay 生效）就不动，否则把整个目录复制到 `/data/adb/equiloud/stage` 再把模块的 `.so` 放进去，`mount --bind` 覆盖回原位。配置同理，已在线的配置声明了 `equiloud` 就什么都不做。
- **云更新**。`module.prop` 带 `updateJson` 指向仓库根的 `update.json`，管理器「检查更新」按钮直接可用；模块自己也带 `update.sh`，开机 `service.sh` 调一次（24 小时限流），`action.sh`（管理器里的模块 Action 按钮）强制检查并打印启动报告。发现新版本就下到 `/data/adb/equiloud/dl/`，校验 `PK` 头和最小体积，再交给 `ksud module install` / `apd module install` / `magisk --install-module` 安装。装完重启生效。
- **等响曲线插值方式修正（借鉴 Contourtonist）**。原来是把 αf、Tf、Lu 三个系数各自线性插值再代入公式，现在改成在相邻两个锚点上各算一次声压级、再按对数频率插值曲线本身。低频到中频几乎不动，高频低 phon 处最多差 0.12 dB（约 5.5 kHz），但逻辑上终于是「插值等响曲线」而不是「插值曲线的系数」。改动在 `rust/src/iso226.rs`，来源与致谢写进 README 的 Acknowledgements。

## 实测补偿（与 v0.1.0 一致）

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
adb push EquiLoud-v0.1.1.zip /data/local/tmp/

# Magisk
adb shell su -c "magisk --install-module /data/local/tmp/EquiLoud-v0.1.1.zip"
# KernelSU
adb shell su -c "ksud module install /data/local/tmp/EquiLoud-v0.1.1.zip"
# APatch
adb shell su -c "apd module install /data/local/tmp/EquiLoud-v0.1.1.zip"

adb reboot
adb shell su -c "cat /data/local/tmp/equiloud.log"
```

管理器 UI 里「从本地安装」也行：Magisk → 模块 → 从存储安装，KernelSU → 模块 → 从存储安装，APatch → 模块 → 从存储安装。

## 更新日志 — v0.1.1（versionCode 2）

新增：

- KernelSU / APatch 支持，三家管理器共用同一个 zip
- `update.json` + `update.sh` + `action.sh`：管理器更新按钮与模块自更新两条路径，24 小时限流，`PK` 头与体积校验，按当前管理器选择 `ksud` / `apd` / `magisk` 安装
- `customize.sh` 打印探测到的管理器名称，收尾提示更新入口

修正：

- vendor 库标 `vendor_file`、vendor/odm 配置标 `vendor_configs_file`（v0.1.0 统一按 `system_file`，vendor 分区会被拒载）
- `post-fs-data.sh` 改为按目录 bind（复制到 `/data/adb/equiloud/stage` 后覆盖），KernelSU 无 metamodule 时也能生效；配置已在线则跳过
- `rust/src/iso226.rs` 锚点间改为对数频率插值声压级（借鉴 Contourtonist 的 `EqualLoudness.cpp`），原来插值的是 αf/Tf/Lu 三个系数

实测数据（host 自测，未变）：

- 48 kHz 拟合最差误差 1.18 dB @ 20 kHz，单段最大提升 11.33 dB
- 44100 Hz 0.80 dB / 96000 Hz 3.44 dB / 192000 Hz 5.40 dB（各自最差处）
- 0 dB 音量下限幅参与率 28.1%，−6 dB 及以下 0.0%
- 5 秒满幅输入后最大状态量 2.4546，未发散

已知限制：

- 仍未在真机上验证，只有 host 自测、`bash -n` 语法检查、`update.json` 解析与版本比较的实测
- phon 由数字音量衰减推算，不是实测声压
- 192 kHz 采样率下低频端拟合误差 5.40 dB
- `update.sh` 依赖设备上存在 `curl`、`wget` 或 busybox 之一；三样都没有时会打印 `update: no curl or wget available` 并放弃本次检查

## 致谢

等响曲线插值方式借鉴 [Contourtonist](https://github.com/stoatworks-labs/contourtonist)（Stoatworks Labs，MIT，Copyright (c) 2026 Stoatworks Labs）。详见 README 的 Acknowledgements 一节。
