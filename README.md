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
reference curve. The correction is realised as a 16-section peaking biquad cascade,
a 4-section Harman-flavoured voicing layer (v0.2), and a soft limiter.

### Runtime profiles and strength (v0.3.0)

`mode` selects one of three profiles; `strength` is an integer percentage
0–100 (default 100). Both are read at runtime — see **Control** below.

| mode | phon mapping | boost cap | voicing layer |
|------|--------------|-----------|---------------|
| `speaker` (default) | `clamp(90 + 1.5*volume_db, 30, 90)` | 18 dB | Harman-flavoured, 4 sections |
| `iso` | `clamp(90 + 1.0*volume_db, 30, 90)` | 15 dB | none |
| `headphone` | same as `speaker` | 18 dB | draft low shelf + air shelf, 2 sections |

- **`speaker` 100** is the v0.2.1 sound: +5.0 dB @ 180 Hz (Q 0.8),
  +1.5 dB @ 450 Hz (Q 1.0), +2.0 dB @ 3 kHz (Q 1.0) and a +2.5 dB @ 9 kHz
  high shelf (Q 0.707), weighted by `w = 0.35 + 0.65*min(1, |volume_db|/15)`.
- **`iso`** restores the v0.1.1 pure equal-loudness behaviour: no voicing and a
  15 dB cap. At full volume its compensation is zero.
- **`headphone`** adds a +6 dB low shelf at 100 Hz (Q 0.707) and a +3 dB high
  shelf at 10 kHz (Q 0.707), with the same volume weight as `speaker`. This is
  an initial draft curve, not a measured calibration for a particular headphone;
  use `strength` or stay on `speaker` if it sounds too warm.

`strength 0` makes `process()` return `ENODATA` immediately: true bypass, no
sections and no limiter. For `1..99`, the equal-loudness target and the voicing
layer's weight are both multiplied by `s = strength/100` **before** fitting;
the phon mapping, volume weight, profile constants and boost cap do not scale.
`strength 100` is the unchanged full design.

Measured total response of the real biquad cascade at 48 kHz, `speaker` 100 (dB):

| volume | phon | w    | 50 Hz  | 100 Hz | 180 Hz | 200 Hz | 1 kHz | 3 kHz | 9 kHz |
|--------|------|------|--------|--------|--------|--------|-------|-------|-------|
| 0 dB   | 90   | 0.35 | +0.22  | +0.91  | +1.85  | +1.83  | +0.30 | +0.73 | +0.51 |
| -6 dB  | 81   | 0.61 | +4.32  | +4.38  | +5.20  | +5.07  | +0.63 | +1.29 | +1.10 |
| -12 dB | 72   | 0.87 | +8.44  | +7.83  | +8.53  | +8.29  | +0.97 | +1.86 | +1.69 |
| -15 dB | 67.5 | 1.00 | +10.36 | +9.54  | +10.19 | +9.89  | +1.14 | +2.14 | +1.99 |

The equal-loudness part alone stays within 0.27 dB of 0 dB at 1 kHz; the extra
~1 dB there is the low tail of the 180 Hz warmth section. The 16-section fit
stays within 0.51 dB of its target on every anchor at 48 kHz (worst at 20 kHz,
-15 dB). The limiter starts at |x| = 0.90 and saturates at 0.999. For a
full-scale 50 Hz sine with the volume gain applied first, it engages on 31.7%
of frames at 0 dB and 0% at -6 dB and below; a six-partial music-like signal
peaking at 0.5 stays at 0.00% at every tested volume (all `speaker` 100).

Measured total response of `headphone` 100 at 48 kHz (dB, actual response):

| volume | phon | w    | 50 Hz  | 100 Hz | 180 Hz | 500 Hz | 1 kHz | 3 kHz | 9 kHz | 10 kHz |
|--------|------|------|--------|--------|--------|--------|-------|-------|-------|--------|
| 0 dB   | 90   | 0.35 | +1.97  | +1.05  | +0.19  | +0.00  | +0.00 | +0.00 | +0.38 | +0.53 |
| -6 dB  | 81   | 0.61 | +7.37  | +4.63  | +2.31  | +0.60  | +0.11 | +0.03 | +0.88 | +1.23 |
| -12 dB | 72   | 0.87 | +12.77 | +8.18  | +4.41  | +1.19  | +0.21 | +0.06 | +1.39 | +1.94 |
| -15 dB | 67.5 | 1.00 | +15.32 | +9.95  | +5.46  | +1.48  | +0.27 | +0.07 | +1.64 | +2.30 |

