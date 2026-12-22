# EquiLoud v0.2.1 — 修复 APatch 覆盖安装失败

## 这一版修了什么

v0.2.0 在已启用旧版 EquiLoud 的设备上直接覆盖安装会失败（APatch 实测）：

```
! /vendor/etc/audio_effects.xml already declares equiloud
Error: Failed to install module script
```

原因是安装期间旧模块的 overlay 还挂着，安装脚本读到的 `/vendor/etc/audio_effects.xml` 已经是旧模块注入过的文件，里面本来就有 EquiLoud 的三行声明。v0.2.0 把它当成了外来冲突。

- **覆盖安装不再误报**：`customize.sh` 先精确剥离旧版注入的 library / effect / apply 三行，再从干净基底重新注入，覆盖安装的结果与全新安装逐字节一致；不是本模块注入的 `equiloud` 声明仍然拒绝。
- **兼容自闭合 `<postprocess/>`**：OEM 配置里 postprocess 为空元素时不再误报 `<postprocess> imbalance`。
- 新增 `test/installer_upgrade_test.sh`：9 个用例（3 种 OEM postprocess 布局的全新安装与旧 overlay 升级、旧注入行缩进 / CRLF 变体、2 种外来声明拒绝）。

## 安装 / 升级

- 设备上已装 v0.1.x / v0.2.0 的直接装这个 zip，不用先卸载旧版，装完重启。
- Magisk / KernelSU / APatch 仍是同一个 zip。

## 说明

- DSP 代码与 v0.2.0 完全相同，本次只改安装脚本与文档。
- 真机听感 A/B 与 `volume` 状态行仍待实机确认。
