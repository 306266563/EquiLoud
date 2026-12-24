# EquiLoud v0.3.0 PRD（草案，待确认）

- 状态：**草案，未获批，尚未开始开发**
- 版本：v0.3.0 / versionCode 5（相对 v0.2.1 的 versionCode 4 递增）
- 基线：`main @ e945b76`（v0.2.1）
- 日期：2026-12-24

## 1. 问题与背景

v0.2.1 的音频库只有一套写死的调音：外放版 Harman 音色层（四段）、等响斜率 k=1.5、单段上限 18 dB、满音量仍保留 35% 音色。用户想换回 v0.1.1 的纯等响、或戴耳机时想用另一套曲线，只能改 `rust/src/filter.rs` 的编译期常量 `HARMAN` 后重新编译、重新打包、重装。

v0.2.0 PRD 明确留给后续的两件事至今没做：

1. 运行时切换模式与强度（当时担心 audioserver 读不到，先落地成编译期常量）。
2. 耳机版曲线（初稿：low shelf +6 dB @ 100 Hz、air +3 dB @ 10 kHz）。

现在安装器已经稳定（v0.2.1），继续改等响参数只能靠发版猜听感；下一版的价值在于**让用户不需要重编译就能切档位、调强度，并补上耳机档**。

## 2. 目标与成功标准

### 2.1 三档音效 + 强度

| 档位 | 等响部分 | 音色层 | 适用场景 |
|---|---|---|---|
| `speaker`（默认） | 16 段，k=1.5，上限 18 dB | 外放 Harman 四段：180 Hz peaking +5.0 dB Q0.8；450 Hz peaking +1.5 dB Q1.0；3 kHz peaking +2.0 dB Q1.0；9 kHz high shelf +2.5 dB Q0.707；权重 w = 0.35 + 0.65×min(1, \|vol\|/15) | 手机外放，与 v0.2.1 完全一致 |
| `iso` | 16 段，k=1.0，上限 15 dB | 无（w=0），即 v0.1.1 的纯等响行为 | 与旧版 A/B、想要严格等响补偿 |
| `headphone` | 16 段，k=1.5，上限 18 dB | 耳机版两段：100 Hz low shelf +6.0 dB Q0.707；10 kHz high shelf +3.0 dB Q0.707；权重沿用上方 w 公式 | 耳机/蓝牙耳机，手动切换 |

- 强度 `strength`：0–100 的整数百分比，默认 100。
  - `100` = 该档位的标准响应，`speaker` 100 必须与 v0.2.1 的系数、响应、限幅行为一致。
  - `0` = 真旁路：不滤波、不碰限幅器，输入字节原样到输出（等价于 effect disabled）。
  - `1..99` = 在拟合前把目标补偿量整体乘以 s = strength/100：等响部分与音色层的目标响应都线性缩放，仍受该档上限约束。phon 映射、音量权重和档位常量本身不随 strength 改变。
- `headphone` 的两段增益/Q 是 **v0.2 PRD 的草案值，不是针对任何具体耳机型号的实测校准值**，是可选的初始参数；最终听感以用户实机 A/B 为准，用户可以只用默认 `speaker` 忽略它。

### 2.2 运行时配置