The headphone shelves land at +5.99 dB at DC (weight 1) and +3.00 dB at 100 Hz
for the low shelf, +1.50 dB at 10 kHz and +3.00 dB at Nyquist for the air shelf.

Strength measurements at 48 kHz and -12 dB (target = profile target × s,
including a voicing weight of `w*s`; worst over 31 anchors):

| profile | s=25 | s=50 | s=75 | s=100 |
|---------|------|------|------|-------|
| speaker | 0.11 dB @32 Hz | 0.20 dB @20 kHz | 0.30 dB @20 kHz | 0.41 dB @20 kHz |
| iso | 0.16 dB @32 Hz | 0.19 dB @40 Hz | 0.20 dB @20 kHz | 0.27 dB @20 kHz |
| headphone | 0.11 dB @32 Hz | 0.20 dB @20 kHz | 0.30 dB @20 kHz | 0.41 dB @20 kHz |

For example at -12 dB with `speaker` s=50: 50 Hz actual +4.16 dB vs target
+4.05 dB, 1 kHz +0.48 vs +0.37, 9 kHz +0.84 vs +0.71. Across **every**
integer strength 1–99 × three profiles at 48 kHz the worst fit is 0.404 dB
(`speaker`, s=99). Higher sample rates keep the inherited v0.2.1 fit behaviour:
at s=100 the worst is 0.40 dB (44.1 kHz), 0.51 (48 kHz), 1.59 (96 kHz) and
5.75 dB (192 kHz; 25 kHz anchor), so the 0.50 dB acceptance applies to 48 kHz,
not to high-rate rebuilds. The selftest reports the measured figures.

## Install

Requirements: root via Magisk 20.4+, KernelSU or APatch; Android 14–17;
arm64-v8a / armeabi-v7a / x86_64. The same zip serves all three managers. The
installer is `customize.sh`, which each manager sources through its own
`install_module` path, so nothing under `META-INF/` is needed.

```sh
adb push EquiLoud-v0.3.0.zip /data/local/tmp/

# Magisk
adb shell su -c "magisk --install-module /data/local/tmp/EquiLoud-v0.3.0.zip"
# KernelSU
adb shell su -c "ksud module install /data/local/tmp/EquiLoud-v0.3.0.zip"
# APatch
adb shell su -c "apd module install /data/local/tmp/EquiLoud-v0.3.0.zip"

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

## Control

v0.3.0 ships `/data/adb/modules/equiloud/equiloud-ctl.sh`. Run it as root:

```sh
adb shell su -c "sh /data/adb/modules/equiloud/equiloud-ctl.sh status"
adb shell su -c "sh /data/adb/modules/equiloud/equiloud-ctl.sh mode headphone"
adb shell su -c "sh /data/adb/modules/equiloud/equiloud-ctl.sh strength 50"
adb shell su -c "sh /data/adb/modules/equiloud/equiloud-ctl.sh reset"
```

| command | effect |
|---------|--------|
| `status` | configured mode/strength, channel, invalid marker, properties, config file, and the last profile the running effect logged |
| `mode speaker\|iso\|headphone` | change the profile, keep the current strength |
| `strength 0..100` | change intensity (plain digits only), keep the current profile; `0` = bypass |
| `reset` | write `mode=speaker strength=100` (the defaults) |
| `help` | usage |

Usage errors exit 2 with an `equiloud-ctl:` prefix. A successful write is read
back and prints `OK mode=... strength=... channel=...`; the channel is `properties`
or `file`. The CLI does not talk to AudioFlinger. The running effect polls the
configuration only in non-realtime callbacks — `INIT`, `SET_CONFIG`, `ENABLE`,
`SET_VOLUME` and `SET_DEVICE` — and a changed profile is logged as `config`
immediately. In practice, wait for the next volume change or effect command;
`status` shows both what is configured and what the engine last reported. A
reboot is not required to persist or read the setting, but no on-device test can
guarantee how soon a particular OEM framework sends one of those commands.

**Configuration channel and precedence.** The engine first reads the properties
`persist.equiloud.mode` and `persist.equiloud.strength`. If either is non-empty,
the property pair is the whole configuration and the file is ignored. Only when
both are empty does it read `/data/misc/audioserver/equiloud.conf`, then
`/data/misc/audio/equiloud.conf`. The file uses plain `mode=...` and
`strength=...` lines; comments (`#`) and blank lines are allowed, and duplicates
are rejected. If neither channel yields a config, the default is `speaker` 100.
An unknown mode, a non-integer or out-of-range strength, or a syntax error
invalidates the whole config: the engine falls back to `speaker` 100 and logs
`invalid=1 invalid config`, never a half-applied pair. The same applies to an
invalid non-empty property pair even if a valid file also exists. `status` flags
this case too.

