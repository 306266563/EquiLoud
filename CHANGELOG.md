# Changelog

All notable changes to EquiLoud are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [EquiLoud 0.2.1] - 2026-12-22

### Fixed

- In-place upgrade over an older EquiLoud that is still enabled no longer
  aborts with `already declares equiloud` (seen on APatch as
  `! /vendor/etc/audio_effects.xml already declares equiloud` followed by
  `Error: Failed to install module script`). While the installer runs, the old
  module's overlay is still mounted and the source config already carries the
  three lines EquiLoud injected. `magisk/customize.sh` now strips lines that
  match its own injection exactly (library, effect, apply) before injecting
  again, so an upgrade yields the same config as a fresh install. A
  declaration of `equiloud` that is not ours still aborts.
- OEM configs whose `<postprocess/>` is self-closing are accepted: the
  postprocess check now counts `<postprocess` elements on both sides instead of
  comparing `</postprocess>` close tags.

### Added

- `test/installer_upgrade_test.sh` runs the real installer against fixtures for
  clean installs, upgrades over a mounted old overlay, whitespace/CRLF variants
  of the old injected lines, and foreign-declaration rejection (9 cases).

## [EquiLoud 0.2.0] - 2026-12-22

### Added

- Speaker-tuned Harman voicing layer (`filter::SIGNATURE`, 4 biquads run after the
  16 equal-loudness sections): +5.0 dB @ 180 Hz Q 0.8 (warmth), +1.5 dB @ 450 Hz
  Q 1.0 (body), +2.0 dB @ 3 kHz Q 1.0 (presence), +2.5 dB @ 9 kHz high shelf
  Q 0.707 (air). Weight `w = 0.35 + 0.65 * min(1, |volume_db| / 15)`: 35% at full
  volume, 100% at -15 dB and below (`filter::signature_weight`).
- Volume diagnosis: `engine.rs` appends one line per volume change of at least
  0.5 dB (and on init) to `/data/local/tmp/equiloud_fx.log` and to logcat tag
  `EquiLoud`: `vol=-12.0 dB phon=72.0 weight=0.87 boost=+X.X dB volume`.
  `magisk/action.sh` shows a `volume` row read from that file, falling back to
  `logcat -d -s EquiLoud:I`, and `--  no data yet` when neither has a line.
- Compile-time mode switch `filter::HARMAN` (default `true`; `false` restores the
  v0.1.1 iso behaviour: k = 1.0, 15 dB ceiling, no voicing).
- selftest: [5] per-volume iso/total table, [6] full-scale 50 Hz sine limiter
  statistics per volume, [7] now covers the total curve, [8] also runs the four
  voicing sections, [9] acceptance table 0/-6/-12/-15 dB x 50 Hz-10 kHz,
  [10] six-partial program-like signal limiter statistics.

### Changed

- `filter::phon_for_volume`: `phon = clamp(90 + 1.5 * volume_db, 30, 90)` (was
  slope 1.0). -15 dB now lands on 67.5 phon instead of 75 phon.
- `filter::max_boost_db`: 18 dB ceiling (was 15 dB). `REFERENCE_PHON`,
  `MIN_PHON`, `PHON_SLOPE` and `MAX_BOOST_DB` moved from `engine.rs` to
  `filter.rs`; `HARMAN = false` keeps the old 15 dB ceiling.
- `filter::design` takes `sig_weight` and returns the four voicing coefficients
  in `Design::sig`; `engine.rs` runs the voicing sections after the 16
  equal-loudness sections in all three PCM paths. A redesign is triggered by a
  phon change of 0.35 dB or a weight change of 0.01.
- `lib.rs`: diagnostic exports `equiloud_compensation_db` and
  `equiloud_design_gains` follow the new model.
- `magisk/module.prop`: version v0.2.0, versionCode 3; description mentions the
  speaker-tuned Harman voicing.
- `README.md`: measured response table for v0.2, tuning constants, diagnostics.
- `PRD-v0.2.md`: status updated with the implementation record.

### Measured (48 kHz, 16+4 biquad cascade, dB)

- 0 dB (90 phon, w 0.35): 50 Hz +0.22 | 100 +0.91 | 180 +1.85 | 200 +1.83 |
  1 kHz +0.30 | 3 kHz +0.73 | 9 kHz +0.51
- -6 dB (81 phon, w 0.61): +4.32 | +4.38 | +5.20 | +5.07 | +0.63 | +1.29 | +1.10
- -12 dB (72 phon, w 0.87): +8.44 | +7.83 | +8.53 | +8.29 | +0.97 | +1.86 | +1.69
- -15 dB (67.5 phon, w 1.00): +10.36 | +9.54 | +10.19 | +9.89 | +1.14 | +2.14 |
  +1.99
- Equal-loudness fit at 1 kHz: 0.27 dB max. Anchor fit residual 0.51 dB max
  (20 kHz). Preamp 0.00 dB. Largest single-section gain 9.81 dB at -15 dB.
- Soft limiter (|x| > 0.90, saturates at 0.999): full-scale 50 Hz sine engages
  it on 31.7% of frames at 0 dB and 0% at -6 dB and below; a six-partial 0.5-peak
  signal stays at 0.00% at every tested volume.

### Notes

- v0.2.0 is built and tested locally only; `update.json` still advertises
  v0.1.1 until the release is published.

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

[Unreleased]: https://github.com/306266563/EquiLoud/compare/v0.2.1...HEAD
[EquiLoud 0.2.1]: https://github.com/306266563/EquiLoud/compare/v0.2.0...v0.2.1
[EquiLoud 0.2.0]: https://github.com/306266563/EquiLoud/releases/tag/v0.2.0
[EquiLoud 0.1.1]: https://github.com/306266563/EquiLoud/compare/v0.1.0...v0.1.1
[EquiLoud 0.1.0]: https://github.com/306266563/EquiLoud/releases/tag/v0.1.0