- 用户不需要改代码、重编译、重装或重启；root 下通过模块自带的小脚本切换档位与强度，配置掉电保留。
- 切换在 DSP 的非实时回调里生效（下一次 `INIT`/`SET_CONFIG`/`ENABLE`/`SET_VOLUME`/`SET_DEVICE` 命令；实际操作后按一下音量键或暂停再播放即可）。`process()` 内仍不得读文件、取锁或做系统调用。
- `speaker` 100 的回归：在 0 / −6 / −12 / −15 dB 的 48 kHz 验收表与 v0.2.1 一致（biquad 系数逐项等于，响应误差 ≤ 0.01 dB），selftest 原表不变。
- `iso` 100 与旧版行为等价：k=1.0、上限 15 dB、无音色层（与 v0.2.1 把 `HARMAN` 设为 false 时一致）。
- `headphone` 100：新增 low shelf 的系数实现，selftest 输出总响应表；等响部分拟合残差与 v0.2.1 同级（31 锚点最大 ≤ 0.51 dB 量级），音色两段按设计增益生效。
- strength 的 0 / 25 / 50 / 75 / 100 各档均有 selftest 表；0 为字节一致的旁路；其余实测响应相对「标准响应按 s 缩放后的目标」拟合残差 ≤ 0.5 dB。
- 非法配置不崩溃：未知 mode 或非整数/越界 strength → 整份配置回退到 `speaker` 100，并在诊断日志与状态卡标出 `invalid config`；从不悄悄停留在半档状态。
- 数值稳定：三档 × 全 strength × 常见采样率（8/11.025/12/16/22.05/24/32/44.1/48/96/192 kHz）无 NaN/Inf、不越过限幅上限 0.999；f32/i16/i32 三条路径行为一致。节目型 0.5 峰值多分量样本期望限幅触发 0.00%；若 `headphone` 初始值导致触发，先回调增益再考虑放行。

### 2.3 可观测与可操作

- `action.sh` 状态卡新增一行 `profile`，显示当前**引擎实际生效**的档位与强度（含是否回退到默认、是否非法配置）。
- 诊断日志（`/data/local/tmp/equiloud_fx.log` 与 logcat tag `EquiLoud`）每行带上 `mode=` 与 `strength=`；切换档位/强度当次记一行 `config`，不再等音量变化超过 0.5 dB。
- 新脚本 `equiloud-ctl.sh`（最终名字实现时可微调，README 必须写全）至少支持：
  - `status`：显示配置值、引擎最近一次上报的生效值（读不到就说明无数据）。
  - `mode speaker|iso|headphone`
  - `strength 0..100`
  - `reset`：恢复 `speaker` 100。
- 文档（README、CHANGELOG、RELEASE-v0.3.0.md）写清三条命令、生效时机、SELinux/机型差异与回退办法。

### 2.4 工程门槛

- host selftest 覆盖新矩阵；新增纯函数配置解析测试（无设备也能跑）与 CLI 校验测试。
- `cargo check` / 三目标交叉构建零警告；`cargo run --release --bin selftest` 全 PASS。
- `test/installer_upgrade_test.sh` 保持 9 passed, 0 failed（本版不动 XML 注入逻辑）。
- `python -X utf8 build_module.py` 成功生成 `build/EquiLoud-v0.3.0.zip` 并自检通过；三架构 `.so` 均更新，脚本权限 755，打包自带的新脚本；桌面交付 `EquiLoud-v0.3.0.zip`（不覆盖旧版）。
- **本地交付完成的判据**是以上全绿 + zip 可复现；**真机验收**（配置通道真的可读、三档切换听感、重启后保留）需要用户在已 root 的 xaga/APatch 设备上确认，本地没有连接设备，不能把它冒充为已验证。

## 3. 范围

### 做

- DSP 参数化：三档配置、strength、RBJ low shelf；把写死常量收进可解析的 Profile 结构。
- 配置通道（root 可写、audioserver 可读）+ `equiloud-ctl.sh` + 状态卡/诊断日志可见性。
- 既有 selftest 扩展、配置解析/CLI 测试、打包脚本的必需文件清单更新。
- 版本号、README、CHANGELOG、RELEASE notes、桌面 zip、SKILL 台账复盘。

### 不做

- 不做 APK、图标、图形界面、快捷设置磁贴、独立 App 或 Web 调音台。
- 不做任意段数/频率/增益/Q 的用户自定义 EQ；只有三个内置档位 + 一个总强度。
- 不做按耳机型号建校准库，不读取耳机型号，不自动识别输出设备/蓝牙编码。
- 不做动态压缩、混响、空间音频、耳返、声道扩展；不为了响亮改 preamp 或整体增益。
- 不改 AudioFlinger、不 hook framework、不新增 SELinux sepolicy 补丁、不引入第三方 Rust crate。
- 不动 v0.2.1 的安装器 XML 注入/覆盖升级逻辑（只保证回归不坏）。
- 本次不 commit、不 push、不改线上 update.json、不发 GitHub Release；外发要另外明确点头。