The CLI writes properties through `setprop`, then the manager's `resetprop`
locations if needed, verifying both values with `getprop`. If no property route
works it clears any partial pair and writes the file instead: it chooses an
existing `/data/misc/audioserver` or `/data/misc/audio`, uses owner `0:0`, mode
`0644`, attempts `chcon u:object_r:audioserver_data_file:s0` (with `restorecon`
fallback), atomically renames a temporary file in the same directory, and reads
it back. **These Android routes are not all verified on real hardware.** Host
tests cover syntax, argument rejection and the Rust parser/precedence only. The
`resetprop` flags available on a given manager, persistence across reboot, and
whether an OEM's SELinux policy lets `audioserver` read the file are device
dependent. Check `status`: if the `engine` row stays different from
`configured`, or is `-- no engine data yet`, that channel has not been observed
to work on the device. The engine keeps playing with the safe default rather
than crashing.

The **engine row** in `status` and the `profile` row in the module Action card
come from the newest `/data/local/tmp/equiloud_fx.log` line that carries
`mode=` (logcat tag `EquiLoud` is the fallback). They describe the last profile
the effect actually applied, not merely what was requested.

**Rollback.** Run `reset`: it writes `speaker` + `strength 100`, which is the
v0.2.1 behaviour. `mode speaker` alone also restores the old DSP while keeping
your chosen strength. An invalid config already falls back on its own. To roll
back the software version, install the official v0.2.1 zip from Releases and
reboot; v0.2.1 ignores both new properties and the config file, so leaving them
in place is harmless. No uninstall or data wipe is needed.

## Updates

Two paths, both driven by `update.json` in the repo root (served from
`https://raw.githubusercontent.com/306266563/EquiLoud/main/update.json`):

- **Manager update button.** `module.prop` carries `updateJson` pointing at that
  URL; the manager compares its `versionCode` with the installed one and offers
  `zipUrl`. Keep `version` / `versionCode` in `update.json` in sync with
  `module.prop`, and make sure the release asset named by `zipUrl` exists before
  bumping `versionCode`.
