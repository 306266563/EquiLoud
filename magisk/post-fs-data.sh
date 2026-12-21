#!/system/bin/sh
# EquiLoud - early boot fallback
#
# The module overlay normally replaces the config before this runs. If the
# overlay did not take effect the staged copy is bind mounted in its place.

MODDIR=${0%/*}
LOG=/data/local/tmp/equiloud.log

for c in /vendor/etc/audio_effects.xml /odm/etc/audio_effects.xml /system/etc/audio_effects.xml; do
  [ -f "$c" ] || continue
  grep -q 'name="equiloud"' "$c" && exit 0

  alt="$MODDIR/system$c"
  if [ -f "$alt" ]; then
    mount --bind "$alt" "$c" && echo "bind $alt -> $c" >> "$LOG"
  else
    echo "staged config missing: $alt" >> "$LOG"
  fi
  exit 0
done