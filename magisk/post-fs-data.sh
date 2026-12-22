#!/system/bin/sh
# EquiLoud - early boot fallback
#
# Magisk's magic mount, APatch's overlayfs and KernelSU with a metamodule
# (meta-overlayfs) put the staged files in place on their own. This script
# only fills the gaps, before zygote starts:
#
#   library  the staged libequiloud.so is not visible under /system or
#            /vendor yet (KernelSU without a metamodule does not mount
#            system/). The live soundfx directory is copied to /data, the
#            library is added and the merged copy is bind mounted over it.
#   config   the live audio_effects.xml lacks equiloud or the manager has not
#            mounted the module yet. The staged copy is bind mounted over it.

MODDIR=${0%/*}
LOG=/data/local/tmp/equiloud.log
STAGE=/data/adb/equiloud/stage

bind_lib_dir() {
  src=$1
  dst=$2
  [ -f "$src" ] || return 0
  [ -d "$dst" ] || return 0
  [ -f "$dst/libequiloud.so" ] && return 0

  m="$STAGE$dst"
  rm -rf "$m" 2>/dev/null
  mkdir -p "$m" || return 0
  cp -a "$dst/." "$m/" 2>/dev/null || cp -R "$dst/." "$m/" 2>/dev/null || return 0
  cp -f "$src" "$m/libequiloud.so" || return 0

  case "$dst" in
    /vendor/*) chcon -R u:object_r:vendor_file:s0 "$m" 2>/dev/null ;;
    *)         chcon -R u:object_r:system_file:s0 "$m" 2>/dev/null ;;
  esac

  mount --bind "$m" "$dst" 2>/dev/null && echo "bind $m -> $dst" >> "$LOG"
}

bind_lib_dir "$MODDIR/system/lib64/soundfx/libequiloud.so" /system/lib64/soundfx
bind_lib_dir "$MODDIR/system/lib/soundfx/libequiloud.so" /system/lib/soundfx
bind_lib_dir "$MODDIR/system/vendor/lib64/soundfx/libequiloud.so" /vendor/lib64/soundfx
bind_lib_dir "$MODDIR/system/vendor/lib/soundfx/libequiloud.so" /vendor/lib/soundfx

for c in /vendor/etc/audio_effects.xml /odm/etc/audio_effects.xml /system/etc/audio_effects.xml; do
  [ -f "$c" ] || continue
  grep -q 'name="equiloud"' "$c" && break

  alt="$MODDIR/system$c"
  if [ -f "$alt" ]; then
    mount --bind "$alt" "$c" 2>/dev/null && echo "bind $alt -> $c" >> "$LOG"
  else
    echo "staged config missing: $alt" >> "$LOG"
  fi
  break
done
