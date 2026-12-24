#!/system/bin/sh
# EquiLoud - module Action button (Magisk / KernelSU / APatch)
#
# Prints a compact status card (live library, live config, audioserver,
# whether audio_flinger lists the effect, last volume seen by the engine)
# and then runs the cloud update check without the once-a-day rate limit.
# The raw boot report stays in /data/local/tmp/equiloud.log; it is not
# dumped here.

MODDIR=${0%/*}
BAR="=============================================="
RULE="----------------------------------------------"

prop() {
  sed -n "s/^$1=//p" "$MODDIR/module.prop" 2>/dev/null | head -n 1
}

row() {
  printf '  %-12s %-3s %s\n' "$1" "$2" "$3"
}

ver=$(prop version)

if [ -n "$KSU" ] || [ -d /data/adb/ksu ]; then
  manager=KernelSU
elif [ -n "$APATCH" ] || [ -d /data/adb/ap ]; then
  manager=APatch
else
  manager=Magisk
fi

echo "$BAR"
printf '  EquiLoud %s  -  %s\n' "$ver" "$manager"
echo "$BAR"
echo

lib=""
for p in /system/lib64/soundfx/libequiloud.so \
         /system/lib/soundfx/libequiloud.so \
         /vendor/lib64/soundfx/libequiloud.so \
         /vendor/lib/soundfx/libequiloud.so; do
  if [ -f "$p" ]; then
    lib=$p
    break
  fi
done

cfg=""
for c in /vendor/etc/audio_effects.xml /odm/etc/audio_effects.xml /system/etc/audio_effects.xml; do
  if [ -f "$c" ] && grep -q 'name="equiloud"' "$c" 2>/dev/null; then
    cfg=$c
    break
  fi
done

pid=$(pidof audioserver 2>/dev/null)
pid=${pid%% *}

fx=0
if [ -n "$pid" ]; then
  timeout 6 dumpsys media.audio_flinger 2>/dev/null | grep -qi 'equiloud' && fx=1
fi

# Last SET_VOLUME the effect received. engine.rs appends to
# /data/local/tmp/equiloud_fx.log (may be denied by SELinux for audioserver)
# and writes logcat tag EquiLoud; try the file first, then logcat.
live=""
if [ -f /data/local/tmp/equiloud_fx.log ]; then
  live=$(tail -n 1 /data/local/tmp/equiloud_fx.log 2>/dev/null)
fi
if [ -z "$live" ]; then
  live=$(logcat -d -s EquiLoud:I 2>/dev/null | grep 'vol=' | tail -n 1 | sed 's/^.*EquiLoud[^:]*: *//')
fi

if [ -n "$lib" ]; then row library OK "$lib"; else row library -- missing; fi
if [ -n "$cfg" ]; then row config OK "$cfg"; else row config -- "not declared"; fi
if [ -n "$pid" ]; then row audioserver OK "pid $pid"; else row audioserver -- "not running"; fi
if [ "$fx" -eq 1 ]; then row effect OK active; else row effect -- "not loaded"; fi
if [ -n "$live" ]; then row volume OK "$live"; else row volume -- "no data yet"; fi

# Profile actually reported by the engine in its last log line. A missing
# mode= field means an old line or no engine report at all.
live_mode=$(printf '%s\n' "$live" | sed -n 's/.* mode=\([^ ]*\).*/\1/p')
live_strength=$(printf '%s\n' "$live" | sed -n 's/.* strength=\([^ ]*\).*/\1/p')
live_source=$(printf '%s\n' "$live" | sed -n 's/.* source=\([^ ]*\).*/\1/p')
live_note=""
case "$live" in
  *invalid=1*) live_note=" (invalid config, fallback speaker/100)";;
esac
if [ -n "$live_mode" ] && [ -n "$live_strength" ]; then
  row profile OK "mode=$live_mode strength=$live_strength source=${live_source:-?}$live_note"
else
  row profile -- "no engine data yet"
fi

echo
echo "$RULE"

out=$(sh "$MODDIR/update.sh" check force 2>&1)
if [ -z "$out" ]; then
  printf '  %-12s     %s\n' update "no answer from update.sh"
else
  first=1
  printf '%s\n' "$out" | while IFS= read -r ln; do
    [ -n "$ln" ] || continue
    ln=${ln#update: }
    if [ "$first" -eq 1 ]; then
      printf '  %-12s     %s\n' update "$ln"
      first=0
    else
      printf '  %-12s     %s\n' '' "$ln"
    fi
  done
fi

echo "$BAR"
