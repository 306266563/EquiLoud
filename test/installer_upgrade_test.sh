#!/usr/bin/env bash
# Regression tests for the EquiLoud installer's audio_effects.xml injection.
#
# Covers: clean installs across several OEM postprocess layouts; in-place
# upgrades over an installed EquiLoud whose overlay is still mounted while
# customize.sh runs (the APatch "already declares equiloud" failure); old
# injected lines with different whitespace / CRLF; and the abort on a foreign
# equiloud declaration. Runs the real shell script with manager helpers stubbed.
#
# Usage: bash test/installer_upgrade_test.sh
set -u

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SH="${SH:-sh}"
PY="${PY:-python}"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/equiloud-installer.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
FIX="$WORK/fixtures"
mkdir -p "$FIX"

# Fixtures come from the Python reference injector: pristine OEM XML plus the
# "old module overlay" = that same file already injected once (the format
# v0.1.0 / v0.1.1 installed on device, unchanged in v0.2.x).
"$PY" - "$FIX" "$ROOT/test/xml_inject.py" <<'PY'
import os
import sys

out, ref_path = sys.argv[1], sys.argv[2]
sys.path.insert(0, os.path.dirname(os.path.abspath(ref_path)))
import xml_inject as ref


def write(name, text):
    with open(os.path.join(out, name), "w", encoding="utf-8", newline="\n") as fh:
        fh.write(text)


variants = {"full": ref.AOSP_FULL, "empty_pp": ref.EMPTY_POSTPROCESS,
            "pp_no_music": ref.PP_WITHOUT_MUSIC}
for key, src in variants.items():
    write("fresh_%s.xml" % key, src)
    write("overlay_%s.xml" % key, "\n".join(ref.inject(src.splitlines())) + "\n")

overlay = open(os.path.join(out, "overlay_full.xml"), encoding="utf-8").read()
# A hypothetical older copy with other indentation, CRLF and a space before "/>".
spaced = overlay.replace(
    ref.LIB_LINE, "\t " + ref.LIB_LINE.strip().replace("/>", " />")
).replace(
    ref.EFF_LINE, "\t" + ref.EFF_LINE.strip().replace("/>", " />")
).replace(
    ref.APPLY_LINE, "  " + ref.APPLY_LINE.strip().replace("/>", " />")
).replace("\n", "\r\n")
assert spaced.replace("\r", "") != overlay.replace("\n", "") or " />" in spaced
with open(os.path.join(out, "overlay_whitespace.xml"), "wb") as fh:
    fh.write(spaced.encode("utf-8"))

foreign = ref.AOSP_FULL.replace(
    '        <library name="bundle"',
    '        <library name="equiloud" path="libnotours.so"/>\n        <library name="bundle"', 1)
assert "libnotours.so" in foreign
write("foreign_library.xml", foreign)

foreign_apply = overlay.replace(
    '            <apply effect="equiloud"/>',
    '            <apply effect="equiloud" chain="extra"/>', 1)
assert 'chain="extra"' in foreign_apply
write("foreign_apply.xml", foreign_apply)
PY

HARNESS="$WORK/harness.sh"
cat > "$HARNESS" <<'EOF'
ui_print() { printf '%s\n' "$*"; }
abort() { printf 'ABORT: %s\n' "$*" >&2; exit 1; }
getprop() {
  case "$1" in
    ro.build.version.release) printf '14\n' ;;
    ro.build.version.sdk) printf '34\n' ;;
    *) printf '\n' ;;
  esac
}
grep_prop() { sed -n "s/^$1=//p" "$2" | head -n 1 | tr -d '\r'; }
set_perm() { :; }
set_perm_recursive() { :; }
. "$CUSTOMIZE"
EOF

PASS=0
FAIL=0
ok()  { PASS=$((PASS + 1)); printf '  ok    %s\n' "$1"; }
bad() { FAIL=$((FAIL + 1)); printf '  FAIL  %s\n' "$1"; }

setup_case() { # $1 case name, $2 fixture file
  CASE="$WORK/$1"
  MOD="$CASE/modpath"
  XML="$CASE/vendor/etc/audio_effects.xml"
  mkdir -p "$MOD/payload/arm64" "$CASE/vendor/etc"
  cp "$ROOT/magisk/module.prop" "$MOD/module.prop"
  printf 'stub payload\n' > "$MOD/payload/arm64/libequiloud.so"
  cp "$FIX/$2" "$XML"
  TARGET="$MOD/system$XML"
}

