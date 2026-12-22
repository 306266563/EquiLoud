# EquiLoud

Android audio effect that applies ISO 226:2003 equal-loudness compensation so that
perceived tonal balance stays close to the reference monitoring level at any volume
step. Written in Rust, packaged as one module zip that installs under Magisk,
KernelSU or APatch.

## What it does

Human hearing loses low-frequency sensitivity faster than midrange sensitivity as
sound level drops. A mix that is balanced at 85 dB SPL becomes thin and hollow at
60 phon. EquiLoud reads the numeric volume the framework pushes through
`EFFECT_CMD_SET_VOLUME`, derives an approximate listening level in phon, and
computes the frequency response correction that maps that level back onto the
reference curve. The correction is realised as a 16-section peaking biquad cascade
followed by a soft limiter.

At full volume the correction is identically 0 dB, so the effect is transparent.
As volume falls, low-frequency gain rises monotonically and the midrange stays put:

| volume | level   | 50 Hz    | 1 kHz | 2 kHz   |
|--------|---------|----------|-------|---------|
| 0 dB   | 90 phon | 0.00 dB  | 0 dB  | 0.00 dB |
| -10 dB | 80 phon | +4.20 dB | 0 dB  | -0.29 dB|
| -20 dB | 70 phon | +8.38 dB | 0 dB  | -0.59 dB|
| -30 dB | 60 phon | +12.55 dB| 0 dB  | -0.89 dB|
| -40 dB | 50 phon | +16.67 dB| 0 dB  | -1.21 dB|
| -50 dB | 40 phon | +20.72 dB| 0 dB  | -1.55 dB|
| -60 dB | 30 phon | +24.65 dB| 0 dB  | -1.93 dB|

The per-band design targets are clamped to a 15 dB boost ceiling, so the cascade
saturates around 15 dB in the 20–80 Hz region at the lowest steps.

## Install

Requirements: root via Magisk 20.4+, KernelSU or APatch; Android 14–17;
arm64-v8a / armeabi-v7a / x86_64. The same zip serves all three managers. The
installer is `customize.sh`, which each manager sources through its own
`install_module` path, so nothing under `META-INF/` is needed.

```sh
adb push EquiLoud-v0.1.1.zip /data/local/tmp/

# Magisk
adb shell su -c "magisk --install-module /data/local/tmp/EquiLoud-v0.1.1.zip"
# KernelSU
adb shell su -c "ksud module install /data/local/tmp/EquiLoud-v0.1.1.zip"
# APatch
adb shell su -c "apd module install /data/local/tmp/EquiLoud-v0.1.1.zip"

adb reboot
```

The same three buttons in the manager UI work too: Magisk → Modules → Install
from storage, KernelSU → Module → Install from storage, APatch → Module → Install
from storage. The installer prints the manager it detected (`manager: Magisk`,
`KernelSU` or `APatch`).

The installer copies the library to both `system/lib*/soundfx` and
`system/vendor/lib*/soundfx`, then rewrites the active `audio_effects.xml` with
three insertions:

```xml
<libraries>  <library name="equiloud" path="libequiloud.so"/>  </libraries>
<effects>    <effect  name="equiloud" library="equiloud"
                       uuid="6c7a1e2f-3b4d-4a9c-9f21-8e5d7c0a1b34"/>  </effects>
<postprocess> <stream type="music"> <apply effect="equiloud"/> </stream> </postprocess>
```

Copies that end up in vendor partitions get their SELinux label set explicitly:
the `system/vendor/lib*/soundfx/libequiloud.so` library is `vendor_file`, and a
config taken from `/vendor` or `/odm` is `vendor_configs_file`; anything under
`/system` stays `system_file`.

The rewritten config is staged under `$MODPATH/system` at the same path it was read
from, so managers that mount the module directory over `/system` and `/vendor`
(Magisk, KernelSU with metamodules, APatch) replace it. `post-fs-data.sh` covers
the rest: for each of the four `soundfx` directories it leaves the directory alone
when `libequiloud.so` is already visible in it (the overlay took), otherwise it
copies the directory into `/data/adb/equiloud/stage` with the module's library and
bind-mounts that over the live directory. The config gets the same treatment when
the live file does not already declare the effect. It does nothing when the live
config already lists `equiloud`. Every bind is logged to
`/data/local/tmp/equiloud.log`.

## Updates

Two paths, both driven by `update.json` in the repo root (served from
`https://raw.githubusercontent.com/306266563/EquiLoud/main/update.json`):

- **Manager update button.** `module.prop` carries `updateJson` pointing at that
  URL; the manager compares its `versionCode` with the installed one and offers
  `zipUrl`. Keep `version` / `versionCode` in `update.json` in sync with
  `module.prop`, and make sure the release asset named by `zipUrl` exists before
  bumping `versionCode`.
- **On-device self-update.** `service.sh` calls `update.sh check` once the boot
  completes; `action.sh` (the module Action button) forces a check immediately and
  prints the boot report. `update.sh` fetches `update.json` (curl, then wget, then
  busybox wget), compares `versionCode` with the installed `module.prop`, and when
  a newer build exists downloads the zip to `/data/adb/equiloud/dl/`, checks the
  `PK` signature and a minimum size, then hands it to the manager's CLI:
  `ksud module install`, `apd module install`, or `magisk --install-module`. The
  module is updated on disk; reboot to apply. Automatic checks run at most once
  per 24 h (`/data/adb/equiloud/update.stamp`); results are appended to the same
  log.

## Verify

```sh
adb shell su -c "cat /data/local/tmp/equiloud.log"
```