- **On-device self-update.** `service.sh` calls `update.sh check` once the boot
  completes; `action.sh` (the module Action button) prints a status card (live
  library, live config, audioserver, effect state, the last applied profile and
  the last volume line the engine reported, read from `/data/local/tmp/equiloud_fx.log` or logcat tag
  `EquiLoud`) and forces a check immediately.
  The raw boot report stays in `/data/local/tmp/equiloud.log`.
  `update.sh` fetches `update.json` (curl, then wget, then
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

The engine logs one line per 0.5 dB volume change (and on init) to
`/data/local/tmp/equiloud_fx.log` and to logcat tag `EquiLoud`, in the form
`vol=-12.0 dB phon=72.0 weight=0.87 boost=<largest section gain> dB mode=speaker strength=100 source=default volume`.
A profile change is logged as `config` immediately, without waiting for the
volume threshold. `source` is `properties`, `file` or `default`; a rejected
config appends `invalid=1 invalid config`. Example check:

```sh
adb shell su -c "tail -n 5 /data/local/tmp/equiloud_fx.log"
adb shell su -c "sh /data/adb/modules/equiloud/equiloud-ctl.sh status"
```

Move the volume slider, then open the Action card: the `volume` row changing
means the framework really delivers `EFFECT_CMD_SET_VOLUME`; a row stuck at
`--  no data yet` means it does not (the effect then stays at full-volume
parameters). The Action card's `profile` row shows the mode/strength actually
logged by the engine, with `(invalid config, fallback speaker/100)` when it
rejected the requested configuration.

A/B listening check: play a track with sustained bass content, then step volume
down from 100% to 30%. Low frequencies should stay present and get noticeably
fuller; at 100% only a light voicing remains.

## Tune

Runtime tuning uses `equiloud-ctl.sh` (see **Control**); no rebuild is needed to
change profile or strength. Source-level constants live in `rust/src/filter.rs`:

| constant | default | meaning |
|----------|---------|---------|
| `REFERENCE_PHON` | 90.0 | listening level treated as flat |
| `MIN_PHON` | 30.0 | floor for the phon estimate |
| `PHON_SLOPE` | 1.5 | speaker/headphone phon drop per dB; `Mode::Iso` overrides to 1.0 |
| `MAX_BOOST_DB` | 18.0 | speaker/headphone per-band boost ceiling |
| `ISO_MAX_BOOST_DB` | 15.0 | iso ceiling |
| `DEFAULT_STRENGTH` | 100 | default intensity percentage |
| `SIGNATURE` | 4 bands | speaker: +5 dB @180 Hz Q0.8, +1.5 @450 Hz Q1.0, +2.0 @3 kHz Q1.0, +2.5 @9 kHz high shelf Q0.707 |
| `HEADPHONE_SIGNATURE` | 2 bands | headphone draft: +6 dB low shelf @100 Hz Q0.707, +3 dB high shelf @10 kHz Q0.707 |
| `CENTERS` | 16 bands, 20 Hz–16 kHz | equal-loudness peaking centres |
| `Q` | 1.5 | equal-loudness section Q |
| `RIDGE` | 0.08 | least-squares ridge term |
| `PASSES` | 3 | design iterations |

In `rust/src/engine.rs`, `REDESIGN_THRESHOLD_DB` is 0.35 dB and `DIAG_PATH` is
`/data/local/tmp/equiloud_fx.log`. Design rebuilds run only in non-realtime
commands or when the volume moves past the threshold, never in the per-sample
loop. A peaking section whose gain is below 1e-4 dB, or whose centre is at or
above 0.45×sample_rate, is bypassed; that guard prevents unstable RBJ poles
when common low sample rates cannot represent a high-frequency bell.

## Build

Host verification (release build):

```sh
cargo run --release --bin selftest
cargo test --release --lib
```

The selftest keeps the ISO 226 / A-weighting cross-check, monotonicity, the
speaker 100 acceptance table and PCM path checks. v0.3.0 adds: profile response
and shelf checks; a strength table at 0/25/50/75/100 for all profiles; the
headphone 100 total-response table; exhaustive numerical stability over three
profiles × every integer strength 0–100 × eleven sample rates (8, 11.025, 12,
16, 22.05, 24, 32, 44.1, 48, 96, 192 kHz); and fit acceptance for every strength
1–99 at 48 kHz. The final run reports **75 checks passed, 0 failed**; the five
Rust library tests (config defaults, invalid atoms, property precedence, file
syntax, file source) pass. Representative figures: speaker 100 worst anchor
residual 0.51 dB at 20 kHz (-15 dB), peak single-section boost 9.81 dB, 1 kHz
equal-loudness error 0.27 dB; all-strength worst 48 kHz fit 0.404 dB; 3333/3333
stability configurations finite and bounded, maximum output peak 0.993957
(ceiling 0.999), maximum state magnitude 1.096; f32/i16/i32 paths agree to
0.0000305 (one i16 LSB step at this scale) for f32 vs i16 and ≤3e-10 for i32.

Android cross-compilation needs the three Rust targets and an NDK clang linker
for API 24 or later:

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo build --release --lib --target aarch64-linux-android
cargo build --release --lib --target armv7-linux-androideabi
cargo build --release --lib --target x86_64-linux-android
```

Package:

```sh
python build_module.py
```

`build_module.py` reads the version from `module.prop`, stages the payloads for
each ABI, writes the zip with explicit POSIX modes, and then verifies the archive:
no corrupt entries, every required member present (shell scripts including
`update.sh`, `action.sh` and `equiloud-ctl.sh`), ELF magic on each library, and
mode 755 on every script. `update.json` stays in the repo and is not packed into the zip.

Shell checks (run under bash with busybox `sh` available as `$SH` or on PATH):

```sh
bash test/installer_upgrade_test.sh
bash test/cli_validate_test.sh
```

`test/xml_inject.py` is a reference implementation of the config rewriter that runs
against four fixtures (full AOSP config, no postprocess block, self-closing
postprocess, postprocess without a music stream). It asserts that each variant gets
exactly one library, one effect and one music apply, and that no tag is
unbalanced. Run it after touching the insertion logic in `customize.sh`.

## Layout

```
magisk/           module shell: installer, boot hook, report, uninstall,
                  update.sh / action.sh (cloud update), equiloud-ctl.sh, module.prop
update.json       manager update feed, served from the raw main branch
rust/src/abi.rs   C ABI mirrors of audio_effect.h / system_audio_effect.h
rust/src/iso226.rs  ISO 226:2003 tables and SPL computation
rust/src/filter.rs  biquad cascade, least-squares design, soft limiter
rust/src/engine.rs  effect library implementation and realtime path
rust/src/config.rs  property/file configuration parser and precedence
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
iterates 16 equal-loudness sections plus the profile's voicing sections per
channel per frame, which is the dominant cost; the reported CPU load of 90 in
the effect descriptor reflects that this is not a cheap effect. All three
profiles share the same 16+4 processing topology; unused voicing slots are
bypass coefficients. The reported numerical acceptance is host-side only: no
acoustic measurement or Android device run is claimed for v0.3.0.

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
