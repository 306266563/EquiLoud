# Changelog

## [0.1.1] - 2026-12-22

### 新增
- KernelSU / APatch 支持：`customize.sh` 作为唯一安装入口，被三家管理器的 `install_module` 路径 source；安装时打印 `manager: Magisk|KernelSU|APatch`。
- 云更新三件套：`update.json`（仓库根，管理器 `updateJson` 读取）、`magisk/update.sh`（24 小时限流、`PK` 头与 1024 字节下限校验、按管理器选择 `ksud module install` / `apd module install` / `magisk --install-module`）、`magisk/action.sh`（模块 Action 按钮，打印启动报告并强制检查）。
- `service.sh` 在 `sys.boot_completed` 之后追加一次 `update.sh check`。
- `magisk/module.prop` 增加 `updateJson` 指向 `https://raw.githubusercontent.com/306266563/EquiLoud/main/update.json`。
- README 新增 `## Updates` 整节、`## Acknowledgements` 致谢段。

### 修改
- `rust/src/iso226.rs`：锚点之间改为按对数频率插值声压级（在两个锚点上各算一次 `spl_from` 再线性插值），替换原来「插值 αf / Tf / Lu 三个系数再代入公式」的做法。借鉴 Contourtonist 的 `EqualLoudness.cpp`（`locate()` / `soundPressureLevel()`）。
- `magisk/post-fs-data.sh`：改为按目录 bind——库目录里已可见 `libequiloud.so` 则跳过，否则整目录复制到 `/data/adb/equiloud/stage` 后 `mount --bind` 覆盖；配置已在线声明 `equiloud` 则不做任何事，缺 staged 副本时只记一行日志（不再 `exit 0` 提前退出）。
- `magisk/customize.sh`：`MANAGER` 探测与打印；收尾提示更新入口。
- `build_module.py`：`EXECUTABLE` 与 `REQUIRED` 加入 `update.sh`、`action.sh`。
- `README.md` 整篇重写（166 → 约 250 行），补三家安装、SELinux 标签、stage bind 兜底、更新链路、布局。

### 修复
- SELinux 标签：`system/vendor/lib*/soundfx/libequiloud.so` 标 `u:object_r:vendor_file:s0`；配置来自 `/vendor/*` 或 `/odm/*` 时标 `u:object_r:vendor_configs_file:s0`（v0.1.0 统一按 `system_file`，vendor 分区会被 audioserver 拒载）。

### 删除
- 无。

### 自检
- `cargo run --release --bin selftest`（宿主，stable-x86_64-pc-windows-gnu）：A-weighting 交叉校验 1000 Hz +0.0000 dB / 10000 Hz -0.0000 dB；形状违例 0 处；补偿曲线数字不变（-60 dB → 50 Hz +24.65 / 2 kHz -1.93）；最差拟合 1.18 dB @ 20000 Hz；preamp 0.00 dB；单段最大提升 11.33 dB；限幅参与率 0 dB 音量 28.1%、-6 dB 及以下 0.0%；44100 0.80@100Hz / 48000 1.18@20k / 96000 3.44@20k / 192000 5.40@25Hz；5 秒最大状态量 2.4546。
- 交叉编译（`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`，NDK r28c API 21 clang）：aarch64 287584 B、armv7 215516 B、x86_64 315992 B。
- `python build_module.py`：entries 12，`build/EquiLoud-v0.1.1.zip` 457028 B，verify 通过（ELF 魔数、脚本 755、必需成员齐全）。
- `cargo check --release --lib` 与 `--bins` 均零警告（清掉了 `Design` 的 `peak_total_db`/`fit_error_db` 两个无人读的字段、随之空转的 `cascade_db`，以及 `iso226` 里三个死函数）。
- `bash -n`：customize.sh / post-fs-data.sh / service.sh / update.sh / action.sh / uninstall.sh 全部 syntax OK。
- `update.json` 解析实测（Git bash）：ver=v0.1.1 code=2 zip=…/v0.1.1/EquiLoud-v0.1.1.zip，与 module.prop 一致，判定 up to date；`out=$(cmd); rc=$?` 的退出码捕获已实测为命令自身的状态（rc=7），不是赋值语句的。
- 未做：真机安装验证、真实网络下的自更新端到端（`curl`/`wget`/busybox 三选一可用性只在代码层兜底）。

### 交付
- `C:\Users\1\Documents\deepseek-harness\default-workspace\equiloud\build\EquiLoud-v0.1.1.zip`
- `C:\Users\1\Documents\deepseek-harness\default-workspace\equiloud\RELEASE-v0.1.1.md`
- `C:\Users\1\Documents\deepseek-harness\default-workspace\equiloud\README.md`
- `C:\Users\1\Documents\deepseek-harness\default-workspace\equiloud\update.json`
- `C:\Users\1\Documents\deepseek-harness\default-workspace\equiloud\magisk\update.sh`
- `C:\Users\1\Documents\deepseek-harness\default-workspace\equiloud\magisk\action.sh`
- `C:\Users\1\Documents\deepseek-harness\default-workspace\equiloud\magisk\customize.sh`
- `C:\Users\1\Documents\deepseek-harness\default-workspace\equiloud\magisk\post-fs-data.sh`
- `C:\Users\1\Documents\deepseek-harness\default-workspace\equiloud\magisk\service.sh`
- `C:\Users\1\Documents\deepseek-harness\default-workspace\equiloud\magisk\module.prop`
- `C:\Users\1\Documents\deepseek-harness\default-workspace\equiloud\rust\src\iso226.rs`
- `C:\Users\1\Documents\deepseek-harness\default-workspace\equiloud\build_module.py`
