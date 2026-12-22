#!/system/bin/sh
#
# EquiLoud - ISO 226 equal-loudness compensation
# Module installer for Magisk, KernelSU and APatch
#
# Overlay layout: every target is staged under $MODPATH/system, because all
# three managers map $MODPATH/system/vendor onto /vendor (and /odm likewise).
# Staging a second copy at $MODPATH/vendor would make the overlay report a
# duplicate mount point, and KernelSU/APatch move system/<part> out to
# $MODPATH/<part> with a symlink back, so the staged paths must stay inside
# $MODPATH/system for that rewrite to find them.

NAME=equiloud
UUID=6c7a1e2f-3b4d-4a9c-9f21-8e5d7c0a1b34
VER=$(grep_prop version "$MODPATH/module.prop")

MANAGER=Magisk
[ -n "$KSU" ] && MANAGER=KernelSU
[ -n "$APATCH" ] && MANAGER=APatch

ui_print " "
ui_print "  EquiLoud $VER"
ui_print "  Android $(getprop ro.build.version.release) / API $(getprop ro.build.version.sdk)"
ui_print "  manager: $MANAGER"
ui_print " "

case "$ARCH" in
  arm64) ABI=arm64-v8a;   LIBDIR=lib64; PAY="$MODPATH/payload/arm64" ;;
  arm)   ABI=armeabi-v7a; LIBDIR=lib;   PAY="$MODPATH/payload/arm" ;;
  x64)   ABI=x86_64;      LIBDIR=lib64; PAY="$MODPATH/payload/x86_64" ;;
  *)     abort "! unsupported architecture: $ARCH" ;;
esac
ui_print "- abi: $ABI"

[ -f "$PAY/libequiloud.so" ] || abort "! payload missing: $ABI"

for d in "$MODPATH/system/$LIBDIR/soundfx" "$MODPATH/system/vendor/$LIBDIR/soundfx"; do
  mkdir -p "$d" || abort "! cannot create $d"
  cp -f "$PAY/libequiloud.so" "$d/libequiloud.so" || abort "! copy failed to $d"
done
ui_print "- library staged: system/$LIBDIR/soundfx, system/vendor/$LIBDIR/soundfx"

# Installer tests point EQUILOUD_XML_CANDIDATES at a fixture; on device it stays unset.
XML_CANDIDATES="${EQUILOUD_XML_CANDIDATES:-/vendor/etc/audio_effects.xml /odm/etc/audio_effects.xml /system/etc/audio_effects.xml}"
XML_SRC=""
for c in $XML_CANDIDATES; do
  if [ -f "$c" ]; then
    XML_SRC="$c"
    break
  fi
done
[ -n "$XML_SRC" ] || abort "! audio_effects.xml not found"

XML_TARGET="$MODPATH/system$XML_SRC"
ui_print "- config: $XML_SRC"

mkdir -p "${XML_TARGET%/*}" || abort "! cannot create config dir"

LIB_LINE="        <library name=\"$NAME\" path=\"lib$NAME.so\"/>"
EFF_LINE="        <effect name=\"$NAME\" library=\"$NAME\" uuid=\"$UUID\"/>"
APPLY_LINE="            <apply effect=\"$NAME\"/>"
LIB_BLOCK="    <libraries>
$LIB_LINE
    </libraries>"
EFF_BLOCK="    <effects>
$EFF_LINE
    </effects>"
PP_BLOCK="    <postprocess>
        <stream type=\"music\">
$APPLY_LINE
        </stream>
    </postprocess>"

# An older EquiLoud that is still installed keeps its overlay mounted while
# the new package is being installed, so $XML_SRC is that old module's output:
# the original file plus the three lines injected above. Strip lines that
# match our own injection exactly, so an in-place upgrade starts from the same
# base as a fresh install. Any other use of the name is still a conflict.
XML_BASE="$MODPATH/.audio_effects.base"
: > "$XML_BASE" || abort "! cannot write $XML_BASE"
INJ_LIB_C=$(printf '%s' "$LIB_LINE" | tr -d '[:space:]')
INJ_EFF_C=$(printf '%s' "$EFF_LINE" | tr -d '[:space:]')
INJ_APPLY_C=$(printf '%s' "$APPLY_LINE" | tr -d '[:space:]')
while IFS= read -r line || [ -n "$line" ]; do
  case "$line" in
    *"name=\"$NAME\""*|*"effect=\"$NAME\""*)
      # Compare with all whitespace removed, so indentation, CRLF and a
      # space before "/>" in an older copy do not hide an injected line.
      squeezed=$(printf '%s' "$line" | tr -d '[:space:]')
      if [ "$squeezed" = "$INJ_LIB_C" ] || \
         [ "$squeezed" = "$INJ_EFF_C" ] || \
         [ "$squeezed" = "$INJ_APPLY_C" ]; then
        continue
      fi
      ;;
  esac
  printf '%s\n' "$line" >> "$XML_BASE"
done < "$XML_SRC"

if grep -q "\"$NAME\"" "$XML_BASE"; then
  rm -f "$XML_BASE"
  abort "! $XML_SRC already declares $NAME"
fi

lib_added=0
eff_added=0
pp_added=0
in_pp=0
music_done=0

: > "$XML_TARGET" || abort "! cannot write $XML_TARGET"

