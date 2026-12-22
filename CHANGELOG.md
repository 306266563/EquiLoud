# Changelog

All notable changes to EquiLoud are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [EquiLoud 0.1.1] - 2026-12-22

### Added

- KernelSU and APatch support. `customize.sh` is the single install entry point,
  sourced by the `install_module` path of all three managers, and the installer
  now prints the manager it detected (`Magisk` / `KernelSU` / `APatch`).
- Cloud update chain: `update.json` at the repository root (read through
  `updateJson` in `module.prop`), `magisk/update.sh` (24-hour rate limit, `PK`
  header and 1024-byte floor check, installs through `ksud module install` /
  `apd module install` / `magisk --install-module`), and `magisk/action.sh`
  (the module Action button, prints the boot report and forces a check).
- `service.sh` runs one `update.sh check` after `sys.boot_completed`.
- `magisk/module.prop`: `updateJson` pointing at
  `https://raw.githubusercontent.com/306266563/EquiLoud/main/update.json`.
- README: new `## Updates` section and `## Acknowledgements` section.

### Changed

- `rust/src/iso226.rs`: interpolate the sound pressure level in log-frequency
  between adjacent anchors (evaluate `spl_from` at both anchors, then
  interpolate), replacing the previous approach of interpolating `αf` / `Tf` /
  `Lu` and then feeding them into the formula. Method borrowed from
  Contourtonist's `EqualLoudness.cpp` (`locate()`, `soundPressureLevel()`);
  maximum difference 0.12 dB near 5.5 kHz.
- `magisk/post-fs-data.sh`: bind by directory instead of by file. Skip when
  `libequiloud.so` is already visible in the live soundfx directory, otherwise
  copy the whole directory to `/data/adb/equiloud/stage` and `mount --bind` it
  over the original. When the live config already declares `equiloud`, do
  nothing; a missing staged copy is now a single log line instead of `exit 0`.
- `magisk/customize.sh`: detect and print `MANAGER`; point at the update entry
  in the closing message.
- `build_module.py`: add `update.sh` and `action.sh` to `EXECUTABLE` and
  `REQUIRED`.
- `README.md`: rewritten end to end (166 → ~250 lines) with the three managers,
  SELinux labels, the stage-bind fallback, the update chain and the layout.

### Fixed

- SELinux labels now follow the partition: `system/vendor/lib*/soundfx/
  libequiloud.so` is tagged `u:object_r:vendor_file:s0`, and a config coming
  from `/vendor/*` or `/odm/*` is tagged `u:object_r:vendor_configs_file:s0`.
  v0.1.0 tagged everything `system_file`, which `audioserver` refuses to load
  from a vendor partition.
- `magisk/update.sh`: `ksud` and `apd` are now probed across several paths
  (`/data/adb/ksu/bin/ksud`, `/data/adb/ksud`; `/data/adb/ap/bin/apd`,
  `/data/adb/apd`) instead of a single hardcoded one.

### Removed

- `rust/src/iso226.rs`: dropped `anchor_phon_floor()` and `level_offset_db()`,
  both unused.
- `rust/src/filter.rs`: dropped the `Design::peak_total_db` and
  `Design::fit_error_db` fields, which no caller read, along with `cascade_db()`
  — that helper was burning 95 pointless cascade evaluations on every
  `design()` call.

### Security

- Update zips are validated before install: the first two bytes must be `PK` and
  the file must be at least 1024 bytes, otherwise the download is deleted.

## [EquiLoud 0.1.0] - 2026-12-21

### Added

- First release. ISO 226:2003 equal-loudness compensation as an Android audio
  effect, written in Rust and packaged as a Magisk module.
- 16-section peaking filter bank fitted to the compensation curve, per-sample
  soft limiter, 44.1 / 48 / 96 / 192 kHz support.
- `test/xml_inject.py` reference implementation and four `audio_effects.xml`
  fixtures.

[Unreleased]: https://github.com/306266563/EquiLoud/compare/v0.1.1...HEAD
[EquiLoud 0.1.1]: https://github.com/306266563/EquiLoud/compare/v0.1.0...v0.1.1
[EquiLoud 0.1.0]: https://github.com/306266563/EquiLoud/releases/tag/v0.1.0