The log is written eight seconds after boot and contains the staged library
listings, the matching config lines, the audioserver pid, and the effect entries
reported by AudioFlinger. Confirm that `dumpsys media.audio_flinger` lists
`equiloud` under the music stream's effect chain. If the effect is absent while the
config line is present, the library failed to load: check
`adb logcat -b all | grep -i -E 'equiloud|EffectsFactory'` for a dlopen error or an
`AELI` version mismatch.

A/B listening check: play a track with sustained bass content, then step volume
down from 100% to 30%. Low frequencies should stay present rather than thinning
out; at 100% the sound must be unchanged from stock.

## Tune

`rust/src/engine.rs`

| constant             | default | meaning                                    |
|----------------------|---------|--------------------------------------------|
| `REFERENCE_PHON`     | 90.0    | listening level treated as flat            |
| `MIN_PHON`           | 30.0    | floor for the phon estimate                |
| `MAX_BOOST_DB`       | 15.0    | boost ceiling per band                     |
| `REDESIGN_THRESHOLD_DB` | 0.35 | volume change that triggers a redesign     |

`rust/src/filter.rs`

| constant    | default | meaning                      |
|-------------|---------|------------------------------|
| `CENTERS`   | 16 bands, 20 Hz–16 kHz | peaking filter centres |
| `Q`         | 1.5     | section Q                    |
| `RIDGE`     | 0.08    | least-squares ridge term     |
| `PASSES`    | 3       | design iterations            |

Design rebuilds are cheap and run only when the volume moves past the threshold,
never inside the audio callback's inner loop.

## Build

Host selftest:

```sh
cargo run --release --bin selftest
```

The selftest cross-checks the ISO 226 implementation against A-weighting, verifies
curve monotonicity, reports the fit residual per band, walks the volume steps,
measures the true chain peak with the volume gain applied before the compensation,
checks every common sample rate, and runs five seconds of full-scale input looking
for state divergence. Current figures: worst fit residual 1.18 dB at 20 kHz,
single-section peak boost 11.33 dB, limiter engagement 28.1% of frames at 0 dB
volume and 0% below -6 dB.

Android cross-compilation without an NDK:

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo build --release --lib --target aarch64-linux-android
```

Package:

```sh
python build_module.py
```

`build_module.py` reads the version from `module.prop`, stages the payloads for
each ABI, writes the zip with explicit POSIX modes, and then verifies the archive:
no corrupt entries, every required member present (shell scripts including
`update.sh` and `action.sh`), ELF magic on each library, and mode 755 on every
script. `update.json` stays in the repo and is not packed into the zip.

`test/xml_inject.py` is a reference implementation of the config rewriter that runs
against four fixtures (full AOSP config, no postprocess block, self-closing
postprocess, postprocess without a music stream). It asserts that each variant gets
exactly one library, one effect and one music apply, and that no tag is
unbalanced. Run it after touching the insertion logic in `customize.sh`.

## Layout

```
magisk/           module shell: installer, boot hook, report, uninstall,
                  update.sh / action.sh (cloud update), module.prop
update.json       manager update feed, served from the raw main branch
rust/src/abi.rs   C ABI mirrors of audio_effect.h / system_audio_effect.h
rust/src/iso226.rs  ISO 226:2003 tables and SPL computation
rust/src/filter.rs  biquad cascade, least-squares design, soft limiter
rust/src/engine.rs  effect library implementation and realtime path
rust/src/bin/selftest.rs  host verification suite
test/             config rewriter reference and fixtures
build_module.py   module packager
```

## Notes

The phon estimate is derived from numeric volume attenuation, not from measured
output SPL. Device speaker sensitivity and any downstream processing shift the
absolute level, so the mapping is approximate by construction; the shape of the
correction is what matters, not the absolute anchor.

`process()` performs no allocation, takes no locks, and makes no system calls. It
iterates 16 biquad sections per channel per frame, which is the dominant cost; the
reported CPU load of 90 in the effect descriptor reflects that this is not a cheap
effect.

## Acknowledgements

EquiLoud stands on other people's work.

- **ISO 226:2003** (and the tables printed with it) — the equal-loudness contours
  and coefficients that the whole effect exists to apply.
- **[Contourtonist](https://github.com/stoatworks-labs/contourtonist)** by
  **Stoatworks Labs** (stoatworks-labs), MIT licence, Copyright (c) 2026
  Stoatworks Labs — an equal-loudness compensation EQ for live sound. Borrowed:
  its way of interpolating the contour between the tabulated frequencies, in
  `EqualLoudness.cpp` (`locate()` / `soundPressureLevel()`). Between two anchor
  frequencies it interpolates the sound-pressure level of the two anchors in
  log-frequency, instead of interpolating αf, Tf and Lu separately and feeding
  the mixed coefficients back into the formula. `iso226.rs` now does the same;
  on 20 Hz–16 kHz the two methods differ by at most 0.12 dB (the largest
  differences sit around 5.5 kHz at low phon levels). Its
  `ContourFilterBank.cpp` notes on dense-grid least-squares fitting and on shelf
  sections were also read and tried: a 96-point log grid added to the anchor fit
  gave no net improvement in this module's 16-section all-peaking topology
  (44.1 kHz 0.80 → 0.79 dB, 48 kHz 1.18 → 1.27 dB, 96 kHz 3.44 → 3.71 dB,
  192 kHz 5.40 → 4.02 dB worst residual), so the filter bank keeps the original
  anchor-only fit. Thank you, Stoatworks Labs, for publishing both the code and
  the reasoning behind it.

Licensed under GPL-3.0-or-later.