while IFS= read -r line || [ -n "$line" ]; do
  case "$line" in
    *"<libraries"*)
      printf '%s\n' "$line" >> "$XML_TARGET"
      if [ "$lib_added" -eq 0 ]; then
        printf '%s\n' "$LIB_LINE" >> "$XML_TARGET"
        lib_added=1
      fi
      continue
      ;;
    *"<effects>"*)
      printf '%s\n' "$line" >> "$XML_TARGET"
      if [ "$eff_added" -eq 0 ]; then
        printf '%s\n' "$EFF_LINE" >> "$XML_TARGET"
        eff_added=1
      fi
      continue
      ;;
    *"<postprocess/>"*)
      printf '%s\n' "$PP_BLOCK" >> "$XML_TARGET"
      pp_added=1
      continue
      ;;
    *"<postprocess>"*)
      printf '%s\n' "$line" >> "$XML_TARGET"
      in_pp=1
      continue
      ;;
  esac

  if [ "$in_pp" -eq 1 ] && [ "$music_done" -eq 0 ]; then
    case "$line" in
      *"type=\"music\""*">"*)
        printf '%s\n' "$line" >> "$XML_TARGET"
        printf '%s\n' "$APPLY_LINE" >> "$XML_TARGET"
        music_done=1
        pp_added=1
        continue
        ;;
    esac
  fi

  case "$line" in
    *"</postprocess>"*)
      if [ "$in_pp" -eq 1 ] && [ "$music_done" -eq 0 ] && [ "$pp_added" -eq 0 ]; then
        {
          printf '%s\n' "        <stream type=\"music\">"
          printf '%s\n' "$APPLY_LINE"
          printf '%s\n' "        </stream>"
        } >> "$XML_TARGET"
        pp_added=1
      fi
      in_pp=0
      ;;
    *"</audio_effects_conf>"*)
      if [ "$lib_added" -eq 0 ]; then
        printf '%s\n' "$LIB_BLOCK" >> "$XML_TARGET"
        lib_added=1
      fi
      if [ "$eff_added" -eq 0 ]; then
        printf '%s\n' "$EFF_BLOCK" >> "$XML_TARGET"
        eff_added=1
      fi
      if [ "$pp_added" -eq 0 ]; then
        printf '%s\n' "$PP_BLOCK" >> "$XML_TARGET"
        pp_added=1
      fi
      ;;
  esac

  printf '%s\n' "$line" >> "$XML_TARGET"
done < "$XML_BASE"

[ "$lib_added" -eq 1 ] || abort "! no <libraries> anchor and no root close tag"
[ "$eff_added" -eq 1 ] || abort "! no <effects> anchor and no root close tag"
[ "$pp_added" -eq 1 ]  || abort "! no <postprocess> anchor and no root close tag"

n_lib=$(grep -c '<library ' "$XML_TARGET")
n_eff=$(grep -c '<effect ' "$XML_TARGET")
n_apply=$(grep -c "apply effect=\"$NAME\"" "$XML_TARGET")
o_lib=$(grep -c '<library ' "$XML_BASE")
o_eff=$(grep -c '<effect ' "$XML_BASE")

[ "$n_lib" -eq $((o_lib + 1)) ] || abort "! library count $n_lib, expected $((o_lib + 1))"
[ "$n_eff" -eq $((o_eff + 1)) ] || abort "! effect count $n_eff, expected $((o_eff + 1))"
[ "$n_apply" -ge 1 ] || abort "! apply entry missing"

[ "$(grep -c '</libraries>' "$XML_TARGET")" -eq "$(grep -c '</libraries>' "$XML_BASE")" ] || abort "! </libraries> imbalance"
[ "$(grep -c '</effects>' "$XML_TARGET")" -eq "$(grep -c '</effects>' "$XML_BASE")" ] || abort "! </effects> imbalance"
# A self-closing <postprocess/> in the base becomes one open/close pair, so
# compare the number of postprocess elements (open, close or self-closing).
[ "$(grep -c '<postprocess' "$XML_TARGET")" -eq "$(grep -c '<postprocess' "$XML_BASE")" ] || abort "! <postprocess> imbalance"
[ "$(grep -c '</audio_effects_conf>' "$XML_TARGET")" -eq 1 ] || abort "! root close tag count"

rm -f "$XML_BASE"

ui_print "- injected: 1 library, 1 effect, $n_apply postprocess apply"

rm -rf "$MODPATH/payload"
for f in post-fs-data.sh service.sh update.sh action.sh uninstall.sh customize.sh; do
  [ -f "$MODPATH/$f" ] && set_perm "$MODPATH/$f" 0 0 0755
done
set_perm "$MODPATH/module.prop" 0 0 0644
set_perm_recursive "$MODPATH/system" 0 0 0755 0644

# $MODPATH/system is mapped onto /system, where system_file is the right
# label. /vendor and /odm are not /system: files there keep their own labels.
# A vendor soundfx library is vendor_file; an audio_effects.xml under
# /vendor/etc or /odm/etc is vendor_configs_file.
set_perm "$MODPATH/system/vendor/$LIBDIR/soundfx/libequiloud.so" 0 0 0644 u:object_r:vendor_file:s0
case "$XML_SRC" in
  /vendor/*|/odm/*) set_perm "$XML_TARGET" 0 0 0644 u:object_r:vendor_configs_file:s0 ;;
esac

ui_print " "
ui_print "- installed, reboot to apply"
ui_print "- after boot: cat /data/local/tmp/equiloud.log"
ui_print "- check for updates: manager update button or module Action"
ui_print " "
