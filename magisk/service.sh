#!/system/bin/sh
# EquiLoud - late boot check

LOG=/data/local/tmp/equiloud.log

until [ "$(getprop sys.boot_completed)" = "1" ]; do sleep 3; done
sleep 8

{
  echo "== $(date)"
  echo "-- library"
  ls -l /system/lib64/soundfx/libequiloud.so 2>/dev/null || ls -l /system/lib/soundfx/libequiloud.so 2>/dev/null
  echo "-- config"
  for c in /vendor/etc/audio_effects.xml /odm/etc/audio_effects.xml /system/etc/audio_effects.xml; do
    [ -f "$c" ] && grep -n 'equiloud' "$c"
  done
  echo "-- audioserver"
  pidof audioserver
  echo "-- flinger"
  timeout 6 dumpsys media.audio_flinger 2>/dev/null | grep -i -E 'equiloud|effect' | head -n 20
} > "$LOG" 2>&1
