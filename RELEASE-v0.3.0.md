# EquiLoud v0.3.0 — 三档音色与 0–100 强度

v0.3.0 把原来编译期写死的音色变成运行时可调：`speaker`、`iso`、`headphone` 三档，加 `strength` 0–100。默认仍是 `speaker` 100，听感与 v0.2.1 对齐。

## 新增

### 三档 profile

| 档位 | phon 映射 | 提升上限 | 音色层 |
|---|---|---|---|
| `speaker`（默认） | `clamp(90 + 1.5*vol, 30, 90)` | 18 dB | v0.2.1 的 Harman 四段：180 Hz +5 dB / 450 Hz +1.5 dB / 3 kHz +2.0 dB / 9 kHz 高架 +2.5 dB |
| `iso` | `clamp(90 + 1.0*vol, 30, 90)` | 15 dB | 无，找回 v0.1.1 的纯等响 |
| `headphone`（草案） | 同 speaker | 18 dB | 100 Hz low shelf +6 dB（Q 0.707）+ 10 kHz high shelf +3 dB（Q 0.707） |

`headphone` 是初始草案曲线，不是某款耳机的实测校准；嫌低频太重就用 `strength` 降低强度，或者留在 `speaker`。

### strength 0–100

- `0`：`process()` 直接返回 `ENODATA`，完全旁路，不过滤波器也不限幅。
- `1..99`：拟合前把等响目标与音色权重同乘 `s/100`；phon 映射、音量权重、档位常量和上限不跟着缩。
- `100`：完整设计，默认。

### 运行时控制

```sh
adb shell su -c "sh /data/adb/modules/equiloud/equiloud-ctl.sh status"
adb shell su -c "sh /data/adb/modules/equiloud/equiloud-ctl.sh mode headphone"
adb shell su -c "sh /data/adb/modules/equiloud/equiloud-ctl.sh strength 50"
adb shell su -c "sh /data/adb/modules/equiloud/equiloud-ctl.sh reset"
```

- 写入并回读成功会打印 `OK mode=... strength=... channel=...`，`channel` 是 `properties` 或 `file`。
- 配置通道优先级：`persist.equiloud.mode` / `persist.equiloud.strength` 任一非空 → 整份用属性、忽略文件；两者都空 → `/data/misc/audioserver/equiloud.conf`，再退 `/data/misc/audio/equiloud.conf`；都没有 → 默认 `speaker` 100。
- 任一字段非法（未知 mode、非整数、越界、重复/未知键、语法错）整份回退 `speaker` 100，日志带 `invalid=1 invalid config`，不会半档生效。
- 运行中的效果在下一个非实时回调（`INIT` / `SET_CONFIG` / `ENABLE` / `SET_VOLUME` / `SET_DEVICE`）读新配置并立即记一行 `config`；CLI 本身不直接戳 AudioFlinger，没有重启门槛，但具体多快生效取决于 OEM 框架何时发这些命令。
- 状态卡新增 `profile` 行；`status` 同时显示“配置了什么”和“引擎最近实际报了什么”。日志格式为 `vol=... phon=... weight=... boost=... dB mode=speaker strength=100 source=default volume`。

### 修复与诊断

- 修了低采样率下高频 peaking 段中心超过 Nyquist 导致 RBJ 极点出单位圆、状态发散的问题：频率 ≥ `0.45*sample_rate` 或增益小于 `1e-4 dB` 的段直接旁路。
- 日志、状态卡和 `status` 都会标出 profile、强度、来源以及非法回退。

## 实测（主机 release，48 kHz）

- `selftest`：**75 项通过，0 失败**；`cargo test --release --lib`：5 项通过。
- `speaker` 100 与 v0.2.1 的 40 格验收表逐格零差异；最差锚点残差 0.51 dB @ 20 kHz（-15 dB），单段最大增益 9.81 dB，0.5 峰值节目型信号限幅触发 0.00%。
- 三档 × 0/25/50/75/100 强度表齐全；-12 dB 时最差 0.41 dB。48 kHz 下全部整数强度 1–99 × 三档最差拟合 0.404 dB（speaker s=99）。
- 数值稳定全矩阵：3 档 × 101 个强度 × 11 个采样率 = **3333/3333** 稳定，最大输出峰 0.993957（上限 0.999），最大状态量 1.096。
- f32 与 i16 最大差 0.0000305，与 i32 最大差不超过 3e-10。

`headphone` 100 总响应实测（dB）：

| 音量 | phon | w | 50 Hz | 100 Hz | 180 Hz | 500 Hz | 1 kHz | 3 kHz | 9 kHz | 10 kHz |
|---|---|---|---|---|---|---|---|---|---|---|
| 0 dB | 90 | 0.35 | +1.97 | +1.05 | +0.19 | +0.00 | +0.00 | +0.00 | +0.38 | +0.53 |
| -6 dB | 81 | 0.61 | +7.37 | +4.63 | +2.31 | +0.60 | +0.11 | +0.03 | +0.88 | +1.23 |
| -12 dB | 72 | 0.87 | +12.77 | +8.18 | +4.41 | +1.19 | +0.21 | +0.06 | +1.39 | +1.94 |
| -15 dB | 67.5 | 1.00 | +15.32 | +9.95 | +5.46 | +1.48 | +0.27 | +0.07 | +1.64 | +2.30 |

高采样率沿用 v0.2.1 的拟合行为：speaker 100 最差残差 0.40 dB（44.1 kHz）、0.51（48 kHz）、1.59（96 kHz）、5.75（192 kHz，25 kHz 锚点）。0.50 dB 的强度拟合验收和所有表都按 48 kHz；高采样率下的中间强度设计不宣称满足 0.50 dB。

## 安装 / 升级 / 回滚

- 同一个 zip 支持 Magisk、KernelSU、APatch，直接覆盖安装 v0.2.x，重启生效。
- 回退到旧听感：`equiloud-ctl.sh reset`（写回 `speaker` 100）；`mode speaker` 只切档位、保留当前强度。
- 回退软件版本：装回官方 v0.2.1 zip 并重启。旧版不读这两个新属性和配置文件，留着无害，不用卸载或清数据。
- 配置非法时引擎自动用 `speaker` 100，不崩溃。

## 尚未真机验证

本版发布时没有连接 Android 设备。主机只验证了 Rust 解析/优先级、DSP 数值、PCM 路径、CLI 语法与非法参数。以下必须真机确认：

- `persist.equiloud.*` 在具体管理器/ROM 上的持久化，以及各 `resetprop` 参数是否被接受；
- 回退文件在 SELinux 下是否能被 audioserver 读取（脚本尽力设属主 `0:0`、0644、标签 `audioserver_data_file` 或 `restorecon`）；
- 实际听感、`headphone` 草案是否合耳、Action 卡与 `dumpsys media.audio_flinger` 是否显示生效。

在真机上用 `equiloud-ctl.sh status` 对照 `configured` 与 `engine` 两行：引擎行没变或显示 `-- no engine data yet`，就说明该通道在你这台机器上还没被观察到生效。