run_install() {
  OUT="$(MODPATH="$MOD" ARCH=arm64 APATCH=1 KSU= EQUILOUD_XML_CANDIDATES="$XML" \
    CUSTOMIZE="$ROOT/magisk/customize.sh" "$SH" "$HARNESS" 2>&1)"
  RC=$?
}

validate_injected() {
  "$PY" - "$1" <<'PY'
import sys
import xml.etree.ElementTree as ET

root = ET.parse(sys.argv[1]).getroot()


def tag(e):
    return e.tag.split("}")[-1]


def named(kind, attr, value):
    return [e for e in root.iter() if tag(e) == kind and e.get(attr) == value]


libs = named("library", "name", "equiloud")
effs = named("effect", "name", "equiloud")
applies = named("apply", "effect", "equiloud")
assert len(libs) == 1, "library nodes: %d" % len(libs)
assert libs[0].get("path") == "libequiloud.so"
assert len(effs) == 1, "effect nodes: %d" % len(effs)
assert effs[0].get("library") == "equiloud"
assert effs[0].get("uuid") == "6c7a1e2f-3b4d-4a9c-9f21-8e5d7c0a1b34"
assert len(applies) == 1, "apply nodes: %d" % len(applies)
music = [s for pp in root.iter() if tag(pp) == "postprocess" for s in pp
         if tag(s) == "stream" and s.get("type") == "music"]
assert len(music) == 1, "music postprocess streams: %d" % len(music)
if not [a for a in music[0] if tag(a) == "apply" and a.get("effect") == "equiloud"]:
    raise AssertionError("equiloud not applied to the music postprocess stream")
PY
}

echo "installer XML injection tests"

for key in full empty_pp pp_no_music; do
  setup_case "fresh_$key" "fresh_$key.xml"
  run_install
  if [ "$RC" -eq 0 ] && validate_injected "$TARGET" >/dev/null 2>&1 && \
     cmp -s "$TARGET" "$FIX/overlay_$key.xml" && [ ! -e "$MOD/.audio_effects.base" ]; then
    ok "fresh install ($key) matches a single injection"
  else
    bad "fresh install ($key) rc=$RC"
    printf '%s\n' "$OUT" | tail -n 12
  fi
done

for key in full empty_pp pp_no_music; do
  setup_case "upgrade_$key" "overlay_$key.xml"
  run_install
  if [ "$RC" -eq 0 ] && validate_injected "$TARGET" >/dev/null 2>&1 && \
     cmp -s "$TARGET" "$FIX/overlay_$key.xml" && [ ! -e "$MOD/.audio_effects.base" ]; then
    ok "upgrade over mounted old overlay ($key) == fresh install"
  else
    bad "upgrade over mounted old overlay ($key) rc=$RC"
    printf '%s\n' "$OUT" | tail -n 12
  fi
done

setup_case "upgrade_whitespace" "overlay_whitespace.xml"
run_install
# OEM lines keep their CRLF when copied through; injected lines are LF. Strip
# CR for the comparison against the canonical LF-only expected file.
if [ "$RC" -eq 0 ] && validate_injected "$TARGET" >/dev/null 2>&1 && \
   tr -d '\r' < "$TARGET" | cmp -s - "$FIX/overlay_full.xml"; then
  ok "upgrade strips own lines with other indentation / CRLF / ' />'"
else
  bad "upgrade whitespace variant rc=$RC"
  printf '%s\n' "$OUT" | tail -n 12
fi

for f in foreign_library foreign_apply; do
  setup_case "reject_$f" "$f.xml"
  run_install
  if [ "$RC" -ne 0 ] && printf '%s' "$OUT" | grep -q 'already declares equiloud' && \
     [ ! -e "$TARGET" ] && [ ! -e "$MOD/.audio_effects.base" ]; then
    ok "foreign declaration rejected ($f)"
  else
    bad "foreign declaration ($f) rc=$RC"
    printf '%s\n' "$OUT" | tail -n 12
  fi
done

printf '\n%d passed, %d failed\n' "$PASS" "$FAIL"
[ "$FAIL" -eq 0 ]