## 4. 限制条件与风险

1. **SELinux / 权限不确定**：`persist.equiloud.mode`、`persist.equiloud.strength` 能否由管理器的 root 写入、audioserver 能否读取，在 v0.2.0 就缺实机证据。首选方案是这两个持久化属性；若被拒绝，退到 audioserver 自己数据目录下的配置文件（候选 `/data/misc/audio/equiloud.conf`，注意属主与 `restorecon` 标签），由 CLI 写入、库在命令回调读。两条路都必须在 xaga 上实测；本地只能测解析与回退逻辑，不能提前宣布通道可用。
2. **热切换边界**：为了守住 `process()` 零系统调用，引擎不在音频回调里轮询配置；只改配置而没有任何 effect 命令到达时，当前实例不会立刻变声。这是刻意的取舍，用户按一次音量键/重播即可，文档必须明说。
3. **耳机曲线没实测**：+6 dB @ 100 Hz 的 low shelf 叠加等响补偿后低频较重，可能挤占限幅余量或偏闷；先以可选档上线并给出 strength，不默认启用。初始参数听感差可回调，不影响 `speaker` 默认。
4. **强度与拟合**：目标整体乘 s 后重跑最小二乘，设 0<s≤1 时限制在各自上限内；s 只影响补偿深度，不改变 phon=clamp(90+k·vol, 30, 90) 与音量权重曲线。
5. **无实机构建机**：rDNS/交叉编译工具链与 v0.2 相同（MSVC host + NDK r28c wrapper，GNU host selftest）；设备端 adb 当前不在，真机项留作用户验收清单，发布说明必须如实标注。
6. **状态显示口径**：状态卡显示的是引擎最近一次上报的生效值，不是 CLI 刚写入的磁盘值；两者不一致时用户可能以为切换失败，`status` 要同时列出「已配置」和「上次生效」，并提示按音量键。

## 5. 开发计划（获批后执行）

1. 记录基线：当前 v0.2.1 selftest 全表存档到构建产物，确认 `cargo`/工具链可用。
2. 先做配置通道小验证（能改代码后再看设备反馈；无设备则以可测试的「读取器 + 注入模拟」实现，真机项挂起）。若属性/文件方案都可能被拒，实现保持同一 `ConfigSource` 接口，更换底层不动 DSP。
3. `filter.rs`：定义 `Profile`（Speaker/Iso/Headphone）、各档常量、low_shelf、按 strength 的目标缩放；`engine.rs` 在 create/init/set_volume 等非实时回调读配置、缓存比对、重设计；`lib.rs` 诊断辅助函数带 mode/strength；`selftest.rs` 加三档×强度矩阵、旁路一致性、异常稳定性。
4. root 侧 `equiloud-ctl.sh` + `action.sh` 状态行 + 日志字段；新增配置解析与 CLI 测试。
5. 原始 selftest、新测试、`test/installer_upgrade_test.sh`、三目标构建与零警告检查；打包 v0.3.0。
6. README/CHANGELOG/RELEASE-v0.3.0.md、module.prop bump 到 0.3.0/5；复跑全套；桌面交付并 present；SKILL.md 23.3 写复盘。
7. 用户真机：安装 v0.3.0、看 status、切 speaker→iso→headphone、strength 调 50/0/100、重启看保留、A/B 听感；有问题按日志回调。GitHub 发布与 update.json 等用户单独说「发」。

## 6. 需要拍板

1. **是否按本 PRD 做三档（speaker/iso/headphone）+ strength 0–100？** 推荐一次做完；若想更稳，可砍成 `speaker`/`iso` 两档 + strength，耳机档继续押后。
2. 版本号定为 **v0.3.0 / versionCode 5** 是否同意（新增运行时档位是特性，按语义化版本升 minor，不叫 v0.2.2）。
3. 本轮是否只做**本地构建 + 桌面 zip + 文档**，GitHub 发布与线上 update.json 另行确认（推荐，保持外发可控）。
