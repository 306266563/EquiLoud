#!/system/bin/sh
# EquiLoud - module Action button (Magisk / KernelSU / APatch)
#
# Shows the last boot report and runs the cloud update check right away,
# bypassing the once-a-day rate limit.

MODDIR=${0%/*}
LOG=/data/local/tmp/equiloud.log

echo "== EquiLoud status =="
if [ -f "$LOG" ]; then
  cat "$LOG"
else
  echo "no boot report yet ($LOG)"
fi

echo
echo "== update check =="
sh "$MODDIR/update.sh" check force
